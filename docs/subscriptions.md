# Subscriptions and clients

[简体中文](#订阅与客户端)

Crabforge can route requests through a signed-in browser profile or an inference API with a plan key. Some subscriptions are accessed through the vendor’s own agent. That agent owns sign-in, model selection, and tool execution.

For an agent session, copy the exact model ID from **Models**, then choose the client in **Quick client setup**. OpenCode and other Chat Completions clients use `/agent/<client>/v1`, Codex uses Responses, and Claude Code uses Messages. Each client executes its own function calls. Browser providers support text and client function tools, and the selected web model must follow the function-call instructions. The Codex launcher disables vendor-hosted search and namespaced tools when the selected route needs protocol translation.

| Product | Account access and Crabforge setup |
| --- | --- |
| Perplexity Pro | Add **Perplexity Web** and sign in from its provider card. **Read models** refreshes the account’s selectable models and updates the running gateway. Copy the qualified ID from **Models**. |
| ChatGPT | Add **ChatGPT Web** and sign in from its provider card. The `chatgpt-web` route uses the model selected in that Chrome profile. |
| ZCode | Z.ai sign-in applies GLM Coding Plan quota in ZCode. With a plan key, use **Zhipu GLM / Coding Plan** or **Z.ai / Coding Plan** as a Crabforge upstream. ZCode can also use Crabforge through **Model settings → Add provider → Create custom provider**. Choose **Chat Completions**, enter `http://127.0.0.1:3330/agent/zcode/v1`, paste the gateway key, and add the exact model ID. [ZCode model setup](https://zcode.z.ai/en/docs/configuration#custom-provider) |
| Codex | Choose **Sign in with ChatGPT** in Codex to use an eligible ChatGPT plan. To use a model served by Crabforge, run `crabforge-cli agent codex <model-id>`. [Codex sign-in](https://github.com/openai/codex#using-codex-with-your-chatgpt-plan) |
| Claude Code | Use `claude auth login` for subscription access in Claude Code. To use Crabforge’s Messages endpoint, run `crabforge-cli agent claude <model-id>`. [Claude Code authentication](https://code.claude.com/docs/en/authentication) |
| Antigravity | Sign in within `agy` for account quotas. `crabforge-cli agent antigravity <model-id>` connects the CLI to Crabforge using Gemini API key mode. [Antigravity setup](antigravity.md) |
| GitHub Copilot | Sign in with GitHub for Copilot’s own models. `crabforge-cli agent copilot <model-id>` passes the Crabforge endpoint and key to Copilot CLI’s BYOK configuration. [Copilot CLI](https://docs.github.com/en/copilot/concepts/copilot-surfaces/copilot-cli) |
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

If you changed Crabforge’s listening port, use the saved port in the endpoint. Plan API access depends on the account and region tied to the key.

## 订阅与客户端

Crabforge 可通过已登录的浏览器配置或使用套餐密钥的推理 API 转发请求。部分订阅通过供应商自己的智能体使用，由该智能体负责登录、模型选择和工具执行。

运行智能体时，在「模型」页复制完整 ID，再到「快速客户端设置」选择客户端。OpenCode 等 Chat Completions 客户端使用 `/agent/<客户端>/v1`，Codex 使用 Responses，Claude Code 使用 Messages。工具由客户端执行。网页供应商支持文本和客户端函数工具，所选网页模型需要遵循工具调用指令。所选路由需要协议转换时，Codex 启动器会关闭供应商托管的搜索与命名空间工具。

| 产品 | 账号接入与 Crabforge 配置 |
| --- | --- |
| Perplexity Pro | 添加「Perplexity 网页版」，通过供应商卡片登录。「读取模型」会刷新账号可选的模型并更新正在运行的网关。在「模型」页复制带供应商前缀的 ID。 |
| ChatGPT | 添加「ChatGPT 网页版」，通过供应商卡片登录。`chatgpt-web` 使用对应 Chrome 配置中选中的模型。 |
| ZCode | 在 ZCode 中用 Z.ai 账号登录即可使用 GLM Coding Plan 额度。将套餐密钥填入 Crabforge 的「Zhipu GLM / Coding Plan」或「Z.ai / Coding Plan」预设即可接入。ZCode 也可连接 Crabforge。在「模型设置 → 添加供应商 → 创建自定义供应商」中选择 Chat Completions，填写 `http://127.0.0.1:3330/agent/zcode/v1`、网关密钥和完整模型 ID。[ZCode 模型配置](https://zcode.z.ai/cn/docs/configuration#custom-provider) |
| Codex | 在 Codex 中选择「使用 ChatGPT 登录」可使用符合条件的 ChatGPT 套餐。要使用 Crabforge 提供的模型，运行 `crabforge-cli agent codex <模型ID>`。[Codex 登录](https://github.com/openai/codex#using-codex-with-your-chatgpt-plan) |
| Claude Code | 在 Claude Code 中用 `claude auth login` 登录订阅账号。运行 `crabforge-cli agent claude <模型ID>` 可连接 Crabforge 的 Messages 接口。[Claude Code 登录](https://code.claude.com/docs/en/authentication) |
| Antigravity | 在 `agy` 中登录可使用账号额度。`crabforge-cli agent antigravity <模型ID>` 通过 Gemini API 密钥模式连接 Crabforge。[Antigravity 配置](antigravity.md#简体中文) |
| GitHub Copilot | 用 GitHub 账号登录可使用 Copilot 自带的模型。`crabforge-cli agent copilot <模型ID>` 通过 Copilot CLI 的 BYOK 配置传入 Crabforge 地址和密钥。[Copilot CLI](https://docs.github.com/en/copilot/concepts/copilot-surfaces/copilot-cli) |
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

如果更改过 Crabforge 的监听端口，请使用已保存的端口。套餐 API 权限取决于密钥所属的账号和地区。
