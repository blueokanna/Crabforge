# Subscription plugins

[简体中文](#订阅插件)

Crabforge runs subscription adapters as native executables. C, C++, Zig, Rust and assembly use the same stdin/stdout protocol. Each account has its own working directory. The executable inherits the desktop user’s permissions, so review the adapter before registering it.

## Native registry

Open **Providers → Native plugin registry**. The Windows package opens its bundled `desktop/native-plugins.json` with the Zig Antigravity and Rust Copilot adapters. Use **Open registry file** to browse a publisher’s local index. Search by name, ID, description or language. To install, enter the SHA-256 from the publisher’s release and select the local runtime if required. The Crabforge Windows release lists both adapter hashes in `SHA256SUMS`. Connect the `main` account from the provider card after installation.

`crabforge-cli subscription-plugin browse <index.json>` reads the index. `crabforge-cli subscription-plugin install <index.json> <id> --sha256 <digest>` installs a binary. Add `--runtime <path>` when the package requires a runtime and repeat `--env <name>` for each environment variable the adapter needs. Installation never runs the binary and preserves existing registrations with a different manifest.

An index has `version: 1` and a `packages` array. Each entry supplies `id`, `name`, `description`, a SemVer `version`, `language` and an `artifacts` array. Optional flags are `text_prompt`, `requires_runtime`, `reset_first` and `session_affinity`. Each artifact specifies `os`, `arch`, a `file` beside the index and `sha256`. For `zig`, `rust`, `c`, `cpp`, `asm` and `go`, use a native executable for `windows`, `linux` or `macos` and `x86_64` or `aarch64`. For `nodejs`, use a self-contained `.mjs` or `.cjs` module. For `java`, use an executable `.jar`. Both require `requires_runtime: true` and can set `os` and `arch` to `any`. Select an installed interpreter when installing these entries. All adapters implement the same stdin/stdout protocol and run with the current user's permissions.

## Doubao Work OpenAPI

Build the Rust adapter with `cargo build --locked --release -p crabforge-doubao`. Register it with `crabforge-cli subscription-plugin register doubao-work doubao-work.json`. Set `DOUBAO_WORK_USER_TOKEN` and `DOUBAO_WORK_MODEL` in the gateway environment before launching Crabforge. Use a user token issued to an approved Doubao application with `doubao:session:list`, `doubao:session:create` and `doubao:session.event:read` permissions. Enter the exact model ID available to that application and user. Run `crabforge-cli subscription-plugin login doubao-work main` to verify the token and publish the configured model. After token rotation restart the process with the new token and reconnect. [Registration manifest](#豆包工作-openapi)

Each upstream call creates a user-visible Doubao Work conversation, submits a text prompt and reads the SSE stream through its terminal event. The adapter returns the committed text. Crabforge supplies the history and client tool definitions through `text_prompt`. Multi-round tool use can create several visible conversations. [Official application authorization](https://open.doubao.com/document/doubao-developer-guide/openapi-call-flow.md) · [Official event protocol](https://open.doubao.com/document/uAjLw4CM/ukTMukTMukTM/doubao/agent-v1/session-event/event-overview.md)

Doubao’s store-app flow allows eligible personal accounts to authorize an approved application. Session API messages appear in Doubao Work and in the Doubao Work view in Feishu. [Store-app onboarding](https://open.doubao.com/document/store-app-development) · [OpenAPI call flow](https://open.doubao.com/document/doubao-developer-guide/openapi-call-flow)

## Google Antigravity

1. Install the official `agy` 1.5.18 or later and put it on `PATH`, or set `CRABFORGE_AGY` to the executable. The Windows x64 package bundles `desktop/crabforge-antigravity.exe`. To build the adapter locally, use Zig 0.17.1 and run `zig build-exe -O ReleaseSafe -femit-bin=crabforge-antigravity.exe plugins/antigravity/src/main.zig`.
2. Open **Providers → Antigravity plugin → Connect** and authorize the account in Google’s browser flow. From the top-right gateway menu, open **Models** and copy the full ID under `antigravity-plugin`.
3. Open the provider’s account dialog to see current quotas and reset times when `agy` reports them. For several accounts, register a manifest using the adapter and `agy` as the two `command` entries, `text_prompt: true`, and a distinct `id` for each account. The CLI commands below also accept `antigravity-plugin`.

The adapter uses a dedicated `agy` home and workspace per account. It reads model IDs through ACP and tries the official `/usage` command for quota. Quota can be unknown while ACP inference is available. Plain text streams through ACP. Crabforge validates tool-call replies and forwards the calls to the client for execution. [Antigravity ACP](https://antigravity.google/docs/ide/extensions/acp/) · [Official usage command](https://antigravity.google/docs/cli/commands/usage/)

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

## Executable protocol v1

Registration stores the manifest under `CRABFORGE_HOME/subscription-plugins`. Shared provider configurations reference the plugin ID. Each gateway host registers its executable locally. A manifest contains an absolute executable path and up to sixteen accounts with unique lowercase IDs. Each account can supply `args`, `disabled` and `env`, a list of environment variable names whose values are supplied outside the manifest.

Crabforge appends the account’s `args` and then the operation name to `command`. The executable receives `CRABFORGE_SUBSCRIPTION_ACCOUNT` and `CRABFORGE_SUBSCRIPTION_DIRECTORY`. It reads one JSON document from stdin through EOF. Stdout starts with a single LF-terminated JSON line such as `{"version":1,"status":200}`. Flush it before streaming. Store credentials in the official secure store or the protected account profile.

| Operation | Input | Successful body |
| --- | --- | --- |
| `login` | `{}` | `{}` after authorization completes |
| `logout` | `{}` | `{}` after the profile is signed out |
| `inspect` | `{}` | `{"connected":true,"models":["model-id"],"quotas":[{"id":"premium","remaining_percent":42,"reset_at":1796083200,"model":"model-id"}]}` |
| `complete` | OpenAI Chat Completions with the upstream model ID | Chat Completions JSON, or SSE ending with `data: [DONE]` when `stream` is true |

`reset_at` is a UTC Unix timestamp in seconds. Omit `model` for an account-wide window. Omit `remaining_percent` or use `null` when the quota is unknown. A value of `0` marks the window exhausted. For each account, the gateway takes the lowest remaining percentage across active windows for the requested model. It prefers the largest positive known quota, then unknown quotas, with manifest order breaking ties. **Read models** and `crabforge-cli provider refresh <provider-id>` refresh discovery immediately. The default scheduled directory refresh runs every 15 minutes. A partial refresh preserves known entries, and a complete refresh delists models no longer available from any enabled account. A running gateway checks for saved changes every five seconds.

Use `reset_first: true` to prioritize available accounts with the earliest known reset for the selected model. Use `session_affinity: true` to prefer the account last used by the same client session, provider and model while that account can answer. Desktop registration of the Antigravity adapter enables both options. Existing manifests use remaining-quota order unless these options are set.

Before submitting a turn upstream, an adapter can return `401`, `403`, `429` or `503` with `"retryable":true` to authorize failover to another account. Optional `retry_after` gives the cooldown in seconds. A response that carries `retry_after` alone applies the cooldown to future turns. A `429` cools down the requested model. Other eligible statuses cool down the account. The gateway forwards `Retry-After` for waits of up to 30 seconds. Longer cooldowns stay local, so clients can continue their own fallback. Account-wide exhaustion can be reported through `inspect`.

Use `text_prompt: true` for text-only adapters. Crabforge passes the client history and function definitions as text, validates proposed calls and sends the tool requests back to the client for execution. The Rust adapter provides a reference implementation. [Adapter source](../crates/copilot-adapter/src/)

## 订阅插件

Crabforge 以原生可执行文件运行订阅适配器。C、C++、Zig、Rust 和汇编共用标准输入输出协议。每个账号有独立的工作目录。适配器以桌面用户权限运行，注册前请审核程序来源。

### 原生插件目录

打开「供应商 → 原生插件目录」。Windows 包会加载随包提供的 `desktop/native-plugins.json`，其中包含 Zig Antigravity 和 Rust Copilot 适配器。通过「打开目录文件」浏览其他发布方提供的本地索引。可按名称、ID、描述或语言检索。安装时填写从可信发布渠道取得的可执行文件 SHA-256，Crabforge Windows 发行版可在 `SHA256SUMS` 中查询。按条目要求选择本机运行时，安装后从供应商卡片连接 `main` 账号。

CLI 可用 `crabforge-cli subscription-plugin browse <索引.json>` 浏览，通过 `crabforge-cli subscription-plugin install <索引.json> <ID> --sha256 <摘要>` 安装。需要运行时的条目使用 `--runtime <路径>`。适配器需要读取环境变量时，可重复指定 `--env <变量名>`，值由网关进程提供。安装阶段只校验和登记，已有同 ID 的不同注册会保留。

索引使用 `version: 1` 和 `packages` 数组。条目填写 `id`、`name`、`description`、SemVer `version`、`language` 和 `artifacts` 数组。可选字段为 `text_prompt`、`requires_runtime`、`reset_first` 和 `session_affinity`。产物声明 `os`、`arch`、与索引同目录的文件名 `file` 和 `sha256`。`zig`、`rust`、`c`、`cpp`、`asm`、`go` 使用对应平台的可执行文件。`nodejs` 使用单文件 `.mjs` 或 `.cjs`，`java` 使用可执行 `.jar`，两者都设 `requires_runtime: true`，可将 `os` 与 `arch` 一并设为 `any`。安装时选择本机运行时，所有适配器共用以下标准输入输出协议。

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

1. 安装官方 `agy` 1.5.18 或更新版本并加入 `PATH`，也可用 `CRABFORGE_AGY` 指定可执行文件。Windows x64 包内置 `desktop/crabforge-antigravity.exe`。本地编译使用 Zig 0.17.1，运行 `zig build-exe -O ReleaseSafe -femit-bin=crabforge-antigravity.exe plugins/antigravity/src/main.zig`。
2. 打开「供应商 → Antigravity 插件 → 连接」，在浏览器中完成 Google 授权。从右上角网关菜单进入「模型」，复制 `antigravity-plugin` 下的完整 ID。
3. 点击供应商卡片打开账号窗口，查看 `agy` 返回的额度和重置时间。多个账号可用清单注册，将适配器和 `agy` 路径依次填入 `command`，设置 `text_prompt: true`，并给每个账号分配不同的 `id`。下面的 CLI 命令同样适用于 `antigravity-plugin`。

适配器为每个账号使用独立的 `agy` 主目录和工作区，通过 ACP 读取模型 ID，并尝试用官方 `/usage` 命令读取额度。额度未知时，ACP 仍可能正常推理。普通文本通过 ACP 流式返回。Crabforge 校验工具调用后将请求交给客户端执行。[Antigravity ACP](https://antigravity.google/docs/ide/extensions/acp/) · [官方用量命令](https://antigravity.google/docs/cli/commands/usage/)

在 Windows 上，适配器会将当前用户配置的手动系统代理用于 `agy`。清单中的账号也可在 `env` 中列出 `HTTP_PROXY` 和 `HTTPS_PROXY`，使用网关环境提供的显式值。`NO_PROXY` 可指定需要直连的主机。

### GitHub Copilot

1. 运行 `cargo build --locked --release -p crabforge-copilot`。Windows 产物为 `target/release/crabforge-copilot.exe`，Unix 产物为 `target/release/crabforge-copilot`。
2. 下载对应架构的 GitHub Copilot 官方运行时 `1.0.117`。适配器使用 NextJSON 通过第 4 版协议与官方运行时通信。Windows x64 下载 `github-copilot-1.0.117-win32-x64.tgz`。按发行校验值验证压缩包后，保留运行时及同目录依赖。Windows 选择 `copilot-runtime.exe`，Unix 选择 `copilot-runtime`。[官方运行时发行页](https://github.com/github/copilot-cli/releases/tag/v1.0.117) · [GitHub 的 Rust 运行时](https://github.blog/ai-and-ml/generative-ai/migrating-the-github-copilot-runtime-to-rust-using-copilot/)
3. 打开「供应商 → 连接 GitHub Copilot」，选择适配器与官方运行时。在账号窗口点击「连接」，在浏览器中确认要授权的 GitHub 身份。适配器要求使用官方运行时的安全凭据存储。登录成功后，在「模型」页复制完整 ID。[Copilot SDK 身份验证](https://docs.github.com/en/copilot/how-tos/copilot-sdk/auth/authenticate)

Windows x64 也可直接下载 Microsoft 官方 SDK `2.0.4` 平台压缩包，按包元数据中的 `dist.integrity` 验证，再用 `tar` 解压 `package/prebuilds/win32-x64/`。选择该目录下的 `copilot-runtime.exe` 并保留同目录的依赖库。[平台压缩包](https://registry.npmjs.org/@microsoft/copilot-sdk-win32-x64/-/copilot-sdk-win32-x64-2.0.4.tgz) · [包元数据](https://registry.npmjs.org/@microsoft%2fcopilot-sdk-win32-x64/2.0.4)

![Crabforge 0.1.4 Windows 实机的 Copilot 适配器和官方运行时选择窗口](screenshots/windows-0.1.4/copilot-setup-zh.png)

接入多个账号时，按上面的 JSON 为每个账号设置独立 ID，从「注册订阅插件」导入。CLI 也提供 `register`、`login`、`accounts` 和 `logout`。适配器会在浏览器中请求选择账号，并在本机配置中记录所选 GitHub 登录名。读取目录、额度或发起推理前会核对该身份。早期开发构建创建的配置需重新连接以绑定身份。目录和额度以账号与组织权限为准。普通文本可流式返回，客户端函数调用在网关校验后交给客户端执行。[Copilot 用量与计费](https://docs.github.com/en/copilot/how-tos/copilot-sdk/features/usage-and-billing)

Gemini CLI 发布的 ACP 运行时依赖 Node.js，当前原生插件入口没有 Gemini CLI 适配器。Google 已在 2026 年 6 月 18 日终止个人 Code Assist、Google AI Pro 和 Ultra 的 Gemini CLI 登录，并于 2026 年 10 月 9 日停止销售新的 Standard 和 Enterprise 席位。存量组织套餐按 Google 的计划退役。Gemini API 密钥可用「Gemini」预设，Antigravity 账号使用独立登录入口。[Gemini CLI ACP](https://geminicli.com/docs/cli/acp-mode/) · [个人套餐迁移](https://developers.google.com/gemini-code-assist/docs/deprecations/code-assist-individuals) · [组织套餐退役](https://docs.cloud.google.com/gemini/docs/codeassist/sunset)

### 可执行协议与额度路由

本机清单保存在 `CRABFORGE_HOME/subscription-plugins`，共享配置只引用插件 ID。每份清单可配置最多十六个账号。账号支持 `args`、`disabled` 和要转交的环境变量名 `env`，变量值由本机提供。Crabforge 在 `command` 后追加账号参数和操作名，并设置 `CRABFORGE_SUBSCRIPTION_ACCOUNT` 与 `CRABFORGE_SUBSCRIPTION_DIRECTORY`。

程序从 stdin 读入 JSON 直到 EOF。stdout 第一行是以 LF 结尾的状态头，例如 `{"version":1,"status":200}`。`login` 和 `logout` 成功后返回 `{}`。`inspect` 返回连接状态、模型及额度。`complete` 接收上游模型 ID 与 OpenAI Chat Completions 请求，按 `stream` 返回 JSON 或以 `data: [DONE]` 结尾的 SSE。

`reset_at` 为 Unix 秒。省略 `model` 表示账号级额度，`remaining_percent` 的 `0` 表示耗尽，缺失或 `null` 表示未知。每个账号按适用的未过期窗口中最低的余额参与路由。网关优先选择已知余额最高的账号，其次选择额度未知的账号，同分按清单顺序。「读取模型」和 `crabforge-cli provider refresh <供应商ID>` 可立即刷新目录。默认每 15 分钟刷新，部分失败时保留已知条目，完整刷新后下架所有启用账号均已移除的模型。运行中的网关每五秒检查已保存的变更。

设置 `reset_first: true` 可优先使用所选模型最早重置额度的可用账号。设置 `session_affinity: true` 后，同一客户端会话在同一供应商和模型上优先沿用上次使用的可用账号。桌面注册 Antigravity 插件时会开启两项设置。已有清单默认仍按剩余额度排序。

仅在尚未提交推理时，可给 `401`、`403`、`429` 或 `503` 标记 `retryable: true`，让网关切换账号。`retry_after` 指定秒数，单独返回时仅影响后续请求。`429` 按模型冷却，其他可冷却状态按账号处理。等待时间不超过 30 秒时，网关会向客户端发送 `Retry-After`。更长的冷却在网关内部执行，客户端可以继续尝试其他模型。账号整体额度可通过 `inspect` 报告。

只接收文本的适配器可启用 `text_prompt: true`。网关以文本传入历史与函数定义，对模型提出的工具调用做校验，再交给客户端执行。[Rust 适配器源码](../crates/copilot-adapter/src/)
