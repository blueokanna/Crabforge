# Connect Antigravity CLI

## Use an Antigravity account as an upstream

Install `agy` 1.5.17 or later and select **Providers → Sign in with Google**. `agy acp` opens Google’s authorization page and stores its credentials in the managed profile under `CRABFORGE_HOME/antigravity-subscription`. You can cancel sign-in from the provider card. Copy a model ID from **Models** when authorization finishes. [Antigravity ACP authentication](https://antigravity.google/docs/ide/extensions/acp/#authentication)

The gateway requests text through an ACP session and returns its response when the turn completes. It denies ACP tool permission requests and runs `agy` with a dedicated workspace, sandbox flags and tool restrictions. Client-side function calls depend on the model following the tool instructions and execute in the client. The account route was checked with the official Windows `agy` 1.5.20 through unauthenticated ACP startup and with a local fixture for authenticated turns.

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

安装 `agy` 1.5.17 或更新版本，在「供应商」中点击「使用 Google 登录」。`agy acp` 打开 Google 的授权页，并将凭据保存在 `CRABFORGE_HOME/antigravity-subscription` 下的专用配置。可以在供应商卡片中取消登录。授权结束后，在「模型」页复制模型 ID。[Antigravity ACP 授权](https://antigravity.google/docs/ide/extensions/acp/#authentication)

网关通过 ACP 会话发送文本请求，在该轮完成后返回结果。网关拒绝 ACP 工具授权请求，并为 `agy` 设置专用工作目录、沙箱和工具限制。客户端函数调用依赖模型遵循工具指令，具体执行由客户端负责。账号路由已用官方 Windows `agy` 1.5.20 验证未登录启动，并用本地夹具验证授权后对话。

### 在 Antigravity CLI 中使用 Crabforge 模型

安装 Antigravity CLI 并将 `agy` 加入 `PATH`。启动 Crabforge 网关，从「模型」中复制模型 ID，在项目目录中运行上方命令。 [Antigravity 安装步骤](https://antigravity.google/docs/getting-started?tab=cli#download-and-install)

Crabforge 使用 `agy --settings` 为当前会话启用 Gemini API 密钥模式并选择模型，通过 `GEMINI_API_KEY` 和 `GOOGLE_GEMINI_BASE_URL` 传入网关密钥和客户端根地址。可在 `--` 后追加 Antigravity 参数。 [API 密钥认证](https://antigravity.google/docs/install)

项目指令使用 `AGENTS.md`。项目 MCP、钩子和子代理使用 `.agents` 配置目录。全局钩子、技能和子代理使用 `~/.gemini/config`。MCP 支持 stdio 和 Streamable HTTP。 [配置发现规则](https://antigravity.google/docs/customization-discovery) · [MCP 文档](https://antigravity.google/docs/mcp)

Windows 上的 Antigravity CLI 1.5.20 已加载 `AGENTS.md`，初始化项目的 Streamable HTTP MCP 服务器并获取工具列表，通过兼容 Gemini API 的夹具流式收取回复，且网关记录了对应客户端。上游 Gemini 错误会反馈给客户端，下一次会话可继续流式收取回复。测试确认原生设置、项目指令与 MCP 配置文件均保留原内容。HTTP 传输使用 `serverUrl`。历史 SSE 配置仍可读取，新配置使用受支持的传输方式。
