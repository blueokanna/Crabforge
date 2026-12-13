use super::{register_manifest, valid_id};
use crate::{
    config,
    skills::tree::{is_link, windows_filename},
};
use anyhow::{Context, Result, ensure};
use nextjson::{NsonDeserialize, NsonSerialize, Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, env, fs, io, path::Path};

const MAX_PACKAGES: usize = 1024;
const MAX_EXECUTABLE: usize = 64 * 1024 * 1024;

#[derive(NsonDeserialize)]
#[njson(deny_unknown_fields)]
struct Registry {
    version: u32,
    packages: Vec<Package>,
}

#[derive(NsonDeserialize, NsonSerialize)]
#[njson(deny_unknown_fields)]
struct Package {
    id: String,
    name: String,
    description: String,
    version: String,
    language: String,
    artifacts: Vec<Artifact>,
    #[njson(default)]
    text_prompt: bool,
    #[njson(default)]
    searches: bool,
    #[njson(default)]
    requires_runtime: bool,
    #[njson(default)]
    reset_first: bool,
    #[njson(default)]
    session_affinity: bool,
}

#[derive(NsonDeserialize, NsonSerialize)]
#[njson(deny_unknown_fields)]
struct Artifact {
    os: String,
    arch: String,
    file: String,
    sha256: String,
}

impl Package {
    fn runtime_payload(&self) -> bool {
        matches!(self.language.as_str(), "nodejs" | "java")
    }

    fn valid_artifact(&self, artifact: &Artifact) -> bool {
        let extension = Path::new(&artifact.file)
            .extension()
            .and_then(|ext| ext.to_str());
        let portable = artifact.os == "any" && artifact.arch == "any";
        let native_target = matches!(artifact.os.as_str(), "windows" | "linux" | "macos")
            && matches!(artifact.arch.as_str(), "x86_64" | "aarch64");
        match self.language.as_str() {
            "nodejs" => {
                (portable || native_target)
                    && self.requires_runtime
                    && matches!(extension, Some("cjs" | "mjs"))
            }
            "java" => {
                (portable || native_target) && self.requires_runtime && extension == Some("jar")
            }
            _ => {
                native_target
                    && (artifact.os != "windows"
                        || extension.is_some_and(|ext| ext.eq_ignore_ascii_case("exe")))
            }
        }
    }
}

fn valid_digest(digest: &str) -> bool {
    digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn read_registry(path: &Path) -> Result<Registry> {
    let bytes = config::read_limited(path, config::MAX_CONFIG)?;
    let registry: Registry = nextjson::from_slice(&bytes)
        .map_err(|_| anyhow::anyhow!("invalid native plugin registry"))?;
    ensure!(
        registry.version == 1 && registry.packages.len() <= MAX_PACKAGES,
        "unsupported native plugin registry version or size"
    );
    let mut ids = BTreeSet::new();
    for package in &registry.packages {
        let mut targets = BTreeSet::new();
        ensure!(
            valid_id(&package.id)
                && ids.insert(&package.id)
                && semver::Version::parse(&package.version).is_ok()
                && matches!(
                    package.language.as_str(),
                    "zig" | "rust" | "c" | "cpp" | "asm" | "go" | "nodejs" | "java"
                )
                && !package.name.trim().is_empty()
                && package.name.len() <= 128
                && package.description.len() <= 2048
                && !package.artifacts.is_empty()
                && package.artifacts.iter().all(|artifact| {
                    targets.insert((&artifact.os, &artifact.arch))
                        && artifact.file.len() <= 128
                        && windows_filename(&artifact.file)
                        && package.valid_artifact(artifact)
                        && valid_digest(&artifact.sha256)
                }),
            "invalid package in native plugin registry"
        );
    }
    Ok(registry)
}

pub fn browse_registry(path: &Path) -> Result<Value> {
    let registry = read_registry(path)?;
    Ok(
        json!({"version":registry.version,"os":env::consts::OS,"arch":env::consts::ARCH,"packages":registry.packages}),
    )
}

pub fn install_from_registry(
    root: &Path,
    index: &Path,
    id: &str,
    sha256: &str,
    runtime: Option<&Path>,
    environment: &[String],
) -> Result<()> {
    ensure!(
        valid_digest(sha256),
        "supply the publisher's SHA-256 for this executable"
    );
    let registry = read_registry(index)?;
    let package = registry
        .packages
        .iter()
        .find(|package| package.id == id)
        .context("plugin is absent from the registry")?;
    ensure!(
        package.requires_runtime == runtime.is_some(),
        "supply the required local runtime only for packages that declare it"
    );
    let artifact = package
        .artifacts
        .iter()
        .find(|value| value.os == env::consts::OS && value.arch == env::consts::ARCH)
        .or_else(|| {
            package
                .artifacts
                .iter()
                .find(|value| value.os == "any" && value.arch == "any")
        })
        .context("plugin has no artifact for this operating system and architecture")?;
    ensure!(
        artifact.sha256.eq_ignore_ascii_case(sha256),
        "the pin differs from the registry SHA-256"
    );
    let source = index
        .parent()
        .context("registry has no parent directory")?
        .join(&artifact.file);
    let metadata = fs::symlink_metadata(&source)?;
    ensure!(
        metadata.is_file() && !is_link(&metadata),
        "the plugin artifact must be a regular file beside the registry"
    );
    let bytes = config::read_limited(&source, MAX_EXECUTABLE)?;
    let hash = hex::encode(Sha256::digest(&bytes));
    ensure!(
        hash.eq_ignore_ascii_case(sha256),
        "plugin executable SHA-256 does not match"
    );
    match package.language.as_str() {
        "nodejs" => ensure!(
            !bytes.is_empty() && std::str::from_utf8(&bytes).is_ok() && !bytes.contains(&0),
            "expected a UTF-8 Node.js module"
        ),
        "java" => ensure!(
            bytes.starts_with(b"PK\x03\x04"),
            "expected a Java JAR archive"
        ),
        _ => ensure!(
            matches_executable(&bytes, &artifact.os, &artifact.arch),
            "plugin binary is incompatible with this platform"
        ),
    }

    let directory = std::path::absolute(root.join("native-plugins").join(id).join(&hash))?;
    let path = directory.join(&artifact.file);
    let artifact_path = path
        .to_str()
        .context("plugin path must be UTF-8")?
        .to_owned();
    let mut command = Vec::new();
    if !package.runtime_payload() {
        command.push(artifact_path.clone());
    }
    if let Some(runtime) = runtime {
        let runtime = fs::canonicalize(runtime).context("the local runtime is unavailable")?;
        ensure!(
            runtime.is_file()
                && (!cfg!(windows)
                    || runtime
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))),
            "select a native runtime executable"
        );
        command.push(
            runtime
                .into_os_string()
                .into_string()
                .ok()
                .context("runtime path must be UTF-8")?,
        );
    }
    if package.runtime_payload() {
        if package.language == "java" {
            command.push("-jar".into());
        }
        command.push(artifact_path);
    }
    let manifest = json!({
        "version":1,"command":command,
        "text_prompt":package.text_prompt,"searches":package.searches,"reset_first":package.reset_first,"session_affinity":package.session_affinity,
        "accounts":[{"id":"main","env":environment}]
    });
    let manifest = nextjson::to_vec(&manifest).map_err(anyhow::Error::msg)?;
    register_manifest(
        root,
        id,
        &manifest,
        Some(InstallArtifact {
            path: &path,
            bytes: &bytes,
            #[cfg(unix)]
            executable: !package.runtime_payload(),
        }),
    )
}

