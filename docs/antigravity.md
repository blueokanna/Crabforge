# Connect Antigravity

## Connect Antigravity desktop

Save a fixed gateway port and choose a listed conversational model. For example, `crabforge-cli client-setup antigravity --model group/review:high` selects the `review` group and requests high effort. Omit the suffix to start at medium or, when unavailable, the lowest displayed level. The gateway fits an explicit effort to the nearest available level. Exact model names and key aliases take precedence over suffixes.

The command stages `~/.gemini/config/config.json` for 2.30 and later and `~/.antigravity/settings.json` for 2.29 and earlier. `--file <path>` targets only that file. Setup preserves unrelated settings and JSONC comments. It checks ownership before replacing a gateway or model list. The new file is shared with `agy`. Organization policy and `AGY_LLM_GATEWAY_*` environment overrides may take precedence.

Set `AGY_LLM_GATEWAY_API_KEY` in the desktop process environment and restart the app. The settings files contain the gateway URL, OpenAI wire protocol and model selection. `models.listSource` reads `/agent/antigravity/v1/models?format=antigravity` using the caller's key. `start` reserves the startup model's complete menu within the 32-entry limit. Other menus expand only when every level fits. Groups expose the image support and reasoning levels common to their conversational members. Saved profile subsets and exact legacy selectors use `models.list` instead.

## Use an Antigravity account as an upstream

