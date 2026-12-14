# Crabforge 本地 Harness

在桌面打开「本地智能体」，选择模型或路由组，也可以运行 `crabforge-cli local-agent <模型或路由组ID>`。可以授权一个工作区并选择已安装的技能。更换模型、工作区或技能时，新建会话。

Harness 把用户消息、已完成的会话记录和本轮可用的工具交给主模型。主模型可以直接作答，也可以提出工具请求。Harness 先检查整批调用的 ID、工具名称、工作区相对路径和技能权限，再执行只读操作。文件和目录访问被限定在选定工作区，技能读取限定在本次会话的选择。参数等价的调用复用本轮结果，重复的调用 ID 会终止本轮。

工具结果作为数据回传主模型。每批最多四个调用，单次请求最多六批工具往返，回合预算为 10 分钟。生成完成才提交会话记录。点击「停止回复」或遇到失败时，保留上次成功的会话。单次文件读取上限 8 KiB，模型请求上限 128 KiB。上下文变长时从最早的完整回合开始裁剪，当前回合的工具调用与结果始终成对保留。

在主模型下拉框选择已验证的网页模型，即可用网页模型直接驱动 Harness。该网站会收到对话、工具定义及本次授权读取的结果。每次只请求一个函数，后续请求根据历史校验续接对应的网页会话。只想咨询网页时，选择独立的网页咨询模型并输入 `/web <问题>`，咨询请求只发送这一条问题。主路由也支持 API、订阅适配器和 GGUF。路由组仅使用直接路由的非浏览器成员。

