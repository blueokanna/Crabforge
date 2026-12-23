<p align="center"><img src="assets/crabforge-mark.png" width="88" alt="Crabforge logo"></p>

<h1 align="center">Crabforge</h1>

<p align="center">A local gateway for model APIs, subscription accounts and GGUF inference</p>

<p align="center">
  <a href="https://github.com/blueokanna/Crabforge/releases/latest">Download</a> ·
  <a href="docs/windows-release.en.md">Verify a Windows package</a> ·
  <a href="README.zh-CN.md">简体中文</a>
</p>

Crabforge serves model APIs, subscription accounts and local GGUF inference through one authenticated HTTP gateway. Address an upstream as `provider/model` or use `group/name` to apply a routing policy. The desktop console and CLI share the Rust gateway, model catalog and settings directory.

The gateway accepts OpenAI Chat Completions and Responses, Anthropic Messages, and Gemini Developer API requests. It forwards native calls and translates supported generation requests between protocols. Tool calls, reasoning controls, media generation and usage data depend on the upstream model and endpoint.

![Windows Routes view showing one request and two upstream attempts](docs/screenshots/windows-0.1.8/routes-en.png)

*Crabforge 0.1.8 on Windows with local upstreams. The first attempt returned HTTP 503 and the second streamed a reply.*

## Installation

