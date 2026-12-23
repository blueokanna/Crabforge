<p align="center"><img src="assets/crabforge-mark.png" width="88" alt="Crabforge 标志"></p>

<h1 align="center">Crabforge</h1>

<p align="center">统一接入模型 API、订阅账号与 GGUF 推理的本地网关</p>

<p align="center">
  <a href="https://github.com/blueokanna/Crabforge/releases/latest">下载</a> ·
  <a href="docs/windows-release.md">验证 Windows 软件包</a> ·
  <a href="README.md">English</a>
</p>

Crabforge 通过统一的鉴权 HTTP 网关接入模型 API、订阅账号和本地 GGUF 推理。客户端可用 `供应商/模型` 指定上游，或用 `group/组名` 应用路由策略。桌面控制台与 CLI 共用 Rust 网关、模型目录和配置目录。

网关支持 OpenAI Chat Completions、Responses、Anthropic Messages 和 Gemini Developer API，优先转发原生协议请求，并为支持的生成请求提供协议转换。工具调用、推理控制、媒体生成和用量统计的可用性取决于上游模型与接口。

![Windows 路由页中的一次请求与两次上游尝试](docs/screenshots/windows-0.1.8/routes-zh.png)

*Crabforge 0.1.8 在 Windows 上的本地集成测试。首个上游返回 HTTP 503，第二个上游返回流式响应。*

## 安装

