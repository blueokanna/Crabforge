use std::{env, fs, path::PathBuf};

fn main() {
    const PAYLOAD: &str = "CRABFORGE_PORTABLE_PAYLOAD";
    const DIGEST: &str = "CRABFORGE_PORTABLE_SHA256";
    println!("cargo:rerun-if-env-changed={PAYLOAD}");
    println!("cargo:rerun-if-env-changed={DIGEST}");
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    #[cfg(windows)]
    embed_icon(&output);
    let source = match env::var_os(PAYLOAD) {
        Some(path) => {
            let path = PathBuf::from(path).canonicalize().expect("Windows payload");
            println!("cargo:rerun-if-changed={}", path.display());
            let digest = env::var(DIGEST).expect("Windows payload SHA-256");
            assert!(digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()));
            format!(
                "const DIGEST: &str = {digest:?};\nconst PAYLOAD: &[u8] = include_bytes!({path:?});\n"
            )
        }
        None => "const DIGEST: &str = \"\";\nconst PAYLOAD: &[u8] = &[];\n".to_owned(),
    };
    fs::write(output.join("payload.rs"), source).expect("generate Windows payload descriptor");
}

#[cfg(windows)]
fn embed_icon(output: &std::path::Path) {
    const ICON: &str = "../../gui/windows/runner/resources/app_icon.ico";
    println!("cargo:rerun-if-changed={ICON}");
    let target = env::var("TARGET").expect("Cargo target");
    if !target.ends_with("-windows-msvc") {
        return;
    }
    let arch = env::var("CARGO_CFG_TARGET_ARCH").expect("Cargo target architecture");
    let sdk = find_msvc_tools::find_windows_sdk(&arch).expect("find the Windows SDK");
    let compiler = sdk
        .path()
        .map(|path| path.join("rc.exe"))
        .find(|path| path.is_file())
        .expect("find the Windows SDK resource compiler");
    fs::copy(ICON, output.join("app_icon.ico")).expect("copy the Crabforge icon");
    fs::write(output.join("app_icon.rc"), "101 ICON \"app_icon.ico\"\n")
        .expect("write the Windows icon resource script");
    let status = std::process::Command::new(compiler)
        .current_dir(output)
        .args(["/nologo", "/fo", "app_icon.res", "app_icon.rc"])
        .status()
        .expect("compile the Windows icon resource");
    assert!(
        status.success(),
        "compile the Windows icon resource: {status}"
    );
    println!(
        "cargo:rustc-link-arg-bin=crabforge-windows-portable={}",
        output.join("app_icon.res").display()
    );
}