This source tree builds the Rust workspace and desktop assets at `0.1.9`. The Flutter application uses `0.1.9+1`. For a published build, download the package and its `.sha256` file from the same release and use the documentation at that release’s Git tag. [Releases](https://github.com/blueokanna/Crabforge/releases)

| Platform | Package or entry point |
| --- | --- |
| Windows x64 | Portable EXE, MSI or setup EXE. Packages include `crabforge-cli.exe` and the legacy `carbforge-cli.exe` alias. |
| Linux x64 | Extract the archive and run `crabforge/crabforge`. |
| macOS arm64 | Build from source or select the macOS workflow manually. Open `crabforge/Crabforge.app` in the extracted archive. |

## Connect an existing ChatGPT subscription

Sign in to Codex with ChatGPT. Open **Providers → Add provider → ChatGPT subscription · Codex** and select **Add existing subscription**. Crabforge asks the official App Server for the account and visible models. **Subscription usage** shows the quota windows supplied by OpenAI. **Disconnect** removes the link and keeps Codex signed in. Use **Connect ChatGPT** or **Use a device code** to authorize a separate profile.

This route accepts the local owner key only. An API key login does not qualify. If detection fails, set `CRABFORGE_CODEX` to the official CLI executable and restart Crabforge. [Discovery and authorization](docs/subscriptions.md#connect-a-chatgpt-subscription)

[Detected Codex login](docs/screenshots/windows-0.1.8/subscriptions-en.png) · [Six Zig adapters](docs/screenshots/windows-0.1.8/plugins-en.png) · [Manual review preview](docs/screenshots/windows-0.1.8/review-en.png)

## Connect a client

1. Open **Providers → Add provider**. Search the API catalog by name, ID or hostname. Choose a preset or enter a compatible base URL. Enter the upstream key in **API key** or specify its environment variable under **Advanced settings**.
2. Select **Load model catalog** or enter the model IDs published by the provider. Save the provider.
3. In **Gateway**, select **Start gateway** and **Copy client key**. Open **Models** from the gateway menu and copy a full ID.
4. In the client, enter the gateway address, the client key and the model ID. The default OpenAI-compatible base URL is `http://127.0.0.1:3330/v1`. Existing installations retain their saved port.

**Providers** lists configured upstreams. Search by provider ID, host or model ID, and use the routing switch to exclude a provider from new requests. **Add provider** contains the API catalog, account integrations and browser proxy setup.

With the desktop gateway running, the following PowerShell command lists the models available to clients. For a CLI-only session, start `./crabforge-cli.exe serve` in a separate terminal first.

```powershell
$key = (./crabforge-cli.exe key).Trim()
Invoke-RestMethod 'http://127.0.0.1:3330/v1/models' `
  -Headers @{ Authorization = "Bearer $key" } |
  Select-Object -ExpandProperty data |
  Select-Object -ExpandProperty id
```

The gateway listens on loopback by default. Browser clients need an allowed origin for cross-origin access. Windows stores settings and the gateway key in `%LOCALAPPDATA%\com.blue.crabforge`. Set `CRABFORGE_HOME` to an absolute path to change the directory for both applications, or pass `--data-dir` to the CLI.

### Import providers from Magpie

Preview an encrypted backup with `crabforge-cli provider import-backup backup.bin --provider work --key-env work=WORK_API_KEY`. Enter the backup passphrase at the prompt. For each provider with a saved key, supply the name of an environment variable available to the gateway. Review the selected IDs and repeat the command with `--apply` to save them.

Use `crabforge-cli import-backup backup.bin --provider work --group review --key-env work=WORK_API_KEY` to import related providers and groups together. Repeat `--provider` and `--group` for dependencies. Omitting either selector includes its entire section. Add `--settings` to include supported gateway settings, or use `crabforge-cli import-backup backup.bin --settings-only` to preview just those settings.

## Routing and failover

Route groups can contain models and other groups. A group can select members by ID, catalog pattern or request rule. The gateway filters incompatible endpoints, disabled members and active rate limits before dispatch. The default strategy follows the configured order.

**Routes** shows up to 128 recent attempts from the current gateway process. Select an attempt to inspect its client, upstream, outcome and reported usage. The overview counts distinct requests in the visible history window and shows additional attempts separately. **Usage history** opens persisted statistics when local history is enabled.

### Provider limits

Open **Providers → Request limits** on a provider card. Each account or API key shares its limits across models and gateway clients. For example, `crabforge-cli provider concurrency work 2` permits two simultaneous requests per credential. `crabforge-cli provider queue work 4 15` allows four more requests to wait for up to 15 seconds each. A group can use another eligible account or model while the preferred one is busy. Pins and strict bindings still apply.

Use `off` to remove a limit or `default` to restore an inherited concurrency limit. See [provider limits](docs/gateway-behavior.md#provider-limits) for per-account overrides, simultaneous accounts, conversation limits, RPM and HTTP 429 responses.

### Routing templates

Open **Route groups → Routing templates** or run `crabforge-cli group templates` to preview the members, classifier and any missing requirements. `crabforge-cli group template smart "Daily work"` creates a group with an optional display name. Use the returned group ID in client requests.

| Template | How it routes |
| --- | --- |
| `smart` | Classify routine and complex tasks. Prefer the lower-cost model for routine work and conversation summaries, and the strongest model for complex work. |
| `thrifty` | Try up to two lower-cost models from different providers before the strongest. High reasoning effort selects the strongest first. |
| `steady` | Try up to three providers in model ranking order. |
| `plan` | Prefer subscriptions and token plans, with up to three providers in total. |
| `fast` | Use observed streaming performance to order up to three providers. |
| `even` | Rotate among up to four providers offering the same model ID after its last `/`. |

Catalog updates refresh the generated selection. Renaming the group or editing its notes keeps this behavior. Editing members, strategy, rules or classifier ends automatic selection. Copies and shared groups keep the current selection independently. See [template ranking and refresh](docs/gateway-behavior.md#routing-templates).

### Manual configuration

| Strategy | CLI option for `group set` | Selection rule |
| --- | --- | --- |
| Ordered | No strategy flag | Try members in the listed order. |
| Round robin | `--rotate` | Advance the starting member on each turn. |
| Weighted round robin | `--weight provider/model=3` | Distribute first attempts according to relative weights. Unspecified weights default to one. |
| Manual | `--pick provider/model` | Use the selected member. The first member becomes the default if the selection disappears. |
| Earliest reset | `--quota smart` | Prefer an eligible allowance that renews sooner, comparing weekly resets first when reported. |
| Least used | `--quota usage` | Compare the highest used percentage across applicable windows. Recent traffic breaks ties. An unknown allowance counts as unused. |
| Allowance pace | `--quota pace` | Compare the remaining allowance per hour until reset or expiry. Compatible short-window limits can lower the weekly rate. |
| Use in sequence | `--quota drain` | Keep the current member until its allowance runs out, then continue in list order. |
| Keep the selected allowance | `--quota pace-drain` | Start with `pace` and keep the selected route and account until failure, exhaustion or loss of eligibility. |
| Lowest price | `--quota cheap` | Compare the sum of input and output rates, then the cache read rate. Models without a known price follow priced models. |
| Free models first | `--quota free` | Try zero-cost models first. Preserve list order within the free and paid sets. |
| Expiring free quota | `--quota expiring` | Spend free plans and zero-cost models in order of expiry, then select paid members by `smart`. |
| Free quota, then price | `--quota free-cheap` | Use the same free quota order, then select paid members by current price. |
| Smallest context | `--quota small` | Prefer the smallest known context window that fits the estimated request size. |
| Fastest response | `--quota fast` | Compare recent streaming latency and throughput. Periodically try unmeasured members. |
| Local strategy | `--quota local/Pick` | Let an installed [routing plugin](docs/gateway-behavior.md#local-routing-plugins) order eligible members. |

For the two model IDs below, the group exposes `group/review` to clients. Substitute IDs from the local catalog.

```sh
crabforge-cli group set review openai/gpt-4.1 deepseek/deepseek-chat --quota usage --stays auto --first-content 8 --patience 20
crabforge-cli group show review
crabforge-cli group share review
```

Install a compiled WebAssembly routing module with `crabforge-cli routing-plugin install local ./routes.wasm`. Crabforge runs it in an embedded Rust interpreter with limits on memory and execution. Existing self-contained JavaScript modules use the same install command with a `.mjs` file. Both runtimes are built in and require no Bun installation. `crabforge-cli routing-plugin list` shows the runtime, exported strategies and usage observer availability. Groups, gateway keys and subscription policies reference case-sensitive strategy names. Shared groups carry only the name. Each gateway stores its module and options locally. [Routing plugin ABI](docs/gateway-behavior.md#webassembly-routing-abi)

`--first-content` limits the wait for meaningful streamed output when a compatible fallback remains. Heartbeats do not satisfy the deadline. An explicit terminal event or upstream error is preserved. With a `--patience` budget, transient API failures respect a positive `Retry-After`. Without a usable delay, backoff doubles from 2 seconds to a maximum of 30 seconds. An HTTP 429 with a positive delay also pauses that provider and model across requests. Subscription plugins maintain their own account and model cooldowns.

`--stays` sets [group affinity](docs/gateway-behavior.md#group-affinity) for clients that send a session ID. `turn` keeps tool continuations together, `auto` also favors recent cache reuse, `session` prefers the last successful model and plugin account, and `strict` rejects a different selection. `off` disables group affinity. New groups inherit provider behavior when the option is omitted.

The owner key grants local access to [accounts, quotas and session routes](docs/gateway-behavior.md#local-gateway-queries). Send a `pin` from `/v1/crabforge/accounts` in `X-Crabforge-Account` to select a subscription account or provider API key. Exclusions, authorization checks and usage caps still apply.

Custom HTTP relays can publish a separate ID for each reasoning level. Crabforge groups compatible IDs into [one model with an effort menu](docs/gateway-behavior.md#reasoning-levels-on-http-relays). Existing exact IDs keep their own permissions and budgets.

### Context and output limits

In **Models → Token limits and usage**, set a context window or maximum reply length for a model or an entire provider. Clearing a field restores inheritance. The gateway checks the exact model, the provider’s `*` entry, the provider catalog and the bundled models.dev data in order. `k` and `m` mean 1,000 and 1,000,000 tokens.

```sh
crabforge-cli model context "openai/*" 200k
crabforge-cli model output openai/gpt-4.1 32k
crabforge-cli group set review --context smallest --compact 150k
crabforge-cli model window opencode group/review=128k
```

Groups advertise their largest known member window and smallest known reply limit by default. Choose `smallest`, `largest` or a fixed window in the group editor. At 95% of an upstream window, routing favors a larger eligible member. Client-specific windows and compaction thresholds affect client behavior independently of upstream capacity. [Client catalogs and compaction](docs/gateway-behavior.md#client-catalogs-and-compaction)

## Client access and budgets

**Gateway → Gateway keys** issues a separate credential for each client. The dialog displays generated keys once. Rotation retains the key ID, permissions and counters. Changes apply on the next request. Use `--key -` with `add` or `rotate` to import an existing credential from standard input.

```sh
crabforge-cli accounts --models
crabforge-cli gateway-key add Review --model group/review
crabforge-cli gateway-key list
crabforge-cli gateway-key limit <id> week --tokens 2m --cost 20
crabforge-cli gateway-key limit <id> add 5h --tokens 200k
crabforge-cli gateway-key limit <id> list
crabforge-cli gateway-key concurrency <id> 3
crabforge-cli gateway-key sessions <id> 8
crabforge-cli gateway-key redact <id> on
crabforge-cli gateway-key aliases <id> Daily=group/review
crabforge-cli gateway-key routing <id> free-cheap
crabforge-cli gateway-key tier <id> fast
crabforge-cli gateway-key issuer <id> on
crabforge-cli gateway-key issue --from <id> --ttl 30m --tokens 50k --json
```

Expand a key in **Gateway keys** to edit its model aliases, routing strategy and OpenAI service tier. The client can select `Daily` from its catalog. Permissions and budgets still apply to `group/review` and the selected upstream. `routing` affects the requested group and preserves manual picks. `tier fast` requests `priority` on compatible Chat Completions and Responses routes. [Per-key model and routing settings](docs/gateway-behavior.md#per-key-model-and-routing-settings)

Temporary keys last from one minute to 720 hours. An issued key inherits the issuer’s current permissions and shares its budgets. Disabling the issuer blocks its children. `--read-only` limits a key to its usage, limits, activity and authorized quota queries. Use `gateway-key access <id> read-only` to restrict an existing key. [Temporary credentials](docs/gateway-behavior.md#temporary-credentials)

`concurrency` queues excess model requests until a response finishes. `sessions` limits active conversations, allowing existing conversations to continue. Both limits apply to the key and its issuer. `GET /v1/crabforge/concurrency` reports active and waiting requests. [Request and conversation limits](docs/gateway-behavior.md#request-and-conversation-limits)

For a live display, create a permanent read-only key without grant restrictions or usage budgets. Read `GET /v1/crabforge/route-events/snapshot`, then subscribe to `/v1/crabforge/route-events?after=<cursor>`. The feed reports attempts, fallback, first content and completion without exposing prompts, replies or session IDs. [Live route events](docs/gateway-behavior.md#live-route-events)

Access can cover individual models, routing groups, provider accounts or reusable account groups. Each key supports up to five simultaneous limits. `GET /v1/crabforge/limit` reports the caller’s usage, reservations and remaining budget. Token and cost limits depend on upstream usage reports and available prices. Concurrent requests can exceed a cap. See [permissions and settlement](docs/gateway-behavior.md#gateway-keys).

Reusable account groups support encrypted file transfers and two-way sync through WebDAV, S3, Azure Blob and private GitHub repositories. Preview membership changes before applying them. Import and sync require matching provider credentials or subscription authorization revisions. [Account-group transfer](docs/gateway-behavior.md#account-group-transfer)

Open `http://127.0.0.1:3330/me` to check a key’s model catalog, limits and recorded usage or copy settings for OpenAI-compatible clients, Claude Code and Codex. `gateway-key kinds <id> chat` filters discovery. Use `gateway-key models <id> none` to disable model access. Codex can read its catalog from `/v1/codex/models`.

## Network sharing and MCP

`crabforge-cli sharing on --allow 192.168.1.0/24` enables HTTP on all interfaces of the configured address family after restart. Remote clients need a named key. Restrict access to trusted networks because HTTP carries credentials in plaintext. `sharing off` restores loopback binding on restart.

The management API requires an administrative role on a named key. It manages HTTP providers, plugin account policies, routing groups, keys and account groups. It can also initiate Codex device authorization. [Management API](docs/gateway-behavior.md#management-api)

`crabforge-cli mcp-router on` lets authenticated clients invoke library tools, including commands on the gateway host. Set [MCP permissions](docs/gateway-behavior.md#mcp-router) before enabling the router. `gateway-key mcp <id> none` blocks MCP access. A grant such as `files/read_file` permits an individual tool. The router and LAN sharing are both off by default.

For a shared HTTPS server that requires OAuth, choose **Project MCP → MCP library → Web sign-in**. [Remote MCP sign-in](docs/gateway-behavior.md#remote-mcp-sign-in) keeps credentials encrypted on this device. Only local clients with the owner key can use the signed-in server through the gateway.

For [web search and page reading](docs/gateway-behavior.md#web-search-over-mcp), mount `/mcp/crabforge/web-search`. In **Network settings**, choose a provider or model, use Kimi Code or GLM Coding Plan search, or combine search APIs. **Additional search APIs** lets you try a separate API plan before or after provider search. `web_search` returns sources and `web_fetch` reads a public page. Each tool has a separate grant. [Hosted search in translated conversations](docs/gateway-behavior.md#web-search-in-translated-conversations) works independently of MCP.

When the active plan includes Tavily, set `CRABFORGE_TAVILY_API_KEY` and open **Providers → Accounts and balances → Tavily** or run `crabforge-cli provider usage search:tavily` to check credit usage by key and account.

[Codex web.run](docs/gateway-behavior.md#codex-webrun) uses `POST /v1/alpha/search` with the gateway key. It works with the MCP router off and honors the `crabforge:web-search/web_search` grant. Cached and indexed requests never fall back to live search. In **Network settings**, Codex and MCP share up to eight ordered search alternatives (`searcher_then`). If the primary reaches a quota, credit or rate limit and the list yields no successful search, the gateway can try two more authorized providers.

To enable search for one launch, run `crabforge-cli agent codex <model-id> --web-run live`. To save it in the Codex profile, use **Quick client setup → Codex → Write client configuration** or `crabforge-cli client-setup codex --web-run live`. New profiles default to `off`. Use `cached` to restrict search to a compatible relay's cache.

For the local owner's [ChatGPT subscription](docs/subscriptions.md#connect-a-chatgpt-subscription), declare a hosted search tool in the conversation request. Search is off by default. The official Codex App Server handles it within that thread, independently of `--web-run` and the gateway search plan. In Responses, set `external_web_access` to `false` on the tool for cached search.

Enable **Use gateway search in conversations** (`crabforge-cli mcp-router --search-all on`) to apply the configured plan to eligible live searches in Chat, Responses, Messages, Gemini and Codex `web.run`. The conversation model can call search even if its provider has no built-in web search. Each model exchange and search can incur separate charges. Pinned accounts and cached or indexed searches retain their original route. The switch defaults to off.

For [DeepSeek Flash page reading](docs/gateway-behavior.md#deepseek-flash-page-reading), enable **Let DeepSeek Flash open pages during web searches** in the provider settings. This option defaults to off. Eligible conversations use the provider's own page reader and API key.

For [image recognition](docs/gateway-behavior.md#image-recognition-over-mcp), mount `/mcp/crabforge/vision` and call `analyze_image`. Choose the model in **Network settings** or use `crabforge-cli mcp-router --vision auto`. Model permissions, concurrency limits and budgets apply to each call. Use `--vision off` to disable the tool.

For [image and video generation](docs/gateway-behavior.md#image-and-video-generation-over-mcp), mount `/mcp/crabforge/image`. Choose separate defaults in **Network settings** or run `crabforge-cli mcp-router on --image-gen auto --video-gen auto`. Use `generation_result` to check a pending job. Download files using the gateway key that submitted the request.

Mount [shared memory](docs/gateway-behavior.md#shared-memory-over-mcp) at `/mcp/crabforge/memory`. The local owner can use it when the router is on. For a permanent named key, enable `crabforge-cli gateway-key memory <id> on` and include `crabforge:memory` or individual tools in any MCP allowlist. Temporary and read-only keys cannot access shared memory.

To [search local conversations](docs/gateway-behavior.md#local-sessions-over-mcp), select agents in **Network settings** or run `crabforge-cli mcp-router on --sessions claude,codex`. Connect to `/mcp/crabforge/sessions` with the local owner key. `crabforge-cli mcp sessions` provides the same tools over stdio. No agents are enabled by default.

Use [Settings MCP](docs/gateway-behavior.md#local-settings-over-mcp) to inspect the model catalog, edit routing and search preferences, or select a model in a connected client. Run `crabforge-cli mcp settings` over stdio or connect to `/mcp/crabforge/settings` with the local owner key over loopback. `get_config` lists editable client fields. `list_settings` identifies writable preferences and their defaults.

The running gateway reads the saved router switch. With a fixed port, saving a router or address change updates supported project files automatically. Codex, Claude Code, OpenCode, Grok Build and Qwen Code receive one hub per project and client. The client reads `CRABFORGE_GATEWAY_KEY` from its environment. Turning routing off restores supported direct entries, including their native transport settings. Manually edited entries are preserved. After resolving conflicts, run `crabforge-cli project-mcp library sync`.

In **Project MCP → MCP library**, each server can stay direct, be disabled, exclude tools or use a custom idle timeout. Use `${NAME}` in `headers` and `env` for credentials. Shared servers with literal headers or recognized inline credentials require attention before direct restoration. For clients without built-in tool search, project hubs with more than ten visible tools offer `find_tools` and `call_tool` by default. Other apps can request the same behavior at `/mcp/crabforge/hub?tools=on-demand`. Use `crabforge-cli mcp-router --tools all` to send all permitted schemas, or `--tools on-demand` to restore the default. Connected clients can subscribe to tool changes from the library and upstream servers.

When a tool needs [interactive confirmation](docs/gateway-behavior.md#interactive-tool-confirmation), compatible clients display the server name and a form or HTTPS link. Each question stays open for up to ten minutes. The answer applies only to that call.

Each hub request checks up to four servers in parallel. When some servers are unavailable, search returns only complete listings and `call_tool` requires the exact `server__tool` name. Search indexes are scoped to the key, permissions, project, client and server configuration. They expire after 30 seconds or when an upstream server announces a change.

## Usage and costs

**Routes** groups attempts by request ID and shows response progress, final status, first-token latency, throughput and the model reported by the upstream when available. Select an attempt to inspect its fallback path, or search for `#` followed by the request ID. The in-memory history holds 128 completed attempts. **Usage breakdown** groups measured tokens by session, provider and account, or model. `quota` queries supported provider balances and subscription accounts.

```sh
crabforge-cli model price openai/gpt-4.1
crabforge-cli model prices
crabforge-cli model aliases
crabforge-cli model wires
crabforge-cli quota --json
crabforge-cli provider usage deepseek
crabforge-cli usage on
crabforge-cli usage 7d --by account
crabforge-cli usage 7d --by gateway-key
crabforge-cli usage 30d --csv > usage.csv
```

**Gateway → Local usage history** enables recording on the next start. Recording is off by default. **Routes → Local usage history** reports up to 30 local calendar days. The log includes model and plugin account IDs, keyed fingerprints of sessions and upstream keys, outcomes and reported counts. Prompts and replies are excluded. `usage off` stops recording on the next start and preserves existing files. See [retention and export](docs/gateway-behavior.md#local-usage-history).

**Routes → Local usage history → Sync usage** previews encrypted daily files on WebDAV or S3. Review the changes before applying them. The devices button switches between local and combined reports. **Quota history** shows up to 45 days of remaining allowances from supported API providers. Drag across a curve to inspect a reading. [Shared usage and quota history](docs/gateway-behavior.md#shared-usage-and-quota-history)

```sh
crabforge-cli usage-sync https://dav.example.com/team/ --user alice --password-env DAV_PASSWORD
crabforge-cli sync-schedule usage status
crabforge-cli usage 7d --shared --by device
crabforge-cli quota-history --shared
```

To save a 15-minute schedule, repeat the preview command with `--apply <revision> --every 15`. Each device publishes its own eligible API activity. Personal subscriptions, login credentials, prompts, replies and sessions stay local. Downloaded records only contribute to shared reports. They never affect key limits, routing or CSV exports.

With the gateway stopped, **Models → USD per million tokens** edits model or provider prices, one-hour cache writes and long-context tiers. Provider settings support multipliers and ordered UTC rate windows. `model price <id>` shows current rates and their source. `--reset` removes the override. Historical reports and CSV use current tariffs at the original request time. Settled budgets keep their original charges. Usage aliases merge labels after pricing each request. Estimates exclude subscription fees. [Prices and reporting](docs/gateway-behavior.md#usage-and-prices)

**Routes** shows queue time and lets you search by service tier or upstream stop reason. Usage history and CSV record the requested, sent and reported tiers separately. Missing or unrecognized values stay empty. Search and page counts include attempts without reported tokens. When a page read leads to another model round, each prompt is priced separately.

In **Model settings**, change the ID clients see, select an upstream API or set a service tier for direct requests. `crabforge-cli model id relay/vendor-model daily` lists the model as `relay/daily`. Directory refreshes retain the mapping. `model api relay/daily responses` selects Responses on a compatible provider. `model tier relay/daily fast --agent codex` sets Fast for Codex. Groups have their own defaults and member overrides. [Catalog IDs, APIs and service tiers](docs/gateway-behavior.md#catalog-ids-and-api-selection)

If a relay requires a different submission name, set **Model sent upstream** or run `crabforge-cli model wire relay/daily vendor/preview`. In a provider default such as `model wire 'relay/*' 'vendor/*'`, `*` expands to the original provider ID. An exact rule takes precedence and expands `*` to the local ID. **Routes** and CSV show the submitted name when it differs, plus the credits reported for the attempt. An explicit zero means the provider reported no charge. [Upstream names and plan credits](docs/gateway-behavior.md#upstream-names-and-plan-credits)

[OTLP/HTTP export](docs/gateway-behavior.md#opentelemetry) is optional and independent of local history. It sends request and attempt spans to a configured collector and can include latency and token histograms. Export is disabled by default.

## Accounts and execution environments

| Integration | Requirements |
| --- | --- |
| ChatGPT subscription | Detect a local Codex sign-in or use **Connect ChatGPT** for independent browser or device authorization. Local owner only. |
| GitHub Copilot | Rust adapter, official Copilot runtime and browser authorization through **Connect GitHub Copilot**. |
| Antigravity CLI | Open **Providers → Add provider → Antigravity CLI** for the official installation guide, detection and account tools. Personal entitlements stay in the CLI. [Official CLI setup](https://antigravity.google/docs/getting-started/?tab=cli) |
| OpenAI, Anthropic and Gemini APIs | A key for the corresponding API. A subscription login in a client does not issue an API key. |
| Kimi Code and GLM Coding Plan | A plan key and a preset matching the service and region. |
| Native subscription plugins | **Providers → Add provider → Native plugin registry** detects supported CLI runtimes. Profile sharing requires explicit consent. [Installation and protocol](docs/subscription-plugins.md#native-registry) |

The [Zig adapters](plugins/subscriptions/README.md) use WorkBuddy Code, Qoder, TraeCode and Kiro through their official CLIs. OpenCode Zen Free lists only zero-price chat models available to the CLI. ZCode uses the standard Z.ai or BigModel API with separate billing. It cannot import a Coding Plan subscription.

Plugins can report a model directory and account-wide or model-specific allowances. The account dialog and `subscription-plugin configure` control the usage cap, excluded models and tie order for each account, plus routing and session affinity for the pool. A plugin may authorize failover before submitting a turn. A failure after submission ends that request. [Account policies](docs/subscription-plugins.md#account-policies) · [Subscription setup](docs/subscriptions.md) · [Antigravity](docs/antigravity.md)

Open **Providers → Add provider → Direct API** to configure a provider’s published API. For example, choose **Perplexity / Sonar** and enter a Perplexity API key. To send a request through the browser, select the corresponding web model ID. The API and browser routes use separate model IDs, credentials and billing. [API presets and browser operation](docs/subscriptions.md#direct-api-and-browser-routing)

**Browser proxy** uses Chrome and a compatible ChromeDriver. Place the extracted driver in the `tools` folder under Crabforge’s data directory (`%LOCALAPPDATA%\com.blue.crabforge` on Windows by default). To use a specific driver, set `CRABFORGE_CHROMEDRIVER` to its executable path and restart Crabforge. Chrome starts on demand. Reusable headless sessions close after 60 seconds of idle time, and Doubao can retain its verified tab for page-scoped login. [ChromeDriver version selection](https://developer.chrome.com/docs/chromedriver/downloads/version-selection)

Supported sites include DeepSeek, ChatGLM, Perplexity, ChatGPT, Doubao, Qwen and Tencent Yuanbao. Verify sign-in on the provider card, then use `GET /v1/web/models` for qualified IDs and sign-in status. Each site accepts one active turn. A challenge, rate limit or uncertain submission pauses automation until the operator verifies the session. [Browser proxy endpoints and recovery](docs/subscriptions.md#verify-web-sign-in)

## Client configuration

**Client connections → Quick client setup** provides launch commands and native configuration tools. With a fixed gateway port, **Client model profiles** saves separate lists of conversational models for Antigravity CLI, Antigravity desktop, Gemini CLI, Codex, Claude Code, OpenCode, DeepSeek Harness, Grok Build and Qwen Code. Saved selections follow model and group renames. The first entry is the default where supported. Crabforge validates all targets before replacing each file and attempts to roll back earlier writes on failure.

Quick client setup also detects Pi, Oh My Pi, OmO, mu, Prime Agent, Crush, DevEco Code, Goose, Kimi Code, MiMo Code, nanobot and Mistral Vibe. Select a model, copy the launch command and run it in your project. Desktop discovery and the CLI use the same executable lookup. The copied command contains the model ID and leaves the gateway key out of shell history.

Run `crabforge-cli agent gemini <model-id>` with a fixed local gateway port. To reuse a selection, run `crabforge-cli client-setup gemini --model <model-id>` followed by `crabforge-cli agent gemini --saved`. The gateway uses a separate profile under `agents/gemini`. The launcher rejects ACP mode and additional model flags that could override this selection or its credentials. Run `gemini` directly for your usual Google account and settings.

Run `crabforge-cli agent agy` to use your Google account in the [official CLI](docs/antigravity.md). For a gateway session, run `crabforge-cli agent agy <model-id>`. To reuse a selection, run `crabforge-cli client-setup agy --model <model-id>` and then `crabforge-cli agent agy --saved`. Setup accepts `--effort high` when the model offers that level. Configure [Antigravity desktop](docs/antigravity.md#connect-antigravity-desktop) separately with `crabforge-cli client-setup antigravity --model group/review:high` and set `AGY_LLM_GATEWAY_API_KEY` in the app’s environment.

If the CLI cannot open a browser, run `crabforge-cli agent agy -- login --no-browser` and complete the authorization at the Google address printed in the terminal. Google determines account and regional eligibility. [Google CLI authentication](https://antigravity.google/docs/install/#signing-in-and-checking-status-from-the-shell)

In **Quick client setup → Antigravity CLI**, **Subagent model** routes built-in Gemini requests from workers and from a main session switched to a built-in model. Set a listed target with `crabforge-cli agents agy-subagent group/review` or restore the requested model with `--clear`. For trusted projects, **Batch workspace tools** installs [Fast Tools](docs/antigravity.md#fast-tools) for the CLI and desktop. It can edit files and run shell commands. It starts disabled.

`crabforge-cli agent codex <model-id>` and `crabforge-cli agent claude <model-id>` pass the gateway credential through the child process environment. After setup, replace `<model-id>` with `--saved` to use the configured model, reasoning level and menu. For custom files, add `--profile <name>` for Codex or `--profile <path>` for Claude Code.

Codex gateway profiles disable automatic request and stream retries to avoid duplicate submissions. Setup and launch check `model_providers.crabforge` in `$CODEX_HOME/config.toml` for inherited credentials, headers and conflicting catalog URLs. Keep personal credentials in a separate provider. In `agy` account mode, the launcher passes through terminal, profile, proxy and certificate settings and excludes gateway and provider keys.

The launchers reject conflicting provider or credential overrides. For Claude Code, the launcher sets `CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST=1` to keep project settings from replacing the gateway connection. Use the official Claude Code client directly for [Claude subscription access](https://code.claude.com/docs/en/legal-and-compliance). Named and temporary gateway keys cannot access the owner’s ChatGPT subscription or ChatGPT browser session, including through aliases and groups.

After configuring Grok Build or Qwen Code, run `crabforge-cli agent grok --saved` or `crabforge-cli agent qwen --saved`. Add `--profile <path>` to read a specific configuration file. The launcher checks the saved gateway address and model, builds an isolated profile and supplies `CRABFORGE_GATEWAY_KEY` to the client process. The terminal keeps its existing environment.

To save a reasoning level for Grok Build, run `crabforge-cli client-setup grok --model <model-id> --effort high`. **Quick client setup** shows the levels available for the selected model. Setup stops if the requested level is unavailable or if existing credentials conflict with the gateway. [Profile checks and model changes](docs/gateway-behavior.md#saved-grok-and-qwen-profiles)

**Client connections → Long conversations** controls advertised windows, compaction thresholds and percentages. Grok Build retains its native default under the shared automatic policy. Qwen Code 0.x accepts a compaction percentage. Its 1.x provider format uses per-model context and output limits and leaves compaction to the client. Reapply saved profiles and restart clients after changing these settings.

```sh
crabforge-cli profile save work --client codex=group/review --client claude=group/review
crabforge-cli profile use work
crabforge-cli agent opencode group/review
```

### Manage client resources

The client library manages user and project instructions, skills, hooks, MCP servers, subagents and plugin bundles. Open **Client connections → User instructions** for Claude Code, Codex, Antigravity, DeepSeek Harness, Grok Build, Oh My Pi, OpenCode, Pi, Qoder or Qwen Code. Run `crabforge-cli user-instructions agy` to inspect the file shared by Antigravity and its CLI. [Edit and restore user instructions](docs/gateway-behavior.md#user-instructions)

To preview a backup section, run `crabforge-cli memory import-backup backup.bin`, `crabforge-cli commands import-backup backup.bin` or `crabforge-cli subagents import-backup backup.bin`. Append `--apply` to save the selected section. Commands and subagents support repeated `--name` selectors. Use `commands sync` or `subagents sync` to publish their assignments.

You can [preview user messages](docs/gateway-behavior.md#distilling-memories-from-a-local-session), [schedule distillation and cleanup](docs/gateway-behavior.md#automatic-distillation-and-nightly-cleanup) and [publish approved memories to client instructions](docs/gateway-behavior.md#publishing-memory-to-client-instructions). Run `crabforge-cli memory --help` for the available commands. [Operator guide in Chinese](CRABFORGE.md)

### Encrypted sync

Provider catalogs, memory, account groups, client model profiles, current model selections, reusable definitions and gateway preferences can share one encrypted backup. Each command previews its own section and preserves the other sections. Supply the storage credential through the named environment variable and enter the backup passphrase separately. To apply the reviewed changes, repeat the same command with `--apply <revision>` using the revision from its preview.

```sh
crabforge-cli provider sync https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
crabforge-cli memory sync https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
crabforge-cli memory sync s3://team-vault/desktop --region us-east-1 --access-key-id ID --secret-key-env S3_SECRET
crabforge-cli memory sync azure://teamstore/vault/desktop --sas-env AZURE_CONTAINER_SAS
crabforge-cli gateway-key groups sync github://owner/private-repo/desktop --branch main --token-env GITHUB_TOKEN
crabforge-cli profile sync https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
crabforge-cli agents sync https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
crabforge-cli agents sync-settings https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
crabforge-cli project-mcp library sync-definitions https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
crabforge-cli commands sync-definitions https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
crabforge-cli subagents sync-definitions https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
crabforge-cli rules sync-definitions https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
crabforge-cli skills sync-definitions https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
crabforge-cli plugin-bundles sync-definitions https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
crabforge-cli hooks sync-definitions https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
crabforge-cli environment sync-definitions https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
crabforge-cli instruction-sets sync-definitions https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
crabforge-cli settings sync https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
```

**Providers → Sync providers** shares HTTPS API endpoints and model catalogs. New providers start disabled. Review the endpoint and configure credentials on the receiving device before enabling a provider. Existing keys, sign-ins and activation settings stay local. A different endpoint or a deletion on another device leaves the local provider intact.

**Quick client setup → Client model profiles → Sync model profiles** merges saved model lists in order. If both devices changed the same profile differently, the merge stops. Review the saved lists before choosing **Apply profile** or running `crabforge-cli profile use work` to update native client files.

**Quick client setup → Sync current models** updates the defaults of connected clients when you apply the preview. A model and its supported reasoning level travel together. The preview flags disconnected clients, private account routes and selections missing from the receiving client's menu. Restart affected clients to use the new defaults.

**Quick client setup → Sync client preferences** merges selected fields in existing Claude Code, Codex and Pi settings. Review permission lists, paths and sandbox options in the preview. Scheduled sync skips changes to these fields. To undo the last local update to an unchanged client file, run `crabforge-cli agents undo-settings claude`, substituting `codex` or `pi` as needed. [Supported preferences and recovery](docs/gateway-behavior.md#client-preferences)

**Project MCP → MCP library → Sync server definitions** downloads servers in a disabled state. Review the command or endpoint before enabling a server and assigning it to a project. OAuth sign-ins and project assignments stay local. Use environment references such as `${TOKEN}` for credentials. The [sync rules](docs/gateway-behavior.md#encrypted-sync) describe which entries are skipped.

**Client connections → Slash commands, Subagents or Rules** syncs user definitions by name. Downloads start unassigned. Review prompts, model choices, tool references and file patterns before assigning a definition. A rule with no file patterns applies to every conversation. Client assignments, project paths and source receipts stay local.

**Client connections → Skills → Sync skills** exchanges skill groups and complete folders, including scripts and binary attachments. Use **New group** to organize skills without changing client assignments. Open the skill editor or run `crabforge-cli skills list` to find the local snapshot. Review the files before assigning clients. Source paths and assignments stay local. [Skill sync limits](docs/gateway-behavior.md#encrypted-sync)

**Client connections → Shared plugin library → Sync plugin bundles** merges complete folders from the encrypted backup. Open a bundle to inspect its snapshot before assigning it to a project. Repository URLs, installation state and project assignments stay local. [Plugin sync limits](docs/gateway-behavior.md#encrypted-sync)

**Client connections → Hooks → Sync hook definitions** shares saved commands, events, matchers and timeouts. Downloads start unassigned. Review each command in the hook editor before assigning a client or project. Existing assignments stay local. `crabforge-cli hooks sync` retries local publication.

**Client connections → Environment variables → Sync variable names** shares names from the user library. Values and assignments stay on each device. Enter a local value before assigning a downloaded variable to Claude Code, Codex or Pi.

**User instructions → Instruction sets** lets you combine reusable Markdown in a chosen order and add client-specific text. **Sync instruction sets** shares names and Markdown by ID. Downloads start disabled. Review the combined text in **Preview** and select **Publish instructions** to update the current client. Antigravity and `agy` share one target.

Choose **Link a Markdown file** to keep editing an existing file. Linked sets stay on this device. Enable automatic updates in the publication preview to have the running gateway check for changes once a minute. [Link, publish and stop updates](docs/gateway-behavior.md#user-instructions)

**Gateway → Sync gateway settings** merges routing timeouts, image recognition and generation models, video models and search preferences by field. The destination device checks incoming model choices against its catalog. Credentials, network access, MCP permissions and privacy controls stay local.

For S3-compatible storage, use `--endpoint` and, if required, `--path-style`. WebDAV, S3 and Azure Blob updates require strong ETags and conditional writes. Azure accepts a container SAS URL, a SAS token or a storage account key. GitHub sync checks repository privacy and uses the selected branch or the default branch. [Storage requirements](docs/gateway-behavior.md#encrypted-sync)

To schedule a reviewed sync, add `--every 15` to the command with `--apply <revision>`, or select **Save this destination** and choose an interval in the desktop dialog. Each section has one optional destination. The gateway runs scheduled merges every 3, 15, 30 or 60 minutes. Use `--every 0` for a saved destination with manual sync only.

```sh
crabforge-cli sync-schedule memory status
crabforge-cli sync-schedule memory now
crabforge-cli sync-schedule memory manual
crabforge-cli sync-schedule memory 30
crabforge-cli sync-schedule memory off
```

Replace `memory` with `providers`, `groups`, `profiles`, `agents`, `agent-files`, `mcp`, `commands`, `subagents`, `rules`, `skills`, `plugins`, `hooks`, `environment`, `instructions` or `settings` to manage another section. Usage sharing has its own `usage` schedule. `manual` pauses automatic updates. `off` removes the saved destination and its local credentials. [Credential storage and retry behavior](docs/gateway-behavior.md#scheduled-sync)

## Privacy and storage

Stop the gateway to change **Redact outgoing requests**. This setting replaces recognized API keys, bearer tokens, private keys, email addresses and selected credential fields in JSON. It disables multipart uploads. Detection is rule-based and can miss unrecognized values.

Use `gateway-key redact <id> follow|on|off` to change masking for a named key while the gateway runs. An issuer that enforces masking also enforces it for its temporary keys.

**Restore masked values in replies and tool arguments** is a separate option. It retains mappings in memory for the current request and restores matching placeholders in supported generated text and tool inputs. Client tools receive the restored values. See [scope and limits](docs/gateway-behavior.md#request-masking).

On Windows, API requests use proxy environment variables first, then the current user’s manual proxy settings. Loopback connections remain direct. Browser sessions, native client processes and plugins maintain their own execution environments.

## Local inference and tools

Install `llama-server` from [llama.cpp](https://github.com/ggml-org/llama.cpp) on `PATH` or set `CRABFORGE_LLAMA_SERVER`. Stop the gateway and import a GGUF in **Providers**. **Local agent** can run with the gateway stopped. A running gateway also exposes the registered model through its API.

```sh
crabforge-cli model import offline qwen3-4b ./Qwen3-4B-Q4_K_M.gguf
crabforge-cli local-agent offline/qwen3-4b --workspace .
```

For planning or final review, choose a non-browser model and open **Local agent → Web review**. Enter a goal, up to two code excerpts and an optional response format. Inspect the redacted preview, copy it into a browser you control and paste the response back. This workflow needs no driver or browser credentials. It uses the website’s existing quota.

**Pause** keeps an encrypted checkpoint on this computer. Reopen the same model, workspace and skills to continue. **Skip web review** sends the brief directly to the primary model. Both paths include local session context and completed tool results. The separate `/web` command sends its question through a configured browser profile. [Review commands and tool permissions](docs/harness.md#manual-web-review) · [Peer tunnels](CRABFORGE.md#p2p)

## Verify a peer before sending a gateway key

[Remote magpie](https://usemagpie.ai/docs/remote) documents sharing a gateway by address and API key. With Crabforge’s signed routes, you can test which QUIC path reaches the expected gateway before giving an application its key. The HTTP listener can stay on loopback.

Run `crabforge-cli peer-id` on each device. Verify the gateway ID through a separate trusted channel. Add the client ID to the gateway’s P2P allowlist, configure its QUIC listener and start the gateway. In another terminal on the gateway, sign a reachable address from `serve`, including its final `/p2p/…` component.

```powershell
crabforge-cli peer-invite $clientId --address $directAddress --ttl 600
```

Transfer the single line privately to the client as `$invite`. It contains peer IDs and addresses in readable form, without any API key. Use the gateway ID you verified separately. Piping the invitation through `--invite -` keeps it out of the process arguments.

```powershell
$invite | crabforge-cli peer-check $gatewayId --invite -
$invite | crabforge-cli tunnel $gatewayId --invite - --listen 127.0.0.1:3426
```

`peer-check` makes a live connection and prints a NextJSON report with both identities, the selected address, protocol, connection time in milliseconds and expiry in Unix seconds. Configure your application to use `http://127.0.0.1:3426/v1` with a dedicated gateway key. A successful check confirms transport and peer access only.

Repeat `--address` for up to two direct addresses and one relay circuit. The first verified direct route wins. The relay is contacted only if every direct route fails. During recovery the tunnel retains its local port and closes interrupted requests without replaying them. Invitations last 600 seconds by default, up to 3,600. Expiry stops new handshakes and reconnects. Established connections continue. For peers without the verification protocol, use the [original address-based tunnel](CRABFORGE.md#p2p).

## Build and test

Crabforge uses NextJSON for its data model and for JSON, YAML and TOML configuration. Courierust handles HTTP in the gateway, adapters and loopback tests. Tzcraft handles protocol timestamps and signing dates. Routing and budget windows use Jiff’s time zone database to follow local daylight saving rules.

Crabforge keeps each client’s native configuration format. Before saving an edited YAML or TOML profile, it parses the result with NextJSON and checks every field against the intended values. An edit that cannot be verified leaves the file unchanged.

Leave `COURIERUST_DUMP_REQUEST` unset. Courierust’s HTTP/1 trace can write authorization headers to disk. The gateway and Doubao adapter reject outbound requests when this option is set.

Peer identity records use RustBinary. The published libp2p stack requires `multiaddr`, which depends on Serde. Certificate libraries pull in `time`. No workspace package depends directly on any of these three crates.

CI checks the manifests and the enabled dependency graph across all targets. [Cargo.lock](./Cargo.lock) also records dependencies of optional features. These include `http` and `http-body` for libp2p’s UPnP support and `toml_edit` for rquickjs macros. Crabforge enables neither feature. Run `cargo tree --locked --workspace --all-features --target all` to inspect the graph, or append `-i serde` to trace Serde to its callers.

CI uses Rust `1.99.1`, Flutter `3.47.9` and Zig `0.17.1`. After regenerating the bridge, run `cargo +1.99.1 fmt --all` to format the workspace. Use the same Flutter version as CI when updating the lockfile and generating localizations. Both outputs can vary between SDK releases.

Windows builds require Visual Studio with **Desktop development with C++** and a Windows SDK. Run from the repository root.

```powershell
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace --no-fail-fast
cargo build --locked --release --package crabforge-cli
Set-Location gui
flutter pub get --enforce-lockfile
flutter analyze --no-pub
flutter test --no-pub
flutter build windows --release --no-pub
Set-Location ..
.\.github\scripts\stage-subscriptions.ps1 -Platform windows -Destination gui\build\windows\x64\runner\Release
```

### Linux and macOS

On Linux, install Clang, CMake, Ninja, pkg-config and the GTK 3 development headers, then run `flutter build linux --release` from `gui`. On macOS, install Xcode and run `flutter build macos --release` from the same directory. The default workflows build Windows and Linux. The macOS build requires manual selection.

[Windows CI](.github/workflows/windows-build.yml) · [Linux and optional macOS builds](.github/workflows/platform-build.yml) · [Release packaging](.github/workflows/windows-release.yml)

The Windows route animation profile records frame timing, idle frames and process RSS. The measurement guide includes the workload, build command and comparison against `c659b44`. [Desktop measurements](docs/gateway-behavior.md#desktop-measurements)

## License

The original Crabforge source code is distributed under the [PolyForm Perimeter License 1.0.1](LICENSE). [Third-party components](licenses/) and [fonts](assets/fonts/manifest.json) retain their respective licenses.
