use crate::config;
use anyhow::{Context, Result, ensure};
use std::{fs::File, io::Read, path::Path};

/// Register an instruction model already downloaded to disk. The model file
/// stays in place so importing large or sharded models consumes no extra space.
pub fn import(root: &Path, provider: &str, model: &str, file: &Path) -> Result<()> {
    ensure!(
        !cfg!(target_os = "android"),
        "local llama-server requires a desktop host"
    );
    let file = std::path::absolute(file)?;
    check_gguf(&file)?;
    let path = file.to_str().context("model path must be Unicode")?;
    let previous = config::snapshot(root)?;
    let mut settings = config::Config::parse(&previous)?;
    let entry = nextjson::json!({"id": provider, "models": [model], "offline_gguf": path});
    settings
        .providers
        .push(nextjson::from_value(entry).map_err(anyhow::Error::msg)?);
    config::save(root, &previous, &settings.to_json()?)
}

fn check_gguf(path: &Path) -> Result<()> {
    ensure!(path.is_absolute(), "GGUF path must be absolute");
    ensure!(
        path.metadata()?.is_file(),
        "GGUF path must refer to a regular file"
    );
    let mut file = File::open(path).context("open GGUF model")?;
    let mut header = [0; 24];
    file.read_exact(&mut header).context("read GGUF header")?;
    ensure!(header.starts_with(b"GGUF"), "expected GGUF weights");
    let version = u32::from_le_bytes(header[4..8].try_into()?);
    let tensors = u64::from_le_bytes(header[8..16].try_into()?);
    ensure!(
        (2..=3).contains(&version) && tensors > 0,
        "expected a GGUF v2/v3 model with tensors"
    );
    Ok(())
}

/// Convert a local Transformers checkpoint with an installed llama.cpp converter.
/// The converter and its dependencies are supplied by the caller.
#[cfg(not(target_os = "android"))]
pub async fn convert_hugging_face(
    source: &Path,
    output: &Path,
    python: &Path,
    converter: &Path,
) -> Result<()> {
    use nextjson::Value;
    use std::{fs, io::ErrorKind, process::Stdio};

    let source = std::path::absolute(source)?;
    let output = std::path::absolute(output)?;
    let converter = std::path::absolute(converter)?;
    ensure!(
        converter.is_file(),
        "select llama.cpp's convert_hf_to_gguf.py"
    );
    ensure!(
        output
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("gguf")),
        "output must be a .gguf file"
    );
    ensure!(!output.try_exists()?, "output GGUF already exists");
    ensure!(
        fs::read_dir(&source)?.filter_map(Result::ok).any(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            (name == "model.safetensors" || name.starts_with("model-"))
                && name.ends_with(".safetensors")
                && entry.path().is_file()
        }),
        "expected model.safetensors or model-*.safetensors in the checkpoint"
    );
    for name in ["config.json", "tokenizer_config.json"] {
        let bytes = match config::read_limited(&source.join(name), config::MAX_CONFIG) {
            Ok(bytes) => bytes,
            Err(err) if name == "tokenizer_config.json" && err.kind() == ErrorKind::NotFound => {
                continue;
            }
            Err(err) => return Err(err).with_context(|| format!("read checkpoint {name}")),
        };
        let value: Value = nextjson::from_slice(&bytes)
            .map_err(anyhow::Error::msg)
            .with_context(|| format!("parse checkpoint {name}"))?;
        ensure!(
            value.as_object().is_some() && value.get("auto_map").is_none(),
            "checkpoint {name} must be an object without custom Transformers code"
        );
    }
    let stage = tempfile::tempdir_in(output.parent().context("missing output directory")?)?;
    let staged = stage.path().join("converted.gguf");
    let status = tokio::process::Command::new(python)
        .arg("-E")
        .arg(converter)
        .args(["--outtype", "auto", "--outfile"])
        .arg(&staged)
        .arg(source)
        .env("HF_HUB_OFFLINE", "1")
        .env("TRANSFORMERS_OFFLINE", "1")
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .status()
        .await
        .context("run Python with the installed llama.cpp conversion dependencies")?;
    ensure!(status.success(), "llama.cpp conversion failed ({status})");
    check_gguf(&staged)?;
    tempfile::TempPath::try_from_path(staged)?
        .persist_noclobber(&output)
        .with_context(|| format!("save GGUF to {}", output.display()))?;
    Ok(())
}

#[cfg(target_os = "android")]
#[derive(Default)]
pub(crate) struct Backends;

#[cfg(target_os = "android")]
impl Backends {
    pub(crate) async fn connect(&self, _: &str, _: &str, _: &Path) -> Result<(url::Url, String)> {
        anyhow::bail!("run this offline model on a connected desktop gateway")
    }
}