在某个服务未开放的地区，可选用已获授权的区域端点，或者在本机运行 GGUF。若要在上游不可用时继续工作，将合适的 API 或本地模型加入显式路由组。Harness 按组内设置路由，组中可用的成员可能收到完整的模型请求，包括已读取的工具结果。[供应商与客户端](subscriptions.md#订阅与客户端)

### 手动网页审阅

在「供应商 → 本地智能体」选择 GGUF、API、订阅适配器或显式非网页路由组。启动会话，打开「网页审阅」。该流程无需配置网页供应商或 ChromeDriver，也不会读取浏览器 Cookie、请求头或登录状态。网站原有额度与使用条款仍然适用。

1. 填写目标（2 KiB）、最多两段主动选取的源码（每段 4 KiB）及可选的回复格式（1 KiB）。上限按 UTF-8 字节计算，预览总量最多 12 KiB。
2. 选择「预览」。应用会遮盖常见密钥、认证头、邮箱及部分本机路径。自动检测可能遗漏业务数据和自定义凭据。核对预览后再点击「复制请求」，在个人浏览器中自行提交。剪贴板历史和跨设备同步由操作系统管理。
3. 粘贴网页回复（最多 32 KiB），选择「导入并继续」。主模型收到脱敏请求、可用的会话历史、当前步骤及作为不可信资料的回复。该次推理关闭工具调用，后续对话仅保留审阅问题和主模型结论。选择「跳过网页审阅」时，主模型直接处理请求，忽略网页回复。
4. 「暂停」允许关闭窗口。恢复时使用同一数据目录、主模型或路由组、工作区和技能选择。每种配置保留一个待处理审阅。更换上游地址后无法载入原审阅。进度存储在 `harness-reviews` 私有目录，在 Windows 上使用当前用户的 DPAPI，在 Linux 和 macOS 上使用本机密钥与 AES-GCM。完成或丢弃审阅会删除对应记录。

预览只包含显式提供的审阅内容。检查点另存本地历史和已完成的工具结果，最多 512 KiB。需要跨进程保留当前步骤时，先生成审阅预览。Harness 仅提供受限的读取工具，构建和测试仍在本地开发环境运行。

在交互式命令行中，模型请求期间按 `Ctrl+C` 可取消当前回合并保留会话，输入 `/exit` 退出。普通回合遇到错误或取消后，在同一会话重发相同消息会复用已完成的读取。改发其他消息会开始新回合。若已导入网页回复，使用 `/review` 查看恢复命令。

| 交互命令 | 行为 |
| --- | --- |
| `/review <目标>` | 准备并保存短请求。也接受下方 JSON 格式。 |
| `/review` | 显示待处理预览和操作 ID。 |
| `/reply <id> <回复>` | 保存脱敏回复并请求主模型。 |
| `/resume <id>` | 用已导入的回复重试主模型，可能再次计费。 |
| `/skip <id>` | 交由主模型直接处理。 |
| `/discard <id>` | 删除待处理审阅，不发送模型请求。 |

## Local Harness

Open **Local agent** and choose a configured model or route group. From the CLI, run `crabforge-cli local-agent <provider/model or group/name>`. You can grant read access to a workspace and select installed skills for the session. Start a new session to change these selections.

The Harness sends the user's message, completed conversation history and available tools to the primary model. The model can answer or request tools. The Harness validates the entire batch before any reads, including call IDs, tool names, workspace-relative paths and access to selected skills. Equivalent calls reuse the result within the turn. A repeated call ID ends the turn.

The model receives tool results as data. A turn permits six batches of up to four calls and has a ten-minute deadline. A file read can return up to 8 KiB and a model request can contain up to 128 KiB. The session commits history after a completed answer. **Stop response** and failed turns preserve the preceding conversation. When the context grows, the Harness drops the oldest completed turns while keeping calls and results together.

Select a verified browser model as the primary model to run the Harness with that website. It can receive the conversation, available tools and results from the files and skills you allow. The Harness requests one tool at a time and continues the browser conversation when its history matches. For a separate consultation, select a web consultation model and enter `/web <question>`. That request contains only the question. Primary routes can also use a GGUF model, an API, a subscription adapter or an explicitly configured route group. The group must use direct model routing and its configured members must use non-browser backends. [Provider and client setup](subscriptions.md)

### Manual web review

Select a non-browser primary model under **Providers → Local agent**, start the session and open **Web review**. The workflow requires no driver, managed web provider, browser cookies or saved sign-in state. The website’s quota and terms still apply.

1. Supply a goal (2 KiB), up to two selected excerpts (4 KiB each) and an optional response format (1 KiB). Limits use UTF-8 bytes. The complete preview is limited to 12 KiB.
2. Check the preview for confidential material. Masking covers common credentials, authentication headers, email addresses and some local paths. Custom secrets and business data can escape detection. **Copy request** places only the preview on the system clipboard. Check clipboard history and sync settings before sharing. Submit the brief in your own browser.
3. Paste the response (32 KiB maximum) and select **Import and continue**. The primary model receives the brief, available session context, completed steps and the masked answer as untrusted reference material. Tools are disabled for this request. Future turns retain the brief and primary model’s conclusion. **Skip web review** omits the web response.
4. **Pause** preserves one review per configuration. Use the same data directory, route, workspace and skills to reopen it. Changing the upstream endpoint prevents recovery under the new identity. Checkpoints include local history and tool results, are capped at 512 KiB and remain under `harness-reviews` until completion or discard. Windows uses user-scoped DPAPI. Linux and macOS use AES-GCM with a local key.

In the interactive CLI, press `Ctrl+C` during inference to cancel the current turn and keep the session open. Enter `/exit` to quit. After a normal turn fails or is cancelled, repeating the same message within the session reuses completed reads. A different message begins a new turn. If a web reply has already been imported, enter `/review` to see the recovery commands.

Generate a review preview before closing the session to retain the current step across restarts. Run builds and tests in the local development environment. The Harness exposes only scoped read tools.

| Command | Action |
| --- | --- |
| `/review <goal>` | Prepare a brief using plain text or the JSON form below. |
| `/review` | Display the pending brief and its ID. |
| `/reply <id> <answer>` | Save the masked answer and request synthesis. |
| `/resume <id>` | Retry synthesis using the saved answer. Another charge is possible. |
| `/skip <id>` | Proceed directly with the primary model. |
| `/discard <id>` | Delete the pending review without contacting a model. |

[Windows 审阅预览](screenshots/windows-0.1.8/review-zh.png) · [Windows review preview](screenshots/windows-0.1.8/review-en.png)

截图来自 Windows 集成测试，使用本机回环模型和测试片段。The Windows integration test uses a loopback model and a test excerpt.

### CLI · 多行输入与输出 / Multiline input and output

`crabforge-cli local-agent <provider/model> -` 从标准输入读取一条完整消息，适合传递多行回复。预览写入标准输出，操作 ID 和提示写入标准错误。避免将敏感内容写入命令行参数或 shell 历史。

Use `-` to read one complete message from standard input. The preview goes to stdout. The review ID and instructions go to stderr. Keep sensitive data out of command arguments and shell history.

```text
/review {"goal":"Check cancellation during retries","excerpts":["let reply = client.send(request).await?;"],"format":"List failure modes and a test for each."}
```

[API retry budgets](gateway-behavior.md) · [网页反代与订阅](subscriptions.md#验证网页登录)