当前源码中的 Rust 工作区与桌面资源包版本为 `0.1.9`，Flutter 应用版本为 `0.1.9+1`。安装已发布的版本时，请从同一发行版下载软件包和对应的 `.sha256` 文件，并查阅该版本 Git 标签下的文档。[发行记录](https://github.com/blueokanna/Crabforge/releases)

| 平台 | 软件包或启动入口 |
| --- | --- |
| Windows x64 | 便携 EXE、MSI 或安装 EXE。软件包包含 `crabforge-cli.exe` 及旧名称 `carbforge-cli.exe`。 |
| Linux x64 | 解压后运行 `crabforge/crabforge`。 |
| macOS arm64 | 从源码构建，或手动启用 macOS 工作流。解压后打开 `crabforge/Crabforge.app`。 |

## 接入已有的 ChatGPT 订阅

使用 ChatGPT 账号登录 Codex。在「供应商 → 添加供应商 → ChatGPT 订阅 · Codex」中选择「添加已有订阅」。Crabforge 通过官方 App Server 核验账号并加载可用模型。「订阅用量」显示 OpenAI 返回的额度窗口。「断开」只解除关联，Codex 保持登录。独立授权可选择「连接 ChatGPT」或「使用设备码」。

该路由仅允许本机所有者密钥访问。使用 API 密钥登录的 Codex 账号无法接入个人订阅。若自动识别失败，将 `CRABFORGE_CODEX` 指向官方 CLI 可执行文件并重启 Crabforge。[识别路径与授权机制](docs/subscriptions.md#连接-chatgpt-订阅)

[本机 Codex 登录识别](docs/screenshots/windows-0.1.8/subscriptions-zh.png) · [六个 Zig 插件](docs/screenshots/windows-0.1.8/plugins-zh.png) · [手动网页审阅预览](docs/screenshots/windows-0.1.8/review-zh.png)

## 连接客户端

1. 打开「供应商 → 添加供应商」。按名称、ID 或主机名检索 API 目录，选择预设或填写兼容的 API 基址。在「API 密钥」中填写上游凭据，或在「高级设置」中指定其环境变量。
2. 点击「读取模型目录」，也可手动填写供应商公布的模型 ID，然后保存。
3. 在「网关」页点击「启动网关」和「复制客户端密钥」。从网关菜单打开「模型」，复制完整模型 ID。
4. 在客户端填写网关地址、客户端密钥和模型 ID。兼容 OpenAI 的接口默认使用 `http://127.0.0.1:3330/v1`，已有配置沿用保存的端口。

「供应商」列出已配置的上游，可按供应商 ID、主机或模型 ID 检索。关闭某个供应商的路由开关后，新请求会跳过该上游。「添加供应商」集中提供 API 目录、订阅接入和网页反代配置。

桌面网关启动后，可在软件包目录用 PowerShell 查询客户端可用的模型。仅使用命令行时，先在另一终端运行 `./crabforge-cli.exe serve`。

```powershell
$key = (./crabforge-cli.exe key).Trim()
Invoke-RestMethod 'http://127.0.0.1:3330/v1/models' `
  -Headers @{ Authorization = "Bearer $key" } |
  Select-Object -ExpandProperty data |
  Select-Object -ExpandProperty id
```

网关默认监听回环地址。浏览器客户端跨源访问时，需将来源加入允许列表。Windows 默认将配置和网关密钥保存在 `%LOCALAPPDATA%\com.blue.crabforge`。桌面端与 CLI 均可通过 `CRABFORGE_HOME` 指定绝对路径，CLI 还支持 `--data-dir`。

### 从 Magpie 导入供应商

执行 `crabforge-cli provider import-backup backup.bin --provider work --key-env work=WORK_API_KEY` 预览加密备份，按提示输入备份口令。备份中存有密钥的供应商需分别指定网关可读取的环境变量名。核对所选 ID 后，在原命令末尾加上 `--apply` 保存。

要一起导入有依赖关系的供应商和路由组，可执行 `crabforge-cli import-backup backup.bin --provider work --group review --key-env work=WORK_API_KEY`。可重复使用 `--provider` 和 `--group` 补齐依赖。省略其中一项时，默认选中该类全部条目。加上 `--settings` 会一并导入支持的网关设置。只预览这些设置时，执行 `crabforge-cli import-backup backup.bin --settings-only`。

## 路由与故障转移

路由组可以包含模型和其他路由组，通过模型 ID、目录匹配模式和请求规则选择成员。网关在转发前检查协议兼容性、成员启用状态及限流窗口。默认按列表顺序尝试。

「路由」显示当前网关进程最近的最多 128 条尝试记录。选择条目可查看客户端、上游、请求结果及已上报的用量。概览按请求去重，并单独统计额外尝试。启用本地用量历史后，可在「用量历史」中查看持久化统计。

### 供应商请求上限

在「供应商」页打开对应卡片的「请求上限」。每个账号或 API 密钥单独计数，所有模型和网关客户端共用该额度。例如，运行 `crabforge-cli provider concurrency work 2` 后，每个凭证最多同时处理两个请求。再运行 `crabforge-cli provider queue work 4 15`，每个凭证还可接受四个排队请求，每个请求最多等待 15 秒。首选账号繁忙时，路由组可选择其他符合条件的账号或模型。指定账号和严格会话绑定仍然生效。

用 `off` 解除上限，用 `default` 恢复并发上限的继承关系。账号单独设置、同时使用的账号数、会话数、每分钟请求数及 HTTP 429 响应详见[供应商请求上限](docs/gateway-behavior.md#provider-limits)。

### 路由模板

在「路由组 → 路由模板」中或运行 `crabforge-cli group templates`，可预览成员、分类器和缺少的条件。运行 `crabforge-cli group template smart "日常工作"` 创建路由组，显示名称可省略。客户端使用命令返回的组 ID。

| 模板 | 路由方式 |
| --- | --- |
| `smart` | 按任务复杂度分流。日常任务和对话压缩优先使用低价模型，复杂任务优先使用综合排名最高的模型。 |
| `thrifty` | 先尝试来自不同供应商的低价模型，最多两个，再回退到排名最高的模型。高推理强度请求优先使用排名最高的模型。 |
| `steady` | 按模型排名依次尝试，最多选择三家供应商。 |
| `plan` | 优先使用订阅和令牌套餐，最多选择三家供应商。 |
| `fast` | 根据实测流式响应速度排序，最多选择三家供应商。 |
| `even` | 对最后一个 `/` 后模型 ID 相同的供应商进行轮询，最多选择四家。 |

目录更新时，模板会重新选择成员。重命名或修改备注会保留自动更新。手动修改成员、策略、规则或分类器后，该组停止跟随模板。复制或分享得到的组独立保留当时的选择。详见[模板排序与刷新规则](docs/gateway-behavior.md#routing-templates)。

### 手动配置

| 策略 | `group set` 选项 | 选择规则 |
| --- | --- | --- |
| 顺序回退 | 省略策略参数 | 按列表顺序依次尝试。 |
| 轮询 | `--rotate` | 每轮更换首选成员。 |
| 加权轮询 | `--weight provider/model=3` | 按相对权重分配首次尝试，未指定的权重为 1。 |
| 手动选择 | `--pick provider/model` | 仅使用选定成员。原选择消失后默认使用首个成员。 |
| 最早重置优先 | `--quota smart` | 优先选择额度充足且较早重置的成员。上游提供周窗口时，先比较周额度重置时间。 |
| 用量最低优先 | `--quota usage` | 按适用窗口中的最高使用率升序排列，用量相同时比较近期流量。未知额度按未使用处理。 |
| 额度使用速率优先 | `--quota pace` | 比较距重置或到期前每小时可用的剩余额度。适用的短窗口可限制周额度使用速率。 |
| 按顺序用完额度 | `--quota drain` | 持续使用当前成员，额度耗尽后按列表顺序切换。 |
| 持续使用当前额度 | `--quota pace-drain` | 先按 `pace` 选择路由和账号，持续使用至请求失败、额度耗尽或不再满足条件。 |
| 最低价格优先 | `--quota cheap` | 先比较输入与输出单价之和，再比较缓存读取单价。价格未知的模型排在已知价格的模型之后。 |
| 免费模型优先 | `--quota free` | 先尝试零单价模型。免费和付费成员分别保留列表顺序。 |
| 免费额度到期优先 | `--quota expiring` | 先按到期时间使用免费套餐或零单价模型，再按 `smart` 选择付费成员。 |
| 免费额度优先，其次按价格 | `--quota free-cheap` | 免费额度的顺序与 `expiring` 相同，付费成员按当前价格排序。 |
| 最小上下文优先 | `--quota small` | 根据请求大小估算值，优先选择能够容纳请求的最小已知上下文窗口。 |
| 响应速度优先 | `--quota fast` | 比较近期流式请求的首段延迟和生成速率，定期尝试尚无测量数据的成员。 |
| 本地策略 | `--quota local/Pick` | 由已安装的[路由插件](CRABFORGE.md#本地路由插件)对可用成员排序。 |

以下命令将两个模型发布为 `group/review`。成员 ID 需与本机模型目录一致。

```sh
crabforge-cli group set review openai/gpt-4.1 deepseek/deepseek-chat --quota usage --stays auto --first-content 8 --patience 20
crabforge-cli group show review
crabforge-cli group share review
```

使用 `crabforge-cli routing-plugin install local ./routes.wasm` 安装编译后的 WebAssembly 路由模块。Crabforge 使用内嵌的 Rust 解释器执行模块，并限制内存和执行量。已有的独立 JavaScript 模块可通过同一命令安装，文件参数使用 `.mjs`。两种运行时均已内置，无需 Bun。`crabforge-cli routing-plugin list` 可查看运行时、策略名称和用量回调。路由组、网关密钥和订阅账号策略可引用区分大小写的策略名称。共享路由组时仅携带名称，模块和选项由各网关在本地保存。[WebAssembly 路由 ABI](docs/gateway-behavior.md#webassembly-routing-abi)

存在兼容的后备成员时，`--first-content` 限制等待首段有效流式内容的时间。心跳不会结束等待，显式结束事件和上游错误会保留。启用 `--patience` 后，普通 API 临时故障按 `Retry-After` 指定的有效时长等待。缺少有效等待时间时，从 2 秒开始指数退避，单次最多 30 秒。HTTP 429 携带有效等待时间时，后续请求也会避开该供应商下处于冷却期的模型。订阅插件独立维护账号级与模型级冷却状态。

客户端发送会话 ID 时，`--stays` 可设置[路由组的会话策略](docs/gateway-behavior.md#group-affinity)。`turn` 让同一轮的工具调用沿用原路由，`auto` 还会优先复用近期缓存，`session` 优先选择上次成功响应的模型和插件账号，`strict` 拒绝切换。`off` 关闭组级绑定。新建路由组时省略该参数，沿用供应商的默认行为。

持有网关主密钥的本机客户端可以查询账号、额度和会话路由。将 `/v1/crabforge/accounts` 返回的 `pin` 作为 `X-Crabforge-Account` 请求头的值，即可指定订阅账号或供应商 API 密钥。排除规则、授权检查和用量上限仍然生效。[本机查询接口](docs/gateway-behavior.md#local-gateway-queries)

自定义 HTTP 中转站可为不同推理档位提供独立 ID。Crabforge 会将兼容的 ID [合并为一个可选档位的模型](CRABFORGE.md#中转站推理档位)。已有的精确 ID 仍沿用各自的授权和预算。

### 上下文与输出上限

在「模型 → Token 上限与用量统计」中，可为单个模型或整个供应商设置上下文窗口和最大回复长度。清空字段可恢复继承。网关依次查找模型设置、供应商的 `*` 设置、供应商目录和内置的 models.dev 数据。`k` 和 `m` 分别表示一千和一百万个 token。

```sh
crabforge-cli model context "openai/*" 200k
crabforge-cli model output openai/gpt-4.1 32k
crabforge-cli group set review --context smallest --compact 150k
crabforge-cli model window opencode group/review=128k
```

路由组默认向客户端公布成员中最大的已知上下文窗口和最小的已知输出上限。组编辑器支持选择最小窗口、最大窗口或固定值。估算输入达到上游窗口的 95% 时，网关优先选择能够容纳请求的更大模型。客户端专属窗口和压缩阈值独立生效，实际路由仍按上游容量判断。[客户端目录与自动压缩](docs/gateway-behavior.md#client-catalogs-and-compaction)

## 客户端权限与预算

「网关 → 网关密钥」可为每个客户端单独签发凭据。自动生成的完整密钥仅显示一次。轮换密钥时保留 ID、权限和计数，变更从下一次请求起生效。为 `add` 或 `rotate` 指定 `--key -` 可从标准输入导入已有凭据。

```sh
crabforge-cli accounts --models
crabforge-cli gateway-key add Review --model group/review
crabforge-cli gateway-key list
crabforge-cli gateway-key limit <id> week --tokens 2m --cost 20
crabforge-cli gateway-key limit <id> add 5h --tokens 200k
crabforge-cli gateway-key limit <id> list
crabforge-cli gateway-key concurrency <id> 3
crabforge-cli gateway-key sessions <id> 8
crabforge-cli gateway-key redact <id> on
crabforge-cli gateway-key aliases <id> Daily=group/review
crabforge-cli gateway-key routing <id> free-cheap
crabforge-cli gateway-key tier <id> fast
crabforge-cli gateway-key issuer <id> on
crabforge-cli gateway-key issue --from <id> --ttl 30m --tokens 50k --json
```

在「网关密钥」中展开某把密钥，可设置模型别名、路由策略和 OpenAI 服务等级。上述设置让客户端在模型目录中选择 `Daily`，网关仍按 `group/review` 和实际选中的上游检查权限与预算。`routing` 仅覆盖直接请求的路由组，手动选择的成员优先。`tier fast` 在兼容的 Chat Completions 和 Responses 接口请求 `priority` 等级。[密钥级模型和路由设置](docs/gateway-behavior.md#per-key-model-and-routing-settings)

临时密钥的有效期为 1 分钟至 720 小时。子密钥继承签发方的当前权限，共享其预算。停用签发方后，其子密钥也无法使用。`--read-only` 仅允许查询自身用量、上限、请求状态和已授权的额度。已有密钥可通过 `gateway-key access <id> read-only` 切换为只读。[临时密钥](docs/gateway-behavior.md#temporary-credentials)

`concurrency` 限制并发请求数，到达上限后，新请求排队等待。`sessions` 限制活跃会话数，已有会话仍可继续。子密钥和签发方的上限同时生效。`GET /v1/crabforge/concurrency` 可查询执行中和排队中的请求。[并发与会话上限](docs/gateway-behavior.md#request-and-conversation-limits)

实时看板可使用未限制授权范围、未设置用量预算的长期只读密钥。先请求 `GET /v1/crabforge/route-events/snapshot`，再通过 `/v1/crabforge/route-events?after=<cursor>` 订阅事件。事件包含路由尝试、回退、首段内容到达时间和请求结束状态，不含提示词、回复正文和会话标识。[实时路由事件](docs/gateway-behavior.md#live-route-events)

可按模型、路由组、供应商账号或账号组授权。每个密钥最多同时启用五项上限。`GET /v1/crabforge/limit` 返回当前密钥的用量、预留量和剩余预算。计数依赖上游上报的用量，费用估算还需要可用的单价。并发请求可能导致最终用量超过上限。详见[权限与结算规则](docs/gateway-behavior.md#gateway-keys)。

账号组支持加密文件导入和导出，也可通过 WebDAV、S3、Azure Blob 或 GitHub 私有仓库双向同步。应用前可预览成员变更。导入和同步要求供应商凭据或订阅授权版本匹配。[账号组迁移](docs/gateway-behavior.md#account-group-transfer)

打开 `http://127.0.0.1:3330/me`，可查看当前密钥的模型列表、预算和已记录的用量，复制兼容 OpenAI 的客户端、Claude Code 和 Codex 配置。`gateway-key kinds <id> chat` 仅过滤模型列表。使用 `gateway-key models <id> none` 可禁止模型访问。Codex 可通过 `/v1/codex/models` 读取模型目录。

## 网络共享与 MCP

执行 `crabforge-cli sharing on --allow 192.168.1.0/24` 并重启网关后，HTTP 服务将在配置地址族的所有网络接口上监听。远程客户端需要单独签发的网关密钥。HTTP 以明文传输凭据，应将来源限制在可信网络内。执行 `sharing off` 并重启后恢复回环监听。

管理接口要求具名网关密钥具有管理权限，支持配置 HTTP 供应商、插件账号策略、路由组、密钥和账号组，也可发起 Codex 设备授权。[管理接口](docs/gateway-behavior.md#management-api)

执行 `crabforge-cli mcp-router on` 后，已认证的客户端可以调用 MCP 库中的工具，包括在网关主机上执行命令。启用前请配置 [MCP 权限](docs/gateway-behavior.md#mcp-router)。`gateway-key mcp <id> none` 禁止访问所有 MCP 服务，`files/read_file` 这类授权仅允许调用指定工具。MCP 路由和局域网共享默认关闭。

需要 OAuth 的共享 HTTPS 服务可在「项目 MCP → MCP 库」中选择[网页登录](CRABFORGE.md#登录远程-mcp-服务)。凭据在本机加密保存。登录期间，仅持有所有者密钥的本机客户端可通过网关调用该服务。

启用路由后，本机所有者可通过 `/mcp/crabforge/memory` 挂载[共享记忆](docs/gateway-behavior.md#shared-memory-over-mcp)。永久命名密钥需单独执行 `crabforge-cli gateway-key memory <id> on`。若密钥已限制 MCP 范围，还需将 `crabforge:memory` 或具体工具加入允许列表。临时密钥和只读密钥无法访问共享记忆。

通过 `/mcp/crabforge/web-search` [搜索和读取网页](CRABFORGE.md#通过-mcp-搜索和读取网页)。在「网络设置」中指定供应商或模型、使用 Kimi Code 或 GLM Coding Plan 套餐搜索，或组合多个搜索 API。设置「额外的搜索 API」后，可选择在供应商搜索之前或之后尝试独立 API 方案。`web_search` 返回搜索来源，`web_fetch` 读取公开网页，两项工具可独立授权。跨协议对话也能直接使用上游的网页搜索功能，无需启用 MCP。

当前搜索方案启用了 Tavily 时，设置 `CRABFORGE_TAVILY_API_KEY` 后，可在「供应商 → 账号与余额 → Tavily」或通过 `crabforge-cli provider usage search:tavily` 查看各密钥和所属账号的点数用量。

[Codex web.run](CRABFORGE.md#codex-webrun) 通过 `POST /v1/alpha/search` 调用搜索，使用网关密钥和 `crabforge:web-search/web_search` 权限。关闭 MCP 路由后仍可使用。缓存和索引查询不会回退到实时联网搜索。在「网络设置」中可为 Codex 和 MCP 配置最多八个按顺序尝试的备用搜索服务（`searcher_then`）。主服务额度耗尽、余额不足或受到限流且备用项均未成功时，网关还可尝试最多两家其他已授权供应商。

仅本次启动启用搜索时，运行 `crabforge-cli agent codex <模型 ID> --web-run live`。要写入 Codex 配置，可在「快速连接客户端 → Codex → 写入客户端配置」中选择「实时搜索」，或运行 `crabforge-cli client-setup codex --web-run live`。新配置默认关闭搜索（`off`）。选择 `cached` 时只使用兼容中转站的缓存。

本机所有者通过 [ChatGPT 订阅](docs/subscriptions.md#连接-chatgpt-订阅)使用搜索时，需在对话请求中声明网页搜索工具。搜索默认关闭，由官方 Codex App Server 在当前线程内执行，独立于 `--web-run` 和网关搜索方案。Responses 请求可在工具声明中设置 `external_web_access: false`，仅使用缓存。

开启「在对话中使用网关搜索」（`crabforge-cli mcp-router --search-all on`）后，Chat、Responses、Messages、Gemini 和 Codex `web.run` 中符合条件的实时搜索会使用已配置的方案。支持函数调用的对话模型即使没有内置网页搜索，也能使用该方案。每轮模型请求和搜索都可能单独计费。固定账号、缓存和索引查询仍走原路由。此选项默认关闭。

要在对话中使用 [DeepSeek Flash 网页读取](CRABFORGE.md#deepseek-flash-网页读取)，可在供应商设置中打开「允许 DeepSeek Flash 在搜索时读取网页」。该选项默认关闭。符合条件的对话使用该供应商的密钥和网页读取服务。

通过 `/mcp/crabforge/vision` 调用 `analyze_image` [识别图像](CRABFORGE.md#通过-mcp-识别图像)。在「网络设置」中指定模型，或执行 `crabforge-cli mcp-router --vision auto` 自动选择。每次调用均受模型权限、并发上限和预算约束。使用 `--vision off` 关闭工具。

通过 `/mcp/crabforge/image` [生成图像与视频](CRABFORGE.md#通过-mcp-生成图像与视频)。可在「网络设置」中分别选择默认模型，或执行 `crabforge-cli mcp-router on --image-gen auto --video-gen auto`。使用 `generation_result` 查询未完成的任务，下载文件时需使用提交任务的网关密钥。

要[搜索本机对话](CRABFORGE.md#通过-mcp-搜索本机会话)，请在「网络设置」中选择智能体，或执行 `crabforge-cli mcp-router on --sessions claude,codex`。使用本机所有者密钥连接 `/mcp/crabforge/sessions`。`crabforge-cli mcp sessions` 通过标准输入输出提供相同工具。默认未选中任何智能体。

通过[设置 MCP](CRABFORGE.md#通过-mcp-管理本机设置) 可查询模型目录、调整路由和搜索偏好，或为已连接的客户端切换模型。执行 `crabforge-cli mcp settings` 使用标准输入输出，也可使用本机所有者密钥通过回环地址访问 `/mcp/crabforge/settings`。`get_config` 列出可修改的客户端字段，`list_settings` 返回可写设置及其默认值。

运行中的网关会读取已保存的路由开关。使用固定端口时，切换路由或修改监听地址后，保存设置即可自动更新支持的项目配置。Codex、Claude Code、OpenCode、Grok Build 和 Qwen Code 按项目和客户端分别使用一个聚合入口，从客户端环境变量 `CRABFORGE_GATEWAY_KEY` 读取密钥。关闭路由后，支持直连的服务会恢复为独立配置，包含原生传输参数。手动修改过的条目会保留。解决冲突后可执行 `crabforge-cli project-mcp library sync` 重试。

在项目 MCP 的服务库中，可逐个设置直连、停用服务、禁用工具或调整空闲超时。凭据可在 `headers` 和 `env` 中通过 `${NAME}` 引用环境变量。共享配置含有明文请求头或检测到的内联凭据时，自动恢复直连会跳过该条目并报告原因。

工具需要[交互确认](CRABFORGE.md#通过-mcp-确认工具操作)时，支持该功能的客户端会显示服务名和表单或 HTTPS 链接。每个问题最多等待 10 分钟，答复仅对本次调用生效。

对于没有内置工具搜索功能的客户端，当项目入口可用工具超过 10 个时，默认通过 `find_tools` 和 `call_tool` 按需加载。其他应用可通过 `/mcp/crabforge/hub?tools=on-demand` 启用该模式。执行 `crabforge-cli mcp-router --tools all` 可始终返回所有已授权工具的完整定义，使用 `--tools on-demand` 可恢复默认策略。客户端可订阅服务库和上游工具目录的变更通知。

网关每次最多并行读取 4 个服务的工具目录。部分服务无响应时，搜索只返回已完整读取的目录，`call_tool` 须使用 `服务名__工具名`。搜索索引按密钥、权限、项目、客户端和服务配置隔离，最多复用 30 秒。收到上游变更通知后，下一次搜索会重新读取目录。

## 用量与费用

「路由」按请求 ID 关联各次尝试，显示接收进度和最终状态，并在数据可用时显示首个 token 的延迟、生成速率和上游返回的模型 ID。选择一条记录可查看回退路径，也可输入 `#` 加请求 ID 精确检索。网关在内存中保留最近 128 条已结束的尝试。「用量明细」可按会话、供应商与账号或模型汇总上报用量。`quota` 可集中查询受支持的供应商余额和订阅账号额度。

```sh
crabforge-cli model price openai/gpt-4.1
crabforge-cli model prices
crabforge-cli model aliases
crabforge-cli model wires
crabforge-cli quota --json
crabforge-cli provider usage deepseek
crabforge-cli usage on
crabforge-cli usage 7d --by account
crabforge-cli usage 7d --by gateway-key
crabforge-cli usage 30d --csv > usage.csv
```

「网关 → 本地用量历史」默认关闭，修改后在下次启动网关时生效。「路由 → 本地用量历史」可查看按本地日期统计的最近 30 天用量。记录包含模型与插件账号 ID、会话和上游密钥的带密钥哈希指纹、请求结果及上报用量，不保存提示词和回复正文。`usage off` 从下次启动起停止记录，保留已有文件。详见[保留期限与导出规则](docs/gateway-behavior.md#local-usage-history)。

在「路由 → 本地用量历史 → 同步用量」中预览 WebDAV 或 S3 上的加密日文件，核对后应用。点击设备图标可切换本机与跨设备报表。「额度历史」展示受支持的 API 供应商最近 45 天的剩余额度，沿曲线拖动即可查看各次读数。详见[跨设备用量与额度历史](docs/gateway-behavior.md#shared-usage-and-quota-history)。

```sh
crabforge-cli usage-sync https://dav.example.com/team/ --user alice --password-env DAV_PASSWORD
crabforge-cli sync-schedule usage status
crabforge-cli usage 7d --shared --by device
crabforge-cli quota-history --shared
```

在预览命令末尾加上 `--apply <版本号> --every 15`，即可保存每 15 分钟同步一次的计划。每台设备只发布本机符合条件的 API 用量。个人订阅、登录凭据、提示词、回复和会话保留在本机。下载的记录仅用于跨设备报表，不计入密钥预算、路由决策和 CSV 导出。

停止网关后，可在「模型 → 每百万 token 单价（美元）」中设置模型或供应商的单价、一小时缓存写入价格和长上下文分档。供应商设置支持价格倍率和按顺序匹配的 UTC 时段。`model price <id>` 显示当前单价和来源，`--reset` 移除手动设置。历史报表和 CSV 使用当前价目表，按原请求时间重新估算费用。已结算的预算保留原金额。用量别名在各次请求分别计价后合并统计。费用估算不含订阅费。详见[价格与统计规则](docs/gateway-behavior.md#usage-and-prices)。

「路由」页显示排队耗时，支持按服务等级和上游停止原因搜索。用量历史和 CSV 分别记录客户端请求、网关提交和上游报告的服务等级。缺失或无法识别的值留空。未上报令牌用量的尝试也计入搜索和读页次数。读页后继续调用模型时，各轮提示分别计价。

在「模型设置」中可修改客户端看到的模型 ID、选择上游 API，或为直连请求指定服务等级。`crabforge-cli model id relay/vendor-model daily` 将模型显示为 `relay/daily`，刷新目录时保留映射。供应商支持多个协议时，可用 `model api relay/daily responses` 指定 Responses。`model tier relay/daily fast --agent codex` 为 Codex 启用 Fast。路由组可单独设置默认等级和成员等级。[目录 ID、API 与服务等级](docs/gateway-behavior.md#catalog-ids-and-api-selection)

中转服务要求使用其他提交名称时，可填写「实际提交模型」，或运行 `crabforge-cli model wire relay/daily vendor/preview`。供应商默认规则 `model wire 'relay/*' 'vendor/*'` 中的 `*` 代表供应商原始 ID。单个模型的规则优先，其中的 `*` 代表本地目录 ID。「路由」页和 CSV 显示与目录不同的提交名称及上游报告的本次积分消耗。明确的 `0` 表示上游报告本次未扣积分。[提交名称与套餐积分](docs/gateway-behavior.md#upstream-names-and-plan-credits)

[OTLP/HTTP 导出](docs/gateway-behavior.md#opentelemetry)默认关闭，可独立于本地用量历史启用。网关向指定收集器发送请求及各次转发的追踪记录，也可导出延迟和 token 用量直方图。

## 账号与运行环境

| 接入方式 | 依赖与配置 |
| --- | --- |
| ChatGPT 订阅 | 自动识别本机 Codex 登录，也可通过「连接 ChatGPT」单独完成网页或设备授权。仅供本机所有者使用。 |
| GitHub Copilot | 选择「连接 GitHub Copilot」，指定 Rust 适配器和官方运行时，再完成浏览器授权。 |
| Antigravity CLI | 在「供应商 → 添加供应商 → Antigravity CLI」打开官方安装指南、检测客户端或管理账号。个人权益仅在官方 CLI 中使用。[官方安装说明](https://antigravity.google/docs/getting-started/?tab=cli) |
| OpenAI、Anthropic 与 Gemini API | 使用对应平台签发的 API 密钥。客户端的订阅登录不会签发 API 密钥。 |
| Kimi Code 与 GLM Coding Plan | 使用套餐密钥及与服务、地区匹配的预设。 |
| 原生订阅插件 | 「供应商 → 添加供应商 → 原生插件目录」自动查找支持的 CLI。复用本机登录需明确授权。[安装与协议](docs/subscription-plugins.md#原生插件目录) |

[Zig 适配器](plugins/subscriptions/README.md)通过官方 CLI 接入 WorkBuddy Code、Qoder、TraeCode 和 Kiro。OpenCode Zen Free 仅列出当前 CLI 可用的零价格对话模型。ZCode 使用 Z.ai 或智谱标准 API，单独计费，无法导入 Coding Plan 订阅权益。

插件可以上报模型目录、账号额度和模型专属额度。账号窗口和 `subscription-plugin configure` 支持分别设置各账号的用量上限、排除模型和同分顺序，也可调整整个账号池的路由与会话策略。插件可在提交请求前明确允许故障转移。提交后发生错误时，网关结束本次请求。[账号策略](docs/subscription-plugins.md#账号策略) · [订阅配置](docs/subscriptions.md#订阅与客户端) · [Antigravity 指南](docs/antigravity.md#简体中文)

在「供应商 → 添加供应商 → 官方 API 直连」中配置厂商公开的 API。例如，选择「Perplexity / Sonar」并填写 Perplexity API 密钥。需要通过浏览器发送请求时，使用对应的网页模型 ID。API 与网页接入各自使用独立的模型 ID、凭据和计费。[API 预设与浏览器会话](docs/subscriptions.md#官方-api-与网页路由)

「网页反代」使用 Chrome 和兼容的 ChromeDriver。将解压后的驱动放入 Crabforge 数据目录下的 `tools` 文件夹。Windows 默认数据目录为 `%LOCALAPPDATA%\com.blue.crabforge`。如需指定驱动，将 `CRABFORGE_CHROMEDRIVER` 设为驱动可执行文件的路径，然后重启 Crabforge。Chrome 按需启动。可复用的无头会话空闲 60 秒后关闭。豆包可保留已验证的标签页，以维持该页面的登录会话。[ChromeDriver 版本选择](https://developer.chrome.com/docs/chromedriver/downloads/version-selection)

支持 DeepSeek、智谱清言、Perplexity、ChatGPT、豆包、千问和腾讯元宝。在供应商卡片验证登录后，通过 `GET /v1/web/models` 查询完整模型 ID 与登录状态。每个站点同时处理一轮请求。检测到验证要求、限流或提交结果不明时，自动请求会暂停，待操作者确认会话后恢复。[网页反代接口与恢复流程](docs/subscriptions.md#验证网页登录)

## 客户端配置

「客户端连接 → 快速连接客户端」提供启动命令和原生配置工具。网关端口固定时，可在「客户端模型方案」中分别保存 Antigravity CLI、Antigravity 桌面端、Gemini CLI、Codex、Claude Code、OpenCode、DeepSeek Harness、Grok Build 和 Qwen Code 的对话模型列表。已保存的选择会跟随模型和路由组重命名。支持默认模型的客户端使用列表首项。系统先验证所有目标配置，再逐个替换文件。写入失败时会尝试回滚已完成的更改。

快速连接还会检测 Pi、Oh My Pi、OmO、mu、Prime Agent、Crush、DevEco Code、Goose、Kimi Code、MiMo Code、nanobot 和 Mistral Vibe。选择模型后，复制启动命令，在项目目录中运行即可。桌面端和 CLI 使用相同的规则查找客户端。命令中包含模型 ID，网关密钥不会写入终端历史。

为本机网关设置固定端口后，运行 `crabforge-cli agent gemini <模型 ID>`。要复用选择，先执行 `crabforge-cli client-setup gemini --model <模型 ID>`，之后用 `crabforge-cli agent gemini --saved` 启动。网关会话使用独立配置目录 `agents/gemini`。启动器会拒绝可能覆盖模型或凭据的 ACP 模式和额外模型参数。直接运行 `gemini` 可继续使用原来的 Google 账号和设置。

运行 `crabforge-cli agent agy` 使用 [Antigravity CLI](docs/antigravity.md#简体中文) 的 Google 账号。运行 `crabforge-cli agent agy <模型 ID>` 可为本次会话指定网关模型。要复用选择，先执行 `crabforge-cli client-setup agy --model <模型 ID>`，之后用 `crabforge-cli agent agy --saved` 启动。模型支持高推理强度时，保存命令可加 `--effort high`。用 `crabforge-cli client-setup antigravity --model group/review:high` 单独配置 [Antigravity 桌面端](docs/antigravity.md#连接-antigravity-桌面端)，启动时通过环境变量 `AGY_LLM_GATEWAY_API_KEY` 传入密钥。

CLI 无法打开浏览器时，可运行 `crabforge-cli agent agy -- login --no-browser`，通过终端提供的 Google 授权地址完成登录。账号及地区资格由 Google 判定。[Google CLI 授权文档](https://antigravity.google/docs/install/#signing-in-and-checking-status-from-the-shell)

在「快速连接客户端 → Antigravity CLI」中，「子代理模型」可指定内置 Gemini 请求的网关目标。子代理、协作任务和手动切回内置模型的主会话都会使用该目标。也可用 `crabforge-cli agents agy-subagent group/review` 指定已上架的分组，用 `--clear` 恢复请求中的模型。「[工作区批量工具](docs/antigravity.md#工作区批量工具)」由 CLI 和桌面端共用，可编辑文件和执行终端命令，默认关闭，适合可信项目。

`crabforge-cli agent codex <模型 ID>` 和 `crabforge-cli agent claude <模型 ID>` 通过子进程环境变量传递网关凭据。完成配置后，可将 `<模型 ID>` 换成 `--saved`，使用已保存的模型、推理强度和菜单。自定义配置可追加 `--profile`，Codex 后接方案名，Claude Code 后接配置文件路径。

Codex 的网关配置会关闭客户端请求和流式响应的自动重试，避免重复提交。配置和启动时，Crabforge 会检查 `$CODEX_HOME/config.toml` 中 `model_providers.crabforge` 继承的凭据、请求头和模型目录地址。个人凭据请放在独立的供应商配置中。`agy` 账号模式会保留终端、用户目录、代理和证书设置，并排除网关及供应商密钥。

启动器会拒绝相互冲突的供应商或凭据覆盖项。启动 Claude Code 时会设置 `CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST=1`，防止项目配置覆盖网关连接。使用 [Claude 订阅](https://code.claude.com/docs/en/legal-and-compliance)时直接打开官方 Claude Code。命名密钥和临时密钥均无法访问所有者的 ChatGPT 订阅或 ChatGPT 网页会话，模型别名和路由组也遵循这一限制。

配置 Grok Build 或 Qwen Code 后，运行 `crabforge-cli agent grok --saved` 或 `crabforge-cli agent qwen --saved`。如需读取其他配置文件，可追加 `--profile <路径>`。启动器会核对网关地址和模型，生成独立配置，并通过子进程环境变量 `CRABFORGE_GATEWAY_KEY` 传递密钥。当前终端保留原有环境。

运行 `crabforge-cli client-setup grok --model <模型 ID> --effort high` 可为 Grok Build 保存推理强度。「快速连接客户端」会列出所选模型可用的档位。如果模型不支持指定档位，或配置中已有的凭据与网关冲突，Crabforge 会停止写入。[配置检查与模型切换](CRABFORGE.md#使用已保存的-grok-和-qwen-配置)

「客户端连接 → 长对话设置」可调整客户端看到的上下文窗口、压缩阈值和百分比。通用策略设为自动时，Grok Build 默认沿用自身的压缩规则。Qwen Code 0.x 支持设置压缩百分比，1.x 的供应商配置按模型指定上下文窗口和输出上限，压缩由客户端管理。修改后请重新应用方案并重启客户端。

```sh
crabforge-cli profile save work --client codex=group/review --client claude=group/review
crabforge-cli profile use work
crabforge-cli agent opencode group/review
```

### 管理客户端资源

客户端资源库统一管理用户指令、项目指令、技能、钩子、MCP 服务、子智能体及插件包。在「客户端连接」中选择 Claude Code、Codex、Antigravity、DeepSeek Harness、Grok Build、Oh My Pi、OpenCode、Pi、Qoder 或 Qwen Code，打开「用户指令」即可编辑。运行 `crabforge-cli user-instructions agy` 可查看 Antigravity 与其 CLI 共用的文件。[编辑和恢复用户指令](CRABFORGE.md#用户指令)

执行 `crabforge-cli memory import-backup backup.bin`、`crabforge-cli commands import-backup backup.bin` 或 `crabforge-cli subagents import-backup backup.bin` 可分别预览备份中的记忆、命令或子智能体。加上 `--apply` 保存所选内容。命令和子智能体支持重复指定 `--name`，通过 `commands sync` 或 `subagents sync` 发布到已分配的客户端。

记忆功能支持[预览会话原文](CRABFORGE.md#从会话提炼记忆)、[自动提炼与夜间整理](CRABFORGE.md#自动提炼与夜间整理)，也可[将已审核的记忆发布到客户端指令](CRABFORGE.md#将记忆发布到客户端指令)。命令行选项见 `crabforge-cli memory --help`。[操作手册](CRABFORGE.md)

### 加密同步

供应商目录、记忆、账号组、客户端模型方案、当前模型选择、可复用的资源定义和网关偏好可以共用一份加密备份。每条命令只预览并更新对应的数据，保留备份中的其他部分。存储凭据从指定环境变量读取，备份加密口令单独输入。核对预览后，在原命令末尾加上 `--apply <revision>`，将 `<revision>` 替换为本次预览返回的版本号。

```sh
crabforge-cli provider sync https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
crabforge-cli memory sync https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
crabforge-cli memory sync s3://team-vault/desktop --region us-east-1 --access-key-id ID --secret-key-env S3_SECRET
crabforge-cli memory sync azure://teamstore/vault/desktop --sas-env AZURE_CONTAINER_SAS
crabforge-cli gateway-key groups sync github://owner/private-repo/desktop --branch main --token-env GITHUB_TOKEN
crabforge-cli profile sync https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
crabforge-cli agents sync https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
crabforge-cli agents sync-settings https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
crabforge-cli project-mcp library sync-definitions https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
crabforge-cli commands sync-definitions https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
crabforge-cli subagents sync-definitions https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
crabforge-cli rules sync-definitions https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
crabforge-cli skills sync-definitions https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
crabforge-cli plugin-bundles sync-definitions https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
crabforge-cli hooks sync-definitions https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
crabforge-cli environment sync-definitions https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
crabforge-cli instruction-sets sync-definitions https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
crabforge-cli settings sync https://dav.example.org/backups/ --user team --password-env DAV_PASSWORD
```

在**供应商 → 同步供应商**中同步 HTTPS API 地址和模型目录。新增供应商默认停用，核对地址并配置本机凭据后即可启用。已有密钥、登录信息和启用状态保留在本机。另一台设备更改地址或删除供应商时，本机配置会保留。[供应商同步规则](CRABFORGE.md#同步供应商目录)

在**快速连接客户端 → 客户端模型方案 → 同步模型方案**中合并已保存的模型列表。同步会保留模型顺序。两台设备对同名方案做了不同修改时，合并会停止。核对方案后，选择**应用方案**或运行 `crabforge-cli profile use work` 才会更新原生客户端的配置文件。

在**快速连接客户端 → 同步当前模型**中应用预览后，已连接客户端的默认模型和支持的推理强度会一同更新。预览会列出因未连接、涉及个人账号或本机菜单缺少对应选项而跳过的客户端。重启受影响的客户端即可使用新默认值。

在**快速连接客户端 → 同步客户端偏好**中，按字段合并 Claude Code、Codex 和 Pi 现有配置。请在预览中核对权限列表、路径和沙箱选项。定时同步会跳过这些变更。文件自上次同步后未改动时，可运行 `crabforge-cli agents undo-settings claude` 撤销本机更新，也可将 `claude` 换为 `codex` 或 `pi`。[同步范围与恢复方法](CRABFORGE.md#同步客户端偏好)

在**项目 MCP → MCP 资源库 → 同步服务器定义**中下载的服务器默认停用。核对命令或服务地址后，可在本机启用并分配给项目。OAuth 登录信息和项目分配保留在本机。凭据请使用 `${TOKEN}` 等环境变量引用。详见[同步规则](CRABFORGE.md#同步-mcp-服务器定义)。

在**客户端连接**中打开**斜杠命令**、**子代理**或**规则**，可按名称同步用户资源库。下载后默认不分配。请先核对提示词、模型、工具引用和文件匹配模式。没有匹配模式的规则适用于所有对话。客户端分配、项目路径和来源记录保留在本机。详见[同步用户资源库](CRABFORGE.md#同步用户资源库)。

在**客户端连接 → 技能 → 同步技能**中同步分组和完整的技能目录，包括脚本和二进制附件。点击**新建组**整理技能，客户端分配保持不变。在技能编辑器中或运行 `crabforge-cli skills list` 可查看本机快照路径。请核对文件后再分配给客户端。来源路径和分配记录留在本机。[技能同步限制](docs/gateway-behavior.md#encrypted-sync)

在**客户端连接 → 共享插件库 → 同步插件包**中合并加密备份内的完整插件目录。打开插件包即可查看快照路径，核对文件后再分配给项目。仓库地址、安装状态和项目分配记录保留在本机。[插件同步限制](CRABFORGE.md#同步插件包)

在**客户端连接 → 钩子 → 同步钩子定义**中同步命令、触发事件、匹配条件和超时时间。下载后默认不分配。请在编辑器中核对命令，再分配给客户端或项目。已有分配保留在本机。`crabforge-cli hooks sync` 用于重试本机分配。

在**客户端连接 → 环境变量 → 同步变量名**中共享用户资源库里的变量名。变量值和分配记录保留在各自的设备上。下载后先在本机填写变量值，再分配给 Claude Code、Codex 或 Pi。

在**用户指令 → 指令集**中可按顺序组合多份 Markdown 并追加客户端专属内容。**同步指令集**按 ID 合并名称和正文，下载的指令集默认关闭。通过**预览**核对合成结果后，选择**发布指令**即可更新当前客户端。Antigravity 和 `agy` 共用一份文件。

选择**关联 Markdown 文件**后，可直接编辑原文件。关联的指令集仅保留在本机。在发布预览中开启自动更新后，网关会在运行期间每分钟检查一次文件变化。[关联文件、发布与停止更新](CRABFORGE.md#用户指令)

在**网关 → 同步网关设置**中按字段合并路由超时、图像识别与生成模型、视频模型和搜索偏好。接收设备会根据本机目录校验传入的模型选择。凭据、网络访问权限、MCP 授权和隐私开关保留在本机。

兼容 S3 的服务可通过 `--endpoint` 指定服务地址，按需加上 `--path-style`。更新 WebDAV、S3 和 Azure Blob 对象需要强 ETag 和条件写入支持。Azure 支持容器 SAS URL、SAS 令牌和存储账户密钥。GitHub 同步会校验仓库的私有状态，未指定分支时使用默认分支。[存储要求](docs/gateway-behavior.md#encrypted-sync)

要启用定时同步，在带有 `--apply <revision>` 的命令后追加 `--every 15`，或在桌面同步对话框中打开**保存此同步位置**并选择间隔。每类数据可以独立保存一个同步位置。网关运行时可每隔 3、15、30 或 60 分钟同步一次。使用 `--every 0` 可保存位置并仅手动同步。

```sh
crabforge-cli sync-schedule memory status
crabforge-cli sync-schedule memory now
crabforge-cli sync-schedule memory manual
crabforge-cli sync-schedule memory 30
crabforge-cli sync-schedule memory off
```

将 `memory` 换成 `providers`、`groups`、`profiles`、`agents`、`agent-files`、`mcp`、`commands`、`subagents`、`rules`、`skills`、`plugins`、`hooks`、`environment`、`instructions` 或 `settings` 可管理其他同步计划。用量共享使用独立的 `usage` 计划。`manual` 暂停自动同步，`off` 移除已保存的位置和本机对应凭据。[凭据存储与重试机制](docs/gateway-behavior.md#scheduled-sync)

## 隐私与存储

停止网关后，可在「网关」页启用「发往上游前脱敏」。该功能匹配 JSON 中常见的 API 密钥、Bearer 令牌、私钥、邮箱地址及指定的凭据字段，启用后禁用 multipart 上传。规则无法覆盖所有敏感信息。

网关运行期间，可通过 `gateway-key redact <id> follow|on|off` 为指定密钥设置跟随网关、强制开启或关闭脱敏。签发方强制开启脱敏时，其临时密钥也会执行脱敏。

「在回复和工具参数中还原脱敏值」为独立选项。网关在内存中保留当前请求的映射，在受支持的生成文本和工具输入中还原匹配的占位符。客户端工具会收到还原后的值。详见[适用范围与限制](docs/gateway-behavior.md#request-masking)。

Windows 下的 API 请求优先采用代理环境变量，其次使用当前用户的手动代理设置。回环地址始终直连。浏览器会话、原生客户端进程及插件各自使用独立的运行环境。

## 本地推理与工具

将 [llama.cpp](https://github.com/ggml-org/llama.cpp) 的 `llama-server` 加入 `PATH`，或设置 `CRABFORGE_LLAMA_SERVER`。停止网关后，在「供应商」中导入 GGUF。「本地智能体」可在网关停止时运行。网关启动后，同一模型可通过 API 调用。

```sh
crabforge-cli model import offline qwen3-4b ./Qwen3-4B-Q4_K_M.gguf
crabforge-cli local-agent offline/qwen3-4b --workspace .
```

复杂规划或最终审阅可使用「本地智能体 → 网页审阅」。选择非网页主模型，填写目标、最多两段源码及可选的回复格式。核对脱敏预览后，复制到自行登录的浏览器，再将网页回复粘贴回应用。此流程无需驱动或浏览器凭据，仍受网站原有额度限制。

「暂停」将进度加密保存在本机。重新选择相同的模型、工作区和技能即可继续。「跳过网页审阅」将请求直接交给主模型。两种路径都会向主模型传递会话上下文和已完成的工具结果。独立的 `/web` 命令仍通过已配置的浏览器发送问题。[审阅命令与工具权限](docs/harness.md#手动网页审阅) · [点对点隧道](CRABFORGE.md#p2p)

## 先验证远端节点，再使用网关密钥

[Remote magpie](https://usemagpie.ai/docs/remote) 的公开接入流程使用网关地址和 API 密钥。Crabforge 支持由网关签发连接邀请。客户端可以先确认哪条 QUIC 路径能到达指定网关，再为应用配置密钥。网关的 HTTP 端口可以始终只监听本机回环地址。

两台设备分别运行 `crabforge-cli peer-id`。通过独立的可信渠道核对网关 ID。将客户端 ID 加入网关的 P2P 允许列表，配置 QUIC 监听地址并启动网关。在网关的另一个终端里，用 `serve` 输出的完整可达地址签发邀请，保留末尾的 `/p2p/…`。

```powershell
crabforge-cli peer-invite $clientId --address $directAddress --ttl 600
```

将单行输出私下传给客户端，保存到 `$invite`。邀请不含 API 密钥，持有者可以读出节点 ID 和网络地址。客户端使用事先独立核对的网关 ID，通过 `--invite -` 从标准输入读取邀请，避免邀请出现在进程参数中。

```powershell
$invite | crabforge-cli peer-check $gatewayId --invite -
$invite | crabforge-cli tunnel $gatewayId --invite - --listen 127.0.0.1:3426
```

`peer-check` 会实际连接网关，输出 NextJSON 报告，包含双方身份、选中的地址、协议、连接耗时（毫秒）和到期时间（Unix 秒）。核验成功表示节点和传输路径可用。应用访问 `http://127.0.0.1:3426/v1` 时仍需单独配置网关密钥。

重复指定 `--address` 最多可加入两条直连地址和一条中继线路。客户端采用最先通过验证的直连路径，全部直连失败后才联系中继。断线恢复期间保留本地端口，中断的请求会关闭，不会自动重放。邀请默认有效 600 秒，最长 3,600 秒。到期后停止新握手和重连，已建立的连接仍可使用。旧节点可继续使用[原有地址隧道](CRABFORGE.md#p2p)。

## 构建与测试

Crabforge 使用 NextJSON 表示业务数据，读写 JSON、YAML 和 TOML 配置。网关、适配器与回环测试统一通过 Courierust 处理 HTTP。协议时间戳和请求签名使用 Tzcraft。路由时段与预算周期通过 Jiff 的时区数据库处理本地夏令时切换。

Crabforge 沿用各客户端的原生配置格式。修改 YAML 或 TOML 配置后，写入前会用 NextJSON 重新解析结果，逐项核对预期值。无法确认修改结果时，原文件保持不变。

请勿设置 `COURIERUST_DUMP_REQUEST`。Courierust 的 HTTP/1 调试跟踪可能将鉴权请求头写入磁盘。检测到该环境变量时，网关和豆包适配器会拒绝发送上游请求。

节点身份记录使用 RustBinary。官方 libp2p 依赖地址编解码库 `multiaddr`，后者必须使用 Serde。部分证书库仍依赖 `time`。工作区各包均不直接引入这三个库。

CI 会检查各包的依赖声明和所有目标平台实际启用的依赖树。[Cargo.lock](./Cargo.lock) 还会记录可选功能的依赖，包括 libp2p 的 UPnP 功能所需的 `http`、`http-body`，以及 rquickjs 宏所需的 `toml_edit`。Crabforge 未启用这两项功能。运行 `cargo tree --locked --workspace --all-features --target all` 可查看实际依赖树，追加 `-i serde` 可追溯 Serde 的来源。

CI 使用 Rust `1.99.1`、Flutter `3.47.9` 和 Zig `0.17.1`。重新生成桥接代码后，运行 `cargo +1.99.1 fmt --all` 格式化整个工作区。使用与 CI 相同的 Flutter 版本更新依赖锁文件和本地化代码，避免 SDK 版本差异改变生成结果。

Windows 构建需安装 Visual Studio 的「使用 C++ 的桌面开发」工作负载及 Windows SDK。在仓库根目录执行以下命令。

```powershell
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace --no-fail-fast
cargo build --locked --release --package crabforge-cli
Set-Location gui
flutter pub get --enforce-lockfile
flutter analyze --no-pub
flutter test --no-pub
flutter build windows --release --no-pub
Set-Location ..
.\.github\scripts\stage-subscriptions.ps1 -Platform windows -Destination gui\build\windows\x64\runner\Release
```

### Linux 与 macOS

Linux 需要 Clang、CMake、Ninja、pkg-config 和 GTK 3 开发库。在 `gui` 目录运行 `flutter build linux --release`。macOS 需要 Xcode，在同一目录运行 `flutter build macos --release`。默认工作流构建 Windows 与 Linux，macOS 构建需手动启用。

[Windows 构建](.github/workflows/windows-build.yml) · [Linux 与可选的 macOS 构建](.github/workflows/platform-build.yml) · [发行打包](.github/workflows/windows-release.yml)

Windows 路由动画测量记录帧耗时、空闲帧数和进程常驻内存。测量说明包含测试负载、构建命令和与 `c659b44` 的对照结果。[桌面端测量](docs/gateway-behavior.md#desktop-measurements)

## 许可

Crabforge 原创代码采用 [PolyForm Perimeter License 1.0.1](LICENSE)。[第三方组件](licenses/)与[字体](assets/fonts/manifest.json)分别遵循各自的许可条款。