pub(super) struct InstallArtifact<'a> {
    pub path: &'a Path,
    bytes: &'a [u8],
    #[cfg(unix)]
    executable: bool,
}

impl InstallArtifact<'_> {
    pub(super) fn publish(self, root: &Path) -> Result<()> {
        let folder = self
            .path
            .parent()
            .context("missing native plugin directory")?;
        let root = std::path::absolute(root)?;
        let mut current = root.clone();
        for component in folder.strip_prefix(&root)?.components() {
            current.push(component);
            match fs::create_dir(&current) {
                Ok(()) => (),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    let metadata = fs::symlink_metadata(&current)?;
                    ensure!(
                        metadata.is_dir() && !is_link(&metadata),
                        "native plugin directory must be a regular directory"
                    );
                }
                Err(error) => return Err(error.into()),
            }
        }
        match fs::symlink_metadata(self.path) {
            Ok(metadata) => {
                ensure!(
                    metadata.is_file() && !is_link(&metadata),
                    "native plugin destination must be a regular file"
                );
                ensure!(
                    config::read_limited(self.path, MAX_EXECUTABLE)? == self.bytes,
                    "installed plugin bytes differ from the verified artifact"
                );
                return Ok(());
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            Err(error) => return Err(error.into()),
        }
        #[cfg(unix)]
        let permissions = {
            use std::os::unix::fs::PermissionsExt;
            Some(fs::Permissions::from_mode(if self.executable {
                0o700
            } else {
                0o600
            }))
        };
        #[cfg(not(unix))]
        let permissions = None;
        config::replace_contents(self.path, self.bytes, permissions)
    }
}

