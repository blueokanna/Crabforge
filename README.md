<p align="center"><img src="assets/crabforge-mark.png" width="88" alt="Crabforge logo"></p>

<h1 align="center">Crabforge</h1>

<p align="center">A local model gateway, subscription console, and GGUF agent.</p>

<p align="center">
  <a href="https://github.com/blueokanna/Crabforge/releases/latest">Downloads</a> ·
  <a href="docs/windows-release.en.md">Verify the Windows download</a> ·
  <a href="README.zh-CN.md">简体中文</a>
</p>

Crabforge gives AI clients one local gateway address. Connect API and subscription accounts in **Providers**, publish a stable model ID with **Route groups**, and inspect each upstream attempt in **Routes**. The desktop and CLI can also run an agent with an imported GGUF or a configured API model, selected skills, and read-only workspace tools. Both share a Rust core and configuration.

For provider setup on **v0.1.1**, see the archived README. [v0.1.1 README](https://github.com/blueokanna/Crabforge/blob/v0.1.1/README.md)

![Windows Routes page showing Antigravity CLI, the Crabforge gateway, and both upstream attempts](docs/screenshots/windows-0.1.5/routes-en.png)

*Windows x64 desktop test. The OpenAI API fixture returns `503`, then the DeepSeek API fixture returns `200`.*

## Get started

1. Download the package for your platform and its `.sha256` file from the same release. On Windows x64, use the portable EXE, MSI, or setup EXE. On Linux x64, run `crabforge/crabforge` from the extracted archive. On macOS arm64, open `Crabforge.app` in the extracted `crabforge` folder. Android 7.0 or later supports `arm64-v8a` and `x86_64`. [Releases](https://github.com/blueokanna/Crabforge/releases) · [Windows verification](docs/windows-release.en.md)
2. In **Providers → Add provider**, choose a preset or enter a custom endpoint. If the provider requires a key, paste it into **API key (optional)** or set **API key environment variable** under **Advanced settings**. Use **Load model catalog** if supported, or enter the upstream model IDs manually.
3. In **Gateway**, select **Start gateway**, then **Copy client key**. Open **Models** from the top-right gateway menu. Configure your OpenAI-compatible client with the gateway base URL (`http://127.0.0.1:3330/v1` by default), the copied `sk-forge-…` key, and the full model ID. Existing configurations keep their saved port. Previously configured clients can continue using their original hexadecimal key.

The Windows package includes `crabforge-cli.exe` and its legacy alias `carbforge-cli.exe`. Run `./crabforge-cli.exe serve` from the installed or extracted package directory. In another PowerShell window in that directory, query the gateway’s authenticated model list using the saved port.

```powershell
$gatewayKey = (./crabforge-cli.exe key).Trim()
Invoke-RestMethod -Uri 'http://127.0.0.1:3330/v1/models' `
  -Headers @{ Authorization = "Bearer $gatewayKey" } |
  Select-Object -ExpandProperty data |
  Select-Object -ExpandProperty id
```

The HTTP gateway listens on loopback. Cross-origin browser clients need their origin on the allowlist. On Windows, settings and the gateway key default to `%LOCALAPPDATA%\com.blue.crabforge`. Set `CRABFORGE_HOME` to an absolute path for the desktop app and CLI, or pass `--data-dir` to the CLI. Android stores its configuration in app-private storage.

![Windows Gateway page showing the saved API address, client key action and client connections](docs/screenshots/windows-0.1.5/en-gateway.png)

## Providers, models, and routing

| Task | In Crabforge |
| --- | --- |
| Connect an upstream | Add or edit a provider while the desktop gateway is running. Saved endpoints, credentials and model selections apply to new requests. Use **Models** to copy a qualified model ID. |
| Publish one model ID for multiple upstreams | Create a route group with ordered failover, rotation, weighted selection, or manual selection. Groups can set request-matching rules, first-content timeouts, and retry budgets. |
| Follow a request | Open **Routes** to see the client, gateway, and upstream model for recent and in-flight attempts. The outcome shows HTTP status or cancellation before the response. |
| Move configuration between installations | Import selected entries from a supported encrypted backup with `import-backup`. Export and import a route group with `group share` and `group import`. |

The gateway serves OpenAI Chat Completions and Responses, Anthropic Messages, and Gemini Developer API endpoints. It forwards native requests and translates supported generation requests. Model catalog refresh, subscription usage, and audio, image, video, and decision endpoints depend on upstream support. [Operator guide (中文)](CRABFORGE.md)

For an OpenAI API key, select the **OpenAI** preset and use **Load model catalog**. It requests `https://api.openai.com/v1/models` with your key. **Advanced settings** can override the catalog URL, set the key environment variable, and schedule refresh with model inclusion patterns. Discovery reports network and HTTP errors in the editor.

On Windows, API catalog and inference requests use proxy environment variables first, then the current user's manual Windows proxy. Loopback stays direct, and applicable Windows bypass rules and `NO_PROXY` apply.

### Subscriptions and web sessions

| Integration | Setup |
| --- | --- |
| ChatGPT subscription | Install the official Codex CLI or set `CRABFORGE_CODEX`. Select **Connect ChatGPT** to use OpenAI’s browser or device authorization. |
| OpenAI API | Select the **OpenAI** preset and enter an API key issued by the OpenAI Platform. |
| Claude | Use a Claude Console key with Anthropic Messages. Claude Code supports its own subscription sign-in. Third-party Claude.ai login requires Anthropic approval. |
| GitHub Copilot | Select **Connect GitHub Copilot**, choose the Rust adapter and official Copilot runtime, and authorize the account in the browser. |
| Antigravity | Install `agy` 1.5.18 or later, then choose **Antigravity plugin** under **Providers**. The Windows x64 package includes the Zig adapter. |
| Gemini | Use the **Gemini** preset with an API key. The published Gemini CLI requires Node.js and has no native subscription adapter in Crabforge. |
| Kimi Code and GLM Coding Plan | Select the preset for your key’s service and region. |
| Custom subscription | Select **Register subscription plugin** and load a manifest for a native C, Zig, Rust or assembly executable. |

Subscription plugins can publish a live model directory and optional account or per-model quota windows. Crabforge uses quota to choose an available account. Sign-in and sign-out update the model directory without a gateway restart. [Subscription and client setup](docs/subscriptions.md) · [Native plugins](docs/subscription-plugins.md)

![Crabforge 0.1.4 on Windows showing two test account quotas and an account with unknown quota](docs/screenshots/windows-0.1.4/subscription-accounts-en.png)

*Windows Release build with three test accounts from a native Rust subscription plugin.*

For DeepSeek Web, ChatGLM Web, Perplexity Web, and ChatGPT Web, install Chrome and a matching ChromeDriver on `PATH` or set `CRABFORGE_CHROMEDRIVER`. After sign-in, the provider card offers **Sign out** and **Switch account**. Chrome runs in the background for requests. Perplexity reads its account’s model picker after sign-in verification or a manual catalog refresh. ChatGPT Web uses the model selected in its Chrome profile.

Request a browser model by its qualified ID from **Models**. Route groups and API fallback skip browser profiles. Each site accepts one active turn. Detected restrictions, verification pages, and rate limits pause automation for that site across restarts. After reviewing the site in its Crabforge login window, select **Verify sign-in** to resume.

With OpenCode V2 and the gateway running, launch with `crabforge-cli agent opencode '<model-id>'`. For manual configuration, use `http://127.0.0.1:3330/agent/opencode/v1`. The gateway associates turns and tool results with the client’s session ID. A new session starts a separate conversation. After a gateway restart, conversation eviction, or a history edit, the gateway rebuilds context from the history provided by the client. Browser, Codex and Antigravity account routes support text and client-side function tools. Browser and Antigravity routes depend on the model returning the expected tool-call format.

### Local agent

For GGUF, install `llama-server` on `PATH` or set `CRABFORGE_LLAMA_SERVER`, then stop the gateway and register weights in **Providers → Import GGUF model**. In **Local agent**, choose the GGUF or configured API model, select any skills or folder for the session, then select **Start session**. The agent can read selected skills, list workspace directories, and open UTF-8 text files. The primary model receives conversation history and tool results. **Stop response** cancels the current turn. The agent works with the gateway stopped. [llama.cpp](https://github.com/ggml-org/llama.cpp)

To consult a signed-in browser model, choose **Web model** in the session setup or pass `--web-model <provider/model>` to `local-agent`. Send `/web your question` to send only that question to the selected website. The primary model receives the reply as reference material. The browser integration is off by default.

The same GGUF remains available as an API model when the gateway is running. Android clients can access it through a peer tunnel to the desktop. The CLI also provides `model import-hf` for Safetensors checkpoints supported by the installed llama.cpp converter. [Peer tunnel setup (中文)](CRABFORGE.md#p2p)

```sh
crabforge-cli model import offline qwen3-4b "./Qwen3-4B-Q4_K_M.gguf"
crabforge-cli skills import ./my-review-skill
crabforge-cli local-agent offline/qwen3-4b --workspace . --skill my-review-skill
```

On Windows, Qwen3 4B called `read_file` and `read_skill` and recalled the returned values on later turns. Tool calling depends on the model and its chat template.

![Crabforge 0.1.4 local agent on Windows showing Qwen3 4B using read_skill to retrieve the review code](docs/screenshots/windows-0.1.4/local-agent-en.png)

*The imported Qwen3 4B GGUF reads a selected skill through `read_skill` while the gateway is stopped.*

## Desktop and clients

![Light Client connections page on Windows showing Quick client setup, local resources, and client profiles](docs/screenshots/windows-b19ead1d/clients-en.png)

*Windows development build based on `b19ead1d`. Claude Code is selected and the gateway is stopped.*

The desktop uses Material 3 Expressive color schemes and Material Symbols Rounded. It follows the Windows accent and system light, dark, and high-contrast settings. Client profiles and provider presets display their brand artwork where available. With Google Sans selected, the desktop uses HarmonyOS Sans SC for Han characters. Choose HarmonyOS Sans SC to use it for both English and Chinese. [Font sources and licenses](assets/fonts/manifest.json)

- **Antigravity CLI.** Install `agy` and put it on `PATH`. With the gateway running, run `crabforge-cli agent antigravity '<model-id>'` from your project directory, using a model ID from **Models** and placing `crabforge-cli` on `PATH` or invoking it by its full path. The launcher passes the gateway key and endpoint to that session using Antigravity’s Gemini API key mode. [Antigravity guide](docs/antigravity.md)
- **Quick client setup.** Open **Client connections → Quick client setup** for Codex and Claude Code launch commands, DeepSeek Harness provider settings, and the WorkBuddy custom protocol URL. Choose the model first. The same setup accepts models served through plan APIs and signed-in browser profiles. [Subscription and client setup](docs/subscriptions.md)
- **Accounts and balances.** In **Providers → Accounts and balances**, query the balance for a configured DeepSeek API key. Choose **Antigravity CLI → Open Antigravity CLI**. In the signed-in terminal, run `/usage` for model quotas and reset times or `/credits` for the AI credit balance. [Model quotas](https://antigravity.google/docs/cli/commands/usage/) · [AI credits](https://antigravity.google/docs/cli/commands/credits/)
- **Hooks and plugins.** Open **Client connections → Hooks** to add a command hook or try the built-in Rust privacy hook. Put `crabforge-cli` on the client’s `PATH`, save the hook, and assign it to a supported client. In Codex, review and trust the assigned hook using `/hooks`. For a custom Rust hook, build an executable that reads the client’s JSON event from stdin and use its path as the hook command. **Shared plugin library** imports native bundles that can include the executable.
- **Native MCP tools.** In the client’s **Project MCP → MCP library**, select **Add native executable** and assign the tool to the project. Build the Rust, C, or assembly executable for the client’s OS and architecture and implement MCP over stdin and stdout. For OpenCode V2, this imports the tool into `mcp.servers` with the classic MCP handshake. For tools that implement MCP `2026-07-28`, edit `opencode_protocol` in the library entry. [OpenCode MCP](https://opencode.ai/docs/mcp-servers)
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
