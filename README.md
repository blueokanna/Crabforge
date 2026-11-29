<p align="center"><img src="assets/crabforge-mark.png" width="88" alt="Crabforge logo"></p>

<h1 align="center">Crabforge</h1>

<p align="center">A local model gateway and console for AI clients.</p>

<p align="center">
  <a href="https://github.com/blueokanna/Crabforge/releases/latest">Downloads</a> ·
  <a href="docs/windows-release.en.md">Verify the Windows download</a> ·
  <a href="README.zh-CN.md">简体中文</a>
</p>

Crabforge gives AI clients one local gateway address. Set up upstreams in **Providers**, publish a stable model ID with **Route groups**, and inspect each upstream attempt in **Routes**. The Flutter console and CLI share the same Rust core and configuration.

For provider setup on **v0.1.1**, see the archived README. [v0.1.1 README](https://github.com/blueokanna/Crabforge/blob/v0.1.1/README.md)

![Dark Routes page on Windows showing Antigravity CLI, the Crabforge gateway, and both upstream attempts](docs/screenshots/windows-b19ead1d/routes-en.png)

*Windows development build based on `b19ead1d`. In this local routing test, OpenAI returns `503` and the gateway falls back to DeepSeek, which returns `200`.*

## Get started

1. Download the package for your platform and its `.sha256` file from the same release. On Windows x64, run the portable EXE directly, or use the MSI or setup EXE to install. For the v0.1.2 Windows ZIP, extract the full archive and run `desktop\crabforge.exe`. On Linux x64, extract the archive and run `crabforge/crabforge`. On macOS arm64, open `Crabforge.app` inside the extracted `crabforge` folder. On Android 7.0 or later, install the APK, which supports `arm64-v8a` and `x86_64`. [Releases](https://github.com/blueokanna/Crabforge/releases) · [Windows verification](docs/windows-release.en.md)
2. In **Providers → Add provider**, choose a preset or enter a custom endpoint. If the provider requires a key, paste it into **API key (optional)** or set **API key environment variable** under **Advanced settings**. Use **Load model catalog** if supported, or enter the upstream model IDs manually.
3. In **Gateway**, select **Start gateway**, then **Copy client key**. Configure your OpenAI-compatible client with the gateway base URL (`http://127.0.0.1:3330/v1` by default), the copied client key, and the exact ID from **Models**. Existing configurations keep their saved port.

The Windows package includes `crabforge-cli.exe` and its legacy alias `carbforge-cli.exe`. From the installed or extracted package directory, run `./crabforge-cli.exe serve` with the upstream credentials available to that process. In another PowerShell window in that directory, query the gateway’s authenticated model list. Use `3425` for the default v0.1.2 configuration.

```powershell
$gatewayKey = (./crabforge-cli.exe key).Trim()
Invoke-RestMethod -Uri 'http://127.0.0.1:3330/v1/models' `
  -Headers @{ Authorization = "Bearer $gatewayKey" } |
  Select-Object -ExpandProperty data |
  Select-Object -ExpandProperty id
```

The HTTP gateway listens on loopback. Cross-origin browser clients need their origin on the allowlist. On Windows, settings and the gateway key default to `%LOCALAPPDATA%\com.blue.crabforge`. Set `CRABFORGE_HOME` to an absolute path for the desktop app and CLI, or pass `--data-dir` to the CLI. Android stores its configuration in app-private storage.

## Providers, models, and routing

| Task | In Crabforge |
| --- | --- |
| Connect an upstream | Configure a provider from a preset or enter a custom API endpoint. Use **Models** to search and copy the IDs visible in the desktop catalog. |
| Publish one model ID for multiple upstreams | Create a route group with ordered failover, rotation, weighted selection, or manual selection. Groups can set request-matching rules, first-content timeouts, and retry budgets. |
| Follow a request | Open **Routes** to see the client, gateway, and upstream model for recent and in-flight attempts. The outcome shows HTTP status or cancellation before the response. |
| Move configuration between installations | Import selected entries from a supported encrypted backup with `import-backup`. Export and import a route group with `group share` and `group import`. |

The gateway serves OpenAI Chat Completions and Responses, Anthropic Messages, and Gemini Developer API endpoints. It forwards native requests and translates supported generation requests. Model catalog refresh, subscription usage, and audio, image, video, and decision endpoints depend on upstream support. [Operator guide (中文)](CRABFORGE.md)

### Web sessions and offline models

On desktop, install Chrome and put a matching ChromeDriver on `PATH` or set `CRABFORGE_CHROMEDRIVER`. In **Providers**, add DeepSeek Web, ChatGLM Web, Perplexity Web, or ChatGPT Web and open the provider card to sign in. Each site uses its own Crabforge profile. Perplexity sign-in reads models selectable by that account. Use **Read models** on its provider card to update the list when access changes. ChatGPT Web uses the model selected in its browser profile.

For OpenCode, use `http://127.0.0.1:3330/agent/opencode/` as the base URL and copy the model ID from **Models**. For example, use `perplexity-web/gpt-6.2-sol` when the account offers GPT-6.2 Sol. Browser-backed requests open a fresh conversation with the supplied text history. The client executes any requested functions and sends their results back. Function calls arrive after the browser turn completes, and models can decline or produce an invalid tool response. With Chat Completions, a successful stream ends with `[DONE]`. Failures after streaming begins arrive as SSE error events.

With OpenCode V2 installed and the gateway running, launch a configured session with `crabforge-cli agent opencode perplexity-web/gpt-6.2-sol`. A model ID missing from that account’s catalog returns `model_not_found`. [Subscription and client setup](docs/subscriptions.md)

Install `llama-server` on `PATH`, or set `CRABFORGE_LLAMA_SERVER` to its executable. With the gateway stopped, use **Providers → Import GGUF model**, or run the first command below. Crabforge registers the file in place and starts `llama-server` on loopback when the route first receives a request. The second command converts a local Safetensors checkpoint supported by the installed llama.cpp converter. Android clients can use these models through a peer tunnel to a desktop gateway. [llama.cpp](https://github.com/ggml-org/llama.cpp) · [Peer tunnel setup (中文)](CRABFORGE.md#p2p)

Windows tests streamed replies from DeepSeek R1 Distill Qwen 1.5B, Qwen3 4B, and a converted SmolLM2-135M-Instruct checkpoint. A native picker test verified in-place registration and that stopping the gateway closes the managed process and its listener.

```sh
crabforge-cli model import offline qwen3-4b "./Qwen3-4B-Q4_K_M.gguf"
crabforge-cli model import-hf local-hf smollm2 "./SmolLM2-135M-Instruct" "./smollm2.gguf" --converter "./llama.cpp/convert_hf_to_gguf.py" --python python
```

## Desktop and clients

![Light Client connections page on Windows showing Quick client setup, local resources, and client profiles](docs/screenshots/windows-b19ead1d/clients-en.png)

*Windows development build based on `b19ead1d`. Claude Code is selected and the gateway is stopped.*

The desktop uses Material 3 Expressive color schemes and Material Symbols Rounded. It follows the Windows accent and system light, dark, and high-contrast settings. Client profiles and provider presets display their brand artwork where available. With Google Sans selected, the desktop uses HarmonyOS Sans SC for Han characters. Choose HarmonyOS Sans SC to use it for both English and Chinese. [Font sources and licenses](assets/fonts/manifest.json)

- **Antigravity CLI.** Install `agy` and put it on `PATH`. With the gateway running, run `crabforge-cli agent antigravity '<model-id>'` from your project directory, using a model ID from **Models** and placing `crabforge-cli` on `PATH` or invoking it by its full path. The launcher passes the gateway key and endpoint to that session using Antigravity’s Gemini API key mode. [Antigravity guide](docs/antigravity.md)
- **Quick client setup.** Open **Client connections → Quick client setup** for Codex and Claude Code launch commands, DeepSeek Harness provider settings, and the WorkBuddy custom protocol URL. Choose the model first. The same setup accepts models served through plan APIs and signed-in browser profiles. [Subscription and client setup](docs/subscriptions.md)
- **Accounts and balances.** In **Providers → Accounts and balances**, query the balance for a configured DeepSeek API key. Choose **Antigravity CLI → Open Antigravity CLI**. In the signed-in terminal, run `/usage` for model quotas and reset times or `/credits` for the AI credit balance. [Model quotas](https://antigravity.google/docs/cli/commands/usage/) · [AI credits](https://antigravity.google/docs/cli/commands/credits/)
- **Hooks and plugins.** Open **Client connections → Hooks** to add a command hook or try the built-in Rust privacy hook. Put `crabforge-cli` on the client’s `PATH`, save the hook, and assign it to a supported client. In Codex, review and trust the assigned hook using `/hooks`. For a custom Rust hook, build an executable that reads the client’s JSON event from stdin and use its path as the hook command. **Shared plugin library** imports native bundles that can include the executable.
- **Request redaction.** Stop the gateway, then enable **Redact outgoing requests** on the **Gateway** page. The gateway masks recognized secrets and email addresses in JSON before forwarding. Multipart uploads return HTTP 415 while redaction is enabled.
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

On the corresponding build host, fetch dependencies from `gui` with `flutter pub get --enforce-lockfile`, then run `flutter build linux --release`, `flutter build macos --release`, or `flutter build apk --release --target-platform=android-arm64,android-x64`. Android uses JDK 17, NDK `28.2.13676358`, `cargo-ndk` `4.1.2`, and the Rust targets `aarch64-linux-android` and `x86_64-linux-android`. [Platform CI](.github/workflows/platform-build.yml)

Publication requires native checks on all four platforms. Release packages include SHA-256 sidecars and GitHub build provenance. Windows packages include a `SHA256SUMS` manifest and the Windows release publishes a copy alongside them. Android APKs carry the configured publisher signature. Windows Authenticode signatures depend on the release signing configuration. [Release workflow](.github/workflows/windows-release.yml)

Crabforge’s source is licensed under the PolyForm Perimeter License 1.0.0. Third-party components and assets have their own terms. [License](LICENSE) · [Third-party licenses](licenses/)
