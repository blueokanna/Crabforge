# Connect Antigravity

[简体中文](#简体中文) · [Official CLI](https://github.com/google-antigravity/antigravity-cli) · [Installation](https://antigravity.google/docs/install/)

Install `agy` using [Google’s instructions](https://antigravity.google/docs/getting-started/). Run `agy --version` to check the installation. Crabforge prefers `%LOCALAPPDATA%\agy\bin` on Windows and `~/.local/bin` on macOS and Linux before searching `PATH`. Automatic detection skips known IDE launchers and checks the CLI version. Set `CRABFORGE_AGY` to the full CLI executable path for a custom installation.

## Use a Google account in the official CLI

Run `crabforge-cli agent agy` in your project or open **Providers → Antigravity CLI → Accounts and balances** and launch the CLI. Sign in through Google when prompted. This mode uses the official client’s own profile and works with the gateway stopped. The CLI and desktop launchers pass through a limited set of system, terminal, display, profile, proxy and certificate variables. Gateway overrides, API keys and Google application credentials stay out of the child environment. The `modelProvider` override applies only to this session.

Run `login`, `logout`, `usage` and `remote-control` in account mode. For example, `crabforge-cli agent agy -- remote-control status` checks the connection. A gateway launch with a model ID or `--saved` rejects these commands before passing a key to the client.

Select **Refresh usage** in the desktop account dialog to run the official `agy usage` command once. The dialog shows the client’s report and prompts you to open the CLI if sign-in is required. Closing the dialog stops a pending check. The result stays out of usage history and sync. Run `crabforge-cli agent agy -- usage --json` to check the account from a terminal. In the interactive client, `/usage` shows reported quotas and reset times and `/credits` shows AI credits. Availability depends on the account and region.

Google restricts personal Antigravity entitlements to permitted client use. Crabforge excludes these profiles from gateway inference, model aliases, routing groups and client catalogs. An older `antigravity-subscription` or `antigravity-plugin` profile can be inspected or signed out separately. Signing out of that isolated profile does not sign out of your normal CLI session. [Profile adapter](subscription-plugins.md#google-antigravity) · [Google FAQ](https://antigravity.google/docs/faq/) · [Terms](https://antigravity.google/terms)

## Use Antigravity CLI with a Crabforge model

Save a fixed port, start the gateway and copy a conversational model or group ID from **Models**. Substitute that ID in the launch command.

```powershell
crabforge-cli agent agy '<model-id>'
```

For one session, append an available effort to the ID, as in `crabforge-cli agent agy group/review:high`. The launcher checks exact IDs and recorded renames first. If `group/review:high` is already a model ID, use `crabforge-cli agent agy group/review -- --effort high` to request high effort on `group/review`. Both commands leave the saved choice intact.

Use one source for the reasoning level. The launcher rejects a repeated `--effort`, a level the model does not support, or an extra `--effort` with `--saved` or a generated effort suffix. A prompt such as `--print usage` is passed through as text.

To save a default, open **Quick client setup → Antigravity CLI → Write client configuration** or run the commands below. Substitute a listed model or group. Omit `--effort high` to let the model decide.

```powershell
crabforge-cli client-setup agy --model group/review --effort high
crabforge-cli agent agy --saved
```

`agy-gateway.json` in the Crabforge data directory holds the selection. Applying a named model profile pins its menu. Standalone setup follows the gateway catalog. The launcher checks the selection on every launch. A real model ID ending in `:high` takes precedence over a generated effort option. The saved choice applies only to `--saved`. Running `crabforge-cli agent agy` still opens Google account mode.

The launcher passes a temporary, credential-free menu of `gemini-api://` entries to `agy --settings`. Each supported effort is a separate option with a `thinkingLevel`. The child receives `GEMINI_API_KEY` and `GOOGLE_GEMINI_BASE_URL` in its environment. The gateway URL ends in `/agent/agy`. Extra CLI flags follow `--`. Options that change the selected model, settings or remote agent conflict with this mode. `antigravity` is an alias for `agy` in the `agent` command.

Antigravity and `agy` share `~/.gemini/config/GEMINI.md`. Open **Client connections → User instructions** for either client or run `crabforge-cli user-instructions agy --from instructions.md`. `--restore` restores the previous matching version. Publishing memory to this file makes global and `agy` notes available to both clients. [User instructions and backup imports](gateway-behavior.md#user-instructions)

To follow an existing Markdown file, choose **Instruction sets → Link a Markdown file** and enable updates when publishing the preview. Both clients see the same changes. **Stop automatic file updates** keeps the last published text in `GEMINI.md`.

Project instructions use `AGENTS.md`. Project MCP servers, hooks and subagents use `.agents`. Global hooks, skills and subagents use `~/.gemini/config`. Use stdio or Streamable HTTP with `serverUrl` for new MCP entries. [Configuration discovery](https://antigravity.google/docs/customization-discovery) · [MCP](https://antigravity.google/docs/mcp)

Windows tests with the official `agy` 1.5.30 and a local Gemini-compatible endpoint covered streaming, upstream rejection, recovery in a new session and project HTTP MCP discovery. The tests checked that native settings, project instructions and MCP files retained their original contents. The account-mode check used a fresh, signed-out profile.

## Connect Antigravity desktop

Run `crabforge-cli client-setup antigravity --model group/review:high` with your own listed model or group. The suffix selects a reasoning level. With no suffix, the gateway defaults to medium or the lowest displayed level if medium is unavailable. It fits an explicit request to the nearest supported level. Exact IDs and key aliases take precedence over suffixes.

Setup stages `~/.gemini/config/config.json` for 2.30 and later and `~/.antigravity/settings.json` for 2.29 and earlier. `--file <path>` targets one file. Setup checks ownership before replacing gateway or model settings and preserves unrelated values and JSONC comments. Recent versions share the new file with `agy`. Organization policies and `AGY_LLM_GATEWAY_*` variables may take precedence.

Set `AGY_LLM_GATEWAY_API_KEY` in the desktop process environment and restart Antigravity. The files store the URL, OpenAI protocol and model selection. `models.listSource` reads `/agent/antigravity/v1/models?format=antigravity` using the caller’s key. Within the 32-entry limit, `start` reserves the complete startup menu. Other menus expand only when all levels fit. Groups advertise image support and reasoning levels shared by their conversational members. Saved subsets and exact legacy selectors use `models.list`.

## 简体中文

按 [Google 官方步骤](https://antigravity.google/docs/getting-started/)安装 `agy`，用 `agy --version` 确认版本。Crabforge 优先检查 Windows 的 `%LOCALAPPDATA%\agy\bin` 或 macOS 和 Linux 的 `~/.local/bin`，再搜索 `PATH`。自动检测会跳过已知的 IDE 启动器并核对 CLI 版本。自定义安装时，可将 `CRABFORGE_AGY` 设为 CLI 可执行文件的完整路径。

### 在官方 CLI 中使用 Google 账号

在项目目录运行 `crabforge-cli agent agy`，或从「供应商 → Antigravity CLI → 账号与余额」打开官方客户端，按提示完成 Google 登录。此模式使用官方 CLI 自己的账号配置，无需启动网关。CLI 和桌面启动器只向子进程传递指定的系统、终端、显示、用户目录、代理与证书变量，排除网关覆盖项、API 密钥和 Google 应用凭据。`modelProvider` 设置仅在本次会话生效。

请在账号模式下使用 `login`、`logout`、`usage` 和 `remote-control`。例如，可用 `crabforge-cli agent agy -- remote-control status` 查看连接状态。指定模型 ID 或 `--saved` 时，启动器会在传递网关密钥前拒绝这些命令。

在桌面端账号窗口点击「刷新用量」，Crabforge 会调用一次官方 `agy usage` 并展示报告。尚未登录时，窗口会提示你打开 CLI 登录。关闭窗口会停止正在进行的查询。查询结果不写入用量历史，也不参与同步。终端中可运行 `crabforge-cli agent agy -- usage --json`。交互会话中，`/usage` 显示可用额度和重置时间，`/credits` 显示 AI 积分。可用功能取决于账号和地区。

Google 对个人权益的使用范围有限制。Crabforge 将此类账号排除在网关推理、模型别名、路由组和客户端模型目录之外。已有的 `antigravity-subscription` 和 `antigravity-plugin` 独立配置仍可检查和退出登录。退出旧配置中的账号不会退出日常使用的 CLI 会话。[账号适配器](subscription-plugins.md#google-antigravity-1) · [Google 常见问题](https://antigravity.google/docs/faq/) · [服务条款](https://antigravity.google/terms)

### 在 Antigravity CLI 中使用 Crabforge 模型

保存固定端口并启动网关，从「模型」复制对话模型或路由组的完整 ID，在项目目录中运行 `crabforge-cli agent agy '<模型 ID>'`。

仅为本次会话指定推理强度时，可在 ID 后加上支持的档位，例如 `crabforge-cli agent agy group/review:high`。启动器优先匹配完整 ID 及其重命名记录。如果 `group/review:high` 已是模型 ID，可用 `crabforge-cli agent agy group/review -- --effort high` 为 `group/review` 指定高强度。两种方式都会保留已保存的选择。

每次启动只指定一次推理强度。如果重复传入 `--effort`、指定模型不支持的档位，或在 `--saved`、推理档位后缀之外再传入 `--effort`，启动器会报错。`--print usage` 中的 `usage` 会作为提示词传给模型。

在「快速连接客户端 → Antigravity CLI → 写入客户端配置」中保存默认模型，或运行以下命令。请将 `group/review` 换成本机已列出的模型或路由组。省略 `--effort high` 时由模型自行决定推理强度。

```powershell
crabforge-cli client-setup agy --model group/review --effort high
crabforge-cli agent agy --saved
```

Crabforge 将选择保存到数据目录的 `agy-gateway.json`。应用命名方案会固定模型列表，单独设置则跟随网关目录。启动时会重新校验选择。真实模型 ID 以 `:high` 结尾时，优先保留其原义。只有 `--saved` 会使用已保存的选择。直接运行 `crabforge-cli agent agy` 仍会打开 Google 账号模式。

启动器通过 `agy --settings` 传入不含凭据的临时 `gemini-api://` 模型菜单，每个支持的推理档位都有对应的 `thinkingLevel`。子进程通过 `GEMINI_API_KEY` 和 `GOOGLE_GEMINI_BASE_URL` 接收网关密钥与以 `/agent/agy` 结尾的地址。可在 `--` 后追加 CLI 参数。覆盖所选模型、设置或远程代理的参数会导致启动失败。在 `agent` 命令中，`antigravity` 是 `agy` 的别名。

Antigravity 和 `agy` 共用 `~/.gemini/config/GEMINI.md`。在「客户端连接」中任选一个客户端，打开「用户指令」编辑，或运行 `crabforge-cli user-instructions agy --from instructions.md`。使用 `--restore` 可恢复与当前修订匹配的上一版文件。发布到这里的全局记忆和 `agy` 专属记忆摘要对两个客户端都可见。[用户指令和备份导入](../CRABFORGE.md#用户指令)

要沿用已有的 Markdown 文件，可选择「指令集 → 关联 Markdown 文件」，在发布预览中开启自动更新。两个客户端会同时收到更新。选择「停止自动更新关联文件」后，`GEMINI.md` 会保留上次发布的正文。

项目指令使用 `AGENTS.md`，项目 MCP、钩子和子代理使用 `.agents`，全局钩子、技能和子代理使用 `~/.gemini/config`。新建 MCP 条目可选 stdio 或使用 `serverUrl` 的 Streamable HTTP。[配置发现规则](https://antigravity.google/docs/customization-discovery) · [MCP](https://antigravity.google/docs/mcp)

Windows 测试使用官方 `agy` 1.5.30 和本机 Gemini 兼容端点，验证了流式回复、上游拒绝、下一次会话恢复和项目 HTTP MCP 发现，并核对了原生设置、项目指令和 MCP 配置文件的内容。账号模式使用全新的未登录配置验证。

### 连接 Antigravity 桌面端

用自己的模型或组 ID 运行 `crabforge-cli client-setup antigravity --model group/review:high`。后缀指定推理档位。未指定时默认选择中档，缺少中档时选择菜单中最低的一档。指定的档位不可用时，网关选择最接近的一档。完整模型 ID 和密钥别名优先于档位后缀。

命令同时准备 2.30 及以后版本的 `~/.gemini/config/config.json` 和 2.29 及以前版本的 `~/.antigravity/settings.json`。指定 `--file <路径>` 可仅更新该文件。写入前会核对网关和模型列表的管理记录，保留其他设置和 JSONC 注释。新版本与 `agy` 共用配置文件，组织策略和 `AGY_LLM_GATEWAY_*` 环境变量可能覆盖文件中的设置。

通过桌面进程的环境变量 `AGY_LLM_GATEWAY_API_KEY` 提供密钥，再重启 Antigravity。文件中保存网关地址、OpenAI 协议和模型选项。`models.listSource` 使用调用方密钥读取 `/agent/antigravity/v1/models?format=antigravity`。目录最多 32 项，`start` 为启动模型预留完整菜单，其他模型仅在空间足够时展开所有档位。路由组展示组内对话模型共同支持的图像输入能力和推理档位。保存的模型方案和精确指定的旧版选择器使用 `models.list`。
