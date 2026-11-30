# Connect Antigravity CLI

## Use an Antigravity account as an upstream

Install `agy` 1.5.18 or later and select **Providers → Antigravity plugin → Connect**. Google authorization opens in a browser. When it finishes, open **Models** from the top-right gateway menu and copy the qualified ID. Existing `antigravity-subscription` configurations use their original dedicated profile and the **Sign in with Google** entry. [Native Antigravity adapter](subscription-plugins.md#google-antigravity) · [Antigravity ACP authentication](https://antigravity.google/docs/ide/extensions/acp/#authentication)

The Zig adapter streams plain text through ACP. It runs `agy` in a dedicated workspace with the sandbox enabled and denies ACP tool permission requests. Client-side function calls depend on the model following the tool instructions and execute in the client. On Windows, the adapter can use the current user’s manual system proxy for `agy`. On November 30, 2026, an unpacked Windows x64 build used that proxy with one Google AI Pro account to list 11 models and stream a complete `gemini-4-hydrogen` response over HTTP `200`. ACP exposed no quota windows for that account. Access depends on Google’s regional eligibility, account entitlement, and quota. Plus, Ultra, and other unsupported-region setups still need live verification. [Verification and Magpie comparison](subscriptions.md#015-verification-on-windows-x64)

Google limits Antigravity to its listed countries and territories. Its terms prohibit third-party OAuth access and allow account suspension or termination for violations. Google recommends Gemini Enterprise or a Google AI Studio API key for third-party Gemini clients. [Regional availability and third-party access](https://antigravity.google/docs/faq/) · [Terms of Service](https://antigravity.google/terms)

Magpie’s `agy-cli` plugin documents accounts for which ACP serves the paid tier while print mode refuses a regional tier. Its terminal quota fallback is available on POSIX systems. On Windows, Crabforge keeps the ACP catalog available when `/usage` fails or exceeds the eight-second probe window. [Magpie quota behavior](https://github.com/magpie-community/plugins/tree/main/packages/agy-cli#usage-quota)

## Use Antigravity CLI with a Crabforge model

Install Antigravity CLI and put `agy` on `PATH`. Start the Crabforge gateway and copy a model ID from **Models**. From your project directory, launch the client with the model ID you copied. [Antigravity installation](https://antigravity.google/docs/getting-started?tab=cli#download-and-install)

```powershell
crabforge-cli agent antigravity '<model-id>'
```

Crabforge uses `agy --settings` to configure Gemini API key mode and select the model for this session. It passes the gateway key and client root through `GEMINI_API_KEY` and `GOOGLE_GEMINI_BASE_URL`. You can pass additional Antigravity flags after `--`. [Gemini API key mode](https://antigravity.google/docs/install)

Project instructions use `AGENTS.md`. MCP, hooks, and subagents use Antigravity’s `.agents` workspace structure. Global hooks, skills, and subagents use `~/.gemini/config`. Supported MCP transports are stdio and Streamable HTTP. [Configuration discovery](https://antigravity.google/docs/customization-discovery) · [MCP documentation](https://antigravity.google/docs/mcp)

On Windows, Antigravity CLI 1.5.20 loaded `AGENTS.md`, initialized and listed tools from a project Streamable HTTP MCP server, and streamed through a Gemini-compatible fixture with its own route attribution. It surfaced an upstream Gemini error and streamed successfully in the next session. The test verified that the native settings, project instructions, and MCP configuration files retained their original contents. The HTTP transport uses `serverUrl`. Historical SSE assignments remain readable, and new assignments use a supported transport.

## 简体中文

### 用 Antigravity 账号作为上游

安装 `agy` 1.5.18 或更新版本，在「供应商 → Antigravity 插件」中点击「连接」，在浏览器中完成 Google 授权。完成后，从右上角网关菜单进入「模型」，复制带供应商前缀的完整 ID。已有的 `antigravity-subscription` 配置继续使用原来的专用配置和「使用 Google 登录」入口。[原生 Antigravity 适配器](subscription-plugins.md#google-antigravity-1) · [Antigravity ACP 授权](https://antigravity.google/docs/ide/extensions/acp/#authentication)

Zig 适配器通过 ACP 流式返回普通文本，在专用工作区启用沙箱并拒绝 ACP 工具授权。客户端函数调用依赖模型遵循工具指令，具体执行由客户端负责。在 Windows 上，适配器可将当前用户配置的手动系统代理用于 `agy`。2026 年 11 月 30 日，解包后的 Windows x64 构建通过该代理，用一个 Google AI Pro 账号列出 11 个模型，并以 HTTP `200` 收到 `gemini-4-hydrogen` 的完整流式回复。ACP 未返回该账号的额度窗口。可用性取决于 Google 的地区资格、账号权益和额度。Plus、Ultra 及其他不受支持地区的环境仍待实测。[验证与 Magpie 对照](subscriptions.md#015-windows-x64-实机验证)

Google 将 Antigravity 的可用范围限定在官方列出的国家和地区。服务条款禁止第三方通过 OAuth 接入，违规可能导致账号停用或终止。Google 建议第三方 Gemini 客户端使用 Gemini Enterprise 或 Google AI Studio API 密钥。[地区与第三方接入说明](https://antigravity.google/docs/faq/) · [服务条款](https://antigravity.google/terms)

Magpie 的 `agy-cli` 插件记录过 ACP 可用付费档位、非交互模式却因地区档位被拒的情况。其终端额度兜底可在 POSIX 系统使用。在 Windows 上，`/usage` 失败或超过八秒时，Crabforge 仍保留 ACP 返回的模型目录。[Magpie 额度读取行为](https://github.com/magpie-community/plugins/tree/main/packages/agy-cli#usage-quota)

### 在 Antigravity CLI 中使用 Crabforge 模型

安装 Antigravity CLI 并将 `agy` 加入 `PATH`。启动 Crabforge 网关，从「模型」中复制模型 ID，在项目目录中运行上方命令。 [Antigravity 安装步骤](https://antigravity.google/docs/getting-started?tab=cli#download-and-install)

Crabforge 使用 `agy --settings` 为当前会话启用 Gemini API 密钥模式并选择模型，通过 `GEMINI_API_KEY` 和 `GOOGLE_GEMINI_BASE_URL` 传入网关密钥和客户端根地址。可在 `--` 后追加 Antigravity 参数。 [API 密钥认证](https://antigravity.google/docs/install)

项目指令使用 `AGENTS.md`。项目 MCP、钩子和子代理使用 `.agents` 配置目录。全局钩子、技能和子代理使用 `~/.gemini/config`。MCP 支持 stdio 和 Streamable HTTP。 [配置发现规则](https://antigravity.google/docs/customization-discovery) · [MCP 文档](https://antigravity.google/docs/mcp)

Windows 上的 Antigravity CLI 1.5.20 已加载 `AGENTS.md`，初始化项目的 Streamable HTTP MCP 服务器并获取工具列表，通过兼容 Gemini API 的夹具流式收取回复，且网关记录了对应客户端。上游 Gemini 错误会反馈给客户端，下一次会话可继续流式收取回复。测试确认原生设置、项目指令与 MCP 配置文件均保留原内容。HTTP 传输使用 `serverUrl`。历史 SSE 配置仍可读取，新配置使用受支持的传输方式。
