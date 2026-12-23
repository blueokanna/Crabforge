# Subscription plugins

[简体中文](#订阅插件)

Crabforge runs subscription adapters as native executables. C, C++, Zig, Rust and assembly use the same stdin/stdout protocol. Each account has its own working directory. The executable inherits the desktop user’s permissions, so review the adapter before registering it.

The bundled native adapters require no separate Bun installation. Local route ordering uses a separate plugin interface with an embedded Rust WebAssembly interpreter. [WebAssembly routing ABI](gateway-behavior.md#webassembly-routing-abi)

## Native registry

Open **Providers → Add provider → Native plugin registry**. Windows, Linux and macOS packages include [six Zig adapters](../plugins/subscriptions/README.md). Windows also ships the Antigravity profile and GitHub Copilot adapters. The registry sits next to the desktop executable on Windows and Linux, and next to `Crabforge.app` on macOS.

WorkBuddy, Qoder, Trae, Kiro and OpenCode Zen Free use an official native CLI over ACP. The Zig adapters restrict the child environment, reject tool requests and check the selected model. ZCode uses the issuer’s standard HTTPS API with separate billing. An interrupted stream or uncertain submission ends the turn. Model discovery alone cannot establish available quota or permission to run inference.

Verify the downloaded release before using its bundled SHA-256 values. For an external registry, use **Open registry file** and supply the SHA-256 obtained separately from the publisher. The installer checks the target, executable format and actual bytes before registration. The Windows package lists the hashes in `SHA256SUMS`.

WorkBuddy Code, Qoder, TraeCode, Kiro and OpenCode require native CLI executables. Check the detected path or select a binary. Enable **Allow the plugin to use my existing CLI sign-in** to pass the profile directory variables shown. Otherwise the adapter uses a separate home. Select only the environment names needed for that account.

After installation, open **Accounts and balances**. Once connected, choose **Load model catalog** to save the available models. On Windows, the host resolves long executable paths at launch. An existing registration in a deeply nested directory can be retried with **Reload** after updating Crabforge.

Quota data depends on the official client. OpenCode Zen Free requires both CLI availability and zero pricing in the public catalog. On Windows the catalog request uses the system proxy settings. ZCode requires `ZCODE_MODEL` and either `ZAI_API_KEY` or `ZHIPU_API_KEY` for separately billed standard API access. Coding Plan entitlements cannot be imported.

`crabforge-cli subscription-plugin browse <index.json>` reads the index. `crabforge-cli subscription-plugin install <index.json> <id> --sha256 <digest>` installs a binary. Add `--runtime <path>` when the package requires a runtime and repeat `--env <name>` for each environment variable the adapter needs. Installation never runs the binary and preserves existing registrations with a different manifest.

An index has `version: 1` and a `packages` array. Each entry supplies `id`, `name`, `description`, a SemVer `version`, `language` and an `artifacts` array. Optional flags are `text_prompt`, `requires_runtime`, `reset_first` and `session_affinity`. Each artifact specifies `os`, `arch`, a `file` beside the index and `sha256`. For `zig`, `rust`, `c`, `cpp`, `asm` and `go`, use a native executable for `windows`, `linux` or `macos` and `x86_64` or `aarch64`. For `nodejs`, use a self-contained `.mjs` or `.cjs` module. For `java`, use an executable `.jar`. Both require `requires_runtime: true` and can set `os` and `arch` to `any`. Select an installed interpreter when installing these entries. All adapters implement the same stdin/stdout protocol and run with the current user's permissions.

### Hosted web search

A structured Chat adapter can declare `"searches": true` in its registry entry or registration manifest. The adapter must accept `web_search_options` on `complete` and return `message.annotations` with `url_citation` entries. For managed searches, Crabforge requires evidence of a search, filters the sources and omits the unfiltered summary when a domain filter applies. Choose the provider, a model or a routing group explicitly to use its quota for another model. Automatic search skips subscription plugins.

Registration updates the capability on all providers using the adapter. Removing the flag withdraws the capability. The gateway rechecks the installed manifest before submission and before returning managed results. Text-only adapters and Antigravity account profiles cannot declare this capability.

## Doubao Work OpenAPI

Build the Rust adapter with `cargo build --locked --release -p crabforge-doubao`. Register it with `crabforge-cli subscription-plugin register doubao-work doubao-work.json`. Set `DOUBAO_WORK_USER_TOKEN` and `DOUBAO_WORK_MODEL` in the gateway environment before launching Crabforge. Use a user token issued to an approved Doubao application with `doubao:session:list`, `doubao:session:create` and `doubao:session.event:read` permissions. Enter the exact model ID available to that application and user. Run `crabforge-cli subscription-plugin login doubao-work main` to verify the token and publish the configured model. After token rotation restart the process with the new token and reconnect. [Registration manifest](#豆包工作-openapi)

Each upstream call creates a user-visible Doubao Work conversation, submits a text prompt and reads the SSE stream through its terminal event. The adapter returns the committed text. Crabforge supplies the history and client tool definitions through `text_prompt`. Multi-round tool use can create several visible conversations. [Official application authorization](https://open.doubao.com/document/doubao-developer-guide/openapi-call-flow.md) · [Official event protocol](https://open.doubao.com/document/uAjLw4CM/ukTMukTMukTM/doubao/agent-v1/session-event/event-overview.md)

Doubao’s store-app flow allows eligible personal accounts to authorize an approved application. Session API messages appear in Doubao Work and in the Doubao Work view in Feishu. [Store-app onboarding](https://open.doubao.com/document/store-app-development) · [OpenAPI call flow](https://open.doubao.com/document/doubao-developer-guide/openapi-call-flow)

## Google Antigravity

Use [Antigravity CLI](antigravity.md) for Google account sessions and gateway models. Both launch modes work without an adapter. The `antigravity-plugin` adapter supports existing isolated profiles with `agy` 1.5.18 or later. Windows x64 packages include `desktop/crabforge-antigravity.exe`. To build it with Zig 0.17.1, run `zig build-exe -O ReleaseSafe -femit-bin=crabforge-antigravity.exe plugins/antigravity/src/main.zig`.

The account dialog shows connection status and available quota windows and allows sign-out. Each account has a dedicated home and workspace. Inspection opens an ACP session with cached credentials. A sign-in request returns a signed-out status without starting interactive authorization. `agy usage --json` supplies quota windows when available. A missing reading leaves the quota unknown.

ACP model selectors are profile metadata. The gateway excludes them from routing and the adapter rejects `complete` with status `403` before opening a profile or starting `agy`. [Antigravity ACP](https://antigravity.google/docs/ide/extensions/acp/) · [Official usage command](https://antigravity.google/docs/cli/commands/usage/)

On Windows, the adapter uses the current user’s manual system proxy for `agy`. A manifest account can pass explicit `HTTP_PROXY` and `HTTPS_PROXY` values from the gateway environment by listing their names in `env`. `NO_PROXY` specifies hosts the runtime should contact directly.

## GitHub Copilot

1. Build the Rust adapter with `cargo build --locked --release -p crabforge-copilot`. The executable is `target/release/crabforge-copilot.exe` on Windows and `target/release/crabforge-copilot` on Unix.
2. Get the GitHub Copilot runtime `1.0.117` archive for your architecture. The adapter uses NextJSON to communicate with the official runtime over protocol version 4. The Windows x64 archive is `github-copilot-1.0.117-win32-x64.tgz`. Verify it against the release checksums and extract it with its accompanying libraries. The adapter uses `copilot-runtime.exe` on Windows and `copilot-runtime` on Unix. [Official runtime release](https://github.com/github/copilot-cli/releases/tag/v1.0.117) · [GitHub’s Rust runtime](https://github.blog/ai-and-ml/generative-ai/migrating-the-github-copilot-runtime-to-rust-using-copilot/)
3. Open **Providers → Connect GitHub Copilot** and select the adapter and runtime. In the account dialog, select **Connect** and authorize the intended GitHub identity in the browser. The adapter requires the official runtime’s secure credential storage. After sign-in, copy a model ID from **Models**. [Copilot SDK authentication](https://docs.github.com/en/copilot/how-tos/copilot-sdk/auth/authenticate)

On Windows x64, you can also download Microsoft’s SDK `2.0.4` platform archive directly, verify it against `dist.integrity` in the package metadata, and extract `package/prebuilds/win32-x64/` with `tar`. Select `copilot-runtime.exe` in that folder and keep its adjacent libraries in place. [Package archive](https://registry.npmjs.org/@microsoft/copilot-sdk-win32-x64/-/copilot-sdk-win32-x64-2.0.4.tgz) · [Package metadata](https://registry.npmjs.org/@microsoft%2fcopilot-sdk-win32-x64/2.0.4)

![Crabforge 0.1.4 on Windows waiting for GitHub Copilot browser authorization](screenshots/windows-0.1.4/copilot-authorization-en.png)

For several accounts, save a manifest with a distinct ID for each profile and use **Register subscription plugin**. Confirm the intended browser identity for each authorization. The example uses Windows paths.

```json
{
  "version": 1,
  "command": ["C:/Crabforge/crabforge-copilot.exe", "C:/Copilot/copilot-runtime.exe"],
  "text_prompt": true,
  "accounts": [{"id": "work"}, {"id": "personal"}]
}
```

```sh
crabforge-cli subscription-plugin register copilot-subscription copilot.json
crabforge-cli subscription-plugin login copilot-subscription work
crabforge-cli subscription-plugin accounts copilot-subscription
crabforge-cli subscription-plugin logout copilot-subscription work
```

The adapter requests account selection during browser sign-in and records the selected GitHub login in the local profile. It checks that login before serving a model or reading its directory and quotas. Reconnect a profile created by an earlier development build to bind it to an identity. Chat quota and the billing multiplier reported for each model determine which windows can be used for routing. Models and quotas depend on the account and organization. Plain text can stream. Client function calls use a buffered reply so the gateway can validate the arguments before forwarding them to the client. [Copilot usage and billing](https://docs.github.com/en/copilot/how-tos/copilot-sdk/features/usage-and-billing)

Gemini CLI’s published ACP runtime requires Node.js, so the native plugin setup has no Gemini CLI adapter. Google ended Gemini CLI access for personal Code Assist and Google AI Pro and Ultra on June 18, 2026, and stopped selling new Standard and Enterprise seats on October 9, 2026. Existing organization seats follow Google’s sunset schedule. For Gemini API keys, use the **Gemini** preset. Antigravity account sign-in has its own entry. [Gemini CLI ACP](https://geminicli.com/docs/cli/acp-mode/) · [Personal plan migration](https://developers.google.com/gemini-code-assist/docs/deprecations/code-assist-individuals) · [Organization plan sunset](https://docs.cloud.google.com/gemini/docs/codeassist/sunset)

## Account policies

`crabforge-cli accounts --provider <id> --models` lists selectable account pins. `quota --json --provider <id>` includes the reported windows and available completion timestamps. Send a pin in `X-Crabforge-Account` on a local request. The gateway applies the plugin’s exclusions, cooldowns, caps and strict session bindings before submitting the turn.

A [named gateway key](gateway-behavior.md#gateway-keys) can select an account directly or through an account group. Positive grants bind to the current authorization revision. A login or logout attempt invalidates that revision before credentials can change, even if the operation later fails. Remove the old grant and select the new authorization explicitly. `--stop-at` on a key’s account window limits calls through that key. A plugin account’s `window_caps` apply to every caller.

Open the provider's account dialog or run `subscription-plugin configure` with the plugin ID and account ID. The command validates the complete manifest before replacing the local file. Changes apply to subsequent selections. `accounts` queries the adapters and displays the effective policy.

```sh
crabforge-cli subscription-plugin configure copilot-subscription work --first --max-used-percent 90 --routing smart --session-policy session
crabforge-cli subscription-plugin accounts copilot-subscription
```

`--enabled false` excludes one account. `--first` moves it to the front for ties. Repeat `--exclude <model>` to replace the exclusion list with upstream IDs, or use `--clear-exclusions`. `--max-used-percent` accepts 1 through 100. At 90, an applicable window with 10% remaining or less blocks that account. The default of 100 blocks exhausted windows. An unreported percentage cannot enforce a cap. Directory refresh incorporates exclusions when merging models.

`--window-cap weekly=80` sets a maximum of 80% used for the exact quota ID `weekly`. Other windows inherit the account cap unless they have their own `window_caps` entry. Repeat the flag for distinct IDs or use `--window-cap weekly=default` to remove one override. The editor lists reported windows and saved overrides. Clearing a field restores inheritance. Expired and unrelated model windows do not block the request.

`--routing` and `--session-policy` apply to the **whole plugin**. An explicit plugin strategy takes precedence over the group and gateway key when choosing an account. `default` removes that override. `smart`, `usage`, `pace`, `drain`, `pace-drain`, `expiring` and `fast` use the [group ranking rules](gateway-behavior.md#ranking). A session key combines the provider, upstream model, client and session ID. Send `x-crabforge-session` or a recognized client session header to enable binding.

`--routing local/Pick` uses an installed [routing strategy](gateway-behavior.md#local-routing-plugins). It receives the provider ID and authorized account seats. A model-specific rate limit can appear as `resting: true` when the gateway has a valid cached reading. The gateway skips these accounts at dispatch. Provider ranking and account selection can reuse an order within one request when the module, model, account list, cooldown flags and authorization revisions match. Revisions are private to the gateway.

`drain` uses accounts in list order and retains a successful choice. `expiring` prefers free or trial plans, then compares the earliest applicable reset or credit expiry. An adapter can return the optional `plan` string in an inspection result. The gateway recognizes `free`, `trial`, `免费`, `试用`, `体验` and `體驗`. A missing plan leaves only the model’s zero-cost tariff as evidence of free service.

`pace-drain` retains an eligible account until failure, exhaustion or loss of eligibility. `fast` compares successful streams by authorization and model, using first-token latency and projected completion time for 200 tokens. A new authorization starts with fresh measurements. Strict selection holds its reservation through response completion. Only a successfully completed turn publishes a new binding. A late response cannot displace a newer successful choice.

| Session policy | Account selection |
| --- | --- |
| `off` | Select independently on each request. |
| `prefer` | Prefer the previous eligible account. With quota routing, a remaining share of 2% or less removes this preference. |
| `auto` | Prefer the previous account for up to five minutes while a response is pending or when it reported at least 1,024 cache tokens, or at least 1,024 input tokens without cache activity. |
| `session` | Prefer the last eligible account. Distribute new sessions by the number of bindings used in the past 30 minutes, favoring accounts above the low-quota threshold. |
| `strict` | Bind on success. Return an error if the bound account becomes unavailable, reaches its cap or changes identity. Simultaneous attempts to establish the same binding receive HTTP 503. |

Bindings live in memory, with up to 128 entries per plugin. Restarting the gateway, disabling affinity, eviction or expiry of the idle pool can end a binding. Affinity applies within a plugin and a single upstream model. A group can select another provider or model on a later request. Each account permits one active adapter operation. At most four directory or quota inspections run concurrently per Crabforge process.

## Executable protocol v1

Optional manifest fields `max_concurrency` and `max_accounts` specify default limits per credential and per provider respectively. The parser also accepts `maxConcurrency` and `maxAccounts`. Both values are integers from 0 to 1,000. Zero or omission sets no default cap. A [provider setting](gateway-behavior.md#provider-limits) overrides its manifest default, and an account override takes precedence over provider concurrency. These limits apply to gateway requests. The account profile still allows one adapter operation at a time, including sign-in and inspection.

Set `max_concurrency` to `1` to queue simultaneous turns for a single profile. While a turn waits, another eligible account can take it when a slot opens or its cooldown ends. Pins and strict bindings still apply. The gateway checks the account's authorization, supported models and usage caps again before submission. If all eligible accounts are cooling down, the gateway reports unavailability or tries a configured fallback.

Registration stores the manifest under `CRABFORGE_HOME/subscription-plugins`. Shared provider configurations reference the plugin ID. Each gateway host registers its executable locally. A manifest contains an absolute executable path and up to sixteen accounts with unique lowercase IDs. Each account can supply `args`, `disabled` and `env`, a list of environment variable names whose values are supplied outside the manifest.

Crabforge appends the account’s `args` and then the operation name to `command`. The executable receives `CRABFORGE_SUBSCRIPTION_ACCOUNT` and `CRABFORGE_SUBSCRIPTION_DIRECTORY`. It reads one JSON document from stdin through EOF. Stdout starts with a single LF-terminated JSON line such as `{"version":1,"status":200}`. Flush it before streaming. Store credentials in the official secure store or the protected account profile.

| Operation | Input | Successful body |
| --- | --- | --- |
| `login` | `{}` | `{}` after authorization completes |
| `logout` | `{}` | `{}` after the profile is signed out |
| `inspect` | `{}` | `{"connected":true,"models":["model-id"],"quotas":[{"id":"premium","remaining_percent":42,"reset_at":1796083200,"model":"model-id"}]}` |
| `complete` | OpenAI Chat Completions with the upstream model ID | Chat Completions JSON, or SSE ending with `data: [DONE]` when `stream` is true |

An `inspect` result may include `"rates":{"model-id":{"rate":0.03,"rate_was":0.29}}`. Each key must be in `models`. `rate` gives the plan credits per request and zero explicitly marks free use. `rate_was` is optional. A complete catalog refresh publishes a rate only when all connected, eligible accounts agree.

Use `"service_tiers":{"model-id":["priority","ultrafast"]}` in `inspect` to advertise service tiers per account. `serviceTiers` is also accepted. Use original provider IDs from `models` even when the gateway lists a model under another name. Either tier can be offered alone. The catalog combines eligible offers. After pins and session affinity, the gateway prefers accounts that support the requested speed. It sends the highest explicitly offered tier at or below the requested speed. A Priority request to an Ultrafast-only account omits `service_tier`.

Queued Fast and Ultrafast requests recheck the selected account before submission. They share an inspection completed after preparation or trigger a new one. A withdrawn tier is downgraded or removed. Text-only adapters ignore speed preferences and receive no `service_tier`.

When an adapter submits a different model variant, it can add `sent_model` to the first line of `complete`, for example `{"version":1,"status":200,"sent_model":"model-id-high"}`. Report actual plan charges as a number in `usage.credit` in the Chat JSON or a streamed usage event before `[DONE]`. Omit it for unknown charges. The gateway records the last valid amount once, including when translating the reply for Messages or Responses.

`reset_at` is a UTC Unix timestamp in seconds. Omit `model` for an account-wide window. Omit `remaining_percent` or use `null` when the quota is unknown. A value of `0` marks the window exhausted. For each account, the gateway takes the lowest remaining percentage across active windows for the requested model. It prefers the largest positive known quota, then unknown quotas, with manifest order breaking ties. **Read models** and `crabforge-cli provider refresh <provider-id>` refresh discovery immediately. The default scheduled directory refresh runs every 15 minutes. A partial refresh preserves known entries, and a complete refresh delists models no longer available from any enabled account. A running gateway checks for saved changes every five seconds.

`duration_seconds` distinguishes weekly (604800) and five-hour (18000) windows. In its absence a standalone `week`, `weekly` or `7d` in the quota ID identifies a week. Expired readings are ignored. `reset_first: true` prioritizes the earliest known reset under the default order. `session_affinity: true` maps to `prefer` unless `session_policy` is present. New manifests can specify `routing` and `session_policy` at the top level and `max_used_percent` and `excluded_models` on each account.

For `pace`, optional `limit` and `unit` report the window's total capacity and unit. Use the same unit for comparable weekly and short windows. `expires_at` is a UTC Unix timestamp in seconds for a tranche of remaining credits. Give `expiring` in the same units as `limit` when known. With an expiry and no amount, the calculation assumes the full remaining share expires on that date. Include `remaining_percent` for either form.

Before submitting a turn upstream, an adapter can return `401`, `403`, `429` or `503` with `"retryable":true` to authorize failover to another account. Optional `retry_after` gives the cooldown in seconds. A response that carries `retry_after` alone applies the cooldown to future turns. A `429` cools down the requested model. Other eligible statuses cool down the account. The gateway forwards `Retry-After` for waits of up to 30 seconds. Longer cooldowns stay local, so clients can continue their own fallback. Account-wide exhaustion can be reported through `inspect`.

Use `text_prompt: true` for text-only adapters. Crabforge passes the client history and function definitions as text, validates proposed calls and sends the tool requests back to the client for execution. The Rust adapter provides a reference implementation. [Adapter source](../crates/copilot-adapter/src/)

## 订阅插件

Crabforge 以原生可执行文件运行订阅适配器。C、C++、Zig、Rust 和汇编共用标准输入输出协议。每个账号有独立的工作目录。适配器以桌面用户权限运行，注册前请审核程序来源。

随发行包提供的原生适配器无需 Bun。路由排序使用独立的插件接口，可由内嵌的 Rust WebAssembly 解释器执行。[WebAssembly 路由 ABI](gateway-behavior.md#webassembly-routing-abi)

### 原生插件目录

打开「供应商 → 添加供应商 → 原生插件目录」。Windows、Linux 与 macOS 发行包包含[六个 Zig 适配器](../plugins/subscriptions/README.md)。Windows 另含 Antigravity 账号管理和 GitHub Copilot 适配器。Windows、Linux 的目录文件与桌面可执行程序同级，macOS 的目录文件与 `Crabforge.app` 同级。

WorkBuddy、Qoder、Trae、Kiro 和 OpenCode Zen Free 通过 ACP 连接官方原生 CLI。Zig 适配器限制子进程环境，拒绝工具请求并核对所选模型。ZCode 使用厂商标准 HTTPS API，费用单独结算。流意外中断或提交状态不明时，本轮请求结束。成功读取模型目录无法证明剩余额度或推理权限。

使用随附的 SHA-256 前，请先核验发行包。外部插件需通过「打开目录文件」选择本地索引，另行从发布方的可信渠道取得 SHA-256。安装程序会校验平台、可执行文件格式及实际文件摘要。Windows 包的 `SHA256SUMS` 列出各文件的摘要。

WorkBuddy Code、Qoder、TraeCode、Kiro 和 OpenCode 需要原生 CLI。确认检测到的路径，或手动选择可执行文件。勾选「允许插件使用本机 CLI 的现有登录」后，插件才能接收界面列出的用户目录变量，否则使用独立目录。仅勾选账号所需的环境变量。

安装后打开「账号与余额」，确认已连接，再点击「读取模型目录」保存可用模型。Windows 宿主在启动插件时处理超长可执行文件路径。若已有插件因安装路径过长而无法启动，更新 Crabforge 后点击「重新加载」即可重试，无需重新注册。

额度以官方客户端返回的数据为准。OpenCode Zen Free 仅保留本机 CLI 可用且官方目录明确标价为零的对话模型。Windows 使用系统代理设置读取公共目录。ZCode 需要 `ZCODE_MODEL` 以及 `ZAI_API_KEY`、`ZHIPU_API_KEY` 二者之一，调用标准 API 单独计费，不能导入 Coding Plan 订阅权益。

CLI 可用 `crabforge-cli subscription-plugin browse <索引.json>` 浏览，通过 `crabforge-cli subscription-plugin install <索引.json> <ID> --sha256 <摘要>` 安装。需要运行时的条目使用 `--runtime <路径>`。适配器需要读取环境变量时，可重复指定 `--env <变量名>`，值由网关进程提供。安装阶段只校验和登记，已有同 ID 的不同注册会保留。

索引使用 `version: 1` 和 `packages` 数组。条目填写 `id`、`name`、`description`、SemVer `version`、`language` 和 `artifacts` 数组。可选字段为 `text_prompt`、`requires_runtime`、`reset_first` 和 `session_affinity`。产物声明 `os`、`arch`、与索引同目录的文件名 `file` 和 `sha256`。`zig`、`rust`、`c`、`cpp`、`asm`、`go` 使用对应平台的可执行文件。`nodejs` 使用单文件 `.mjs` 或 `.cjs`，`java` 使用可执行 `.jar`，两者都设 `requires_runtime: true`，可将 `os` 与 `arch` 一并设为 `any`。安装时选择本机运行时，所有适配器共用以下标准输入输出协议。

### 托管网页搜索

支持结构化 Chat 请求的适配器可在插件目录条目或注册清单中声明 `"searches": true`。适配器需要在 `complete` 请求中接受 `web_search_options`，并在 `message.annotations` 中返回 `url_citation` 引用。执行托管搜索时，Crabforge 会检查搜索凭据并筛选来源。指定域名过滤条件后，只返回符合条件的来源，不附带未经筛选的摘要。要让插件为其他模型搜索，请明确选择供应商、模型或路由组。自动搜索会跳过订阅插件。

注册时会同步更新所有使用该适配器的供应商。移除声明即可关闭该能力。网关在提交请求前和返回托管搜索结果前都会复核本机清单。纯文本适配器和 Antigravity 账号配置无法声明此能力。

### 豆包工作 OpenAPI

在已获批的豆包应用中取得用户令牌，并开通 `doubao:session:list`、`doubao:session:create`、`doubao:session.event:read`。从授权配置取得模型 ID。使用 `cargo build --locked --release -p crabforge-doubao` 构建适配器，将密钥与模型 ID 作为 `DOUBAO_WORK_USER_TOKEN`、`DOUBAO_WORK_MODEL` 提供给网关进程。按下面的清单注册，运行 `crabforge-cli subscription-plugin register doubao-work doubao-work.json`，再运行 `crabforge-cli subscription-plugin login doubao-work main` 验证授权并刷新模型。更换令牌后，用新的环境重启 Crabforge 并重新连接。[应用授权流程](https://open.doubao.com/document/doubao-developer-guide/openapi-call-flow.md)

```json
{
  "version": 1,
  "command": ["C:/Crabforge/crabforge-doubao.exe"],
  "text_prompt": true,
  "accounts": [{"id": "main", "env": ["DOUBAO_WORK_USER_TOKEN", "DOUBAO_WORK_MODEL"]}]
}
```

每次上游请求创建一个用户可见的豆包工作会话，携带文本及上下文。适配器读取官方 SSE 的完成事件后返回正文。启用 Harness 工具往返时，同一任务可能产生多个豆包工作会话。[官方事件协议](https://open.doubao.com/document/uAjLw4CM/ukTMukTMukTM/doubao/agent-v1/session-event/event-overview.md)

获批的豆包商店应用可以接受符合条件的个人账号授权。会话接口生成的消息会同步到豆包工作客户端及飞书内的豆包工作。[商店应用接入流程](https://open.doubao.com/document/store-app-development) · [OpenAPI 调用流程](https://open.doubao.com/document/doubao-developer-guide/openapi-call-flow)

### Google Antigravity

使用 [Antigravity CLI](antigravity.md#简体中文) 登录 Google 或连接网关模型，两种启动方式均无需安装适配器。`antigravity-plugin` 为已有独立配置提供账号管理功能，需要 `agy` 1.5.18 或更新版本。Windows x64 包内置 `desktop/crabforge-antigravity.exe`。使用 Zig 0.17.1 本地编译时运行 `zig build-exe -O ReleaseSafe -femit-bin=crabforge-antigravity.exe plugins/antigravity/src/main.zig`。

账号窗口可查看连接状态和可用额度窗口，也可退出登录。每个账号使用独立的主目录和工作区。检查时，适配器使用已有凭据打开 ACP 会话。需要重新授权时返回未登录状态，无需交互。`agy usage --json` 提供额度窗口，未返回读数时显示为未知。

ACP 返回的模型选项仅用于检查账号。网关会将这些选项排除在路由之外，适配器在访问配置目录或启动 `agy` 前即以 `403` 拒绝 `complete`。[Antigravity ACP](https://antigravity.google/docs/ide/extensions/acp/) · [官方用量命令](https://antigravity.google/docs/cli/commands/usage/)

在 Windows 上，适配器会将当前用户配置的手动系统代理用于 `agy`。清单中的账号也可在 `env` 中列出 `HTTP_PROXY` 和 `HTTPS_PROXY`，使用网关环境提供的显式值。`NO_PROXY` 可指定需要直连的主机。

### GitHub Copilot

1. 运行 `cargo build --locked --release -p crabforge-copilot`。Windows 产物为 `target/release/crabforge-copilot.exe`，Unix 产物为 `target/release/crabforge-copilot`。
2. 下载对应架构的 GitHub Copilot 官方运行时 `1.0.117`。适配器使用 NextJSON 通过第 4 版协议与官方运行时通信。Windows x64 下载 `github-copilot-1.0.117-win32-x64.tgz`。按发行校验值验证压缩包后，保留运行时及同目录依赖。Windows 选择 `copilot-runtime.exe`，Unix 选择 `copilot-runtime`。[官方运行时发行页](https://github.com/github/copilot-cli/releases/tag/v1.0.117) · [GitHub 的 Rust 运行时](https://github.blog/ai-and-ml/generative-ai/migrating-the-github-copilot-runtime-to-rust-using-copilot/)
3. 打开「供应商 → 连接 GitHub Copilot」，选择适配器与官方运行时。在账号窗口点击「连接」，在浏览器中确认要授权的 GitHub 身份。适配器要求使用官方运行时的安全凭据存储。登录成功后，在「模型」页复制完整 ID。[Copilot SDK 身份验证](https://docs.github.com/en/copilot/how-tos/copilot-sdk/auth/authenticate)

Windows x64 也可直接下载 Microsoft 官方 SDK `2.0.4` 平台压缩包，按包元数据中的 `dist.integrity` 验证，再用 `tar` 解压 `package/prebuilds/win32-x64/`。选择该目录下的 `copilot-runtime.exe` 并保留同目录的依赖库。[平台压缩包](https://registry.npmjs.org/@microsoft/copilot-sdk-win32-x64/-/copilot-sdk-win32-x64-2.0.4.tgz) · [包元数据](https://registry.npmjs.org/@microsoft%2fcopilot-sdk-win32-x64/2.0.4)

![Crabforge 0.1.4 Windows 实机的 Copilot 适配器和官方运行时选择窗口](screenshots/windows-0.1.4/copilot-setup-zh.png)

接入多个账号时，按上面的 JSON 为每个账号设置独立 ID，从「注册订阅插件」导入。CLI 也提供 `register`、`login`、`accounts` 和 `logout`。适配器会在浏览器中请求选择账号，并在本机配置中记录所选 GitHub 登录名。读取目录、额度或发起推理前会核对该身份。早期开发构建创建的配置需重新连接以绑定身份。目录和额度以账号与组织权限为准。普通文本可流式返回，客户端函数调用在网关校验后交给客户端执行。[Copilot 用量与计费](https://docs.github.com/en/copilot/how-tos/copilot-sdk/features/usage-and-billing)

Gemini CLI 发布的 ACP 运行时依赖 Node.js，当前原生插件入口没有 Gemini CLI 适配器。Google 已在 2026 年 6 月 18 日终止个人 Code Assist、Google AI Pro 和 Ultra 的 Gemini CLI 登录，并于 2026 年 10 月 9 日停止销售新的 Standard 和 Enterprise 席位。存量组织套餐按 Google 的计划退役。Gemini API 密钥可用「Gemini」预设，Antigravity 账号使用独立登录入口。[Gemini CLI ACP](https://geminicli.com/docs/cli/acp-mode/) · [个人套餐迁移](https://developers.google.com/gemini-code-assist/docs/deprecations/code-assist-individuals) · [组织套餐退役](https://docs.cloud.google.com/gemini/docs/codeassist/sunset)

### 账号策略

`crabforge-cli accounts --provider <id> --models` 列出可指定的账号及其 `pin`。`quota --json --provider <id>` 返回账号上报的额度窗口和可用的最近成功响应时间。本机请求可通过 `X-Crabforge-Account` 指定账号，网关在提交前检查排除规则、冷却状态、用量上限及严格会话绑定。

[具名网关密钥](gateway-behavior.md#gateway-keys)可直接选择账号，也可引用账号组。允许列表中的账号绑定到当前授权版本。登录或退出操作在更改凭据前使原版本失效，操作失败也不会恢复原授权。重新授权后，需先移除旧授权，再选择新账号。密钥账号窗口的 `--stop-at` 仅限制通过该密钥发起的请求。插件账号的 `window_caps` 对所有调用方生效。

可在供应商的账号窗口修改设置，或运行 `subscription-plugin configure` 并指定插件 ID 与账号 ID。命令会验证整份清单，再替换本机文件。后续选路读取新设置。`accounts` 会调用适配器查询账号状态，并显示生效的策略。

```sh
crabforge-cli subscription-plugin configure copilot-subscription work --first --max-used-percent 90 --routing smart --session-policy session
crabforge-cli subscription-plugin accounts copilot-subscription
```

`--enabled false` 停用指定账号。`--first` 将其移至同分排序首位。重复传入 `--exclude <模型>` 可用上游模型 ID 替换排除列表，`--clear-exclusions` 清空列表。`--max-used-percent` 取值为 1 至 100。设为 90 时，任一适用窗口剩余不超过 10% 即暂停使用该账号。默认值 100 只拦截已耗尽的窗口。上游未报告使用率时，网关无法据此限制用量。刷新模型目录后，合并结果会反映排除设置。

`--window-cap weekly=80` 将 ID 为 `weekly` 的额度窗口上限设为 80%。其余窗口沿用账号上限，除非在 `window_caps` 中另有配置。可重复传入该参数设置不同窗口，也可使用 `--window-cap weekly=default` 单独删除一项。账号编辑器列出已上报的窗口及已保存的设置，清空对应输入框即可恢复继承。已过期或仅适用于其他模型的窗口不会阻止当前请求。

`--routing` 和 `--session-policy` 对**整个插件**生效。选择账号时，插件显式指定的策略优先于路由组和网关密钥的策略。`default` 清除插件策略。`smart`、`usage`、`pace`、`drain`、`pace-drain`、`expiring` 和 `fast` 使用[路由组排序规则](gateway-behavior.md#ranking)。会话按供应商、上游模型、客户端和会话 ID 区分。客户端需发送 `x-crabforge-session` 或受支持的原生会话请求头。

`--routing local/Pick` 使用已安装的[本地路由策略](../CRABFORGE.md#本地路由插件)。策略接收供应商 ID 和已授权的账号列表。有可用缓存时，因当前模型限流而暂停的账号标记为 `resting: true`，网关提交时会跳过这些账号。网关先估算供应商额度，再选择提交账号时，若模块、模型、账号列表、冷却状态及授权版本均相同，会在同一请求内复用排序。授权版本仅供网关内部校验。

`drain` 按列表顺序选择账号，成功后持续使用该账号。`expiring` 优先使用免费或试用套餐，按最近的额度重置时间或积分到期时间排序。适配器可以在检查结果中返回可选的 `plan` 字符串。网关识别 `free`、`trial`、`免费`、`试用`、`体验` 和 `體驗`。缺少套餐名称时，仅依据模型的零单价判断是否免费。

`pace-drain` 持续使用选中的账号，直至请求失败、额度耗尽或账号不再满足条件。`fast` 按账号授权和模型分别统计成功的流式请求，比较首个 token 的延迟和生成 200 个 token 的预计总耗时。重新授权后重新测量。严格模式将所选路由保留到响应结束，只有成功完成的请求才会建立新绑定。先发后至的响应无法覆盖更新的成功选择。

| 会话策略 | 账号选择 |
| --- | --- |
| `off` | 每次请求独立选择。 |
| `prefer` | 优先沿用上次可用账号。启用额度路由且剩余额度不超过 2% 时取消优先。 |
| `auto` | 最多优先沿用五分钟。上次响应仍在传输、缓存读写合计至少 1,024 个 token，或无缓存活动且输入至少 1,024 个 token 时生效。 |
| `session` | 优先沿用可用账号。新会话按最近 30 分钟内使用过的绑定数分配，优先保留额度充足的账号。 |
| `strict` | 成功后绑定账号。账号不可用、达到用量上限或身份变更时返回错误。并发建立同一会话绑定时，竞争请求返回 HTTP 503。 |

每个插件在内存中最多保留 128 条绑定。重启网关、关闭绑定、记录被淘汰或空闲账号池过期时，绑定可能结束。绑定范围限于同一插件和上游模型，路由组仍可在后续请求中选择其他供应商或模型。每个账号同时只运行一个适配器操作。每个 Crabforge 进程最多并行执行四次目录或额度检查。

### 可执行协议与额度路由

清单顶层的 `max_concurrency` 限制每个账号的并发请求数，`max_accounts` 限制供应商同时使用的账号数。两项均接受 0 到 1,000 的整数，也可写作 `maxConcurrency` 和 `maxAccounts`。省略或填 `0` 表示插件未设置默认上限。[供应商设置](gateway-behavior.md#provider-limits)可覆盖插件默认值，账号单独设置的并发上限优先于供应商设置。每个账号的登录、检查和推理操作仍需互斥执行。

要让同一账号的多个请求排队，可将 `max_concurrency` 设为 `1`。等待期间，其他符合条件的账号释放名额或结束冷却后可接手请求。指定账号和严格会话绑定仍然生效。网关会在提交前复核账号授权、模型支持及用量上限。所有可选账号都处于冷却期时，网关会报告暂不可用或尝试已配置的回退路由。

本机清单保存在 `CRABFORGE_HOME/subscription-plugins`，共享配置只引用插件 ID。每份清单可配置最多十六个账号。账号支持 `args`、`disabled` 和要转交的环境变量名 `env`，变量值由本机提供。Crabforge 在 `command` 后追加账号参数和操作名，并设置 `CRABFORGE_SUBSCRIPTION_ACCOUNT` 与 `CRABFORGE_SUBSCRIPTION_DIRECTORY`。

程序从 stdin 读入 JSON 直到 EOF。stdout 第一行是以 LF 结尾的状态头，例如 `{"version":1,"status":200}`。`login` 和 `logout` 成功后返回 `{}`。`inspect` 返回连接状态、模型及额度。`complete` 接收上游模型 ID 与 OpenAI Chat Completions 请求，按 `stream` 返回 JSON 或以 `data: [DONE]` 结尾的 SSE。

`inspect` 可返回 `"rates":{"model-id":{"rate":0.03,"rate_was":0.29}}`。键必须出现在 `models` 中。`rate` 表示每次请求的套餐积分，零表示免费。可选的 `rate_was` 表示折扣前费率。完整刷新时，仅当所有已连接且可用的账号上报相同费率，网关才会在目录中公布该费率。

每个账号可在 `inspect` 中通过 `"service_tiers":{"model-id":["priority","ultrafast"]}` 声明服务等级，也可使用 `serviceTiers`。键必须为 `models` 中的供应商原始 ID，即使网关已修改本地目录名称。两个等级均可单独声明。目录合并各可用账号支持的等级。网关先遵守指定账号和会话绑定，再优先选择支持请求等级的账号。提交时仅使用账号明确声明且不高于请求的最高等级。向仅支持 Ultrafast 的账号请求 Priority 时，网关会省略 `service_tier`。

经过排队的 Fast 和 Ultrafast 请求在提交前复查所选账号。若已有在本次准备后完成的检查，则复用结果，否则重新检查。已撤回的等级会降档或移除。纯文本适配器不参与等级优先排序，也不会收到 `service_tier`。

适配器选择了其他模型变体时，可在 `complete` 的首行返回 `{"version":1,"status":200,"sent_model":"model-id-high"}`。本次实际消耗的积分写入 Chat JSON 或 `[DONE]` 之前的用量事件，字段为数值型 `usage.credit`，未知时省略。网关只记录最后一次有效的累计值，转换为 Messages 或 Responses 时也保留该记录。

`reset_at` 为 Unix 秒。省略 `model` 表示账号级额度，`remaining_percent` 的 `0` 表示耗尽，缺失或 `null` 表示未知。每个账号按适用的未过期窗口中最低的余额参与路由。网关优先选择已知余额最高的账号，其次选择额度未知的账号，同分按清单顺序。「读取模型」和 `crabforge-cli provider refresh <供应商ID>` 可立即刷新目录。默认每 15 分钟刷新，部分失败时保留已知条目，完整刷新后下架所有启用账号均已移除的模型。运行中的网关每五秒检查已保存的变更。

`duration_seconds` 标明窗口时长，周窗口为 604800，五小时窗口为 18000。缺失时，额度 ID 中独立出现的 `week`、`weekly` 或 `7d` 表示周窗口。已过期的窗口不参与比较。默认排序下，`reset_first: true` 优先使用最早重置的可用账号。未指定 `session_policy` 时，`session_affinity: true` 等同于 `prefer`。新清单可在顶层设置 `routing`、`session_policy`，在各账号中设置 `max_used_percent`、`excluded_models`。

`pace` 可以使用 `limit` 和 `unit` 比较窗口总额度。可直接比较的周窗口和短窗口应使用相同单位。`expires_at` 是一批剩余额度的 UTC Unix 到期时间，单位为秒。已知到期数量时，在 `expiring` 中按 `limit` 的单位上报。只提供到期时间时，按全部剩余额度到期计算。两种方式均需上报 `remaining_percent`。

仅在尚未提交推理时，可给 `401`、`403`、`429` 或 `503` 标记 `retryable: true`，让网关切换账号。`retry_after` 指定秒数，单独返回时仅影响后续请求。`429` 按模型冷却，其他可冷却状态按账号处理。等待时间不超过 30 秒时，网关会向客户端发送 `Retry-After`。更长的冷却在网关内部执行，客户端可以继续尝试其他模型。账号整体额度可通过 `inspect` 报告。

只接收文本的适配器可启用 `text_prompt: true`。网关以文本传入历史与函数定义，对模型提出的工具调用做校验，再交给客户端执行。[Rust 适配器源码](../crates/copilot-adapter/src/)
