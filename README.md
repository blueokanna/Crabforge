<p align="center"><img src="assets/crabforge-mark.png" width="88" alt="Crabforge logo"></p>

<h1 align="center">Crabforge</h1>

<p align="center">A local model gateway and console for AI clients.</p>

<p align="center">
  <a href="https://github.com/blueokanna/Crabforge/releases/latest">Downloads</a> ·
  <a href="docs/windows-release.en.md">Verify the download</a> ·
  <a href="README.zh-CN.md">简体中文</a>
</p>

![Crabforge on Windows in dark mode, showing an Antigravity CLI request falling back from OpenAI to DeepSeek](docs/screenshots/routes-en.png)

*Windows `0.1.1` development build with a local routing fixture.*

Configure upstream models in **Providers**, publish a stable model ID with **Route groups**, and inspect the gateway’s attempts in **Routes**. Clients connect to a single local gateway endpoint while you manage upstream connections in Crabforge. The Flutter desktop and the CLI use the same Rust core and configuration.

## Get started

1. Download the package for your platform and its `.sha256` file from the same release. On Windows x64, extract the entire ZIP and run `desktop\crabforge.exe`. On Linux x64, extract the archive and run `crabforge/crabforge`. On macOS arm64, extract and open `Crabforge.app`. On Android, install the arm64/x86_64 APK. [Releases](https://github.com/blueokanna/Crabforge/releases) · [Windows verification](docs/windows-release.en.md)
2. In **Providers → Add provider**, choose a preset or enter a custom endpoint. Paste the upstream API key and load or enter the model IDs. To use a key from the launch environment, set **API key environment variable** under **Advanced settings**.
3. In **Gateway**, select **Start gateway**, then **Copy client key**. For an OpenAI-compatible client, use `http://127.0.0.1:3425/v1` unless you changed the listen address. Use the copied client key and a model ID from **Models**.

The ZIP also contains `crabforge-cli.exe` and `carbforge-cli.exe`. They expose the same commands. To run the gateway in a terminal, use `./crabforge-cli.exe serve` with the upstream credentials available to that process. In another PowerShell window in the extracted directory, query the default gateway’s authenticated model list.

```powershell
$gatewayKey = (./crabforge-cli.exe key).Trim()
Invoke-RestMethod -Uri 'http://127.0.0.1:3425/v1/models' `
  -Headers @{ Authorization = "Bearer $gatewayKey" } |
  Select-Object -ExpandProperty data |
  Select-Object -ExpandProperty id
```

The HTTP gateway listens on loopback. Browser clients need their origin on the allowlist. On Windows, settings and the gateway key default to `%LOCALAPPDATA%\com.blue.crabforge`. Set `CRABFORGE_HOME` to an absolute path or pass `--data-dir` to isolate a desktop installation. Android stores its configuration in app-private storage.

## Providers, models, and routing

| Task | In Crabforge |
| --- | --- |
| Connect an upstream | Configure a provider from a preset or enter a custom API endpoint. Use **Models** to search and copy the IDs visible in the desktop catalog. |
| Publish one model ID for multiple upstreams | Create a route group with ordered failover, rotation, weighted selection, or manual selection. Groups can set request-matching rules, first-content timeouts, and retry budgets. |
| Follow a request | Open **Routes** to see the client, gateway, and upstream model for recent and in-flight attempts. The outcome shows HTTP status or cancellation before the response. |
| Move configuration between installations | Import selected entries from a supported encrypted backup with `import-backup`. Export and import a route group with `group share` and `group import`. |

The gateway serves OpenAI Chat Completions and Responses, Anthropic Messages, and Gemini Developer API endpoints. It forwards native requests and translates supported generation requests. Model catalog refresh, subscription usage, and audio, image, video, and decision endpoints depend on upstream support. [Operator guide (中文)](CRABFORGE.md)

### Web sessions and offline models

On desktop, install Chrome and put a matching ChromeDriver on `PATH` or set `CRABFORGE_CHROMEDRIVER`. In **Providers**, add DeepSeek Web, ChatGLM Web, or Perplexity Web and sign in from its provider card. Each site uses its own Crabforge profile. Send `model`, string-content `messages`, and optionally `stream` to `/v1/chat/completions`. Each request opens a fresh conversation and includes the supplied history. A successful stream ends with `[DONE]`. If the upstream fails after streaming starts, read the SSE error event. Windows tests used signed-in sessions on all three sites to verify incremental replies, completion, cancellation, and an SSE error after closing the provider tab. Chunk timing depends on when the site displays stable reply text.

Install `llama-server` on `PATH`, or set `CRABFORGE_LLAMA_SERVER` to its executable. With the gateway stopped, use **Providers → Import GGUF model**, or run the first command below. Crabforge registers the file in place and starts `llama-server` on loopback when the route first receives a request. The second command converts a local Safetensors checkpoint supported by the installed llama.cpp converter. Android clients can use offline models through a connected desktop gateway. [llama.cpp](https://github.com/ggml-org/llama.cpp)

Windows tests streamed replies from DeepSeek R1 Distill Qwen 1.5B, Qwen3 4B, and a converted SmolLM2-135M-Instruct checkpoint. A native picker test verified in-place registration and that stopping the gateway closes the managed process and its listener.

```sh
crabforge-cli model import offline qwen3-4b "./Qwen3-4B-Q4_K_M.gguf"
crabforge-cli model import-hf local-hf smollm2 "./SmolLM2-135M-Instruct" "./smollm2.gguf" --converter "./llama.cpp/convert_hf_to_gguf.py" --python python
```

## Desktop and clients

![Crabforge on Windows showing client connection settings, local resources, and a grid of client profiles](docs/screenshots/clients-en.png)

*Client connections in Windows source build `7ee1760`.*

The desktop uses Material 3 Expressive color schemes and Material Symbols Rounded. It follows the Windows accent and system light, dark, and high-contrast settings. Client profiles and provider presets display their brand artwork where available. With Google Sans selected, the desktop uses HarmonyOS Sans SC for Han characters. Choose HarmonyOS Sans SC to use it for both English and Chinese. [Font sources and licenses](assets/fonts/manifest.json)

- **Antigravity CLI.** Install `agy` and put it on `PATH`. With the gateway running, run `crabforge-cli agent antigravity '<model-id>'` from your project directory, using a model ID from **Models** and placing `crabforge-cli` on `PATH` or invoking it by its full path. The launcher passes the gateway key and endpoint to that session using Antigravity’s Gemini API key mode. [Antigravity guide](docs/antigravity.md)
- **Quick client setup.** Open **Client connections → Quick client setup** to detect local clients, copy a launch command, or view the custom provider fields for DeepSeek Harness. In **Providers → Accounts and balances**, read the balance for a configured DeepSeek API key or open Antigravity CLI. Sign in to Antigravity and run `/usage` for quotas or `/credits` for the AI credit balance. [Antigravity quota panel](https://antigravity.google/docs/cli/commands/usage/)
- **Hooks and plugins.** Open **Client connections → Hooks** to add a command hook or try the built-in Rust privacy hook. Put `crabforge-cli` on the client’s `PATH`, save the hook, and assign it to a supported client. In Codex, review and trust the assigned hook using `/hooks`. For a custom Rust hook, build an executable that reads the client’s JSON event from stdin and use its path as the hook command. **Shared plugin library** imports native bundles that can include the executable.
- **Request redaction.** Enable **Redact outgoing requests** in **Gateway** to mask recognized secrets and email addresses in JSON sent upstream. Multipart uploads return HTTP 415 while redaction is enabled.
- **Local sessions and memory.** Open **Client connections** to manage project instructions, MCP, and memory. Optional memory tasks include extraction, nightly cleanup, publication to client instructions, and WebDAV sync. Run `crabforge-cli memory --help` for CLI controls. [Operator guide (中文)](CRABFORGE.md)

## Build from source

CI pins Rust `1.99.1` and Flutter `3.47.9`. On Windows, install the Visual Studio **Desktop development with C++** workload and a Windows SDK. Run from the repository root. [Windows CI](.github/workflows/windows-build.yml)

```powershell
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo build --locked --release --package crabforge-cli
Set-Location gui
flutter pub get --enforce-lockfile
flutter analyze --no-pub
flutter test --no-pub
flutter build windows --release --no-pub
```

From `gui`, use `flutter build linux --release`, `flutter build macos --release`, or `flutter build apk --release --target-platform=android-arm64,android-x64` on the corresponding build host. Android uses JDK 17, NDK `28.2.13676358`, and `cargo-ndk`. The release workflow runs native smoke tests on all four platforms before attaching verifiable packages to a release. [Platform CI](.github/workflows/platform-build.yml) · [Release workflow](.github/workflows/windows-release.yml)

Crabforge’s source is licensed under the PolyForm Perimeter License 1.0.0. Third-party components and assets have their own terms. [License](LICENSE) · [Third-party licenses](licenses/)
