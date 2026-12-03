# Crabforge 本地 Harness

在桌面打开「本地智能体」，选择模型或路由组，也可以运行 `crabforge-cli local-agent <模型或路由组ID>`。可以授权一个工作区并选择已安装的技能。更换模型、工作区或技能时，新建会话。

Harness 把用户消息、已完成的会话记录和本轮可用的工具交给主模型。主模型可以直接作答，也可以提出工具请求。Harness 先检查整批调用的 ID、工具名称、工作区相对路径和技能权限，再执行只读操作。文件和目录访问被限定在选定工作区，技能读取限定在本次会话的选择。参数等价的调用复用本轮结果，重复的调用 ID 会终止本轮。

工具结果作为数据回传主模型。每批最多四个调用，单次请求最多六批工具往返，回合预算为 10 分钟。生成完成才提交会话记录。点击「停止回复」或遇到失败时，保留上次成功的会话。单次文件读取上限 8 KiB，模型请求上限 128 KiB。上下文变长时从最早的完整回合开始裁剪，当前回合的工具调用与结果始终成对保留。

在主模型下拉框选择已验证的网页模型，即可用网页模型直接驱动 Harness。该网站会收到对话、工具定义及本次授权读取的结果。每次只请求一个函数，后续请求根据历史校验续接对应的网页会话。只想咨询网页时，选择独立的网页咨询模型并输入 `/web <问题>`，咨询请求只发送这一条问题。主路由也支持 API、订阅适配器和 GGUF。路由组仅使用直接路由的非浏览器成员。

在某个服务未开放的地区，可选用已获授权的区域端点，或者在本机运行 GGUF。若要在上游不可用时继续工作，将合适的 API 或本地模型加入显式路由组。Harness 按组内设置路由，组中可用的成员可能收到完整的模型请求，包括已读取的工具结果。[供应商与客户端](subscriptions.md#订阅与客户端)

## Local Harness

Open **Local agent** and choose a configured model or route group. From the CLI, run `crabforge-cli local-agent <provider/model or group/name>`. You can grant read access to a workspace and select installed skills for the session. Start a new session to change these selections.

The Harness sends the user's message, completed conversation history and available tools to the primary model. The model can answer or request tools. The Harness validates the entire batch before any reads, including call IDs, tool names, workspace-relative paths and access to selected skills. Equivalent calls reuse the result within the turn. A repeated call ID ends the turn.

The model receives tool results as data. A turn permits six batches of up to four calls and has a ten-minute deadline. A file read can return up to 8 KiB and a model request can contain up to 128 KiB. The session commits history after a completed answer. **Stop response** and failed turns preserve the preceding conversation. When the context grows, the Harness drops the oldest completed turns while keeping calls and results together.

Select a verified browser model as the primary model to run the Harness with that website. It can receive the conversation, available tools and results from the files and skills you allow. The Harness requests one tool at a time and continues the browser conversation when its history matches. For a separate consultation, select a web consultation model and enter `/web <question>`. That request contains only the question. Primary routes can also use a GGUF model, an API, a subscription adapter or an explicitly configured route group. The group must use direct model routing and its configured members must use non-browser backends. [Provider and client setup](subscriptions.md)