fn matches_executable(bytes: &[u8], os: &str, arch: &str) -> bool {
    let word = |offset: usize| {
        bytes
            .get(offset..)?
            .get(..2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
    };
    let dword = |offset: usize| {
        bytes
            .get(offset..)?
            .get(..4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    match (os, arch) {
        ("windows", "x86_64" | "aarch64") if bytes.starts_with(b"MZ") => {
            let Some(offset) = dword(0x3c).and_then(|value| usize::try_from(value).ok()) else {
                return false;
            };
            let Some(pe) = bytes.get(offset..).and_then(|section| section.get(..48)) else {
                return false;
            };
            let machine = if arch == "x86_64" { 0x8664 } else { 0xaa64 };
            let flags = u16::from_le_bytes([pe[22], pe[23]]);
            let sections = u16::from_le_bytes([pe[6], pe[7]]) as usize;
            let optional_header = u16::from_le_bytes([pe[20], pe[21]]) as usize;
            pe.starts_with(b"PE\0\0")
                && u16::from_le_bytes([pe[4], pe[5]]) == machine
                && flags & 0x2002 == 2
                && pe[24..26] == 0x20b_u16.to_le_bytes()
                && pe[40..44] != [0; 4]
                && optional_header >= 112
                && sections > 0
                && bytes.len() - offset >= 24 + optional_header + sections * 40
        }
        ("linux", "x86_64" | "aarch64") => {
            let machine = if arch == "x86_64" { 62 } else { 183 };
            bytes.len() >= 64
                && bytes.starts_with(b"\x7fELF\x02\x01\x01")
                && word(18) == Some(machine)
                && matches!(word(16), Some(2 | 3))
                && bytes[24..32] != [0; 8]
        }
        ("macos", "x86_64" | "aarch64") => {
            let cpu = if arch == "x86_64" {
                0x0100_0007
            } else {
                0x0100_000c
            };
            bytes.len() >= 32
                && dword(0) == Some(0xfeed_facf)
                && dword(4) == Some(cpu)
                && dword(12) == Some(2)
        }
        _ => false,
    }
}

#[cfg(all(
    test,
    any(target_os = "windows", target_os = "linux", target_os = "macos"),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
mod tests {
    use super::*;

    #[test]
    fn runtime_payload_is_installed_with_fixed_entry_arguments() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let root = directory.path().join("installation");
        let index = directory.path().join("native-plugins.json");
        let runtime = env::current_exe()?;
        for (id, language, file, bytes, java) in [
            (
                "example-node",
                "nodejs",
                "adapter.mjs",
                &b"export {}\n"[..],
                false,
            ),
            (
                "example-java",
                "java",
                "adapter.jar",
                &b"PK\x03\x04test fixture"[..],
                true,
            ),
        ] {
            fs::write(directory.path().join(file), bytes)?;
            let hash = hex::encode(Sha256::digest(bytes));
            let catalog = json!({"version":1,"packages":[{"id":id,"name":id,
                "description":"", "version":"1.0.0","language":language,
                "requires_runtime":true,"artifacts":[{"os":"any","arch":"any","file":file,"sha256":hash}]}]});
            fs::write(&index, catalog.to_string())?;
            assert!(install_from_registry(&root, &index, id, &hash, None, &[]).is_err());
            install_from_registry(&root, &index, id, &hash, Some(&runtime), &[])?;
            let manifest = super::super::load(&root, id)?;
            assert_eq!(Path::new(&manifest.command[0]), fs::canonicalize(&runtime)?);
            assert_eq!(manifest.command.len(), if java { 3 } else { 2 });
            if java {
                assert_eq!(manifest.command[1], "-jar");
            }
            let stored = Path::new(manifest.command.last().unwrap());
            assert_eq!(stored.file_name().unwrap(), file);
            assert_eq!(fs::read(stored)?, bytes);
        }
        Ok(())
    }

    #[test]
    fn registry_checks_pin_and_platform_before_registering() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let root = directory.path().join("installation");
        let index = directory.path().join("native-plugins.json");
        let file = format!("fixture{}", env::consts::EXE_SUFFIX);
        let binary = directory.path().join(&file);
        // Only the headers are relevant to the format check. Keep the fixture small
        // even when the test runner has a large debug information section.
        use io::Read;
        let mut bytes = Vec::new();
        fs::File::open(env::current_exe()?)?
            .take(8192)
            .read_to_end(&mut bytes)?;
        fs::write(&binary, &bytes)?;
        let hash = hex::encode(Sha256::digest(&bytes));
        let package = json!({"version":1,"packages":[{"id":"fixture","name":"Fixture",
            "description":"","version":"1.0.0","language":"rust","artifacts":[{
            "os":env::consts::OS,"arch":env::consts::ARCH,"file":file,"sha256":hash}]}]});
        fs::write(&index, package.to_string())?;
        assert!(browse_registry(&index)?.pointer("/packages/0/id").is_some());
        assert!(
            install_from_registry(&root, &index, "fixture", &"0".repeat(64), None, &[]).is_err()
        );
        assert!(!root.exists());
        install_from_registry(&root, &index, "fixture", &hash, None, &[])?;
        install_from_registry(&root, &index, "fixture", &hash, None, &[])?;
        let changed = package.to_string().replace(
            "\"language\":\"rust\"",
            "\"language\":\"rust\",\"text_prompt\":true",
        );
        fs::write(&index, changed)?;
        assert!(install_from_registry(&root, &index, "fixture", &hash, None, &[]).is_err());
        let config = config::load(&root)?;
        assert_eq!(
            config.providers[0].subscription_plugin.as_deref(),
            Some("fixture")
        );
        assert!(!matches_executable(
            b"#!/bin/sh\n",
            env::consts::OS,
            env::consts::ARCH
        ));
        Ok(())
    }
}
