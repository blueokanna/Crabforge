# Subscriptions and clients

[简体中文](#订阅与客户端)

Crabforge can route requests through Codex or Antigravity account authorization, a signed-in browser profile, or an inference API with a plan key.

For GitHub Copilot setup, native C, Zig, assembly or Rust adapters, and the status of Gemini CLI access, see [Subscription plugins](subscription-plugins.md).

### Connect a ChatGPT subscription

1. Install the official Codex CLI on the desktop gateway’s `PATH`, or set `CRABFORGE_CODEX` to the executable path. The integration uses the App Server protocol in Codex `0.172.0`.
2. In **Providers**, select **Connect ChatGPT** and sign in on OpenAI’s website. To sign in from another device, select **Use device code**, enable device authorization in ChatGPT security settings if allowed, and enter the one-time code on OpenAI’s verification page. Crabforge detects completion and adds the `chatgpt-subscription` provider.
3. Copy a model ID from **Models**. The subscription route supports text and client-side function calls. Streamed clients receive completion events when Codex finishes the turn. **Sign out** clears the managed Codex login. The saved model configuration remains available for reconnection.

Codex uses a separate state directory under `CRABFORGE_HOME/codex-subscription` and manages its credentials there or in the OS credential store. Account access, device authorization and limits depend on the plan and workspace. [Codex authentication](https://developers.openai.com/codex/auth/)

The Codex route uses the model’s advertised reasoning levels. If the signed-in account advertises service tiers, `GET /v1/models` includes `service_tiers` on those model entries. Set `service_tier` to an advertised ID in a Chat Completions or Responses request to select it for that turn. Browser routes use the site’s generation settings. Both routes treat output length as a prompt instruction and support text input.

The ChatGPT provider’s **Subscription usage** button uses the official Codex App Server’s `account/rateLimits/read` to read quota windows, reset times and any numeric credit balance for the managed account.

### Connect Google Antigravity

Install `agy` 1.5.17 or later on `PATH`, or set `CRABFORGE_AGY` to its executable. In **Providers**, select **Sign in with Google** and complete the authorization started by `agy`. Crabforge reads the model options returned by the account through ACP and lists them under `antigravity-subscription`. **Read models** updates the running gateway. **Sign out** clears this profile’s Google login through ACP. [Antigravity ACP setup](antigravity.md#use-an-antigravity-account-as-an-upstream)

### Use a developer plan key

- For Kimi K3, choose **Kimi Code** or **Kimi Code (China)**. Open the subscription console from the provider editor, create a Kimi Code key, and read the model directory. If you enter a model ID manually, use an ID your plan includes, such as `k3` or `k3-256k`. The presets support native Responses, Chat Completions and Messages. Crabforge identifies itself in requests to Kimi Code. Use the subscription for personal interactive work. [Kimi Code models and plan requirements](https://www.kimi.com/code/docs/en/kimi-code/models) · [Kimi Code usage guidelines](https://www.kimi.com/code/docs/en/kimi-code/community-guidelines)
- For GLM Coding Plan, choose **Z.ai / Coding Plan** or **Zhipu GLM / Coding Plan** according to the key issuer. Create a personal or team plan key in the corresponding console and select a model for your plan, such as `glm-5.4` where available. Use the provider’s supported tools and scenarios. [Z.ai key management](https://docs.z.ai/devpack/notice/api-key-management) · [Supported tools](https://docs.z.ai/devpack/tool/others)

Kimi Code CLI’s own `/login` uses device authorization. Its standalone executable bundles Node.js, so Crabforge uses the official Kimi Code plan API for native upstream access. ZCode documents account sign-in within ZCode and plan keys for external API access. [Kimi Code login](https://www.kimi.com/code/docs/en/kimi-code-cli/reference/slash-commands.html#account-configuration) · [Kimi Code binary build](https://github.com/MoonshotAI/kimi-code/blob/main/apps/kimi-code/scripts/native/03-inject.mjs) · [ZCode model setup](https://zcode.z.ai/en/docs/configuration)

### Verify web sign-in

Open **Web sign-in** on the provider card, complete sign-in in its Chrome window, and select **Verify sign-in** in Crabforge. If you already closed Chrome, verification reopens the same profile. If Chrome reports a TLS error, open the site in your regular Chrome and check the network, proxy, system clock or trusted certificates as indicated. HTTP `429` means the site asked the client to wait. Retry after the limit clears.

Perplexity sign-in and model discovery have separate outcomes. If sign-in succeeds and the model menu cannot be read, use **Read models** on the provider card to retry discovery with the saved session. Crabforge closes the conversation tab after a failed or cancelled turn. The next request can start a fresh conversation with the history supplied by the client, without resubmitting the failed turn on its own.

For an agent session, copy the exact model ID from **Models**, then choose the client in **Quick client setup**. OpenCode and other Chat Completions clients use `/agent/<client>/v1`, Codex uses Responses, and Claude Code uses Messages. Each client executes its own function calls. Browser providers support text and client function tools, and the selected web model must follow the function-call instructions. The Codex launcher disables vendor-hosted search and namespaced tools when the selected route needs protocol translation.

| Product | Account access and Crabforge setup |
| --- | --- |
| Perplexity Pro | Add **Perplexity Web** and sign in from its provider card. **Read models** refreshes the account’s selectable models and updates the running gateway. Copy the qualified ID from **Models**. |
| ChatGPT | Use **Connect ChatGPT** for the official Codex subscription route. The separate **ChatGPT Web** provider uses the model selected in its Chrome profile. |
| OpenAI API | Select **OpenAI**, enter a Platform API key, and use **Load model catalog**. The catalog and billing use the API account attached to the key. [OpenAI models API](https://platform.openai.com/docs/api-reference/models/list) |
| Claude | Use a Claude Console API key with the Anthropic Messages endpoint at `https://api.anthropic.com`. Third-party Claude.ai login and personal subscription routing require Anthropic’s approval. [Anthropic authentication policy](https://code.claude.com/docs/en/legal-and-compliance) |
| ZCode | Z.ai sign-in applies GLM Coding Plan quota in ZCode. With a plan key, use **Zhipu GLM / Coding Plan** or **Z.ai / Coding Plan** as a Crabforge upstream. ZCode can also use Crabforge through **Model settings → Add provider → Create custom provider**. Choose **Chat Completions**, enter `http://127.0.0.1:3330/agent/zcode/v1`, paste the gateway key, and add the exact model ID. [ZCode model setup](https://zcode.z.ai/en/docs/configuration#custom-provider) |
| Codex | Choose **Sign in with ChatGPT** in Codex to use an eligible ChatGPT plan. To use a model served by Crabforge, run `crabforge-cli agent codex <model-id>`. [Codex sign-in](https://github.com/openai/codex#using-codex-with-your-chatgpt-plan) |
| Claude Code | Use `claude auth login` for subscription access in Claude Code. To use Crabforge’s Messages endpoint, run `crabforge-cli agent claude <model-id>`. [Claude Code authentication](https://code.claude.com/docs/en/authentication) |
| Antigravity | **Sign in with Google** adds an account-backed upstream. `crabforge-cli agent antigravity <model-id>` connects the CLI as a client using Gemini API key mode. [Antigravity setup](antigravity.md) |
| GitHub Copilot | **Connect GitHub Copilot** registers the native upstream adapter and opens account sign-in. To use Copilot CLI as a client instead, `crabforge-cli agent copilot <model-id>` configures its BYOK endpoint. [Native adapter](subscription-plugins.md#github-copilot) · [Copilot CLI](https://docs.github.com/en/copilot/concepts/copilot-surfaces/copilot-cli) |
| Kiro | Use `kiro-cli login` or Kiro’s ACP integration. Eligible paid plans can create a key for Kiro CLI headless runs. [Kiro authentication](https://kiro.dev/docs/getting-started/authentication/) · [ACP](https://kiro.dev/docs/acp/) |
| Grok | Use the **xAI** preset with an xAI inference API key and models available to that key. Grok Build has its own account experience. [xAI developer docs](https://docs.x.ai/) · [Grok Build](https://grok.com/build) |
| WorkBuddy | In **Settings → Models → Add Model**, choose **Custom** and enable **Custom Protocol** in advanced settings. Use `http://127.0.0.1:3330/agent/workbuddy/v1/chat/completions`, the exact model ID, and the gateway key. Enable tool calling for agent tasks. For a subscription upstream, enter the plan key in its matching Crabforge preset, such as GLM Coding Plan. [WorkBuddy model setup](https://cloud.tencent.com/document/product/1831/134445) |
| DeepSeek Harness | In **Settings → Models → Add a custom provider**, use `crabforge` as the provider ID, `http://127.0.0.1:3330/agent/dsh/v1` as the base URL, and `openai-completions` as the protocol. Enter the exact model ID and gateway key. |
| Cursor | `agent login` authenticates the Cursor CLI to a Cursor account. Its Cursor API key is for Cursor workflows. [Cursor CLI authentication](https://cursor.com/docs/cli/reference/authentication) |
| Huawei CodeArts | Use the CodeArts account workflow in CodeArts. For a Huawei Cloud ModelArts MaaS plan key, select **Huawei Cloud MaaS / Token Plan** in Crabforge. DevEco Code is a separate client supported by `crabforge-cli agent deveco <model-id>`. [CodeArts](https://codearts.huaweicloud.com/) · [ModelArts MaaS](https://www.huaweicloud.com/product/modelarts/studio.html) |
| MiniMax | Choose **MiniMax / M Plan** or **MiniMax (China) / M Plan** and enter the regional plan key. If discovery is unavailable, enter a model ID from the plan’s documentation. [Global M Plan](https://platform.minimax.io/docs/m-plan/other-tools) · [China M Plan](https://platform.minimax.cn/docs/m-plan/other-tools) |
| 豆包 (Doubao) | For Doubao models available through Volcengine Ark, choose **Volcengine Ark / Coding Plan**, **Agent Plan**, or **Pay as you go** according to the Ark key. The Doubao consumer account is a separate sign-in in the Doubao app. [Ark API setup](https://docs.volcengine.com/docs/ark/ai-tools-opencode?lang=zh) |
| OpenCode Zen free | Select free chat models within OpenCode. Use the **OpenCode Zen** or **OpenCode Go** preset with an eligible Console key for external API access. [OpenCode Console models](https://opencode.ai/docs/zen/) |
| TRAE | Sign in within TRAE for its account features. In **Settings → Models → Add Model**, choose **MiniMax-Global** or **MiniMax-CN** in the corresponding edition and enter the regional M Plan key. [Global setup](https://platform.minimax.io/docs/m-plan/other-tools#trae) · [China setup](https://platform.minimax.cn/docs/m-plan/other-tools#trae) |
| Qoder | Qoder CLI signs in with its own account. On the Individual plan, its `/model` **Custom** tab accepts plan keys for providers listed in the account’s BYOK wizard. [Qoder CLI sign-in](https://docs.qoder.com/cli/authentication) · [Custom models](https://docs.qoder.com/cli/custom-models) |
| Xiaomi MiMo | In Crabforge, select the **Xiaomi MiMo / Plan** preset matching the region of your Token Plan key. `crabforge-cli agent mimocode <model-id>` connects MiMo Code to a Crabforge model. [MiMo platform](https://platform.xiaomimimo.com/) |
| Zed | For Zed’s built-in agent, open **Settings → AI → LLM Providers** and add an OpenAI-compatible provider at `http://127.0.0.1:3330/agent/zed/v1`. Add the exact model ID and enter the Crabforge gateway key in the provider settings. Zed also provides its own ChatGPT subscription sign-in and can host external agents through ACP. [Gateway setup](https://zed.dev/docs/ai/use-api-access#openai-compatible) · [Subscription support](https://zed.dev/docs/ai/use-an-existing-subscription) |

The default gateway address is `127.0.0.1:3330`. Existing configurations use their saved port. Copy the `sk-forge-…` key from **Gateway** or run `crabforge-cli key`. An existing 32-byte `gateway.key` still authenticates clients configured with its original hexadecimal representation. Plan API access depends on the account and region tied to the plan key.

### Save a client configuration

Start the gateway on a fixed port and load its model catalog. In **Quick client setup**, select **Configure client**. From a terminal, run `crabforge-cli client-setup <opencode|codex|claude|dsh> [--file <path>] [--model <full-id>]`. OpenCode, Codex and Claude Code use `--model` to select a default. In DeepSeek Harness, use the model picker. Run the setup again after changing the gateway port or listed models. The written files contain credential references. Use the gateway key from the same Crabforge data directory.

| Client | Configuration and launch |
| --- | --- |
| OpenCode V2 | Writes `providers.crabforge` to the selected `opencode.json` or `opencode.jsonc`. Run `/reload`, connect Crabforge through `/connect`, and select `crabforge/<full-id>` in `/models`. The OpenCode server also accepts the key through `CRABFORGE_GATEWAY_KEY`. [Providers](https://opencode.ai/docs/providers) |
| Codex | Writes `crabforge.config.toml` and its model catalog directly under `CODEX_HOME` (default `~/.codex`). Export `CRABFORGE_GATEWAY_KEY` and run `codex -p crabforge`. For a different `<name>.config.toml` in that directory, use `codex -p <name>`. |
| Claude Code | Writes `crabforge.settings.json` with a `/model` picker that includes full IDs for local and non-Claude models. Export the gateway key as `ANTHROPIC_AUTH_TOKEN` and run `claude --settings <path>`. Mixed catalogs use translation-compatible thinking and effort defaults. [Model picker](https://code.claude.com/docs/en/settings-reference#modelpicker) |
| DeepSeek Harness | Writes the detected desktop `settings.yaml` or the active `cordis.patch.yml`. If several files are found, choose the active one. Reopen the client with the key available as `CRABFORGE_API_KEY` for desktop settings or `CRABFORGE_GATEWAY_KEY` for a Cordis patch. The desktop form can also discover models using the gateway URL and key. [Provider settings](https://deepseek-harness.github.io/deepseek-harness/guide/providers) |
| WorkBuddy | Use the manual connection steps in the table above. WorkBuddy 5.11.3 opens to sign-in in a fresh desktop profile. |

### 0.1.4 verification on Windows x64

The Release build was exercised with C, Zig, Rust and x64 assembly subscription fixtures, official authentication runtimes, and OpenCode V2 multi-turn sessions with native MCP tools. Qwen3 4B ran through both the gateway and the local agent. The local agent called a skill, cancelled a turn, and recalled the previous completed reply on retry. [Windows screenshots and setup](../README.md)

With a controlled browser launch, the official Copilot runtime opened its OAuth callback listener twice. Cancelling via the desktop bridge closed the listener and runtime on both attempts. The quota screenshot uses test accounts, and the Copilot screenshots show executable selection and the browser authorization prompt. End-to-end inference billed to a real subscription or plan remains unverified. [Copilot setup](subscription-plugins.md#github-copilot)

### 0.1.5 verification on Windows x64

- OpenCode `2.4.3`, Codex `0.172.0` and Claude Code `2.1.332` loaded the configurations written by Crabforge, distinguished models with identical short names by full ID, and streamed replies across a tool call and a follow-up turn. OpenCode’s `/reload`, `/connect` and `/models` sequence applied the new catalog in the same server and saved the gateway key. DeepSeek Harness Desktop discovered the gateway catalog through its manual form and loaded it from `settings.yaml` after automated setup. Its next request carried the result of an actual file read. Separately, llama.cpp served a local SmolLM2-135M GGUF through the gateway.
- Chrome tests verified profile and conversation isolation, recovery after cancellation, and `502` when a ChatGLM tab closed before output. Perplexity’s Chinese model menu returned eight selectable models in both visible and headless Chrome, and a full SSE response was read from `gpt-6.2-sol`.
- The official Codex App Server rejected usage reads when signed out. Protocol fixtures covered account isolation and quota parsing, including ChatGPT windows and credits. Authorized inference, billing and sign-out checks for Copilot, ChatGPT and Antigravity require signed-in accounts. Antigravity uses ACP for sign-in and model discovery. A supported quota interface still needs confirmation. WorkBuddy `5.11.3` reached Tencent sign-in in an isolated profile, so adding the model and running a gateway session remain account-dependent checks.
- The extracted Windows Release package started the desktop gateway on the saved port. It accepted the prefixed and original hexadecimal keys and returned `401` without a key. The Flutter Profile run sampled 907 frames at 144 Hz. Frame duration was 4.902 ms at P95, eight frames exceeded the 6.94 ms budget, and all five 600 ms idle periods produced zero frames.

### Gateway regression checks

Crabforge ranks available subscription plugin accounts by remaining quota percentage and applies model-specific cooldowns. Magpie’s default Smart policy prioritizes accounts whose allowance renews soonest. Magpie also documents account affinity for prompt caching, scheduled warm-up, discovery of existing vendor sign-ins, and per-account bills. Those account-management workflows are outside the regression checks below. The tests use HTTP and runtime fixtures, including the release CLI for cooldown, fallback and service tiers. [Magpie routing and account features](https://usemagpie.ai/docs/)

| Magpie report | Crabforge result |
| --- | --- |
| Long `Retry-After` delays fallback [#5371](https://github.com/yetone/magpie/issues/5371) | A plugin reset of 19,821 seconds keeps that model in cooldown locally. The gateway returns `429` without a `Retry-After` header. |
| A quota limit blocks other models on the same account [#7972](https://github.com/yetone/magpie/issues/7972) | After a plugin returns `429` for one model, the same account can still serve a different model. |
| `429` with no reset time spins through retries [#6318](https://github.com/yetone/magpie/issues/6318) | The gateway tries available candidates and returns `429` when none succeeds. The HTTP test covers direct routes and groups. |
| Slow oversized upload blocks other callers [#6495](https://github.com/yetone/magpie/issues/6495) | A 108,176,386-byte upload is refused at its headers with `413`. A separate 1 MiB request reaches model routing while an allowed upload is still open. |
| An unknown incomplete reason becomes `max_output_tokens` [#6902](https://github.com/yetone/magpie/issues/6902) | A translated JSON or SSE response with `upstream_truncated` before any output returns a `502` that includes the original reason. |
| A group route drops the upstream length limit [#6115](https://github.com/yetone/magpie/issues/6115) | A group fallback from Chat Completions to a Responses client delivers `response.incomplete` with `max_output_tokens` for `finish_reason: length`. |
| A keepalive closes a cut SSE frame [#7012](https://github.com/yetone/magpie/issues/7012) | A redacting gateway preserves the incomplete frame bytes even after the keepalive interval passes. The preceding complete event remains readable. |
| Account model catalog omits service tiers [#7493](https://github.com/yetone/magpie/issues/7493) | A Codex App Server fixture verified `priority` and `ultrafast` on the model advertising them. It also verified tier removal on refresh and single-turn forwarding on a reused thread. |

## 订阅与客户端

Crabforge 可通过 Codex 或 Antigravity 账号授权、已登录的浏览器配置，或使用套餐密钥的推理 API 转发请求。

GitHub Copilot 接入、Gemini CLI 支持状态，以及 C、Zig、汇编或 Rust 原生适配器配置，见[订阅插件](subscription-plugins.md#订阅插件)。

### 连接 ChatGPT 订阅

1. 将官方 Codex CLI 加入桌面网关的 `PATH`，或用 `CRABFORGE_CODEX` 指定可执行文件。集成使用 Codex `0.172.0` 的 App Server 协议。
2. 在「供应商」中点击「连接 ChatGPT」，在 OpenAI 官网登录。若要在另一台设备授权，可选择「使用设备码」，在 ChatGPT 安全设置中启用组织允许的设备授权，再到 OpenAI 验证页输入一次性设备码。Crabforge 会检测授权结果并添加 `chatgpt-subscription` 供应商。
3. 在「模型」页复制模型 ID。订阅路由支持文本和由客户端执行的函数调用。流式客户端会在 Codex 完成该轮时收到完成事件。「退出登录」会清除该 Codex 登录，已保存的模型配置可在重新连接后继续使用。

Codex 使用 `CRABFORGE_HOME/codex-subscription` 下的独立状态目录，并自行在该目录或系统凭据存储中管理凭据。账号权限、设备授权和额度取决于订阅与工作区。[Codex 身份验证](https://developers.openai.com/codex/auth/)

Codex 路由使用模型目录公布的推理级别。如果登录账号公布了服务档位，`GET /v1/models` 会在对应模型条目中返回 `service_tiers`。在 Chat Completions 或 Responses 请求中将 `service_tier` 设为其中一个 ID，即可为该轮选择档位。网页路由使用网站的生成设置。两类路由都接收文本输入，并以提示词约束输出长度。

ChatGPT 供应商的「订阅用量」按钮通过官方 Codex App Server 的 `account/rateLimits/read` 读取托管账号的额度窗口、重置时间和可用的数值积分余额。

### 连接 Google Antigravity

将 `agy` 1.5.17 或更新版本加入 `PATH`，或用 `CRABFORGE_AGY` 指定其可执行文件。在「供应商」中点击「使用 Google 登录」，完成 `agy` 发起的授权。Crabforge 通过 ACP 读取账号返回的模型选项，并添加 `antigravity-subscription`。「读取模型」会更新运行中的网关，「退出登录」会通过 ACP 清除该配置中的 Google 登录。[Antigravity ACP 配置](antigravity.md#用-antigravity-账号作为上游)

### 使用开发者套餐密钥

- 使用 Kimi K3 时，选择「Kimi Code」或「Kimi Code (China)」。在供应商编辑器中打开订阅控制台，创建 Kimi Code 密钥并读取模型目录。手动填写时，使用套餐支持的模型 ID，例如 `k3` 或 `k3-256k`。预设支持原生 Responses、Chat Completions 和 Messages。Crabforge 向 Kimi Code 发送请求时使用自己的客户端标识。请将订阅用于个人交互式开发。[Kimi Code 模型与套餐要求](https://www.kimi.com/code/docs/kimi-code/models) · [Kimi Code 使用规范](https://www.kimi.com/code/docs/kimi-code/community-guidelines)
- 使用 GLM Coding Plan 时，根据密钥签发方选择「Z.ai / Coding Plan」或「Zhipu GLM / Coding Plan」。在对应控制台创建个人或团队套餐密钥，并选择套餐可用的模型，例如 `glm-5.4`。请在供应商支持的工具和场景中使用。[Z.ai 密钥管理](https://docs.z.ai/devpack/notice/api-key-management) · [支持工具](https://docs.z.ai/devpack/tool/others)

Kimi Code CLI 自身的 `/login` 使用设备授权。其独立可执行文件内嵌 Node.js，因此 Crabforge 通过官方套餐 API 接入 Kimi Code。ZCode 官方文档提供应用内账号登录和供外部调用的套餐密钥配置。[Kimi Code 登录](https://www.kimi.com/code/docs/kimi-code-cli/reference/slash-commands.html) · [Kimi Code 二进制构建](https://github.com/MoonshotAI/kimi-code/blob/main/apps/kimi-code/scripts/native/03-inject.mjs) · [ZCode 模型配置](https://zcode.z.ai/cn/docs/configuration)

### 验证网页登录

在供应商卡片点击「网页登录」，在 Chrome 窗口完成登录，再回到 Crabforge 点击「验证登录」。如果已经关闭 Chrome 窗口，验证时会用同一配置重新打开。遇到 TLS 错误时，可用平时使用的 Chrome 打开同一站点，按提示检查网络、代理、系统时钟或受信任证书。收到 HTTP `429` 时，等站点限流解除后再试。

Perplexity 单独报告登录验证和模型读取的结果。登录成功但模型菜单读取失败时，可从供应商卡片点击「读取模型」，用现有登录会话重试。请求失败或取消后，Crabforge 会关闭对应的对话标签页。下一次请求可用客户端提供的历史重建对话，失败的请求由客户端决定是否重试。

运行智能体时，在「模型」页复制完整 ID，再到「快速客户端设置」选择客户端。OpenCode 等 Chat Completions 客户端使用 `/agent/<客户端>/v1`，Codex 使用 Responses，Claude Code 使用 Messages。工具由客户端执行。网页供应商支持文本和客户端函数工具，所选网页模型需要遵循工具调用指令。所选路由需要协议转换时，Codex 启动器会关闭供应商托管的搜索与命名空间工具。

| 产品 | 账号接入与 Crabforge 配置 |
| --- | --- |
| Perplexity Pro | 添加「Perplexity 网页版」，通过供应商卡片登录。「读取模型」会刷新账号可选的模型并更新正在运行的网关。在「模型」页复制带供应商前缀的 ID。 |
| ChatGPT | 「连接 ChatGPT」接入官方 Codex 订阅路由。「ChatGPT 网页版」使用其 Chrome 配置中选中的模型。 |
| OpenAI API | 选择「OpenAI」，填入 Platform API 密钥并点击「读取模型目录」。目录与计费取决于密钥所属的 API 账号。[OpenAI 模型 API](https://platform.openai.com/docs/api-reference/models/list) |
| Claude | 用 Claude Console API 密钥连接 `https://api.anthropic.com` 的 Anthropic Messages 接口。第三方 Claude.ai 登录及个人订阅转发需要 Anthropic 许可。[Anthropic 授权政策](https://code.claude.com/docs/en/legal-and-compliance) |
| ZCode | 在 ZCode 中用 Z.ai 账号登录即可使用 GLM Coding Plan 额度。将套餐密钥填入 Crabforge 的「Zhipu GLM / Coding Plan」或「Z.ai / Coding Plan」预设即可接入。ZCode 也可连接 Crabforge。在「模型设置 → 添加供应商 → 创建自定义供应商」中选择 Chat Completions，填写 `http://127.0.0.1:3330/agent/zcode/v1`、网关密钥和完整模型 ID。[ZCode 模型配置](https://zcode.z.ai/cn/docs/configuration#custom-provider) |
| Codex | 在 Codex 中选择「使用 ChatGPT 登录」可使用符合条件的 ChatGPT 套餐。要使用 Crabforge 提供的模型，运行 `crabforge-cli agent codex <模型ID>`。[Codex 登录](https://github.com/openai/codex#using-codex-with-your-chatgpt-plan) |
| Claude Code | 在 Claude Code 中用 `claude auth login` 登录订阅账号。运行 `crabforge-cli agent claude <模型ID>` 可连接 Crabforge 的 Messages 接口。[Claude Code 登录](https://code.claude.com/docs/en/authentication) |
| Antigravity | 「使用 Google 登录」可添加账号上游。`crabforge-cli agent antigravity <模型ID>` 可让 CLI 以客户端身份通过 Gemini API 密钥模式连接 Crabforge。[Antigravity 配置](antigravity.md#简体中文) |
| GitHub Copilot | 「连接 GitHub Copilot」可注册原生适配器并打开账号登录。若将 Copilot CLI 作为客户端，运行 `crabforge-cli agent copilot <模型ID>` 配置其 BYOK 入口。[原生适配器](subscription-plugins.md#订阅插件) · [Copilot CLI](https://docs.github.com/en/copilot/concepts/copilot-surfaces/copilot-cli) |
| Kiro | 使用 `kiro-cli login` 或 Kiro 的 ACP 集成。符合条件的付费套餐可以创建密钥，用于 Kiro CLI 的非交互运行。[Kiro 登录](https://kiro.dev/docs/getting-started/authentication/) · [ACP](https://kiro.dev/docs/acp/) |
| Grok | 在「xAI」预设中使用 xAI 推理 API 密钥及该密钥可用的模型。Grok Build 有自己的账号使用方式。[xAI 开发者文档](https://docs.x.ai/) · [Grok Build](https://grok.com/build) |
| WorkBuddy | 在「设置 → 模型 → 添加模型」中选择「自定义」，并在高级设置中开启「自定义协议」。填写 `http://127.0.0.1:3330/agent/workbuddy/v1/chat/completions`、完整模型 ID 和网关密钥。运行智能体任务时开启工具调用。上游套餐密钥填入 Crabforge 的对应预设，例如 GLM Coding Plan。[WorkBuddy 模型配置](https://cloud.tencent.com/document/product/1831/134445) |
| DeepSeek Harness | 在「设置 → 模型 → 添加自定义供应商」中填入供应商 ID `crabforge`、基础地址 `http://127.0.0.1:3330/agent/dsh/v1` 与协议 `openai-completions`，再输入完整模型 ID 和网关密钥。 |
| Cursor | 用 `agent login` 登录 Cursor CLI。Cursor API 密钥用于 Cursor 工作流。[Cursor CLI 登录](https://cursor.com/docs/cli/reference/authentication) |
| 华为云 CodeArts | 在 CodeArts 内使用其账号功能。华为云 ModelArts MaaS 套餐密钥可填入 Crabforge 的「Huawei Cloud MaaS / Token Plan」预设。DevEco Code 是另一款客户端，可通过 `crabforge-cli agent deveco <模型ID>` 连接。[CodeArts](https://codearts.huaweicloud.com/) · [ModelArts MaaS](https://www.huaweicloud.com/product/modelarts/studio.html) |
| MiniMax | 选择「MiniMax / M Plan」或「MiniMax (China) / M Plan」，填入对应地区的套餐密钥。无法读取模型目录时，可按套餐文档手动填写模型 ID。[海外 M Plan](https://platform.minimax.io/docs/m-plan/other-tools) · [国内 M Plan](https://platform.minimax.cn/docs/m-plan/other-tools) |
| 豆包 | 对于火山方舟提供的豆包模型，根据方舟密钥选择「Volcengine Ark / Coding Plan」「Agent Plan」或「Pay as you go」。豆包个人账号在豆包应用中单独登录。[火山方舟 API 配置](https://docs.volcengine.com/docs/ark/ai-tools-opencode?lang=zh) |
| OpenCode Zen 免费模型 | 在 OpenCode 中选择免费的对话模型。通过 API 接入其他客户端时，使用符合条件的 Console 密钥与「OpenCode Zen」或「OpenCode Go」预设。[OpenCode Console 模型](https://opencode.ai/docs/zen/) |
| TRAE | 在 TRAE 内登录使用账号功能。在「设置 → 模型 → 添加模型」中，按客户端版本选择 MiniMax-Global 或 MiniMax-CN，填写对应地区的 M Plan 密钥。[海外版配置](https://platform.minimax.io/docs/m-plan/other-tools#trae) · [国内版配置](https://platform.minimax.cn/docs/m-plan/other-tools#trae) |
| Qoder | Qoder CLI 使用自己的账号登录。个人套餐用户可在 `/model` 的「Custom」选项卡中为 BYOK 向导所列出的供应商配置套餐密钥。[Qoder CLI 登录](https://docs.qoder.com/cli/authentication) · [自定义模型](https://docs.qoder.com/cli/custom-models) |
| 小米 MiMo | 在 Crabforge 中选择与 Token Plan 密钥地区相符的「Xiaomi MiMo / Plan」预设。用 `crabforge-cli agent mimocode <模型ID>` 将 MiMo Code 接入 Crabforge 模型。[MiMo 开放平台](https://platform.xiaomimimo.com/) |
| Zed | 若使用 Zed 的内置智能体，在「Settings → AI → LLM Providers」中添加 OpenAI 兼容供应商，地址为 `http://127.0.0.1:3330/agent/zed/v1`，填入完整模型 ID，并在供应商设置中填写 Crabforge 网关密钥。Zed 也有自己的 ChatGPT 订阅登录功能，并可通过 ACP 接入外部智能体。[网关配置](https://zed.dev/docs/ai/use-api-access#openai-compatible) · [订阅支持](https://zed.dev/docs/ai/use-an-existing-subscription) |

网关默认监听 `127.0.0.1:3330`，已有配置使用保存的端口。在「网关」页复制 `sk-forge-…` 密钥，也可运行 `crabforge-cli key` 获取。如果已有 32 字节的 `gateway.key`，配置过原十六进制密钥的客户端可以继续使用。套餐 API 权限取决于套餐密钥所属的账号和地区。

### 保存客户端配置

用固定端口启动网关并加载模型目录。在「快速客户端设置」中点击「配置客户端」，或运行 `crabforge-cli client-setup <opencode|codex|claude|dsh> [--file <路径>] [--model <完整ID>]`。OpenCode、Codex 和 Claude Code 可用 `--model` 设置默认模型。DeepSeek Harness 在客户端内选择模型。网关端口或列出的模型变化后，重新执行配置。写入的文件仅包含凭据引用，请使用同一 Crabforge 数据目录的网关密钥。

| 客户端 | 配置及启动方式 |
| --- | --- |
| OpenCode V2 | 将 `providers.crabforge` 写入所选的 `opencode.json` 或 `opencode.jsonc`。执行 `/reload`，通过 `/connect` 连接 Crabforge，再在 `/models` 中选择 `crabforge/<完整ID>`。也可通过 OpenCode 服务进程的 `CRABFORGE_GATEWAY_KEY` 提供密钥。[供应商配置](https://opencode.ai/docs/providers) |
| Codex | 将 `crabforge.config.toml` 和模型目录写入 `CODEX_HOME` 根目录，默认是 `~/.codex`。设置 `CRABFORGE_GATEWAY_KEY` 后运行 `codex -p crabforge`。若选用该目录下的 `<名称>.config.toml`，用 `codex -p <名称>` 加载。 |
| Claude Code | 写入 `crabforge.settings.json`，在 `/model` 中提供本地模型和非 Claude 模型的完整 ID。将网关密钥设为 `ANTHROPIC_AUTH_TOKEN`，运行 `claude --settings <路径>`。混合目录使用兼容协议转换的默认思考和推理设置。[模型选择器](https://code.claude.com/docs/en/settings-reference#modelpicker) |
| DeepSeek Harness | 写入检测到的桌面 `settings.yaml` 或活动的 `cordis.patch.yml`。发现多个配置时，选择当前使用的文件。桌面设置通过 `CRABFORGE_API_KEY` 读取密钥，Cordis 补丁通过 `CRABFORGE_GATEWAY_KEY` 读取密钥。设置变量后重新打开客户端。也可在桌面表单输入网关地址和密钥后发现模型。[供应商配置](https://deepseek-harness.github.io/deepseek-harness/guide/providers) |
| WorkBuddy | 按上表手动填写。WorkBuddy 5.11.3 在新建桌面配置中首先进入登录页。 |

### 0.1.4 Windows x64 实机验证

Release 构建已验证 C、Zig、Rust 和 x64 汇编订阅夹具、官方授权运行时，以及 OpenCode V2 使用原生 MCP 的多轮会话。真实 Qwen3 4B 已通过网关和本地智能体运行。本地智能体调用了技能，并在取消一轮后继续使用上一轮已完成的对话。[Windows 实机截图与配置](../README.zh-CN.md)

在受控的浏览器启动测试中，Copilot 官方运行时两次启动 OAuth 回环监听。通过桌面桥接取消后，两次均回收了监听和运行时进程。额度截图使用测试账号，Copilot 截图展示了可执行文件选择和等待浏览器授权的界面。使用真实订阅或套餐计费的端到端推理仍待验证。[Copilot 配置](subscription-plugins.md#订阅插件)

### 0.1.5 Windows x64 实机验证

- OpenCode `2.4.3`、Codex `0.172.0` 和 Claude Code `2.1.332` 已加载 Crabforge 写入的配置，通过完整 ID 区分简称相同的模型，并完成流式回复、工具调用、结果回传和续轮。OpenCode 的 `/reload`、`/connect`、`/models` 操作已在同一运行中的服务里加载新目录并保存网关密钥。DeepSeek Harness Desktop 的手动表单可发现网关目录，自动配置后重开客户端可从 `settings.yaml` 加载目录，后续请求也回传了实际的文件读取结果。另用 llama.cpp 验证了本地 SmolLM2-135M GGUF 通过网关生成文本。
- Chrome 测试覆盖配置与对话隔离、取消后恢复，以及 ChatGLM 在首个输出前关闭标签页时返回 `502`。Perplexity 中文菜单在有窗口和无头模式中均发现 8 个可选模型，并从 `gpt-6.2-sol` 收到完整 SSE 响应。
- 官方 Codex App Server 在未登录时拒绝读取用量。账号隔离与额度解析通过协议夹具验证，覆盖 ChatGPT 的额度窗口和积分余额。Copilot、ChatGPT 和 Antigravity 的真实授权推理、计费与退出登录仍需登录账号。Antigravity 通过 ACP 登录和发现模型，受支持的额度接口仍待确认。WorkBuddy `5.11.3` 的隔离实例已到达腾讯登录页，添加模型与通过网关运行会话仍需登录验证。
- Windows Release 解压包成功在已保存端口启动桌面网关，接受带前缀和旧十六进制密钥，无密钥时返回 `401`。Flutter Profile 在 144 Hz 下采集了 907 帧，整帧耗时 P95 为 4.902 ms，8 帧超过 6.94 ms 帧预算，5 次各 600 ms 的静止期均为 0 帧。

### 网关回归验证

Crabforge 按剩余额度百分比为可用订阅插件账号排序，并按模型记录冷却。Magpie 默认的 Smart 策略优先选择额度最早重置的账号。Magpie 还支持为提示缓存维持会话账号、定时预热、发现现有登录和按账号查看账单。这些账号管理流程未纳入下表。下表使用 HTTP 与运行时夹具，其中冷却、回退和服务档位还通过 Release CLI 验证。[Magpie 路由和账号功能](https://usemagpie.ai/docs/)

| Magpie 问题 | Crabforge 验证结果 |
| --- | --- |
| 长 `Retry-After` 延迟回退 [#5371](https://github.com/yetone/magpie/issues/5371) | 插件报告 19,821 秒重置时间时，对应模型在网关内部冷却，客户端收到的 `429` 省略 `Retry-After`。 |
| 同一账号的其他模型被一并暂停 [#7972](https://github.com/yetone/magpie/issues/7972) | 插件的一个模型返回 `429` 后，同一账号仍可为另一个模型提供推理。 |
| 没有重置时间的 `429` 反复重试 [#6318](https://github.com/yetone/magpie/issues/6318) | 网关尝试可用候选，均失败时返回 `429`。HTTP 测试覆盖直连路由和路由组。 |
| 超大慢上传阻塞其他调用 [#6495](https://github.com/yetone/magpie/issues/6495) | 108,176,386 字节的上传在请求头阶段返回 `413`。另一笔允许的上传悬挂时，独立的 1 MiB 请求仍能进入模型路由。 |
| 未知终止原因被改写为 `max_output_tokens` [#6902](https://github.com/yetone/magpie/issues/6902) | 转换上游 JSON 或 SSE 时，若首次输出前取得 `upstream_truncated`，网关返回保留该原因的 `502`。 |
| 路由组丢失上游长度终止 [#6115](https://github.com/yetone/magpie/issues/6115) | 路由组回退到 Chat Completions 上游后，Responses 客户端收到 `response.incomplete`，其原因为与 `finish_reason: length` 对应的 `max_output_tokens`。 |
| 保活注释封闭了截断的 SSE 事件 [#7012](https://github.com/yetone/magpie/issues/7012) | 开启脱敏的网关在经过保活间隔后仍保留截断帧的原字节，前一个完整事件可正常读取。 |
| 账号模型目录丢失服务档位 [#7493](https://github.com/yetone/magpie/issues/7493) | Codex App Server 夹具验证了 `priority` 和 `ultrafast` 的目录显示、刷新时移除，以及复用同一会话时仅影响指定轮次。 |
