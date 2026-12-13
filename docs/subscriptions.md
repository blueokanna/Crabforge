# Subscriptions and clients

[简体中文](#订阅与客户端)

Crabforge supports Codex authorization, signed-in browser profiles and inference APIs with plan keys. The local owner retains exclusive access to ChatGPT subscription and ChatGPT browser routes. Named keys, including temporary keys, cannot use either route through a model grant, alias or nested group.

For GitHub Copilot setup, native C, Zig, assembly or Rust adapters, and the status of Gemini CLI access, see [Subscription plugins](subscription-plugins.md).

### Connect a ChatGPT subscription

1. Install the official Codex CLI on the desktop gateway’s `PATH`, or set `CRABFORGE_CODEX` to the executable path. The App Server integration has been tested with Codex `0.177.4`.
2. In **Providers**, select **Connect ChatGPT** and sign in on OpenAI’s website. To sign in from another device, select **Use device code**, enable device authorization in ChatGPT security settings if allowed, and enter the one-time code on OpenAI’s verification page. Crabforge detects completion and adds the `chatgpt-subscription` provider.
3. Copy a model ID from **Models**. The subscription route forwards each Codex final-answer delta as SSE as soon as it arrives. Client-side function calls are emitted once their arguments can be validated. **Sign out** clears the managed Codex login. The saved model configuration remains available for reconnection.

Codex uses a separate state directory under `CRABFORGE_HOME/codex-subscription` and manages its credentials there or in the OS credential store. Account access, device authorization and limits depend on the plan and workspace. [Codex authentication](https://developers.openai.com/codex/auth/)

On Windows, the gateway passes the manual system HTTPS proxy to Codex when no HTTPS or all-protocol proxy is set in the environment. Output can differ in size from one SSE event to the next because Codex chooses the boundaries. For older models that omit the message phase, the gateway uses the completed assistant message from the turn.

The Codex route uses the model’s advertised reasoning levels. If the signed-in account advertises service tiers, `GET /v1/models` includes `service_tiers` on those model entries. Set `service_tier` to an advertised ID in a Chat Completions or Responses request to select it for that turn. Browser routes use the site’s generation settings. Both routes treat output length as a prompt instruction and support text input.

The ChatGPT provider’s **Subscription usage** button uses the official Codex App Server’s `account/rateLimits/read` to read quota windows, reset times and any numeric credit balance for the managed account.

Hosted search defaults to off. Declare a Chat `web_search_options` object, a Responses `web_search` or `web_search_preview` tool, a Messages web search tool or Gemini `googleSearch` to enable search for that conversation. In Responses, `{"type":"web_search","external_web_access":false}` requests cached search. The App Server receives only the supported search options. A change to the mode, domain list, context size or approximate location starts a separate thread. [Search settings and limits](gateway-behavior.md#web-search-in-translated-conversations)

Peer tunnels can use shared models, including shared members of mixed groups. A peer presenting the owner key still cannot list or invoke personal ChatGPT routes.

For streaming requests, Crabforge forwards Codex output when the App Server identifies it as the final answer. Thread cleanup does not wait for acknowledgment. A request queued behind another turn can wait up to two seconds. After that, the gateway can try a configured fallback or return `503`. Use the model’s advertised reasoning levels and service tiers to control latency and quota use. Generation time depends on the upstream account, network and workload.

### Connect Google Antigravity

Run `crabforge-cli agent agy` for the official Google account flow. Omit the model ID even if the gateway is running. To check usage, run `crabforge-cli agent agy -- usage --json`. Legacy isolated profiles support inspection and sign-out. Personal Antigravity entitlements are excluded from gateway inference. [Antigravity account setup](antigravity.md#use-a-google-account-in-the-official-cli)

### Use a developer plan key

- For Kimi K3, choose **Kimi Code** or **Kimi Code (China)**. Open the subscription console from the provider editor, create a Kimi Code key, and read the model directory. If you enter a model ID manually, use an ID your plan includes, such as `k3` or `k3-256k`. The presets support native Responses, Chat Completions and Messages. Crabforge identifies itself in requests to Kimi Code. Use the subscription for personal interactive work. [Kimi Code models and plan requirements](https://www.kimi.com/code/docs/en/kimi-code/models) · [Kimi Code usage guidelines](https://www.kimi.com/code/docs/en/kimi-code/community-guidelines)
- For GLM Coding Plan, choose **Z.ai / Coding Plan** or **Zhipu GLM / Coding Plan** according to the key issuer. Create a personal or team plan key in the corresponding console and select a model for your plan, such as `glm-5.4` where available. Use the provider’s supported tools and scenarios. [Z.ai key management](https://docs.z.ai/devpack/notice/api-key-management) · [Supported tools](https://docs.z.ai/devpack/tool/others)

Kimi Code CLI’s own `/login` uses device authorization. Its standalone executable bundles Node.js, so Crabforge uses the official Kimi Code plan API for native upstream access. ZCode documents account sign-in within ZCode and plan keys for external API access. [Kimi Code login](https://www.kimi.com/code/docs/en/kimi-code-cli/reference/slash-commands.html#account-configuration) · [Kimi Code binary build](https://github.com/MoonshotAI/kimi-code/blob/main/apps/kimi-code/scripts/native/03-inject.mjs) · [ZCode model setup](https://zcode.z.ai/en/docs/configuration)

### Verify web sign-in

Use browser routing only when the provider permits it for the account and intended use. OpenAI’s individual terms expressly prohibit automatic extraction of data or output. Perplexity, DeepSeek and ChatGLM also publish restrictions on automated access or extraction. Use the official integration for routine agent traffic when browser access lacks authorization. [OpenAI Terms of Use](https://openai.com/policies/row-terms-of-use/) · [Perplexity Terms of Service](https://www.perplexity.ai/hub/legal/terms-of-service) · [DeepSeek Terms of Use](https://cdn.deepseek.com/policies/en-US/deepseek-terms-of-use.html?locale=en_US) · [ChatGLM terms](https://chatglm.cn/legal/agreement)

Open **Web sign-in** on the provider card, complete sign-in in its Chrome window, and select **Verify sign-in** in Crabforge. Older browser profiles without a successful verification need this step once. Starting sign-in or switching accounts revokes the previous verification. Crabforge reads the saved status locally when you open the provider list.

For Doubao, desktop sign-in keeps the verified Chrome tab open in the background for requests from clients and the local Harness. Windows hides the dedicated Chrome window and other desktops minimize it. Open Web sign-in or Switch account when you need to use the browser again. Closing the browser session may require another sign-in. A new client conversation starts from the chat entry page with the history supplied by that client.

Account restrictions, verification pages and rate limits pause automated access across restarts. Resolve the issue in the provider window, then verify sign-in after the site restores access. After a detected `429`, verification waits for at least a 60-second local cooldown. The pause stays in place until verification succeeds. The site may require a longer wait. An active turn or sign-in can also return `429` with a busy message.

Perplexity sign-in and model discovery have separate outcomes. If sign-in succeeds and the model menu cannot be read, use **Read models** on the provider card to retry discovery with the saved session. Before pressing Send, Crabforge records that the turn is in flight. It clears the record after a confirmed reply. If a cancellation, restart or connection failure leaves the outcome unknown, the profile reports `submission_unconfirmed` and new requests return `409`. Review the previous turn in the provider window and verify sign-in before using the profile again.

Browser profiles use Chrome’s system proxy settings by default. Set `CRABFORGE_WEB_PROXY` in the gateway environment to use a single HTTP, HTTPS, SOCKS4 or SOCKS5 proxy URL without credentials. The setting applies to sign-in, model discovery and chat after restarting Crabforge. Chrome continues to validate the site’s TLS certificate. In an ordered route group, web sign-in, browser connection and other failures before submission can use a configured backup. A failure during or after sending the prompt ends the current request.

Crabforge checks the page, conversation and composer before entering and submitting a prompt. A full navigation during a reply or a change to a conversation URL already bound to an active reply ends the turn and closes its tab. After successful recovery, a request can rebuild the conversation from the history supplied by the client.

Each site uses its own Chrome profile directory. Only one Crabforge process can open a particular profile. For recovery, use the provider card in the running desktop gateway, or stop a standalone gateway using the profile before running `crabforge-cli web <site> --login` with the same data directory. Linked profile directories and Windows junctions are rejected. On Unix, only the account running the gateway can access the managed profile directories. On Windows, keep the data directory under your personal user profile so it inherits your account’s access controls.

For an agent session, copy the exact model ID from **Models**, then choose the client in **Quick client setup**. OpenCode and other Chat Completions clients use `/agent/<client>/v1`, Codex uses Responses, and Claude Code uses Messages. Each client executes its own function calls. Browser providers support text and client function tools, and the selected web model must follow the function-call instructions. The Codex launcher defaults to disabled search on translated routes. Use `--web-run live` to enable [Codex web.run](gateway-behavior.md#codex-webrun).

On desktop, **Providers → Browser proxy** lists the supported sites. After verifying sign-in, copy the browser proxy base URL and key from **Gateway**. Use `GET /v1/web/models` for qualified IDs and persisted sign-in status. The default browser base URL is `http://127.0.0.1:3330/v1/web`. The namespace provides `POST /v1/web/chat/completions`, `/v1/web/responses` and `/v1/web/messages`. Authenticate with the Crabforge gateway key. Requests accept qualified browser models and preserve browser-specific errors. To configure the default provider from a terminal, run `crabforge-cli web deepseek --register`, then `crabforge-cli web deepseek --login` and confirm sign-in. The same commands accept `chatglm`, `perplexity` or `chatgpt`.

For Doubao, Qwen and Tencent Yuanbao, add the corresponding website in **Browser proxy** or use `web <site> --register` followed by `web <site> --login` with `doubao`, `qwen` or `yuanbao`. The default qualified IDs are `doubao-web/doubao-web`, `qwen-web/qwen-web` and `yuanbao-web/yuanbao-web`. These adapters use the text chat and model selected by the website. Provider availability and automation permissions depend on the account and the provider’s rules. [Doubao terms](https://www.doubao.com/legal/terms) · [Qwen terms, §7.1.2](https://terms.alicdn.com/legal-agreement/terms/c_end_product_protocol/20231011201348415/20231011201348415.html) · [Tencent Yuanbao terms](https://rule.tencent.com/rule/202403110001)

| Product | Account access and Crabforge setup |
| --- | --- |
| Perplexity Pro | Add **Perplexity Web** and sign in from its provider card. **Read models** refreshes the account’s selectable models and updates the running gateway. Copy the qualified ID from **Models**. |
| ChatGPT | Use **Connect ChatGPT** for the official Codex subscription route. The separate **ChatGPT Web** provider uses the model selected in its Chrome profile. |
| OpenAI API | Select **OpenAI**, enter a Platform API key, and use **Load model catalog**. The catalog and billing use the API account attached to the key. [OpenAI models API](https://platform.openai.com/docs/api-reference/models/list) |
| Claude | Use a Claude Console API key with the Anthropic Messages endpoint at `https://api.anthropic.com`. Third-party Claude.ai login and personal subscription routing require Anthropic’s approval. [Anthropic authentication policy](https://code.claude.com/docs/en/legal-and-compliance) |
| ZCode | Z.ai sign-in applies GLM Coding Plan quota in ZCode. With a plan key, use **Zhipu GLM / Coding Plan** or **Z.ai / Coding Plan** as a Crabforge upstream. ZCode can also use Crabforge through **Model settings → Add provider → Create custom provider**. Choose **Chat Completions**, enter `http://127.0.0.1:3330/agent/zcode/v1`, paste the gateway key, and add the exact model ID. [ZCode model setup](https://zcode.z.ai/en/docs/configuration#custom-provider) |
| Codex | Choose **Sign in with ChatGPT** in Codex to use an eligible ChatGPT plan. To use a model served by Crabforge, run `crabforge-cli agent codex <model-id>`. [Codex sign-in](https://github.com/openai/codex#using-codex-with-your-chatgpt-plan) |
| Claude Code | Use `claude auth login` for subscription access in Claude Code. To use Crabforge’s Messages endpoint, run `crabforge-cli agent claude <model-id>`. [Claude Code authentication](https://code.claude.com/docs/en/authentication) |
| Antigravity | `crabforge-cli agent agy <model-id>` connects the CLI to a gateway model using Gemini API key mode. [Antigravity setup](antigravity.md) |
| GitHub Copilot | **Connect GitHub Copilot** registers the native upstream adapter and opens account sign-in. To use Copilot CLI as a client instead, `crabforge-cli agent copilot <model-id>` configures its BYOK endpoint. [Native adapter](subscription-plugins.md#github-copilot) · [Copilot CLI](https://docs.github.com/en/copilot/concepts/copilot-surfaces/copilot-cli) |
| Kiro | Use `kiro-cli login` or Kiro’s ACP integration. Eligible paid plans can create a key for Kiro CLI headless runs. [Kiro authentication](https://kiro.dev/docs/getting-started/authentication/) · [ACP](https://kiro.dev/docs/acp/) |
| Grok | Use the **xAI** preset with an xAI inference API key and models available to that key. Grok Build has its own account experience. [xAI developer docs](https://docs.x.ai/) · [Grok Build](https://grok.com/build) |
| WorkBuddy | In **Settings → Models → Add Model**, choose **Custom** and enable **Custom Protocol** in advanced settings. Use `http://127.0.0.1:3330/agent/workbuddy/v1/chat/completions`, the exact model ID, and the gateway key. Enable tool calling for agent tasks. For a subscription upstream, enter the plan key in its matching Crabforge preset, such as GLM Coding Plan. [WorkBuddy model setup](https://cloud.tencent.com/document/product/1831/134445) |
| DeepSeek Harness | In **Settings → Models → Add a custom provider**, use `crabforge` as the provider ID, `http://127.0.0.1:3330/agent/dsh/v1` as the base URL, and `openai-completions` as the protocol. Enter the exact model ID and gateway key. |
| Cursor | `agent login` authenticates the Cursor CLI to a Cursor account. Its Cursor API key is for Cursor workflows. [Cursor CLI authentication](https://cursor.com/docs/cli/reference/authentication) |
| Huawei CodeArts | Use the CodeArts account workflow in CodeArts. For a Huawei Cloud ModelArts MaaS plan key, select **Huawei Cloud MaaS / Token Plan** in Crabforge. DevEco Code is a separate client supported by `crabforge-cli agent deveco <model-id>`. [CodeArts](https://codearts.huaweicloud.com/) · [ModelArts MaaS](https://www.huaweicloud.com/product/modelarts/studio.html) |
| MiniMax | Choose **MiniMax / M Plan** or **MiniMax (China) / M Plan** and enter the regional plan key. If discovery is unavailable, enter a model ID from the plan’s documentation. [Global M Plan](https://platform.minimax.io/docs/m-plan/other-tools) · [China M Plan](https://platform.minimax.cn/docs/m-plan/other-tools) |
| 豆包 (Doubao) | For Doubao models available through Volcengine Ark, choose **Volcengine Ark / Coding Plan**, **Agent Plan**, or **Pay as you go** according to the Ark key. The Doubao consumer account is a separate sign-in in the Doubao app. [Ark API setup](https://docs.volcengine.com/docs/ark/ai-tools-opencode?lang=zh) |
| BytePlus Seed | Choose **BytePlus ModelArk / Singapore** with a valid ModelArk API key for Singapore. Check which models your account can invoke and use the exact model or inference endpoint ID. [ModelArk regions](https://docs.byteplus.com/en/docs/modelark/region-availability) · [ModelArk quick start](https://ai.byteplus.com/ark/region:ap-southeast-1/docs/quick-start) |
| Qwen | Choose **Qwen (China)** for Chat Completions or **Qwen / Responses (China)** for Responses. For another supported region, use the official Model Studio workspace endpoint that matches your key. Use a pay-as-you-go key for general gateway traffic and check plan terms before using plan credentials. [Model Studio Responses](https://help.aliyun.com/zh/model-studio/compatibility-with-openai-responses-api) · [Coding Plan tools](https://help.aliyun.com/zh/model-studio/other-tools-coding-plan) |
| Tencent Hunyuan | Choose **Tencent Hunyuan API** for an API key issued in the Hunyuan console. Enter the model ID from your account. TokenHub keys use the corresponding Tencent Cloud presets. [Hunyuan Chat Completions](https://cloud.tencent.com/document/product/1729/111007) |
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
| OpenCode V2 | Writes `providers.crabforge` to the selected `opencode.json` or `opencode.jsonc`. If the Crabforge provider already has an inline `settings.apiKey` or custom model settings, it keeps them when adding models from the gateway. Run `/reload` and select `crabforge/<full-id>` in `/models`. For a new connection, use `/connect` or set `CRABFORGE_GATEWAY_KEY` in the OpenCode server environment. [Providers](https://opencode.ai/docs/providers) |
| Codex | Writes `crabforge.config.toml` and its model catalog directly under `CODEX_HOME` (default `~/.codex`). Export `CRABFORGE_GATEWAY_KEY` and run `codex -p crabforge`. For a different `<name>.config.toml` in that directory, use `codex -p <name>`. |
| Claude Code | Writes `crabforge.settings.json` with a `/model` picker that includes full IDs for local and non-Claude models. Export the gateway key as `ANTHROPIC_AUTH_TOKEN` and run `claude --settings <path>`. Mixed catalogs use translation-compatible thinking and effort defaults. [Model picker](https://code.claude.com/docs/en/settings-reference#modelpicker) |
| DeepSeek Harness | Writes the detected desktop `settings.yaml` or the active `cordis.patch.yml`. If several files are found, choose the active one. Reopen the client with the key available as `CRABFORGE_API_KEY` for desktop settings or `CRABFORGE_GATEWAY_KEY` for a Cordis patch. The desktop form can also discover models using the gateway URL and key. [Provider settings](https://deepseek-harness.github.io/deepseek-harness/guide/providers) |
| WorkBuddy | Use the manual connection steps in the table above. WorkBuddy 5.11.3 opens to sign-in in a fresh desktop profile. |

### 0.1.4 verification on Windows x64

The Release build was exercised with C, Zig, Rust and x64 assembly subscription fixtures, official authentication runtimes, and OpenCode V2 multi-turn sessions with native MCP tools. Qwen3 4B ran through both the gateway and the local agent. The local agent called a skill, cancelled a turn, and recalled the previous completed reply on retry. [Windows screenshots and setup](../README.md)

With a controlled browser launch, the official Copilot runtime opened its OAuth callback listener twice. Cancelling via the desktop bridge closed the listener and runtime on both attempts. The quota screenshot uses test accounts, and the Copilot screenshots show executable selection and the browser authorization prompt. End-to-end inference billed to a real subscription or plan remains unverified. [Copilot setup](subscription-plugins.md#github-copilot)

### 0.1.5 verification on Windows x64

- An earlier Windows Release build verified that OpenCode `2.4.3`, Codex `0.172.0` and Claude Code `2.1.332` loaded the configurations written by Crabforge, distinguished models with identical short names by full ID, and streamed replies across a tool call and a follow-up turn. OpenCode’s `/reload`, `/connect` and `/models` sequence applied the new catalog in the same server and saved the gateway key. DeepSeek Harness Desktop discovered the gateway catalog through its manual form and loaded it from `settings.yaml` after automated setup. Its next request carried the result of an actual file read. Separately, llama.cpp served a local SmolLM2-135M GGUF through the gateway.
- With proxy environment variables cleared, the packaged CLI reached OpenAI’s official model catalog and chat endpoints through the Windows manual proxy in 2.754 s and 0.536 s, respectively. Both returned `401` without an OpenAI key. A local authenticated fixture returned `200` and verified qualified IDs, streamed tool calls, and tool results on follow-up requests.
- Eight Chrome fixture tests covered profile and conversation isolation, persistent pauses, manual recovery, cancellation, and browser failures before output. An independent process holding the profile lock made the gateway return `429` before launching Chrome. Two `/web` turns sent only the question. Local Perplexity fixtures verified that the picker excludes locked models and that a verification page during catalog discovery pauses the profile until the next successful manual sign-in check. Earlier live testing found eight selectable models in the Chinese menu and streamed a reply from `gpt-6.2-sol`.
- The unpacked desktop bridge ran a file-reading tool with a configured API fixture and preserved the completed turn after cancellation. Both the packaged CLI and the desktop bridge ran two turns with a local SmolLM2-135M GGUF.
- The official Codex App Server rejected usage reads when signed out. Protocol fixtures covered account isolation and quota parsing, including ChatGPT windows and credits. The installed Windows gateway used the system proxy and Codex `0.172.0` to generate a real `gpt-6-luna` answer. OpenCode `2.4.1` received eight text updates starting at 16.644 s and finished at 17.942 s. A timed fixture verified that OpenCode received four separate Chinese characters before the turn completed. Live ChatGPT billing and sign-out, and authorized Copilot inference, billing and sign-out, remain unverified. WorkBuddy `5.11.3` reached Tencent sign-in in an isolated profile.
- With official `agy` 1.5.30 on Windows, the Zig adapter reported a fresh profile as signed out before and after logout. It rejected `complete` with `403`. The CLI connected to a local Gemini-compatible endpoint, streamed a reply and discovered project HTTP MCP tools. Earlier `agy` 1.5.20 inference results from November 2026 apply only to the retired account adapter. [Current Antigravity modes](antigravity.md)
- Claude Code 2.1.346 received a streamed Messages response from a loopback fixture with conflicting inherited authentication variables and a different address in the local settings. Codex 0.177.4 exercised standalone search through Responses, Chat, Messages and Gemini fixtures. These checks used isolated client profiles and local test credentials.
- The unsigned Windows x64 Release ZIP passed integrity and SHA-256 checks. The extracted desktop used the Release Flutter engine and started the gateway on both the default port `3330` and a saved port. It returned the full model ID, accepted the prefixed and original hexadecimal keys, and returned `401` without a key. The unpacked CLI and Zig adapter passed the gateway and ACP fixtures above.
- Three Windows desktop integration tests passed. They covered authenticated model discovery, live route fallback and cancellation, and the provider UI for web account actions and keyed catalog discovery.
- In the updated Release build, the desktop wrote an existing OpenCode configuration while preserving its inline key and default model. The unpacked bridge verified default and selected file paths. The JSONC regression test preserved custom model settings and comments, and repeating a write produced identical bytes.
- A separate Flutter Profile run sampled 907 frames at 144 Hz. Frame duration was 4.902 ms at P95, eight frames exceeded the 6.94 ms budget, and all five 600 ms idle periods produced zero frames.

### Gateway regression checks

Crabforge supports quota-based account selection, model-specific cooldowns, and optional earliest-reset ordering and session affinity for native subscription plugins. Magpie Smart gives priority to the weekly quota when an account has one. Magpie can also reuse an existing `agy` sign-in and estimate usage cost per account. Scheduled warm-up, external sign-in discovery, and per-account cost reporting remain outside the current Crabforge implementation. The regression checks use HTTP and runtime fixtures. [Magpie Smart routing](https://usemagpie.ai/docs/start) · [Magpie Antigravity plugin](https://github.com/magpie-community/plugins/tree/main/packages/agy-cli) · [Magpie usage reporting](https://usemagpie.ai/docs/usage)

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

Crabforge 支持 Codex 账号授权、已登录的浏览器配置和使用套餐密钥的推理 API。ChatGPT 订阅和 ChatGPT 网页会话仅供本机所有者使用。命名密钥和临时密钥均无法通过模型授权、别名或嵌套路由组访问这两类账号。

GitHub Copilot 接入、Gemini CLI 支持状态，以及 C、Zig、汇编或 Rust 原生适配器配置，见[订阅插件](subscription-plugins.md#订阅插件)。

### 连接 ChatGPT 订阅

1. 将官方 Codex CLI 加入桌面网关的 `PATH`，或用 `CRABFORGE_CODEX` 指定可执行文件。App Server 集成已使用 Codex `0.177.4` 测试。
2. 在「供应商」中点击「连接 ChatGPT」，在 OpenAI 官网登录。若要在另一台设备授权，可选择「使用设备码」，在 ChatGPT 安全设置中启用组织允许的设备授权，再到 OpenAI 验证页输入一次性设备码。Crabforge 会检测授权结果并添加 `chatgpt-subscription` 供应商。
3. 在「模型」页复制模型 ID。Codex 每发来一段最终答案文字，订阅路由就通过 SSE 转发给客户端。由客户端执行的函数调用会在参数校验完成后发送。「退出登录」会清除该 Codex 登录，已保存的模型配置可在重新连接后继续使用。

Codex 使用 `CRABFORGE_HOME/codex-subscription` 下的独立状态目录，并自行在该目录或系统凭据存储中管理凭据。账号权限、设备授权和额度取决于订阅与工作区。[Codex 身份验证](https://developers.openai.com/codex/auth/)

搜索默认关闭。在对话中声明 Chat `web_search_options`、Responses `web_search` 或 `web_search_preview`、Messages 网页搜索工具或 Gemini `googleSearch`，即可为当前对话开启搜索。Responses 可用 `{"type":"web_search","external_web_access":false}` 选择仅使用缓存。网关只向 App Server 传递支持的选项。更改搜索模式、允许的域名、上下文大小或大致位置时，网关会使用独立线程。[搜索设置与限制](../CRABFORGE.md#在对话中使用网关搜索)

配对设备可以通过隧道使用共享模型和混合组中的共享成员。即使持有所有者密钥，配对设备也无法列出或调用个人 ChatGPT 路由。

在 Windows 上，如果环境变量未设置 HTTPS 或全协议代理，网关会把手动系统 HTTPS 代理传给 Codex。每个 SSE 事件里的字数取决于 Codex 发来的增量。对于未标注消息阶段的旧模型，网关使用该轮已完成的助手消息。

Codex 路由使用模型目录公布的推理级别。如果登录账号公布了服务档位，`GET /v1/models` 会在对应模型条目中返回 `service_tiers`。在 Chat Completions 或 Responses 请求中将 `service_tier` 设为其中一个 ID，即可为该轮选择档位。网页路由使用网站的生成设置。两类路由都接收文本输入，并以提示词约束输出长度。

ChatGPT 供应商的「订阅用量」按钮通过官方 Codex App Server 的 `account/rateLimits/read` 读取托管账号的额度窗口、重置时间和可用的数值积分余额。

流式请求在 App Server 标记最终答案后即可转发，线程清理无需等待上游确认。已有一轮运行时，后续请求最多排队 2 秒，之后可切换到已配置的备用上游。没有可用备用上游时返回 `503`。可按模型公布的推理级别和服务档位调节延迟与额度消耗。模型生成时间取决于上游账号、网络和负载。

### 连接 Google Antigravity

运行 `crabforge-cli agent agy`，通过官方 CLI 登录 Google。即使网关已启动，使用个人账号时也应省略模型 ID。运行 `crabforge-cli agent agy -- usage --json` 查询用量。旧版独立配置支持检查和退出登录，个人权益不参与网关推理。[Antigravity 账号配置](antigravity.md#在官方-cli-中使用-google-账号)

### 使用开发者套餐密钥

- 使用 Kimi K3 时，选择「Kimi Code」或「Kimi Code (China)」。在供应商编辑器中打开订阅控制台，创建 Kimi Code 密钥并读取模型目录。手动填写时，使用套餐支持的模型 ID，例如 `k3` 或 `k3-256k`。预设支持原生 Responses、Chat Completions 和 Messages。Crabforge 向 Kimi Code 发送请求时使用自己的客户端标识。请将订阅用于个人交互式开发。[Kimi Code 模型与套餐要求](https://www.kimi.com/code/docs/kimi-code/models) · [Kimi Code 使用规范](https://www.kimi.com/code/docs/kimi-code/community-guidelines)
- 使用 GLM Coding Plan 时，根据密钥签发方选择「Z.ai / Coding Plan」或「Zhipu GLM / Coding Plan」。在对应控制台创建个人或团队套餐密钥，并选择套餐可用的模型，例如 `glm-5.4`。请在供应商支持的工具和场景中使用。[Z.ai 密钥管理](https://docs.z.ai/devpack/notice/api-key-management) · [支持工具](https://docs.z.ai/devpack/tool/others)

Kimi Code CLI 自身的 `/login` 使用设备授权。其独立可执行文件内嵌 Node.js，因此 Crabforge 通过官方套餐 API 接入 Kimi Code。ZCode 官方文档提供应用内账号登录和供外部调用的套餐密钥配置。[Kimi Code 登录](https://www.kimi.com/code/docs/kimi-code-cli/reference/slash-commands.html) · [Kimi Code 二进制构建](https://github.com/MoonshotAI/kimi-code/blob/main/apps/kimi-code/scripts/native/03-inject.mjs) · [ZCode 模型配置](https://zcode.z.ai/cn/docs/configuration)

### 豆包与千问的地区 API

豆包系列可使用「Volcengine Ark / Pay as you go」。已开通新加坡 ModelArk 的账号可使用「BytePlus ModelArk / Singapore」，从控制台选择账号有权调用的模型或推理接入点。千问可选择「Qwen (China)」或「Qwen / Responses (China)」。其他已开放地区可填写与百炼密钥地域匹配的官方业务空间端点。通用网关请求使用按量 API 密钥，套餐密钥按厂商允许的工具和场景使用。消费端账号和 API 凭据分别管理。当地没有对应服务时，可选择已获授权的备用上游或本地 GGUF。[ModelArk 服务地域](https://docs.byteplus.com/en/docs/modelark/region-availability) · [百炼 Responses](https://help.aliyun.com/zh/model-studio/compatibility-with-openai-responses-api) · [Harness 路由与权限](harness.md)

已经获得豆包工作应用权限的用户可以使用官方 OpenAPI 适配器。混元直连接入使用「Tencent Hunyuan API」，填写腾讯混元控制台签发的 API 密钥及模型 ID。[豆包工作适配器](subscription-plugins.md#豆包工作-openapi) · [腾讯混元兼容接口](https://cloud.tencent.com/document/product/1729/111007)

### 验证网页登录

#### 网页反代接口

仅在平台条款或单独授权允许时，将对应账号用于网页反代。OpenAI 的个人用户条款明确禁止自动提取数据或输出。Perplexity、DeepSeek 和智谱清言也对自动访问或提取数据规定了限制。日常智能体调用应使用账号获准的接入方式。[OpenAI 使用条款](https://openai.com/policies/row-terms-of-use/) · [Perplexity 服务条款](https://www.perplexity.ai/hub/legal/terms-of-service) · [DeepSeek 使用条款](https://cdn.deepseek.com/policies/en-US/deepseek-terms-of-use.html?locale=en_US) · [智谱清言用户协议](https://chatglm.cn/legal/agreement)

安装 Chrome 和匹配主版本的 ChromeDriver，并将驱动放在 `PATH` 或用 `CRABFORGE_CHROMEDRIVER` 指定其路径。在桌面端的「供应商 → 网页反代」添加网站并验证登录，在「网关」复制网页反代基址和密钥。也可在终端用以下命令添加 DeepSeek 网页配置。登录后按提示回到终端按 Enter，再启动网关。已有运行中的桌面网关可以直接使用。

豆包验证成功后，桌面端会保留登录标签页，并在后台处理客户端和本地 Harness 请求。Windows 会隐藏专用 Chrome 窗口，其他桌面系统会将它最小化。需要操作网页时，可使用「网页登录」或「切换账号」。关闭浏览器会话后可能需要重新登录。新的客户端会话从聊天入口开始，并使用客户端提供的历史重建上下文。

豆包、千问、腾讯元宝可在「网页反代」添加。终端可用 `web <site> --register` 和 `web <site> --login`，站点名分别为 `doubao`、`qwen` 和 `yuanbao`。默认完整模型 ID 为 `doubao-web/doubao-web`、`qwen-web/qwen-web` 和 `yuanbao-web/yuanbao-web`。适配器读取网站文字对话，使用网站当前选中的模型。实际可用性和自动化权限取决于账号与平台规则。[豆包用户协议](https://www.doubao.com/legal/terms) · [千问用户协议第 7.1.2 条](https://terms.alicdn.com/legal-agreement/terms/c_end_product_protocol/20231011201348415/20231011201348415.html) · [腾讯元宝用户服务协议](https://rule.tencent.com/rule/202403110001)

```powershell
crabforge-cli web deepseek --register
crabforge-cli web deepseek --login
crabforge-cli serve
```

客户端选择 OpenAI Chat Completions，Base URL 填 `http://127.0.0.1:3330/v1/web`，API Key 填 `crabforge-cli key` 的输出。客户端可从 `/models` 获取完整模型 ID 和状态。`verified` 表示本地已通过登录验证，实际可用性在请求时检查。

```powershell
$base = 'http://127.0.0.1:3330/v1/web'
$headers = @{ Authorization = "Bearer $(crabforge-cli key)" }
Invoke-RestMethod -Uri "$base/models" -Headers $headers
$request = @{
  model = 'deepseek-web/deepseek-web'
  messages = @(@{ role = 'user'; content = '你好' })
} | ConvertTo-Json -Depth 5
Invoke-RestMethod -Uri "$base/chat/completions" -Headers $headers `
  -Method Post -ContentType 'application/json; charset=utf-8' `
  -Body ([Text.Encoding]::UTF8.GetBytes($request))
```

`POST /v1/web/chat/completions`、`POST /v1/web/responses` 和 `POST /v1/web/messages` 只走请求中指定的网页供应商。未登录验证返回 `401`，账号限制或需要平台验证返回 `403`，上一轮提交结果不明返回 `409`，配置繁忙或平台限流返回 `429`。可以设置 `stream: true` 获取 SSE。多轮请求继续发送完整消息历史，并使用固定的 `X-Crabforge-Session`。当前入口覆盖已集成的 DeepSeek、ChatGLM、Perplexity 和 ChatGPT 网页配置。

#### 浏览器账号管理

在供应商卡片点击「网页登录」，在 Chrome 窗口完成登录，再回到 Crabforge 点击「验证登录」。旧配置如果没有验证记录，也需要完成一次验证。打开登录窗口或切换账号会撤销之前的验证。供应商列表只从本地读取验证状态。

检测到账号限制、验证页或限流时，自动访问会暂停，重启后仍然有效。请在供应商窗口处理问题，等站点恢复后再验证。检测到 `429` 后，至少经过 60 秒本地冷却才可重新验证，验证成功后才恢复自动访问。站点可能要求等待更长时间。正在生成或登录时，并发请求也可能返回 `429` 并提示配置忙碌。

Perplexity 单独报告登录验证和模型读取的结果。登录成功但模型菜单读取失败时，可从供应商卡片点击「读取模型」，用现有登录会话重试。Crabforge 在按下发送前记录提交状态，确认回复完成后清除。若取消、重启或连接中断导致结果不明，模型状态为 `submission_unconfirmed`，后续请求返回 `409`。请先在供应商窗口核对上一轮，再执行「验证登录」。

网页配置默认使用 Chrome 的系统代理。在网关环境中设置 `CRABFORGE_WEB_PROXY`，可为网页登录、读取模型和对话指定一个不含凭据的 HTTP、HTTPS、SOCKS4 或 SOCKS5 代理 URL。重启 Crabforge 后生效，站点的 TLS 证书仍由 Chrome 校验。有序路由组可以在网页未登录、连接失败等提交前故障时切换到已配置的备用上游。发送过程中或发送后发生故障，本次请求结束。

Crabforge 在输入和提交前都核对页面、会话和输入框。回复期间如果发生整页跳转，或已绑定的会话地址发生变化，本轮结束并关闭对应的标签页。确认恢复后，后续请求可用客户端提供的历史重建会话。

每个站点使用独立的 Chrome 配置目录，每个配置同一时间由一个 Crabforge 进程控制。桌面网关运行时可直接在供应商卡片恢复。如果独立网关正占用该配置，先停止该网关，再用同一数据目录运行 `crabforge-cli web <站点> --login`。符号链接和 Windows 目录联接不能用作配置目录。Unix 上仅网关运行账号可以访问托管配置目录。Windows 上请将数据目录放在个人用户目录下，以继承该账号的访问权限。

运行智能体时，在「模型」页复制完整 ID，再到「快速连接客户端」选择客户端。OpenCode 等 Chat Completions 客户端使用 `/agent/<客户端>/v1`，Codex 使用 Responses，Claude Code 使用 Messages。工具由客户端执行。网页供应商支持文本和客户端函数工具，所选网页模型需要遵循工具调用指令。所选路由需要协议转换时，Codex 启动器默认关闭搜索。可用 `--web-run live` 开启 [Codex web.run](../CRABFORGE.md#codex-webrun)。

| 产品 | 账号接入与 Crabforge 配置 |
| --- | --- |
| Perplexity Pro | 添加「Perplexity 网页版」，通过供应商卡片登录。「读取模型」会刷新账号可选的模型并更新正在运行的网关。在「模型」页复制带供应商前缀的 ID。 |
| ChatGPT | 「连接 ChatGPT」接入官方 Codex 订阅路由。「ChatGPT 网页版」使用其 Chrome 配置中选中的模型。 |
| OpenAI API | 选择「OpenAI」，填入 Platform API 密钥并点击「读取模型目录」。目录与计费取决于密钥所属的 API 账号。[OpenAI 模型 API](https://platform.openai.com/docs/api-reference/models/list) |
| Claude | 用 Claude Console API 密钥连接 `https://api.anthropic.com` 的 Anthropic Messages 接口。第三方 Claude.ai 登录及个人订阅转发需要 Anthropic 许可。[Anthropic 授权政策](https://code.claude.com/docs/en/legal-and-compliance) |
| ZCode | 在 ZCode 中用 Z.ai 账号登录即可使用 GLM Coding Plan 额度。将套餐密钥填入 Crabforge 的「Zhipu GLM / Coding Plan」或「Z.ai / Coding Plan」预设即可接入。ZCode 也可连接 Crabforge。在「模型设置 → 添加供应商 → 创建自定义供应商」中选择 Chat Completions，填写 `http://127.0.0.1:3330/agent/zcode/v1`、网关密钥和完整模型 ID。[ZCode 模型配置](https://zcode.z.ai/cn/docs/configuration#custom-provider) |
| Codex | 在 Codex 中选择「使用 ChatGPT 登录」可使用符合条件的 ChatGPT 套餐。要使用 Crabforge 提供的模型，运行 `crabforge-cli agent codex <模型ID>`。[Codex 登录](https://github.com/openai/codex#using-codex-with-your-chatgpt-plan) |
| Claude Code | 在 Claude Code 中用 `claude auth login` 登录订阅账号。运行 `crabforge-cli agent claude <模型ID>` 可连接 Crabforge 的 Messages 接口。[Claude Code 登录](https://code.claude.com/docs/en/authentication) |
| Antigravity | `crabforge-cli agent agy <模型 ID>` 通过 Gemini API 密钥模式连接网关模型。[Antigravity 配置](antigravity.md#简体中文) |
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
| OpenCode V2 | 将 `providers.crabforge` 写入所选的 `opencode.json` 或 `opencode.jsonc`。已有的 `settings.apiKey` 和自定义模型设置会在添加网关模型时保留。执行 `/reload` 后，可在 `/models` 中选择 `crabforge/<完整ID>`。首次连接可用 `/connect`，或在 OpenCode 服务进程中设置 `CRABFORGE_GATEWAY_KEY`。[供应商配置](https://opencode.ai/docs/providers) |
| Codex | 将 `crabforge.config.toml` 和模型目录写入 `CODEX_HOME` 根目录，默认是 `~/.codex`。设置 `CRABFORGE_GATEWAY_KEY` 后运行 `codex -p crabforge`。若选用该目录下的 `<名称>.config.toml`，用 `codex -p <名称>` 加载。 |
| Claude Code | 写入 `crabforge.settings.json`，在 `/model` 中提供本地模型和非 Claude 模型的完整 ID。将网关密钥设为 `ANTHROPIC_AUTH_TOKEN`，运行 `claude --settings <路径>`。混合目录使用兼容协议转换的默认思考和推理设置。[模型选择器](https://code.claude.com/docs/en/settings-reference#modelpicker) |
| DeepSeek Harness | 写入检测到的桌面 `settings.yaml` 或活动的 `cordis.patch.yml`。发现多个配置时，选择当前使用的文件。桌面设置通过 `CRABFORGE_API_KEY` 读取密钥，Cordis 补丁通过 `CRABFORGE_GATEWAY_KEY` 读取密钥。设置变量后重新打开客户端。也可在桌面表单输入网关地址和密钥后发现模型。[供应商配置](https://deepseek-harness.github.io/deepseek-harness/guide/providers) |
| WorkBuddy | 按上表手动填写。WorkBuddy 5.11.3 在新建桌面配置中首先进入登录页。 |

### 0.1.4 Windows x64 实机验证

Release 构建已验证 C、Zig、Rust 和 x64 汇编订阅夹具、官方授权运行时，以及 OpenCode V2 使用原生 MCP 的多轮会话。真实 Qwen3 4B 已通过网关和本地智能体运行。本地智能体调用了技能，并在取消一轮后继续使用上一轮已完成的对话。[Windows 实机截图与配置](../README.zh-CN.md)

在受控的浏览器启动测试中，Copilot 官方运行时两次启动 OAuth 回环监听。通过桌面桥接取消后，两次均回收了监听和运行时进程。额度截图使用测试账号，Copilot 截图展示了可执行文件选择和等待浏览器授权的界面。使用真实订阅或套餐计费的端到端推理仍待验证。[Copilot 配置](subscription-plugins.md#订阅插件)

### 0.1.5 Windows x64 实机验证

- 较早的 Windows Release 构建已验证 OpenCode `2.4.3`、Codex `0.172.0` 和 Claude Code `2.1.332` 可加载 Crabforge 写入的配置，通过完整 ID 区分简称相同的模型，并完成流式回复、工具调用、结果回传和续轮。OpenCode 的 `/reload`、`/connect`、`/models` 操作已在同一运行中的服务里加载新目录并保存网关密钥。DeepSeek Harness Desktop 的手动表单可发现网关目录，自动配置后重开客户端可从 `settings.yaml` 加载目录，后续请求也回传了实际的文件读取结果。另用 llama.cpp 验证了本地 SmolLM2-135M GGUF 通过网关生成文本。
- 清除代理环境变量后，随包 CLI 通过 Windows 手动代理访问 OpenAI 官方模型目录和对话接口，分别用时 2.754 秒和 0.536 秒。两者在无 OpenAI 密钥时均返回 `401`。本地鉴权夹具返回 `200`，验证了完整模型 ID、流式工具调用和续轮时的结果回传。
- 8 项 Chrome 夹具测试覆盖配置与对话隔离、持久暂停、手动恢复、取消以及首个输出前的浏览器故障。另一进程持有配置锁时，网关在启动 Chrome 前返回 `429`。两次 `/web` 咨询均只发送了问题正文。Perplexity 本地夹具验证了选择器会排除锁定模型，读取目录时遇到验证页会暂停配置，直到手动验证登录成功。较早的真实账号验证从中文菜单读到 8 个可选模型，并从 `gpt-6.2-sol` 收到完整流式回复。
- 解包后的桌面桥接使用已配置的 API 夹具执行了文件读取，取消时保留了此前已完成的会话。随包 CLI 和桌面桥接分别使用本地 SmolLM2-135M GGUF 完成了两轮对话。
- 官方 Codex App Server 在未登录时拒绝读取用量。协议夹具验证了账号隔离、ChatGPT 的额度窗口和积分余额。安装后的 Windows 网关使用系统代理和 Codex `0.172.0` 完成了真实的 `gpt-6-luna` 推理。OpenCode `2.4.1` 从第 16.644 秒起收到 8 次文字更新，第 17.942 秒完成。定时夹具验证 OpenCode 在回合完成前分四次收到四个汉字。ChatGPT 的真实计费和退出登录，以及 Copilot 的真实授权推理、计费和退出登录仍待验证。WorkBuddy `5.11.3` 的隔离实例已到达腾讯登录页。
- 在 Windows 上使用官方 `agy` 1.5.30 验证，Zig 适配器在执行退出登录前后均正确识别全新配置的未登录状态，向 `complete` 返回 `403`。CLI 通过本机 Gemini 兼容端点接收了流式回复，且能发现项目 HTTP MCP 工具。2026 年 11 月使用 `agy` 1.5.20 得到的推理结果仅适用于已经停用的旧版账号适配器。[当前 Antigravity 使用方式](antigravity.md#简体中文)
- 在继承的认证环境变量和本机配置中的地址均存在冲突时，Claude Code 2.1.346 通过回环地址接收了 Messages 流式回复。Codex 0.177.4 通过 Responses、Chat、Messages 和 Gemini 端点完成独立搜索测试。以上测试使用隔离配置和本机测试凭据。
- 未签名的 Windows x64 Release ZIP 通过归档完整性和 SHA-256 校验。解压后的桌面程序使用 Release Flutter 引擎，网关可在默认端口 `3330` 和已保存端口启动，返回完整模型 ID，接受带前缀和旧十六进制密钥，无密钥时返回 `401`。解包后的 CLI 和 Zig 适配器通过了上述网关及 ACP 夹具。
- 3 项 Windows 桌面集成测试通过，覆盖鉴权模型目录、实时路由回退与取消，以及供应商界面的网页账号操作和带密钥读取目录。
- 更新后的 Release 桌面端成功写入已有 OpenCode 配置，保留了内联密钥和默认模型。解包后的桥接验证了默认路径和指定文件两种入口。JSONC 回归测试确认模型自定义设置和注释得到保留，重复写入的文件字节一致。
- 单独运行的 Flutter Profile 在 144 Hz 下采集了 907 帧，整帧耗时 P95 为 4.902 ms，8 帧超过 6.94 ms 帧预算，5 次各 600 ms 的静止期均为 0 帧。

### 网关回归验证

Crabforge 的原生订阅插件支持按剩余额度选择账号和按模型冷却，也可按最早重置时间排序并为会话沿用账号。Magpie 的 Smart 路由在账号有周额度时优先按周额度判断。Magpie 也可复用 `agy` 的现有登录，并按账号估算请求费用。定时预热、发现外部登录和按账号汇总费用仍待 Crabforge 实现。下表使用 HTTP 与运行时夹具验证。[Magpie Smart 路由](https://usemagpie.ai/docs/start) · [Magpie Antigravity 插件](https://github.com/magpie-community/plugins/tree/main/packages/agy-cli) · [Magpie 用量统计](https://usemagpie.ai/docs/usage)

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