#[cfg(not(target_os = "android"))]
mod desktop {
    use super::check_gguf;
    use anyhow::{Context, Result, ensure};
    use courierust::{
        courierust_client::{Client, ClientConfig},
        courierust_http::Method,
    };
    use ring::rand::{SecureRandom, SystemRandom};
    use std::{
        collections::BTreeMap,
        io::Write,
        net::TcpListener,
        path::{Path, PathBuf},
        process::Stdio,
        sync::Arc,
        time::Duration,
    };
    use tokio::{
        process::{Child, Command},
        sync::Mutex,
        time::{sleep, timeout},
    };
    use url::Url;

    type BackendSlot = Arc<Mutex<Option<Backend>>>;

    #[derive(Default)]
    pub(crate) struct Backends(Mutex<BTreeMap<String, BackendSlot>>);

    struct Backend {
        child: Child,
        endpoint: Url,
        key: String,
        weights: PathBuf,
        model: String,
    }

    impl Backends {
        pub(crate) async fn connect(
            &self,
            id: &str,
            model: &str,
            path: &Path,
        ) -> Result<(Url, String)> {
            let slot = self
                .0
                .lock()
                .await
                .entry(id.to_owned())
                .or_default()
                .clone();
            let mut running = slot.lock().await;
            if let Some(backend) = running.as_mut()
                && backend.model == model
                && backend.weights == path
                && backend.child.try_wait()?.is_none()
            {
                return Ok((backend.endpoint.clone(), backend.key.clone()));
            }
            drop(running.take());
            let backend = Backend::start(model, path).await?;
            let addr = (backend.endpoint.clone(), backend.key.clone());
            *running = Some(backend);
            Ok(addr)
        }
    }

    impl Backend {
        async fn start(model: &str, weights: &Path) -> Result<Self> {
            let source = weights.to_owned();
            tokio::task::spawn_blocking(move || check_gguf(&source)).await??;
            let mut secret = [0; 32];
            SystemRandom::new()
                .fill(&mut secret)
                .map_err(|_| anyhow::anyhow!("could not generate local API key"))?;
            let key = hex::encode(secret);
            let mut key_file = tempfile::NamedTempFile::new()?;
            writeln!(key_file, "{key}")?;
            key_file.flush()?;
            let addr = TcpListener::bind("127.0.0.1:0")?.local_addr()?;
            let executable =
                std::env::var_os("CRABFORGE_LLAMA_SERVER").unwrap_or_else(|| "llama-server".into());
            let mut child = Command::new(executable)
                .arg("--model")
                .arg(weights)
                .args([
                    "--host",
                    "127.0.0.1",
                    "--port",
                    &addr.port().to_string(),
                    "--alias",
                    model,
                    "--parallel",
                    "1",
                    "--ctx-size",
                    "4096",
                    "--jinja",
                ])
                .arg("--api-key-file")
                .arg(key_file.path())
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .kill_on_drop(true)
                .spawn()
                .context("start llama-server (install it on PATH or set CRABFORGE_LLAMA_SERVER)")?;
            let base = Url::parse(&format!("http://{addr}/v1/"))?;
            let models = base.join("models")?.to_string();
            crabforge_io::check_request_privacy()?;
            let client = Client::with_config(ClientConfig {
                max_body: 64 * 1024,
                max_redirects: 0,
                read_timeout: Some(Duration::from_millis(750)),
                connect_timeout: Some(Duration::from_millis(750)),
                ..Default::default()
            });
            timeout(Duration::from_secs(120), async {
                loop {
                    ensure!(
                        child.try_wait()?.is_none(),
                        "llama-server exited while loading {model}"
                    );
                    let (client, models, key, model) = (
                        client.clone(),
                        models.clone(),
                        key.clone(),
                        model.to_owned(),
                    );
                    let ready = tokio::task::spawn_blocking(move || {
                        let response = client
                            .request(&models, Method::GET)
                            .header("authorization", format!("Bearer {key}"))
                            .send()
                            .ok()?;
                        if !response.status.is_success() {
                            return None;
                        }
                        let bytes = response.body.collect_limited(64 * 1024).ok()?;
                        let catalog: nextjson::Value = nextjson::from_slice(&bytes).ok()?;
                        catalog
                            .get("data")?
                            .as_array()?
                            .iter()
                            .any(|entry| {
                                entry.get("id").and_then(nextjson::Value::as_str)
                                    == Some(model.as_str())
                            })
                            .then_some(())
                    })
                    .await?;
                    if ready.is_some() {
                        return Ok::<_, anyhow::Error>(());
                    }
                    sleep(Duration::from_millis(200)).await;
                }
            })
            .await
            .context("llama-server did not load the model within 120 seconds")??;
            Ok(Self {
                child,
                endpoint: base.join("chat/completions")?,
                key,
                weights: weights.to_owned(),
                model: model.into(),
            })
        }
    }
}

#[cfg(not(target_os = "android"))]
pub(crate) use desktop::Backends;