Install `agy` 1.5.18 or later and select **Providers → Antigravity plugin → Connect**. Google authorization opens in a browser. When it finishes, open **Models** from the top-right gateway menu and copy the qualified ID. Existing `antigravity-subscription` configurations use their original dedicated profile and the **Sign in with Google** entry. [Native Antigravity adapter](subscription-plugins.md#google-antigravity) · [Antigravity ACP authentication](https://antigravity.google/docs/ide/extensions/acp/#authentication)

The Zig adapter streams plain text through ACP. It runs `agy` in a dedicated workspace with the sandbox enabled and denies ACP tool permission requests. Client-side function calls depend on the model following the tool instructions and execute in the client. On Windows, the adapter can use the current user’s manual system proxy for `agy`. On November 30, 2026, an unpacked Windows x64 build used that proxy with one Google AI Pro account to list 11 models and stream a complete `gemini-4-hydrogen` response over HTTP `200`. ACP exposed no quota windows for that account. Access depends on Google’s regional eligibility, account entitlement, and quota. Plus, Ultra, and other unsupported-region setups still need live verification. [Verification and Magpie comparison](subscriptions.md#015-verification-on-windows-x64)

Google determines which regions and accounts can use Antigravity. The account route accepts the gateway process's `HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY` and `NO_PROXY` settings with the bundled adapter. On Windows, it also reads the manual system proxy when a scheme has no explicit proxy. Restart the gateway after changing its environment. A configured proxy controls the connection path. Google still evaluates account and regional eligibility. [Regional availability and third-party access](https://antigravity.google/docs/faq/) · [Terms of Service](https://antigravity.google/terms)

The gateway returns `antigravity_unsupported_location` when Google refuses a location. In an ordered route group, a refusal known before prompt submission can fall through to another configured upstream. A refusal after submission ends the current request. The bundled adapter's gateway pool pauses the affected account across its models for 30 seconds. To run independently of Google account availability, configure a supported Gemini API endpoint or a local model and pass its ID or the route group's ID to `crabforge-cli agent antigravity`. [Gateway configuration](../CRABFORGE.md)

**Read models** uses the ACP selector directly. Account usage and quota-aware routing use `/usage` with an eight-second budget. Missing usage is treated as unknown, while ACP models remain available. Magpie documents accounts for which the two official `agy` modes return different eligibility results. [Magpie quota behavior](https://github.com/magpie-community/plugins/tree/main/packages/agy-cli#额度)

Both account adapters supply `agy` with a dedicated profile and an allowlist of desktop and transport environment variables. They discard ACP diagnostic logs. The Zig adapter also discards logs from its usage check. Managed account directories reject symbolic links and Windows junctions. Unix account directories are restricted to their owner. Windows account files inherit the data directory’s access controls. Malformed ACP frames terminate the operation and return a generic gateway error.

The dedicated `antigravity-subscription` route combines matching ACP selectors into one effort menu. Complete, unique effort labels override suffixes. With no requested effort, the gateway uses an unlabelled bare selector, then high, then the strongest available level. A standalone selector such as `-tiered` keeps its exact ID and has no separate effort menu. The gateway selects the model again before a continued prompt. A rejected selector permits fallback before submission. An interrupted submitted prompt ends the turn.

## Use Antigravity CLI with a Crabforge model

Install Antigravity CLI and put `agy` on `PATH`. Start the Crabforge gateway and copy a model ID from **Models**. From your project directory, launch the client with the model ID you copied. [Antigravity installation](https://antigravity.google/docs/getting-started?tab=cli#download-and-install)

```powershell
crabforge-cli agent antigravity '<model-id>'
```

Crabforge uses `agy --settings` to configure Gemini API key mode and select the model for this session. It passes the gateway key and client root through `GEMINI_API_KEY` and `GOOGLE_GEMINI_BASE_URL`. You can pass additional Antigravity flags after `--`. [Gemini API key mode](https://antigravity.google/docs/install)

Project instructions use `AGENTS.md`. MCP, hooks, and subagents use Antigravity’s `.agents` workspace structure. Global hooks, skills, and subagents use `~/.gemini/config`. Supported MCP transports are stdio and Streamable HTTP. [Configuration discovery](https://antigravity.google/docs/customization-discovery) · [MCP documentation](https://antigravity.google/docs/mcp)

On Windows, Antigravity CLI 1.5.20 loaded `AGENTS.md`, initialized and listed tools from a project Streamable HTTP MCP server, and streamed through a Gemini-compatible fixture with its own route attribution. It surfaced an upstream Gemini error and streamed successfully in the next session. The test verified that the native settings, project instructions, and MCP configuration files retained their original contents. The HTTP transport uses `serverUrl`. Historical SSE assignments remain readable, and new assignments use a supported transport.

## 简体中文

### 连接 Antigravity 桌面端

先保存固定的网关端口，再选择目录中的对话模型。例如，`crabforge-cli client-setup antigravity --model group/review:high` 使用 `review` 组，并请求高推理档位。未指定档位时默认选择中档，缺少中档时选择菜单中最低的一档。指定的档位不可用时，网关选择最接近的一档。完整模型名和密钥别名优先于档位后缀。

命令会同时准备 2.30 及以后版本的 `~/.gemini/config/config.json` 和 2.29 及以前版本的 `~/.antigravity/settings.json`。指定 `--file <路径>` 则仅更新该文件。写入前会核对网关和模型列表的管理记录，保留其他设置和 JSONC 注释。新版本与 `agy` 共用配置文件，组织策略和 `AGY_LLM_GATEWAY_*` 环境变量可能覆盖文件中的设置。

通过桌面进程的环境变量 `AGY_LLM_GATEWAY_API_KEY` 提供密钥，再重启应用。文件中保存网关地址、OpenAI 协议和模型选项。`models.listSource` 使用调用方密钥读取 `/agent/antigravity/v1/models?format=antigravity`。目录最多 32 项，`start` 为启动模型预留完整菜单，其他模型仅在空间足够时展开所有档位。路由组展示组内对话模型共同支持的图像输入能力和推理档位。保存的模型方案和精确指定的旧版选择器改用 `models.list`。

### 用 Antigravity 账号作为上游

安装 `agy` 1.5.18 或更新版本，在「供应商 → Antigravity 插件」中点击「连接」，在浏览器中完成 Google 授权。完成后，从右上角网关菜单进入「模型」，复制带供应商前缀的完整 ID。已有的 `antigravity-subscription` 配置继续使用原来的专用配置和「使用 Google 登录」入口。[原生 Antigravity 适配器](subscription-plugins.md#google-antigravity-1) · [Antigravity ACP 授权](https://antigravity.google/docs/ide/extensions/acp/#authentication)

Zig 适配器通过 ACP 流式返回普通文本，在专用工作区启用沙箱并拒绝 ACP 工具授权。客户端函数调用依赖模型遵循工具指令，具体执行由客户端负责。在 Windows 上，适配器可将当前用户配置的手动系统代理用于 `agy`。2026 年 11 月 30 日，解包后的 Windows x64 构建通过该代理，用一个 Google AI Pro 账号列出 11 个模型，并以 HTTP `200` 收到 `gemini-4-hydrogen` 的完整流式回复。ACP 未返回该账号的额度窗口。可用性取决于 Google 的地区资格、账号权益和额度。Plus、Ultra 及其他不受支持地区的环境仍待实测。[验证与 Magpie 对照](subscriptions.md#015-windows-x64-实机验证)

Antigravity 的地区和账号资格由 Google 判定。随包适配器读取网关进程的 `HTTPS_PROXY`、`HTTP_PROXY`、`ALL_PROXY` 和 `NO_PROXY`。在 Windows 上，某协议没有显式代理时也会读取系统手动代理。修改环境变量后需重启网关。代理决定连接路径，账号和地区资格仍由 Google 校验。[地区与第三方接入说明](https://antigravity.google/docs/faq/) · [服务条款](https://antigravity.google/terms)

Google 拒绝当前地区时，网关返回 `antigravity_unsupported_location`。在有序路由组中，如果提交前已知会被拒绝，网关可以换用已配置的备用上游。提交后收到拒绝时，本次请求结束，原生插件账号池会对该账号的所有模型冷却 30 秒。若希望独立于 Google 账号可用性，可配置受支持的 Gemini API 端点或本地模型，将完整模型 ID 或路由组 ID 传给 `crabforge-cli agent antigravity`。[网关配置](../CRABFORGE.md)

「读取模型」直接使用 ACP 的模型选择器。账号用量和额度路由另用 `/usage` 查询，最长等待 8 秒。缺少额度数据时按未知处理，ACP 模型仍可用。Magpie 也记录了官方 `agy` 两种运行模式返回不同资格结果的情况。[Magpie 额度读取行为](https://github.com/magpie-community/plugins/tree/main/packages/agy-cli#额度)

两个账号适配器都为 `agy` 提供独立配置，只传递允许的桌面和网络环境变量，并丢弃 ACP 诊断日志。Zig 适配器也丢弃查额度时的日志。账号目录拒绝符号链接和 Windows 目录联接。Unix 上账号目录仅所有者可访问，Windows 上账号文件继承数据目录的访问控制。遇到无效 ACP 帧时，网关会终止当前操作并返回通用错误。

内置 `antigravity-subscription` 路由会把同系列的 ACP 选择器合并为一个推理档位菜单。档位标签完整且互不重复时优先采用标签。未指定档位时，依次选择没有档位标签的基础 ID、高档、可用的最高档。单独提供的 `-tiered` 等选择器保留原始 ID，不显示独立的推理档位菜单。继续会话前会重新选择模型。提交前选择器被拒绝时可回退，提交后中断则结束该轮请求。

### 在 Antigravity CLI 中使用 Crabforge 模型

安装 Antigravity CLI 并将 `agy` 加入 `PATH`。启动 Crabforge 网关，从「模型」中复制模型 ID，在项目目录中运行上方命令。 [Antigravity 安装步骤](https://antigravity.google/docs/getting-started?tab=cli#download-and-install)

Crabforge 使用 `agy --settings` 为当前会话启用 Gemini API 密钥模式并选择模型，通过 `GEMINI_API_KEY` 和 `GOOGLE_GEMINI_BASE_URL` 传入网关密钥和客户端根地址。可在 `--` 后追加 Antigravity 参数。 [API 密钥认证](https://antigravity.google/docs/install)

项目指令使用 `AGENTS.md`。项目 MCP、钩子和子代理使用 `.agents` 配置目录。全局钩子、技能和子代理使用 `~/.gemini/config`。MCP 支持 stdio 和 Streamable HTTP。 [配置发现规则](https://antigravity.google/docs/customization-discovery) · [MCP 文档](https://antigravity.google/docs/mcp)

Windows 上的 Antigravity CLI 1.5.20 已加载 `AGENTS.md`，初始化项目的 Streamable HTTP MCP 服务器并获取工具列表，通过兼容 Gemini API 的夹具流式收取回复，且网关记录了对应客户端。上游 Gemini 错误会反馈给客户端，下一次会话可继续流式收取回复。测试确认原生设置、项目指令与 MCP 配置文件均保留原内容。HTTP 传输使用 `serverUrl`。历史 SSE 配置仍可读取，新配置使用受支持的传输方式。
