# Crabforge

Crabforge 在本机提供模型网关。Flutter 桌面应用和 Rust CLI 共用供应商配置、路由、客户端密钥和 libp2p 身份。Windows 应用标识为 `com.blue.crabforge`。

## 启动

Windows 桌面版本的入口是 `gui/build/windows/x64/runner/Release/crabforge.exe`。分发时保留整个 `Release` 目录，其中包含 Flutter 运行时、Rust 桥接库和应用资源。

1. 在启动 Crabforge 的环境中设置供应商密钥，例如 `DEEPSEEK_API_KEY`。
2. 在「供应商」页选择预设或填写 API 基址，填入密钥的环境变量名，获取或手动填写模型 ID，然后保存。
3. 在「网关」页启动服务，复制客户端密钥与 API 基址。客户端请求使用此密钥，模型可填写 `供应商ID/模型ID`。新配置的默认基址为 `http://127.0.0.1:3330/v1`，已有配置继续使用保存的端口。
4. 在「路由组」页添加模型或子组，选择按列表顺序、轮询或加权轮询，让客户端请求 `group/组名`。父组把每个子组算作一个成员，子组按自己的策略选择模型。加权轮询只计算支持当前协议的成员。权重默认是 1，最大为 1000。加权首选成员返回可重试错误时，网关按列表顺序尝试其余成员。在「路由」页可查看每次尝试的子组路径、供应商、状态和 Agent。

至少两家供应商配置同一模型时，「路由组」页默认按供应商配置顺序生成路由组。例如 `vendor/claude-opus-5.5@1m` 和 `claude-opus-5-5` 可以通过 `auto/claude-opus-5.5` 或 `group/auto-claude-opus-5-5` 调用。如果供应商 ID 本身为 `auto`，其模型继续占用 `auto/` 前缀。编辑自动组会保存为自定义组，关闭自动分组后仍可使用。可以在配置中用 `"auto_group_skip":["供应商ID"]` 排除供应商，用 `"model_same_as":{"供应商ID/别名":"模型ID"}` 指定两个名称指向同一模型。

自定义供应商可在编辑器填写 models.dev 目录 ID（配置字段 `catalog`），多个目录用逗号或空格隔开。网关按填写顺序查找模型省略的厂商前缀。例如在 `kimi-code-plan-cn` 目录中，`k3.1-pro` 能与其他供应商的 `kimi-k3.1-pro` 合并。已有组优先拥有自己的旧式和公开地址。

Bedrock Runtime 和 Mantle 支持 API key 或 IAM 签名。使用 IAM 时，将供应商的「API 密钥环境变量」留空，在启动 Crabforge 的环境中设置 `AWS_ACCESS_KEY_ID`、`AWS_SECRET_ACCESS_KEY`，临时凭证还需设置 `AWS_SESSION_TOKEN`。Crabforge 从 AWS 端点识别区域和服务名，签署推理请求及 Mantle 的在线目录请求。Runtime 使用内置模型清单。

第三方 Anthropic 接口可在编辑器中选择密钥请求头，或配置 `endpoints.auth_header` 为 `x-api-key` 或 `bearer`。默认发送两个请求头。当 HTTP 401 明确指出两个请求头冲突时，网关或 CLI 目录查询会依次尝试单头，成功后保存选择。编辑器读取尚未保存的供应商目录时，协商只在本次查询内有效。

Google Vertex AI 预设可使用 Express API key。要使用 Google Cloud 项目，在编辑器中打开「Vertex AI 项目设置」，填写项目 ID 和区域，再读取该区域的内置模型清单。使用应用默认凭证（ADC）时把 API 密钥环境变量留空。Crabforge 先读取指定的 ADC 文件，再按 `GOOGLE_APPLICATION_CREDENTIALS`、gcloud 默认文件的顺序查找；指定路径无效时会报告错误。支持用户刷新令牌、服务账号 RSA 密钥及服务账号模拟。也可为代理填入 API 密钥环境变量与资源基址。对应 CLI 配置示例为 `"endpoints":{"vertex":{"project":"example-project","location":"global"}}`，可选字段为 `credentials`、`impersonate` 和 `base_url`。

选择带内置清单的预设后，桌面端会填入可编辑的模型 ID。`carbforge-cli catalog` 的 `models` 字段提供相同内容。`carbforge-cli models 供应商ID` 在使用内置清单时向标准错误输出提示，标准输出仍为每行一个 ID。模型能否调用取决于账户、套餐和区域。

对于提供多个在线目录的供应商，「读取模型目录」会合并各协议完整返回的模型 ID，并保留已填写的模型。如果供应商另有目录，可填写「模型目录完整地址」（配置字段 `endpoints.models_url`），例如 `https://relay.example.com/account/models`。读取目录会向此地址使用该供应商的鉴权配置，推理仍使用相应协议的基址。

使用 Gemini 原生接口的中转时，把服务地址填入 `endpoints.gemini`。可以填写 `https://relay.example.com`、带中转前缀的 `https://relay.example.com/relay/v1beta`，或完整的 `…/models/模型:generateContent` 方法地址。网关保留中转前缀，按页读取目录。目录明确列出支持的方法时，只收录支持 `generateContent` 的模型。

Ollama 客户端使用网关根地址（默认 `http://127.0.0.1:3330`）及 `Authorization: Bearer <网关密钥>`。可通过 `/api/version`、`/api/tags` 和 `/api/show` 查询版本与模型，通过 `/api/chat` 或 `/api/generate` 对话。默认逐行返回 NDJSON，设置 `"stream": false` 可获取单个 JSON 回复。支持 `group/组名` 和 `:latest`。模型详情中未知的上下文窗口按 32768 展示。

### 供应商请求上限

在「供应商」页点击卡片上的「请求上限」。同一供应商下，每个订阅账号或 API 密钥分别计数，所有模型和网关客户端共用。命令中的 `work` 是供应商 ID。省略数值可查看当前配置。`account-concurrency` 会列出本机的账号 ID 或密钥指纹。

```sh
crabforge-cli provider concurrency work 2
crabforge-cli provider at-once work 3
crabforge-cli provider sessions work 8
crabforge-cli provider rpm work 60
crabforge-cli provider queue work 4 15
crabforge-cli provider account-concurrency work
crabforge-cli provider account-concurrency work primary 1
crabforge-cli provider account-concurrency work primary default
```

`concurrency`、`at-once`、`sessions` 分别限制每个凭证的并发请求数、供应商同时使用的凭证数和每个凭证的活跃会话数，最大值均为 1,000。成功的会话空闲 30 分钟后释放。`rpm` 和 `queue` 的第一个数值分别限制每分钟请求数和排队长度，最大值均为 10,000。`queue` 的第二个数值是最长等待秒数，最大值为 3,600，省略时保留原值。

填 `0` 或 `off` 解除对应上限。`concurrency` 和 `at-once` 设为 `default` 时沿用插件声明，账号单独设置为 `default` 时沿用供应商配置。桌面端留空即可恢复继承。插件账号的操作锁仍然有效。并发名额在响应体结束或客户端断开后释放，已发出的请求不受降低上限的影响。

路由组优先选择可用成员。等待期间，其他可选成员释放名额或结束冷却后可接手请求。收到新的 `Retry-After` 冷却时间后，网关会唤醒等待请求，并在首次提交前按原始模型 ID 复查冷却状态。未发送的请求释放预留名额，不计入每分钟请求数。指定账号或严格绑定的会话仍受原有约束。首个有效内容的超时按实际尝试顺序生效，最后一个可用成员沿用常规传输超时。

普通 API 的临时错误重试默认关闭。启用 `--patience` 后，网关优先遵守 `Retry-After` 的正秒数或未来 HTTP 日期。等待时间超出剩余预算时，本轮不再尝试该成员。缺少有效等待时间的临时错误（含 HTTP 429）依次等待 2、4、8、16、30 秒，后续每次最多 30 秒，至多重试 12 轮。已识别的余额耗尽、计费拒绝、请求已排队及无法在限制内完整检查的错误均不自动重试。重试仅发生在模型请求层，复用本轮已完成的工具结果。[手动网页审阅](docs/harness.md#手动网页审阅)

调低上限后，已发出的请求保留并发名额。网关在提交前按预留顺序复核名额。如果并发数或同时使用的账号数已达新上限，失效的预留会返回 HTTP 503。新会话超过调整后的上限时返回 `account_sessions`。这两种情况都不会消耗 RPM 额度。

网关按实际发出的请求计算 RPM。分类、计数、重试、认证协商和媒体下载产生的 HTTP 请求分别计数。同一次尝试中的后续请求保留并发名额，按开始等待的顺序获取频率额度。滚动窗口包含一秒连接时间余量。等待频率额度最长 120 秒，设置了更短的排队超时时间时采用较短值。

队列已满、排队超时、请求频率超限和账号会话数超限均返回 HTTP 429，对应 `queue_full`、`queue_timeout`、`rpm_limit` 和 `account_sessions`。前三种响应提供 `Retry-After`，最后一种提供 `X-Should-Retry: false`。可通过 `GET /v1/crabforge/concurrency` 查看排队和执行状态。`slot` 表示等待并发名额，`rpm` 表示等待频率额度，`upstream` 表示已预留名额或正在处理上游请求。

### 中转站推理档位

自定义 HTTP 中转站返回 `nova-4-low` 和 `nova-4-High` 等兼容 ID 时，网关会将它们合并为 `nova-4`。基础 ID 的最后一段须含数字，并至少有两个不同的档位后缀。支持 `minimal`、`low`、`medium`、`high` 和 `xhigh`，忽略大小写。档位重复、本地名称冲突、协议不兼容或非对话模型会保留独立条目。预设供应商主机、远程网关、Azure、Bedrock 和 Vertex 使用各自的目录。

`model_variants` 记录上游选择器的原始拼写。网关在转换协议前读取请求的推理档位，并应用当前尝试匹配的路由规则。没有完全匹配的档位时取最接近的一档，距离相同时取较高档。未指定档位时优先使用基础 ID，缺少基础 ID 时按 `medium` 匹配。供应商通用提交名称模板使用选中的原始 ID，模型专属模板使用本地 ID。

模型选择器、自动组、匹配规则和模板使用合并后的 ID。已有的组和客户端方案仍可指定精确成员，各自的授权和预算独立生效。目录刷新后若系列拆分，仍可用的已选成员会保留。轮换凭据后重新读取模型，可恢复改名过的系列和档位映射。

### 按网关密钥设置模型和路由

在「网关 → 网关密钥」展开目标密钥。打开「模型别名」，选择有权使用的模型或路由组，输入客户端使用的名称并保存。在同一张卡片中可更改路由策略和 OpenAI 服务等级。新设置从下一次请求起生效。

```sh
crabforge-cli gateway-key aliases <id> Daily=group/review
crabforge-cli gateway-key routing <id> free-cheap
crabforge-cli gateway-key tier <id> fast
```

`aliases` 一次替换整张别名表，`none` 清空。每把密钥最多保存 200 个别名，名称不区分大小写，长度上限为 120 个 UTF-8 字节。客户端可在模型目录中选择 `Daily`。网关只解析一次别名，随后按实际目标检查权限、账号和预算。权限收窄后，失去授权的别名无法继续调用。

`routing` 可选 `follow`、`order`、`rotate`、`weight`、`smart`、`usage`、`pace`、`drain`、`pace-drain`、`cheap`、`free`、`expiring`、`free-cheap`、`fit` 或 `fast`。策略仅作用于直接请求的路由组，手动选择、嵌套组、后备组和插件显式设置的账号策略继续生效。`follow` 优先继承签发方的当前策略，再沿用路由组设置。各密钥的轮询进度独立。

`tier` 控制 Chat Completions 和 Responses 请求中的 `service_tier`。`follow` 沿用客户端请求，`standard` 移除该字段，`fast` 请求 `priority`。`ultrafast` 在裸模型名、Codex 模型或已有等级目录的模型上无法确认支持时，回退到 `priority`。网关按每次尝试的实际目标重新判断支持情况。别名和等级仅对当前密钥生效。上述命令省略设置值时可查看当前配置。

管理接口 `POST gateway-keys/aliases-key`、`POST gateway-keys/routing-key` 和 `POST gateway-keys/tier-key` 分别接收 `{"key":"<id>","aliases":{"Daily":"group/review"}}`、`{"key":"<id>","routing":"free-cheap"}` 和 `{"key":"<id>","serviceTier":"fast"}`。`GET /v1/crabforge/limit` 返回当前生效的 `routing` 和 `serviceTier`。

### 路由模板

「路由组 → 路由模板」显示各模板当前选中的模型、分类器及不可用原因。命令行用 `crabforge-cli group templates` 预览，用 `crabforge-cli group template fast "快速响应"` 创建路由组。省略名称时使用默认名称。名称和 ID 冲突时分别追加序号，客户端使用返回的组地址。

`smart` 用分类器区分常规任务和复杂任务，对话压缩优先使用低价模型。`thrifty` 优先尝试低价模型，推理强度达到 `high` 时先用综合排名最高的模型。两种模板都可为图片请求生成单独的路由规则。`steady` 按排名跨供应商回退，`plan` 优先使用订阅和令牌套餐，`fast` 按实测流式响应速度排序，`even` 在提供同一模型的供应商间轮询。`group set --quota smart` 按剩余额度和重置时间排序。

模板组随模型目录更新。暂时停用的供应商可在恢复后重新入选。删除部分成员且暂时无法重新生成模板时，保留仍有配置的成员。全部成员都将失效时，先修改或移除该组。修改组名、备注或上下文窗口会保留模板关联。手动修改成员、策略、规则或分类器后，组按保存的设置运行。复制、分享得到的组独立管理。

网关按每 4 个 UTF-8 字节约 1 个令牌估算输入长度，计入指令、消息正文、工具声明、函数命名空间和参数，包括 Messages 的 `tool_use.input` 对象。同一段工具结果以字符串、Responses 的 `input_text` 块或 Messages 的 `tool_result` 内的 `text` 块返回时，估算值相同。工具结果中包含的图片也会触发图片路由规则。

输入达到已知上下文窗口的 95% 时，网关会跨嵌套组优先选择容量更大的可用模型。手动选择和已有的严格会话绑定仍然生效。分词方式、图片及输出预算都会影响实际可用容量。

### 本地路由插件

路由组、网关密钥和订阅账号策略均可选择本地 JavaScript 模块导出的策略。安装时网关校验导出项，复制源码并启用模块。使用相同 ID 再次安装可替换模块。`--options` 可省略，指定时文件须为不超过 64 KiB 的 JSON 对象。

```powershell
crabforge-cli routing-plugin install local ./routes.mjs --options ./options.json
crabforge-cli routing-plugin list
crabforge-cli group set review primary/model secondary/model --quota local/Pick
crabforge-cli gateway-key routing <id> local/Pick
crabforge-cli subscription-plugin configure copilot-subscription work --routing local/Pick
crabforge-cli routing-plugin off local
crabforge-cli routing-plugin on local
crabforge-cli routing-plugin remove local
```

模块可具名导出 `strategies`、`onUsage`，也可把它们放在默认导出对象中。`strategies` 的每个属性为一个函数或带 `order` 方法的对象。模块 ID 和策略名区分大小写，各最多 128 个 ASCII 字母、数字、点、下划线或连字符，策略名须以字母或数字开头。`routing-plugins.json` 最多保存 8 个模块，总计不超过 1 MiB。共享路由组仅携带策略名，接收方需在本地安装对应模块。

`order(pool, seats, options)` 返回从零开始的完整索引排列，每个候选项恰好出现一次。组内排序时，`pool` 为 `group/<组名>`，每个分支以首个可用路由参与排序。账号排序时，`pool` 为供应商 ID。`key` 标识路由，`account` 区分订阅账号，`known` 表示是否已知额度，`used` 为已用百分比，`soon` 按窗口时长从长到短列出重置时间，单位为 Unix 毫秒。`pace`、`weight`、`tokens` 分别表示每小时可用额度、权重和近期流量。权限、指定账号、会话绑定、冷却、上下文容量和回退由网关控制。策略缺失、停用、执行失败、超时或返回无效排列时沿用原顺序。

`onUsage(row, options)` 异步接收每次已完成的上游尝试，关闭用量历史后仍可使用。记录包含时间、操作、客户端、供应商、模型、可用的账号和密钥 ID、词元统计、耗时、首段延迟、状态码、尝试序号及费用估算。提示词、回复正文、凭据、会话 ID、请求 ID 和错误原文均不传入回调。模块可仅导出 `onUsage`。

同一模块的两个回调共享运行状态，串行执行，均支持 Promise。每次调用使用独立的输入对象。JavaScript 内存上限为 8 MiB，栈上限为 256 KiB。运行环境不提供外部模块加载、环境变量、文件或网络接口。排序队列容量为 16，时限为 5 秒。用量队列容量为 1,024，每条限时 1 秒，队满时丢弃新增记录。排序优先。管理员可通过 `GET /v1/crabforge/admin/routing-plugins` 查看模块、策略及调用、失败和丢弃计数。

`soon` 只列出适用的更新或到期时间。积分提前失效时采用更早的到期日，剩余积分全部可结转时采用其实际到期日。只有窗口时长时，从当前时间推算下次更新。模型处于冷却期时，`resting` 为 `true`。策略返回的排列必须包含这些候选项，网关在冷却结束前跳过它们。账号重新授权或冷却状态变化后，旧排序缓存失效。插件无法读取授权版本号。

### 命令行

在「供应商」页选择「重命名供应商」，或运行 `carbforge-cli provider rename 旧ID 新ID`。下次启动网关时，原有会话仍可请求旧地址。旧 ID 被另一家供应商使用后，请求归当前供应商。改名同时更新路由组成员、固定供应商前缀的通配规则、权重和手选项，以及 Oh My Pi 各 profile 的角色、回退链、作用域、角色备份和模型目录。如果某个 profile 文件无法读取，修复文件后可重跑原命令。

`carbforge-cli` 和 `crabforge-cli` 提供同一组命令。以下示例使用 PowerShell。`config` 输出当前设置，`config <文件>` 校验并导入。`serve` 占用当前终端，Agent 命令在另一个终端中运行。

```powershell
carbforge-cli config
carbforge-cli catalog
carbforge-cli models deepseek
carbforge-cli group set daily primary/model secondary/model --weight primary/model=3
carbforge-cli group list
carbforge-cli group show daily
carbforge-cli group rename daily work
carbforge-cli group set pinned primary/model secondary/model --pick secondary/model
carbforge-cli group pick pinned primary/model
carbforge-cli group set pinned primary/model secondary/model --rotate
carbforge-cli group set pinned primary/model secondary/model --manual
carbforge-cli group copy work "Work backup"
carbforge-cli group order pinned work work-backup
carbforge-cli group set work-backup primary/model secondary/model --note "工作日备用"
carbforge-cli group member work-backup primary/model off
carbforge-cli group member work-backup primary/model on
carbforge-cli serve
```

`carbforge-cli group auto off` 关闭自动分组，`group auto on` 重新开启。`group remove auto-claude-opus-5-5` 隐藏单个组，`group restore auto-claude-opus-5-5` 恢复它。若其他组仍依赖被移除的组，保存时会指出失效的引用。模型后来只剩一家供应商、或用户关闭自动分组时，先前的自动组地址可继续请求同一模型。

选择「手动选择成员」后，可在组卡片上或用 `group pick` 切换目标。运行中的网关从下一次请求起使用新成员，已经发出的请求沿用原有选择。成员失败时该手动组返回错误，外层顺序组仍可使用其余成员。选定项已从配置中移除时，网关使用组内第一项。

临时改用其他策略后，再用 `group set … --manual` 或在桌面改回手动，仍会选中上次使用的成员。网关运行且组页面可见时，桌面每 3 秒读取外部 CLI 更新的选择。

桌面组卡片的上下箭头和 `group order` 可调整组的显示顺序。未点名的可见组保持相对顺序。下次启动网关时，OpenAI、Gemini 和 Ollama 的模型目录按保存的顺序优先列出这些组。`group copy` 创建独立副本，放在来源组后面，保留成员、权重、手动选择和备注。复制自动组会保存当前成员。名称冲突时按序号命名。备注合并空白，最多保留 200 个 Unicode 字符，`--note=` 可清除备注。

在组编辑器中停用成员，或运行 `group member 组名 成员 off`，可让顺序、轮询和加权轮询跳过该成员。这三种策略至少保留一个启用成员。重新启用会恢复原位置和权重。停用只在当前组生效，手动策略始终使用选中的成员。修改成员启停状态后重新启动网关。运行中的手动成员切换仍可直接使用 `group pick`。

`groups` 列出路由组。`group show 组名` 和 `group 组名` 可查看组的地址、备注、路由策略、成员状态及直接引用它的父组。

`group set work primary/model secondary/model --first-content 15` 为流式请求设置 15 秒的首段内容时限。也可在路由组编辑器中设置。`0` 继承外层组或「网关 → 网络设置」中的默认值，`-1` 表示等待当前成员。只有剩余兼容成员可用时，网关才会在时限内未收到文本、推理或工具调用后记录 HTTP 504 并回退。组复制和分享会保留该值。修改设置后重启网关。

从加权轮询切换到其他策略时，组会记住现有成员的权重。桌面重新选择「加权轮询」或 CLI 使用 `group set 组名 成员列表 --weighted` 可恢复这些权重。显式传入 `--weight 成员=权重` 会按新列表设置权重。

组也可以随供应商的模型目录变化。`carbforge-cli group set free-models 'free:workbuddy/*'` 创建只包含目录明确标记为免费的模型组。`*` 可以跨越 `/`，`re:` 接受匹配整个 `供应商/模型` 的正则表达式，默认忽略大小写，支持 `(?-i)` 及前瞻。默认先尝试显式成员，再按目录顺序尝试匹配项。`group show 组名` 列出每条规则的命中数。`group place 组名 成员列表` 可把指定成员移到最前，省略成员则恢复默认顺序。桌面编辑器可逐行输入规则，预览匹配模型并调整优先级。

`carbforge-cli models 供应商 --sync` 用上游返回的模型 ID 和免费标记更新本机目录。如果会使显式成员失效，保存会报告哪个组引用了该模型。模式组可暂时匹配零项。下次启动网关时会使用更新后的目录。路由组分享携带 `match` 和 `placed`，收件人在自己的目录上重新匹配。

在桌面组卡片上选择「复制路由组以分享」，在另一台设备的「路由组 → 导入路由组」中粘贴。CLI 可用 `carbforge-cli group share work` 输出分享文本，用 `carbforge-cli group import work.json` 从 UTF-8 文件导入，省略文件名则读取标准输入。默认追加为新组。已有自定义组的 ID 与分享文本相同时，`--replace` 在原位置更新它并保留启停状态。导入报告列出缺失成员和本机采用的等价模型。当前可传递顺序、轮询、加权和手选策略、成员开关、目录可见性、备注与历史地址。导入器遇到尚未支持的策略或设置会报告错误。

用 `carbforge-cli group switch daily off` 或点击组卡片左侧的开关，可停用已保存的组。重启网关后，客户端目录会移除该组，向其当前或历史地址发送请求会收到 HTTP 404。顺序、轮询和加权父组会跳过它。手动父组选中它时，请选择另一个可用成员。`group switch daily on` 可恢复原有成员、策略和目录规则。停用期间仍可编辑组，复制得到的新组会启用。自动发现的组须先编辑保存才能切换。

例如，`group set daily local/m group/backup --listed=no` 会在客户端目录中列出 `group/daily`，隐藏其直接成员 `local/m`。子组 `group/backup` 仍控制自己的模型列表。可以继续按完整地址调用隐藏的成员。桌面组编辑器提供同一开关，网关重启和 Agent 下次启动时读取设置。使用 `--listed=yes` 可恢复列出成员，其他组设置的隐藏规则仍然有效。

```powershell
carbforge-cli agent codex deepseek/deepseek-chat -- exec "你好"
carbforge-cli agent copilot deepseek/deepseek-chat -- -p "你好"
crabforge-cli agent claude deepseek/deepseek-chat -- -p "你好"
crabforge-cli agent agy deepseek/deepseek-chat -- --print "你好"
crabforge-cli agent gemini deepseek/deepseek-chat -- -p "你好"
carbforge-cli agent pi deepseek/deepseek-chat -- -p "你好"
carbforge-cli agent omp deepseek/deepseek-chat -- -p "你好"
carbforge-cli agent omp deepseek/deepseek-chat --profile work -- -p "你好"
carbforge-cli agent goose deepseek/deepseek-chat -- run -t "你好"
carbforge-cli agent qwen deepseek/deepseek-chat -- "你好"
carbforge-cli agent vibe deepseek/deepseek-chat -- -p "你好"
carbforge-cli agent crush deepseek/deepseek-chat -- run --quiet "你好"
carbforge-cli agent kimi deepseek/deepseek-chat -- -p "你好"
carbforge-cli agent nanobot deepseek/deepseek-chat -- -m "你好"
carbforge-cli agent omo deepseek/deepseek-chat -- -p "你好"
carbforge-cli agent mu deepseek/deepseek-chat -- -p "你好"
carbforge-cli agent prime-agent deepseek/deepseek-chat -- -p "你好"
carbforge-cli agent opencode deepseek/deepseek-chat -- run "你好"
carbforge-cli agent mimocode deepseek/deepseek-chat -- run "你好"
carbforge-cli agent deveco deepseek/deepseek-chat -- run "你好"
carbforge-cli agents
```

把示例中的模型替换为供应商实际提供的 ID，并安装相应客户端。启动器通过环境变量向子进程传递网关密钥。Pi 的 `agents/pi/models.json` 和 Goose 的 `agents/goose/config/custom_providers/crabforge.json` 包含裸模型名、供应商前缀名和路由组，启动器在每次运行时更新这两个文件。文件中只保存密钥变量名。Agent 请求的可用参数取决于上游协议，使用客户端的原生协议端点可保留其专用字段。 [Antigravity 配置步骤](docs/antigravity.md#简体中文)

[Gemini CLI](https://geminicli.com/docs/get-started/installation/) 使用本机回环地址和固定端口。自定义安装时可将 `CRABFORGE_GEMINI` 设为可执行文件路径。执行 `crabforge-cli client-setup gemini --model <模型 ID>` 将选择保存到 `gemini-gateway.json`，之后用 `crabforge-cli agent gemini --saved` 启动。应用命名模型方案可以限定可选模型，单独配置时可选范围跟随网关目录。

启动器将子进程的 `GEMINI_CLI_HOME` 指向数据目录下的 `agents/gemini`，通过 `GEMINI_API_KEY` 传入网关密钥，保留用户的 `.gemini/settings.json` 和 `.gemini/.env`。网关模式会拒绝 ACP 和额外的模型参数。首次使用时，在 Gemini CLI 中确认项目是否可信。直接运行 `gemini` 可使用原来的个人配置。Antigravity CLI 的账号入口是 `crabforge-cli agent agy`。

`crabforge-cli agent agy group/review:high` 为本次网关会话指定模型和推理强度。完整模型 ID 和已记录的重命名优先。含空格、单引号或中文的 ID 按原文传入，含 `?`、`#`、`%` 或 `\` 时请另设上架 ID。转换到 Chat Completions、Responses 和 Messages 时，网关会匹配工具调用与结果，移除仅供 Gemini 回放的签名。

在「快速连接客户端 → Antigravity CLI → 子代理模型」中选择已上架的模型或分组，或执行 `crabforge-cli agents agy-subagent group/review`。该设置同时作用于子代理、协作任务和手动切回内置 Gemini 的主会话。明确指定的自定义模型、密钥别名和账号保持原路由。目标不可用或无权访问时，网关按原请求检查权限。执行 `crabforge-cli agents agy-subagent --clear` 可恢复默认行为。

「[工作区批量工具](docs/antigravity.md#工作区批量工具)」默认关闭。对可信项目可执行 `crabforge-cli fast-tools on`，重启 Antigravity 后即可批量搜索、读取、编辑文件和运行命令。CLI 和桌面端共用本机插件。`fast-tools status` 检查安装，`fast-tools off` 只移除内容完整的 Crabforge 插件。

Qwen Code 和 Grok Build 的启动器分别使用 `agents/qwen` 和 `agents/grok`，通过子进程环境变量 `CRABFORGE_GATEWAY_KEY` 提供网关密钥。可用 `CRABFORGE_QWEN` 和 `CRABFORGE_GROK` 指定客户端的可执行文件。Qwen Code 0.x 在 `modelProviders.openai` 中读取模型列表，1.x 格式使用 `providers.crabforge`。Grok Build 按模型的原生能力选择 Responses、Messages 或 Chat Completions。

直接启动使用原生配置的客户端时，需在客户端环境中设置 `CRABFORGE_GATEWAY_KEY`。同步时会分别核对上下文窗口和输出上限，保留手动修改的数值。更换 Qwen 版本或移除模型时，只有整条配置仍与写入记录一致的生成项才会被清理。项目 MCP 路由关闭时，自动恢复直连会跳过包含明文请求头或可识别内嵌凭证的共享服务。可在服务库中改用 `${变量名}` 引用后重新同步。

### 在对话中使用网关搜索

本机所有者的 ChatGPT 订阅由官方 Codex App Server 执行搜索，独立于下方的网关搜索方案和 `web.run`。`thread/start.config.web_search` 默认设为 `disabled`。声明网页搜索工具后使用 `live`，指定 `external_web_access: false` 时使用 `cached`。可指定最多 100 个允许的域名、`search_context_size` 和大致位置。强制搜索、排除域名和 `max_uses` 限制会在提交前被拒绝。只有搜索设置和对话历史都匹配时才会复用线程。配对设备即使持有所有者密钥，也只能使用共享模型和混合组内的共享成员。

默认由对话模型的上游服务执行网页搜索。在「网络设置」中开启「在对话中使用网关搜索」，或运行 `crabforge-cli mcp-router --search-all on`（`search_all: true`），可让 Chat `web_search_options`、Responses `web_search` 和 `web_search_preview`、Messages 网页搜索工具、Gemini `googleSearch` 及 Codex `web.run` 使用已配置的搜索方案。无需启用 MCP 路由。密钥必须能访问对话模型和可用的搜索服务。限制了工具范围的密钥还需 `crabforge:web-search/web_search` 权限。

网关向模型提供内部搜索函数，将模型生成的查询词和适用的筛选条件发送给搜索服务，再将筛选后的结果交还发起搜索的模型。通过路由组选择模型时，后续回答仍由同一模型生成。如果同一批次还包含客户端函数，网关只返回客户端函数调用，跳过该批次的内部搜索。固定账号、仅离线搜索、指定上游位置或引用已保存对话的请求沿用原路由。

一次对话请求最多执行 6 轮搜索、16 次调用，共用 300 秒。客户端设置的 `max_uses` 更小时以该值为准。模型输出和搜索结果各有 2 MiB 的累计上限。每次请求均独立检查并发和预算。修改当前搜索方案、相关分组的手选项或撤销权限都可能中断回复。网关搜索失败后不会再向原供应商的内置搜索工具重发查询。使用 `--search-all off` 恢复默认设置。

### Codex web.run

在「快速连接客户端 → Codex → 写入客户端配置」中，可将「Codex web.run」设为「实时搜索」「仅使用缓存」或「已关闭」。选择「保留配置文件中的设置」可沿用原来的选项，新配置默认关闭搜索。

| 生效范围 | 命令 |
| --- | --- |
| 仅本次启动，使用网关中的完整模型 ID | `crabforge-cli agent codex <模型 ID> --web-run live` |
| 写入 `codex -p crabforge` 使用的配置 | `crabforge-cli client-setup codex --web-run live` |
| 仅使用中转站缓存 | `crabforge-cli client-setup codex --web-run cached` |
| 关闭此配置的搜索功能 | `crabforge-cli client-setup codex --web-run off` |

两个命令均接受 `live`、`cached` 和 `off`。更新配置时省略 `--web-run` 会保留已有搜索设置。使用已保存的配置启动 Codex 时，通过环境变量 `CRABFORGE_GATEWAY_KEY` 提供网关密钥。通过 `agent` 启动时，启动器会为子进程设置该变量。

Codex CLI 0.177.4 通过实验性功能 `standalone_web_search` 提供此工具。Crabforge 使用标准 Responses 协议，在 `x-openai-actor-authorization` 请求头中写入固定标记 `crabforge-web-run`。网关不会将此请求头转发到上游。若配置中已有冲突的自定义请求头，写入会停止。转换到 Chat、Messages 或 Gemini 时，网关将带命名空间的客户端函数映射为单个函数名，在 JSON 和流式回复中还原命名空间。函数名冲突时，请求会在提交前被拒绝。

使用 Responses Lite 的客户端可在 `input` 首项通过 `developer` 角色的 `additional_tools` 声明客户端函数或命名空间，此时 `reasoning.context` 可设为 `all_turns`。在对话中途声明工具、同时提供另一份顶层工具列表或携带加密推理历史时，需要使用原生 Responses 端点。

发送 `web.run` 请求的 Codex 客户端可使用 `POST /v1/alpha/search` 或 `POST /alpha/search`，无需启用 MCP 路由。网关密钥须有写入权限，并能访问请求中的对话模型或路由组。限制了工具范围的密钥还需 `crabforge:web-search/web_search` 权限，仅授权 `web_fetch` 无法执行搜索。执行 `crabforge-cli mcp-router --web-search off` 可同时关闭此接口和两项 MCP 网页工具。

网关先解析密钥别名和分组手选项。默认情况下，首选路由为启用了 `searches` 的 Responses 中转站时，网关使用该站的模型名和凭证转发请求。回复中的 `encrypted_output` 等字段按原样保留。启用脱敏还原时，仅还原可见的 `output` 文本。

开启[在对话中使用网关搜索](#在对话中使用网关搜索)后，如果请求仅包含实时网页或图片查询，且当前密钥有权使用配置的搜索方案，网关会直接执行该方案。即使方案执行失败，也不会再向中转站的原生搜索接口发送这次查询。固定账号、缓存或索引查询，以及包含 `open` 等操作的请求仍按原规则路由。修改开关会使尚未完成的 Codex 搜索失效。

* `settings.external_web_access` 为 `false` 或对象时，仅允许中转站按请求使用缓存或索引。中转站无法处理时，网关向 Codex 返回说明，不会转为实时联网搜索。
* 同时包含查询与 `open`、`click`、`find` 等页面操作的请求需要兼容的中转站。中转站无法完成整组操作时，网关返回说明，不会抽取其中的查询发送给其他搜索服务。
* 每条查询可用 `recency` 指定最近多少天的内容。网关会将最多 3,650 天的时间范围传给搜索模型和支持日期筛选的服务。`commands.response_length` 可选 `short`、`medium` 或 `long`，用于指定摘要长度。选择 `short` 还会缩短结果片段。原生中转站收到的参数保持原样。
* 实时搜索支持 `commands.search_query` 和 `commands.image_query`，每项包含查询词 `q` 和可选的域名列表 `domains`。使用 `auto` 时，进入供应商搜索阶段后，Kimi Code 和 GLM Coding Plan 模型先使用自身套餐的搜索服务，失败后再尝试[自动搜索](#通过-mcp-搜索和读取网页)。显式指定搜索后端时优先使用该设置。本机请求固定账号后仅使用该账号，即使开启了「优先使用搜索 API」。
* 网关代为搜索时，`encrypted_output` 为 `null`。搜索服务不可用时，网关通过 HTTP 200 在 `output` 中说明原因，Codex 可以继续对话。请求格式错误或 JSON 字段重复时返回 HTTP 400，权限不足时返回 HTTP 403。

请求上限为 1 MiB，最多包含 20 条查询，每条上限为 64 KiB。回复上限为 2 MiB。单次中转请求限时 30 秒，全部查询共用 120 秒执行时间。批量返回前，网关会再次核验各条查询使用的供应商和分组手选项。撤销已使用的路由或修改相关手选项后，整批结果都不会返回。响应包含 `Cache-Control: no-store`。

### 登录远程 MCP 服务

在「项目 MCP → MCP 库」中，选择共享 HTTPS 服务的网页登录按钮。核对服务地址后，在系统浏览器中授权。服务支持动态注册时，OAuth 公共客户端 ID 留空即可。已配置 `Authorization` 请求头的服务需先移除该请求头。服务端需支持 PKCE S256 和随机端口的 `http://127.0.0.1:<端口>/callback` 回调，授权窗口有效期为十分钟。

运行 `crabforge-cli project-mcp library accounts files` 查看条目版本号、账号 ID、名称和续期状态。每次修改前重新读取版本号。执行 `crabforge-cli project-mcp library sign-in files --revision <版本号> --label Work` 添加并选用新账号。省略 `--label` 会更新当前账号的授权。使用已注册的公共客户端时追加 `--client-id <ID>`。

在「切换账号」中可添加、选用或退出单个账号。每个服务最多保存 32 个账号。命令行使用 `crabforge-cli project-mcp library use-account files <ID> --revision <版本号>` 切换。`crabforge-cli project-mcp library sign-out files --account <ID> --revision <版本号>` 只移除指定账号。移除当前账号后会选用最早保存的剩余账号。省略 `--account` 会移除此服务的所有本机授权。

登录期间，只有通过回环地址使用所有者密钥的本机原生客户端能在网关中发现和调用该服务。令牌在本机加密保存，项目配置和同步备份均不包含这些令牌。网关按需续期，并发请求共用一次续期。收到 HTTP 401 后，网关会停用被拒绝的令牌，已提交的工具调用不会自动重放。

退出登录、更改服务地址或传输协议会移除本机授权并使旧会话失效。若需撤销服务端的授权，请在服务提供方的账号设置中操作。

### 通过 MCP 确认工具操作

服务库中的工具可在 `tools/call` 期间通过 `elicitation/create` 向调用者提问。独立服务入口和聚合入口均支持此功能，上游可使用标准输入输出、传统 SSE 或 Streamable HTTP。网关会在问题开头标明服务名，并拒绝 `sampling/createMessage`、`roots/list` 等其他反向请求。

1. 在 `initialize` 中声明 `capabilities.elicitation`。同时支持表单和链接时，填写 `{"form":{},"url":{}}`，也可以只声明支持的模式。旧版客户端可用空对象声明支持表单。链接模式要求提供不含凭据的 HTTPS 地址和非空的 `elicitationId`。
2. 调用 `tools/call` 时，复用初始化返回的 `Mcp-Session-Id`，并发送 `Accept: application/json, text/event-stream`。无需确认时直接返回 JSON。出现第一个问题时，该 POST 请求转为 SSE 响应。保持连接以接收后续问题和最终结果。
3. 使用同一密钥和会话，将带有问题 ID 的 JSON-RPC 答复 POST 到原路径。每个问题 ID 只能使用一次。可选操作为 `accept`、`decline` 或 `cancel`。只有接受表单时才能附带 `content`。HTTP 202 表示已收到答复，最终结果使用原工具调用的 ID。

每个问题最多等待 10 分钟。网关每 25 秒发送一次心跳，收到答复后重新开始计算 120 秒的工具执行时限。取消调用、连接断开、权限撤销或服务配置变更会使等待中的交互失效。网关会在转发答复和返回工具结果前分别复核权限。

### 通过 MCP 搜索和读取网页

执行 `crabforge-cli mcp-router on --web-search auto --search-count 6`，或在「网络设置」中同时启用 MCP 路由和「网页搜索与读取」。客户端用网关密钥连接 `/mcp/crabforge/web-search` 或 `/mcp/magpie/web-search`。有可用后端且至少获准使用一项工具时，内置目录会显示该服务。执行 `--web-search off` 可关闭两项工具。浏览器和对等连接无法访问该服务。

`auto` 从调用者有权访问的可见模型中选择搜索模型，按原始模型 ID 和实际 HTTPS 地址识别服务。网关优先选择不在 `Retry-After` 冷却期内的模型，再按下表中的协议顺序和供应商配置顺序选择。同一供应商下优先使用小型模型，再比较输入与输出单价之和。OpenRouter 优先使用 Anthropic、OpenAI、Google 和 xAI 的模型。

| 协议 | 可自动识别的搜索服务 |
| --- | --- |
| Messages | Anthropic、DeepSeek、Command Code 的部分 Claude 模型 |
| Responses | OpenAI、xAI、DeepSeek、智谱、Z.ai、火山方舟、Command Code 的部分 GPT、Muse Spark 和 Grok 模型 |
| Chat | OpenAI 搜索模型、OpenRouter 的 `web` 插件 |
| Gemini | Gemini API 的 Google 搜索 |

自动搜索失败或没有符合条件的来源时，网关会尝试下一家可用供应商。每条查询最多尝试三家，每家只选一个模型。各次已提交的模型调用分别计量。修改当前分组或其生效子组的手选项后，排队中的搜索和图像分析会停止使用原选项。

如果中转站自行执行网页搜索，可在供应商高级设置中打开搜索开关，或执行 `crabforge-cli provider set work search=yes`。供应商字段 `searches` 声明该站的 Messages 和 Responses 接口支持搜索，适用于原生请求和跨协议转换。指定使用 Chat 的模型仍走 Chat。`search=no` 取消这项声明。

`auto` 和主服务限额耗尽后的自动回退只会选用上表中可识别的接口。要让中转站代其他模型搜索，请显式选择 `provider:work`、该站的模型或包含该模型的路由组，也可将其加入备用列表。

供应商选择器会先列出可自动搜索的供应商，再列出需手选的中转站和编程套餐。同等优先级沿用配置顺序。手选的供应商同时提供可识别的搜索接口和自行声明的中转接口时，网关优先使用可立即响应的已识别接口。即使该接口进入冷却，`auto` 也不会改用其声明的中转接口。

要在一家供应商内自动选择主搜索模型，可在「网络设置」中选择「供应商 ID · 自动」，或使用 `--web-search provider:work`。供应商 ID 与独立 API 名称或保留设置不冲突时，可省略 `provider:`。例如，`deepseek` 使用独立搜索 API，`provider:deepseek` 使用已配置的同名供应商。此设置跟随供应商重命名。

指定供应商、模型或路由组后，可点击「添加备用搜索服务…」，按优先级设置最多八个备用项。MCP 搜索和网关代为执行的 Codex 搜索共用这份列表。以下命令将 `searcher_then` 替换为两个备用项。

```powershell
crabforge-cli mcp-router --web-search work/mini --search-then group/research --search-then provider:backup
```

网关跳过不可用或未授权的选项。调用失败或上游没有提供搜索记录和来源时，网关按顺序尝试下一项。指定服务已完成搜索但没有匹配来源时，本次查询结束。修改正在使用的备用列表或分组手选项会使待处理的搜索失效。`auto`、`off` 和独立 API 方案会保留这份列表，切回指定后端时生效。使用 `--search-then none` 清空列表。

主服务额度耗尽、余额不足或受到限流时，网关先尝试指定的备用项。如果均未成功，网关可将查询发给最多两家其他已授权供应商，跳过已经尝试过的供应商和处于冷却期的模型。备用列表为空时，这条规则也适用。网关密钥预算耗尽、本地队列已满或仅备用服务受到限流，都不会触发额外的自动搜索。要限定可接收查询的供应商，请设置密钥的模型和账号权限。

兼容中转站可显式指定 `供应商/模型` 或 `group/组名`。网关按嵌套组的当前手选项判断可用性，优先选择有成员能立即处理请求的协议。组内回退仅选择支持该原生协议的成员。模型调用沿用权限、脱敏、排队、用量统计和预算规则。实际可用性取决于模型版本和订阅方案。上游仅返回普通回答且没有搜索记录或来源时，工具会报告错误。

MCP 和直接请求均按实际转发地址适配搜索参数。火山方舟使用 `web_search`，近似位置保留城市、地区和国家，省略时区。`include` 仅保留 `reasoning.encrypted_content`。OpenRouter Chat 将 `web_search_options` 和搜索工具合并为一个 `web` 插件，并保留已有插件设置。回退到其他服务时，网关从原始请求重新生成参数。对于 Messages 和 Responses，MCP 优先列出正文引用的链接，再补充其他搜索结果。

通过 MCP 使用套餐搜索额度时，显式指定 `供应商/模型` 或 `provider:供应商ID`。仅指定供应商且没有符合条件的原生搜索模型时，网关按配置顺序选择首个可见且已授权的套餐模型。MCP 的 `auto` 不会自动使用下列套餐搜索服务。搜索沿用供应商密钥、所选模型的权限和预算，以及账号队列。套餐搜索服务返回带 `Retry-After` 的 HTTP 429 时，网关会按指定时长暂停同一凭证在该服务上的搜索，最长 24 小时。其他凭证和对话请求不受这项限制影响。

| 套餐 | 搜索服务 |
| --- | --- |
| Kimi Code | 国际站和中国站分别使用本站的 `/coding/v1/search` 接口。 |
| GLM Coding Plan | 智谱和 Z.ai 使用 `web_search_prime`。Chat 基础地址须位于 `open.bigmodel.cn` 或 `api.z.ai`，路径为 `/api/coding/paas/v4`，且与模型实际使用的接口同源。仅填写与按量付费账号共用的 Anthropic 地址无法识别套餐。 |

每次 GLM 搜索单独建立 MCP 会话，初始化、通知和工具调用共用一个并发名额。服务端分配会话 ID 后，网关还会尝试关闭会话。每个实际发出的 HTTP 请求均计入账号的每分钟请求数，管理会话的请求不计为搜索重试。网关在发送查询前重新核验权限。

使用独立搜索 API 时，在「网络设置」中选择服务。「添加并行搜索服务」将服务加入最后一组，「添加备用搜索服务」新建下一组。命令行参数 `--web-search 'brave+exa,tavily'` 表示同时搜索 Brave 和 Exa，两者都没有符合条件的来源时再尝试 Tavily。每个服务只能出现一次。单次调用最多并行查询三家服务，每个网关最多同时发送八个搜索 API 请求。每个请求超时为 30 秒，响应上限为 2 MiB。

要同时使用供应商和独立 API，先选择自动、供应商、模型或路由组，再设置「额外的搜索 API」。默认先尝试供应商，可打开「优先使用搜索 API」调整顺序。以下命令先并行搜索 Brave 和 Exa，再尝试 Tavily。API 方案失败或不可用时，网关再尝试 `work/mini` 及其备用项。

```powershell
crabforge-cli mcp-router --web-search work/mini --search-api-plan 'brave+exa,tavily' --search-first api
```

`--search-first provider` 会先完成供应商侧的回退，再尝试 API。任一方成功完成搜索后，即使没有匹配的网页，也不会再向另一方发送查询。修改生效中的方案、顺序或服务偏好会使待处理的搜索失效。使用 `--search-api-plan none` 清空额外方案。选择 `--web-search off` 或只使用独立 API 时，`search_api_plan` 和 `search_first` 会保留但不生效。仅配置 API 密钥不会启用混合搜索。已获搜索工具权限的 MCP 密钥即使没有模型权限，也可以使用独立 API。

| 服务 ID | 网关进程环境变量 |
| --- | --- |
| `brave`、`tavily`、`exa`、`firecrawl`、`deepseek`、`ollama`、`volcengine`、`wsa`、`tinyfish`、`jina` | 将服务 ID 转为大写，设置 `CRABFORGE_<ID>_API_KEY`，例如 `CRABFORGE_BRAVE_API_KEY`。`volcengine` 对应火山引擎豆包搜索，`wsa` 对应腾讯云元宝搜索。 |
| `you`、`contextdev` | You.com 和 Context.dev 允许无密钥查询。使用账号时设置 `CRABFORGE_YOU_API_KEY` 或 `CRABFORGE_CONTEXTDEV_API_KEY`。 |
| `searxng` | 将 `CRABFORGE_SEARXNG_URL` 设为已开启 JSON 搜索的 SearXNG 实例基础地址。`CRABFORGE_SEARXNG_API_KEY` 可选。 |

环境变量变更后重启网关。每个密钥变量最多接受 32 个不同密钥，用英文逗号、分号或空白分隔。网关默认轮流使用这些密钥。服务明确拒绝认证、提示额度不足或限流时，网关暂时降低该密钥的优先级，并尝试下一个密钥。超时或传输失败时结束该服务的尝试。网关不跟随搜索 API 的重定向。

搜索 API 返回 HTTP 429 且 `Retry-After` 指定了有效等待时间时，网关在此期间跳过该服务的这把密钥，最长暂停 24 小时。MCP 和 Codex 搜索共用此限制，已排队的请求和只有一把密钥的服务也会遵守。其他密钥和已配置的备用服务仍可使用。跳过密钥不会在用量日志中增加上游尝试次数。

在「网络设置」中，将服务标签拖到另一项上即可调整顺序，也可点击向上箭头将服务前移一位。触屏上先长按再拖动。调整顺序时，每个阶段的并行服务数量保持不变。点击标签可暂停或恢复该服务，点击环境变量旁的菜单可更改密钥选择方式。

执行 `crabforge-cli mcp-router --search-api exa=order --search-api exa=off` 可将 Exa 设为按列表顺序使用密钥并暂停服务。`--search-api exa=on` 在原位置恢复服务，`--search-api exa=rotate` 恢复密钥轮换。两种模式都会优先使用近期未被拒绝的密钥。`search_apis` 独立保存各服务的偏好，不含密钥值。调用者没有可用的供应商或独立 API 时，MCP 目录隐藏网页搜索服务。

每个服务最多提供 `count` 条符合条件的结果。并行搜索按配置顺序交错合并各服务的同名次结果，忽略协议、片段和末尾斜杠差异后去重。返回数量最多为 `count` 的两倍，上限 20 条。部分服务失败时仍可返回其他服务的结果。

设置 `images: true` 后，Brave、Tavily、Firecrawl 和 SearXNG 返回原图链接。网关按原图所在域名筛选，跳过缺少原图地址的结果。

独立搜索 API 和网页读取受密钥全局预算、调用方及签发方并发限制，已标识的会话还受会话数限制。用量日志按实际提交的请求分别记录服务、状态、耗时和可用的密钥指纹，省略查询内容、网页地址和凭证明文。首批并行搜索均算首次尝试，换钥和后续回退算重试。同一次调用的所有尝试共用请求 ID，最终只计一次工具调用。这些调用不计入模型令牌数，第三方服务费另计。

用 `crabforge:web-search` 授予两项工具权限，或用 `crabforge:web-search/web_search`、`crabforge:web-search/web_fetch` 分别授权。JSON-RPC 消息上限为 1 MiB。多个客户端共用密钥时，调用和取消请求均应携带初始化返回的 `mcp-session-id`。

| 工具 | 参数和限制 |
| --- | --- |
| `web_search` | `query` 为查询内容。`count` 范围为 1–20，默认 6。`allowed_domains` 和 `blocked_domains` 各接受最多 20 个站点。使用域名筛选时返回符合条件的来源和摘要。`recency_days`、`images` 和 `search_context_size` 的支持程度取决于后端。超时为 120 秒。 |
| `web_fetch` | `url` 为公开网页地址。`offset` 从字符 0 开始，`max_chars` 默认 20,000，上限 100,000。长页面按结果中的下一偏移量续读。HTML 转为包含绝对链接的 Markdown。每个网关最多并发读取两个页面，每页上限 5 MiB，超时 30 秒。 |

网页读取采用直连，逐次检查重定向和实际连接地址，仅允许访问公网。请求不会携带网关密钥或客户端 Cookie。开启脱敏后，网关拒绝读取包含可识别敏感文本的 URL。

### 通过 MCP 识别图像

在「网络设置」中打开「MCP 图像识别」，或执行 `crabforge-cli mcp-router on --vision auto`。默认从调用方有权访问、明确支持图像输入的 HTTP 对话路由中选择，遵循嵌套组的当前手选项，优先使用未冷却的模型。所有候选都在冷却时，目录仍会列出工具，调用时返回限流错误。用 `--vision 供应商/模型` 或 `--vision group/组名` 指定路由，可用于未声明输入类型的中转站。`--vision off` 关闭识别。没有可用路由时，内置服务目录会隐藏此入口。

向 `/mcp/crabforge/vision` 或 `/mcp/magpie/vision` 调用 `analyze_image`。必填参数 `image` 接受 HTTP(S) 地址或 Base64 图像数据 URL。可用 `prompt` 指定问题，省略时描述画面并转录可辨认的文字。远程地址直接传给上游模型。仅本机所有者可指定绝对路径、`file:` 本地文件地址或 `~/` 路径。网关校验文件签名并内嵌图像发送。浏览器和对等连接无法调用此工具。

按需在密钥 MCP 授权列表中加入 `crabforge:vision` 或 `crabforge:vision/analyze_image`，并授予所选模型或组的访问权限。普通请求的脱敏、排队、预算和用量统计规则同样适用。提交前和返回答案前均会复查权限。每个网关最多同时分析两张图片。请求上限 32 MiB，本地文件上限 20 MiB，提示词上限 64 KiB，模型回复上限 2 MiB，分析超时为 120 秒。

脱敏范围包括提示词和远程 URL。网关分块验证内联 Base64 并保留图像原始数据，图片中的文字不会被遮盖。多个客户端共用密钥时，请使用初始化返回的 `mcp-session-id` 区分取消请求。

### 通过 MCP 生成图像与视频

在「网络设置」中启用「MCP 图像与视频生成」，连接 `/mcp/crabforge/image` 或 `/mcp/magpie/image`。执行 `crabforge-cli mcp-router on --image-gen auto --video-gen auto` 自动选择可用路由，也可分别指定完整模型 ID 或路由组。`--video-gen off` 仅关闭视频，`--image-gen off` 关闭整个生成服务。图像识别使用独立开关。

`tools/list` 按调用者权限列出工具。可选模型不超过 40 个时，参数中会列出所有选项，超过时接受字符串。通过 `magpie/media_model` 或 `crabforge/media_model` 传入 `tool` 和可选的 `model` 可查询实际选择，无需启动任务。只填写模型名时必须能唯一匹配。如果无权使用已配置的默认模型，请显式选择已获授权的模型。

| 工具 | 参数 |
| --- | --- |
| `generate_image` | 必填 `prompt`，可选 `model`、`size`、`n`（1–4）、`quality`、`complexity`、`background` 和 `resolution`。传入 `reference_images` 可编辑图像。 |
| `generate_video` | 必填 `prompt`，可选 `model`、`size`、`seconds`（1–15）、首帧 `image` 和参考图 `reference_images`。 |
| `generation_result` | 传入待处理任务的 `id`，每次最多等待 20 秒。查询不会重新提交生成请求。 |

各供应商支持的选项有所不同。参考图可使用公开 HTTP(S) 地址或 Base64 图像数据 URL。仅本机所有者可指定文件路径。单个本地文件上限 20 MiB，整个请求上限 32 MiB。浏览器和对等连接无法访问该服务。个人订阅配置不参与生成。

密钥需获准使用所选模型或组，并具有 `crabforge:image` 权限。也可按工具授权，例如 `crabforge:image/generate_image` 和 `crabforge:image/generation_result`。网关执行请求脱敏、账号排队和密钥预算检查，并记录供应商返回的令牌用量。请求提交后遇到超时、连接中断或成功响应格式错误时，网关会停止任务，避免重复计费。

有结果查询权限时，超过 20 秒仍未完成的任务会在 `_meta["usemagpie.ai/pending"]` 中返回任务 ID。无此权限时，原请求会等待任务结束。任务总时限为 15 分钟。`_meta["usemagpie.ai/files"]` 列出下载地址。相对路径以网关地址为基准，下载时使用原网关密钥。回复最多内嵌 5 MiB 图像。临时文件最多保留一小时，重启网关或达到 128 个任务、256 MiB 存储上限时，旧结果可能提前清除。

### 通过 MCP 访问共享记忆

开启 `mcp-router` 后，`GET /v1/crabforge/mcp` 返回已授权的服务库名称，`GET /v1/crabforge/mcp/builtins` 返回可用的内置服务。兼容路径 `GET /v1/magpie/mcp` 返回含 `servers` 数组的对象。内置记忆入口为 `/mcp/crabforge/memory`，兼容 `/mcp/magpie/memory`。

在桌面端的网关密钥设置中开启「允许通过 MCP 读写共享记忆」，或执行 `crabforge-cli gateway-key memory <id> on`。该设置仅适用于永久命名密钥。切换到只读会清除授权，恢复完整访问后需重新开启。临时密钥不继承记忆权限。

仅需查询时，可执行 `crabforge-cli gateway-key mcp <id> crabforge:memory/memory_context crabforge:memory/memory_search`。此命令会替换该密钥的全部 MCP 授权。`memory_context` 返回当前客户端和项目范围，`memory_search` 仅检索有效条目。授予整个 `crabforge:memory` 服务后，还可用 `memory_save` 保存或更新记忆，用 `memory_forget` 归档条目。

命名密钥通过 `X-Crabforge-Memory-Project-Key` 传递项目标识。仓库项目可按 `主机/组织/仓库` 跨客户端共享。以 `dir:` 开头的本地目录标识按密钥隔离。网关不会根据命名密钥提交的目录路径读取主机文件。全局记忆对所有获得相应工具权限的调用方可见。

记忆调用超时为 30 秒。取消操作可中断等待文件锁和扫描记录，已经提交的写入会保留。写入前网关会在持有存储锁和设置锁时复查授权。

### 通过 MCP 管理本机设置

执行 `crabforge-cli mcp settings` 启动本机标准输入输出服务。使用 HTTP 时需开启 MCP 路由，并使用所有者密钥通过回环地址访问 `/mcp/crabforge/settings` 或 `/mcp/magpie/settings`。浏览器、命名密钥、局域网和对等隧道均无法访问该入口。单次请求上限为 1 MiB，HTTP 调用超时为 30 秒。等待文件锁时取消请求，锁释放后不会继续写入。

| 工具 | 用法 |
| --- | --- |
| `get_config` | 查看供应商的模型和账号数量、路由组及已连接客户端的可编辑字段。结果中省略凭据、登录详情、原生配置文件和服务地址。 |
| `list_models` | 用 `query` 搜索对话模型的 ID 和名称。所有关键词均需匹配，忽略大小写。`limit` 默认 100，最多 500。`more` 表示其余匹配数。 |
| `list_settings` | 用 `query` 匹配设置名称，查看类型、当前值、默认值和 `writable` 标记。 |
| `set_setting` | 传入 `key` 和对应类型的 JSON `value`。传入 `null` 恢复默认值。返回原值、新值、是否发生变化以及是否需要重启。 |
| `set_agent_model` | 传入 `agent`、`value` 和可选的 `field`，默认字段为 `model`。模型 ID 必须同时存在于 `list_models` 和客户端菜单中。若返回 `restart: true`，请重启客户端。 |

可写设置包括 `vision`、`imageGen`、`videoGen`、`searcher`、`searcherThen`、`searchApiPlan`、`searchFirst`、`searchCount`、`groupFirstToken`、`groupPatience` 和 `classifyTimeout`。图像识别、生成与搜索设置在下一次请求时生效。通过 HTTP 修改路由默认值会更新当前网关。通过标准输入输出修改路由默认值后，或工具返回 `restart: true` 时，请重启已在运行的网关。

切换模型需要固定网关端口，并已通过 Crabforge 连接 Codex、Claude Code、OpenCode、Antigravity CLI、Antigravity 桌面端、Gemini CLI、Grok Build 或 Qwen Code。现有模型列表会保留。Codex、Claude Code、Grok Build 和两个 Antigravity 客户端在 `get_config` 列出推理强度时支持 `field=effort`。Claude Code 会保留禁用思考的设置和模型专属上限。Antigravity 同时更新新旧版桌面配置。`agy` 和 `gemini` 的选择分别在对应的 `--saved` 启动命令中生效。

### 通过 MCP 搜索本机会话

在「网络设置」中开启 MCP 路由，选择允许读取的智能体。也可执行 `crabforge-cli mcp-router on --sessions claude,codex`。`--sessions` 替换整个列表，支持 `claude`、`codex`、`grok`、`omp` 和 `pi`。执行 `crabforge-cli mcp-router --sessions none` 清空列表。此设置仅控制会话 MCP 工具，默认为空。

HTTP 入口 `/mcp/crabforge/sessions` 和 `/mcp/magpie/sessions` 仅接受本机所有者通过回环地址发起的非浏览器请求。通过标准输入输出连接时，启动 `crabforge-cli mcp sessions`，沿用同一份智能体列表，无需开启 HTTP 路由。

`search_sessions` 按最近修改时间查找包含全部关键词的单条消息、工具调用或工具结果。用双引号指定连续短语。`agent` 限定智能体，`days` 限定最近天数，`limit` 默认 10、最多 50。将返回的 `智能体:会话ID` 传给 `read_session` 的 `session` 参数。`find` 可定位长消息中的匹配位置，`from` 从指定消息序号开始，`from=0` 也优先于 `find`。每次默认返回 20,000 个字符，`max_chars` 上限为 100,000。`full=true` 可展开工具结果和长消息。

搜索按智能体、配置目录和会话 ID 去重。即使只有旧副本命中关键词，也只采用最新副本。将结果中的 24 位十六进制标识 `profile` 一并传给 `read_session`，即可区分多个配置目录中的同名会话。缺少 `profile` 且有多个匹配项时，读取会被拒绝。客户端传入会话标头，或标准输入输出进程继承 `CODEX_THREAD_ID`、`CLAUDE_CODE_SESSION_ID` 时，搜索会排除当前会话。

`search_sessions` 按修改时间合并扫描所选配置目录中的日志。`read_session` 在每个目录中找到最新的匹配副本后即停止扫描该目录。未指定配置目录时，它还会检查其他目录是否含有相同的会话 ID。读取 Grok 会话时，网关会在各项目中匹配目录名，核对 `summary.json` 的会话 ID 后再读取消息。

网关最多缓存两批路径，每批 8,192 条。后续扫描会跳过已确认没有剩余日志的子目录，这项记录仅在本次扫描期间有效。内存中最多保留 32,768 个会话标识的摘要。超过此数量后，已满的批次写入匿名临时文件，搜索结束时自动关闭。每条摘要占 16 字节，文件中不含会话名称、路径或消息正文。

`read_session` 在解码可见消息时生成请求的页面。使用 `find` 时，用户或助手的消息优先于工具调用和结果。网关会校验到日志末尾再返回页面。若 Codex 日志后段的会话标识与开头不符，读取会被拒绝。对于 Pi 和 Oh My Pi，网关先确定活动分支，再按需读取选中的记录，并逐条核对首次扫描时计算的摘要。

每个网关最多同时处理两个会话读取请求，单次调用限时 30 秒。单个日志解压后最大为 16 MiB。搜索时会标出跳过的不可读或超限日志数。工具会遮蔽可识别的敏感文本和工具参数中的常见凭证字段。会话内容仍可能包含私人信息。

### 从会话提炼记忆

`crabforge-cli memory distill <智能体> <会话ID>` 在本机预览最多 24,000 个字符的用户原文。`--profile` 使用 `crabforge-cli sessions` 中的本机配置目录路径。Claude Code 和 Codex 默认读取主配置目录。若多个 Pi 或 Oh My Pi 配置目录含有同一会话 ID，必须指定目录。同一目录内只读取最新副本，即使其中已没有用户消息。

确认预览后，在同一命令中加上 `--model <路由>` 和 `--revision <预览修订值>`，将预览中的消息发送给指定模型。提交前和保存候选记忆前都会核对修订值。若原文、配置目录或项目已变化，请重新预览。

Claude Code 只提取所选会话的用户消息。Codex 日志中存在冲突的会话标识或子代理标记时，提炼会停止，即使冲突出现在预览长度上限之后。Pi 和 Oh My Pi 只提取活动分支上保留的原始用户消息。角色或分支字段重复时，网关会拒绝读取。Grok 按轮次合并用户消息片段，跳过客户端生成的事件。

会话列表只在日志开头的 512 KiB 内查找标题。已知会话 ID 时，即使首条用户消息在大量工具输出之后，也可以直接预览。网关从核对过会话身份的记录中读取工作目录。

在记忆库中按回车或点击搜索图标可应用搜索词。翻页时仍使用上次提交的搜索词，输入框中的草稿会保留。编辑条目后，如果当前页已空，记忆库会回到最后一个有结果的页面。命令行可用 `crabforge-cli memory search --status candidate --limit 50 --offset 0` 查看候选记忆，每翻一页将 `--offset` 增加 50。

### 自动提炼与夜间整理

两项任务默认关闭，网关运行时按各自的计划执行。启用前，请确认所选模型可以接收相应的会话原文或记忆内容。

- `crabforge-cli memory distillation enable <路由> --days 7` 启用自动提炼。回溯起点为启用前 7 天，可改为 30、90、365 天或 `-1`（不限日期）。每小时从最近的 400 个会话中选取至少 30 分钟未更新、含两条以上用户消息的会话，最多尝试 30 次。提交前记录次数，重启后在当前小时内续用。提炼结果以候选记忆保存，供人工审核。
- `crabforge-cli memory tidy enable <路由>` 启用本地时间凌晨 3 点的整理。每批最多 120 条同一作用域内的记忆。已删除或修改的条目会在组装请求时剔除，写入时再次核对版本。未填写 `updated` 的条目以文件修改时间为准，两次核对都会检查该时间。手写和固定的记忆可作为合并目标，原文会保留。超过 30 天仍未审核的普通候选记忆会归档。
- 将 `enable <路由>` 及其参数换成 `status` 可查看状态，换成 `disable` 可关闭对应计划。关闭后，网关会停止后续批次并丢弃尚未保存的模型回复。已开始写入的整理或撤销操作可在重启后继续完成。
- `crabforge-cli memory tidy undo` 撤销上一次整理，保留整理后另行编辑的内容。对未填写 `updated` 的记忆，新生成的整理记录会保存原文件的修改时间。撤销时一并恢复原文和时间，记忆的存放天数不会从撤销当天重新计算。旧版整理记录只能恢复当时已保存的信息。

打开「客户端连接 → 本地会话 → 自动提炼记忆」，可查看上次开始时间、尝试次数、已读会话数和新增候选记忆数。请求中断时，尝试次数可能多于已读会话数。「审核候选记忆」会列出全部待审核的候选记忆，包括往期留下的条目。

缩短回溯期后，自动提炼会跳过范围外的日志。当前会话不足 400 个时，剩余名额用于保留此前已处理的会话记录，优先保留较新的记录。再次扩大回溯期时，仍有记录且修改时间未变的会话会直接跳过。

自动提炼在首次加载模型网关或等待其他进程释放计划文件后，会在记入尝试次数前重新核对会话。查重结束后，保存候选记忆前还会再次核对来源。发现更新的会话副本时，即使用户原文相同，也要等新副本满 30 分钟未更新后再处理。两项任务在等待记忆库时都可以关闭。即使立即用同一路由重新启用，旧计划尚未保存的结果也会丢弃。

### 用户指令

执行 `crabforge-cli user-instructions <客户端>` 可查看文件路径、托管正文、记忆摘要和修订号。`claude` 使用 `CLAUDE.md`，`codex` 优先使用已有的 `AGENTS.override.md`，否则使用 `AGENTS.md`。这两个客户端分别遵循 `CLAUDE_CONFIG_DIR` 和 `CODEX_HOME`。`agy` 和 `antigravity` 共用 `~/.gemini/config/GEMINI.md`。

| 客户端 ID | 默认用户文件 | 自定义目录 |
| --- | --- | --- |
| `dsh` | `~/.dsh/AGENTS.md` | `DSH_HOME` |
| `grok` | `~/.grok/AGENTS.md` | `GROK_HOME` |
| `omp` | `~/.omp/agent/AGENTS.md` | `PI_CONFIG_DIR` 替换 `.omp` |
| `opencode` | `~/.config/opencode/AGENTS.md` | 优先使用 `OPENCODE_CONFIG_DIR`，其次为 `$XDG_CONFIG_HOME/opencode` |
| `pi` | `~/.pi/agent/AGENTS.md` | `PI_CODING_AGENT_DIR` |
| `qoder` | `~/.qoder/AGENTS.md` | `QODER_CONFIG_DIR` |
| `qoder-cn` | `~/.qoder-cn/AGENTS.md` | `QODERCN_CONFIG_DIR` |
| `qwen` | `~/.qwen/QWEN.md` | `QWEN_HOME` |

Pi 依次查找 `AGENTS.override.md`、`AGENTS.md`、`AGENTS.MD`、`CLAUDE.md`、`CLAUDE.MD`，使用第一个已存在的文件。为 OpenCode 创建全局 `AGENTS.md` 后，它会优先读取该文件，跳过 [Claude 的备用指令](https://opencode.ai/docs/instructions/#claudemd-fallback)。Crabforge 只编辑 OpenCode 自己的文件。

Qwen Code 和 Qoder 从用户目录的 `settings.json` 读取 `context.fileName`，支持字符串或列表，使用第一个非空名称。编辑器支持配置目录内的 `.md`、`.markdown` 和 `.txt` 相对路径。目标文件发生变化时，需要重新预览后再发布。

使用 `--from instructions.md` 更新托管正文，`--clear` 移除该区块，`--restore` 恢复匹配的上一版文件。指定 `--revision <修订号>` 可防止覆盖读取后的修改。每个文件最多保留 16 个历史版本。用户手写内容、托管指令和记忆摘要分开保存。

在「用户指令 → 指令集」中新建或编辑 Markdown，选择接收客户端，启用后调整阅读顺序。`default` 始终排在最前。「客户端专属补充」会追加到当前客户端的合成正文末尾。点击「预览 → 发布指令」替换当前客户端的托管正文。预览为空时保留原文件。

```sh
crabforge-cli instruction-sets list
crabforge-cli instruction-sets save review --name Review --from review.md --enable --agent agy --agent codex --revision <指令库修订号>
crabforge-cli instruction-sets extra agy --from local.md --revision <最新指令库修订号>
crabforge-cli instruction-sets publish agy
crabforge-cli instruction-sets publish agy --apply --revision <发布预览修订号>
```

每次编辑都会返回新的 `revision`。`save` 需要指定完整的客户端列表和启用状态。用 `move <ID> up|down` 调整顺序，`remove <ID>` 移除指令集，两者都需带上最新的 `--revision`。用空文件可清空默认指令集或专属补充。发布预览同时校验指令库和目标文件，任一处发生修改后都需重新预览。完整的原生文件上限为 256 KiB。

选择「关联 Markdown 文件」或用 `--link` 指定本机 UTF-8 文件的绝对路径。一次发布所用的关联文件合计上限为 256 KiB。预览和发布时会分别读取源文件。如果合成正文发生变化，需重新预览。指令集同步会跳过关联条目，文件路径和正文均保留在本机。

```powershell
crabforge-cli instruction-sets save team --name Team --link "D:\Docs\team.md" --enable --agent agy --revision <指令库修订号>
crabforge-cli instruction-sets publish agy
crabforge-cli instruction-sets publish agy --apply --follow --revision <发布预览修订号>
crabforge-cli instruction-sets list
crabforge-cli instruction-sets stop-following agy --revision <指令库修订号>
```

使用 `--follow` 后，网关会在运行期间每分钟检查一次。源文件缺失或内容无效时保留上次发布的正文。所选指令集的定义、目标路径或托管区块被手动修改后，自动更新会停止。区块外的手写内容会保留。执行 `stop-following` 时使用 `list` 返回的指令库修订号，停止后保留已发布的内容。Antigravity 和 `agy` 共用这项设置。

用 `crabforge-cli import-backup-instructions backup.bin --agent agy` 预览加密备份中的指令。对于支持独立开关的 Magpie 备份，先读取为该客户端启用的默认指令集，再按保存顺序合并其他启用的指令集，最后追加该客户端的专属内容。没有适用的指令集和专属内容时，保留本机指令。旧备份沿用原先激活的指令集。用 `--set <ID>` 可单独选择一组。核对 `selected_sets` 和 `text` 后加 `--apply` 写入，替换已有托管正文时还需提供 `--revision`。

### 将记忆发布到客户端指令

执行 `crabforge-cli memory context --agent codex` 预览全局摘要和 Codex 专属记忆。预览 Claude Code 时将 `codex` 换成 `claude`。摘要仅包含已生效的记忆，全局部分最多 4,000 个字符，每个客户端另有 1,000 个字符。`crabforge-cli memory digest <目录>` 单独预览项目摘要，最多 1,500 个字符。固定条目优先。单条记忆无法完整放入时，网关会继续尝试较短的条目。

在「用户指令」中开启「每日发布记忆」，或执行 `crabforge-cli memory agent-instructions codex --auto-publish`，可为指定客户端启用每日更新。网关每小时检查一次，距上次更新满 24 小时后刷新摘要。将参数换成 `--publish` 可立即发布，换成 `--stop-auto-publish` 可停止每日更新。

Antigravity 和 `agy` 共用一个发布计划。执行 `crabforge-cli memory context --agent agy` 可预览将写入共用文件的全局记忆和 `agy` 专属记忆摘要。发布后两个客户端都能读取。多个目标同时到期时，网关只扫描一次记忆库，分别生成各自的摘要。托管区块之外的手动修改会保留。若目标文件路径改变或有人编辑了摘要区块，请核对该客户端的指令后重新发布。其他目标仍可正常更新。

### 客户端模型目录

Pi、mu、OmO 和 Prime Agent 各用 `agents/<客户端>/models.json`。启动器只更新其中的 `crabforge` 供应商，保留个人供应商条目，并为每个客户端写入它能解析的环境变量引用。

连接另一个模型网关时，用 `carbforge-cli models 供应商 --sync` 或桌面的「读取模型目录」再保存。目录中的 `native_endpoints` 表示模型能直接处理的协议，`preferred_endpoint` 表示上游首选协议。启动器据此配置每个模型。Pi 和 mu 的 Gemini 模型默认经 Chat 转换，OmO 和 Prime Agent 可直接使用 Gemini。Responses 模型支持严格模式，Messages 模型使用网关根地址。

首次同步已有 Pi 格式的配置会建立模型协议记录。此后，在 `models.json` 中给某个模型指定一个此前未由 Crabforge 写入的受支持 `api`，下次同步会保留它及同一条目中的 `baseUrl`、`compat`。`baseUrl` 只能指向当前网关的同一客户端路径，可带 `/v1` 或 `/v1beta`。删除模型的 `api` 可恢复自动选择。Pi 和 Oh My Pi 遇到与网关冲突的凭据时会停止写入。Pi 还会检查独立配置目录的 `auth.json` 是否已为 `crabforge` 保存凭据。

Oh My Pi 的命令名是 `omp`。Windows 使用 npm 安装的 Oh My Pi 19.2.1 时，需将 Bun 1.4.4 或更高版本加入 `PATH`。启动器按 `models.yml`、`models.yaml`、`models.json` 的顺序读取 `agents/omp` 中的目录，并将旧 JSON 中的供应商带入 YAML。它保留个人供应商，将网关密钥通过子进程的 `CRABFORGE_GATEWAY_KEY` 提供。对话使用 `/agent/omp` 下的协议地址。

Pi 和 Oh My Pi 读取模型目录与协议历史记录时，每个文件上限为 16 MiB。JSON 字段重复或文档末尾有多余内容时，更新会停止。Oh My Pi 在写入非空模型目录前会先检查配置和作用域恢复记录。托管文件和配置目录不能使用符号链接或 Windows 目录联接。

使用命名 profile 时，将 `--profile 名称` 放在传给 Oh My Pi 的 `--` 之前。省略它时依次读取 `OMP_PROFILE` 和 `PI_PROFILE`。空的 `OMP_PROFILE` 或名称 `default` 使用 Crabforge 的默认目录 `agents/omp`。命名 profile 使用已安装客户端通过 `config path` 报告的目录，通常是 `~/.omp/profiles/名称/agent`，其中的个人供应商继续可用。默认目录协议为 Chat Completions，支持原生 Responses、Messages 或 Gemini 的模型会在模型级别使用相应地址。组内所有可用成员都支持 Responses、且有成员首选它时，组也会首选 Responses。

`carbforge-cli omp-profiles` 列出本机默认和命名 profile、当前选择及各自的目录。Oh My Pi 19.2.1 将 `PI_CONFIG_DIR` 解释为相对用户主目录的路径，默认是 `.omp`。对于已有的原生调用，例如 `carbforge-cli agent omp local/m -- --offline --profile work -p "你好"`，启动器将目录写入客户端实际选择的 `work`。两侧都指定时，以 Oh My Pi 原生选项为准。

在「客户端连接」选择 `omp` 后，打开「顾问设置」可编辑对应 profile 的审阅时机、等待阈值和恢复运行的最低问题级别。CLI 用 `carbforge-cli omp-advisor --profile work` 查看当前设置，加 `--review agent-end --wait 3 --wake blocker` 可设为运行结束时审阅、积压三项时等待、仅阻塞问题恢复运行。`--review off` 关闭顾问并保留上次审阅时机。三个选项均可用 `inherit` 清除该项覆盖。设置写入所选 profile 的 `config.yml`，已有 `config.yaml` 且没有 `config.yml` 时使用前者。Oh My Pi 有 `WATCHDOG.yml` 名单时，其中各顾问自己的审阅和等待设置优先。

在同一页打开「思考级别」可设定新会话的 `defaultThinkingLevel`，也可给已选单个模型的角色指定级别。例如 `carbforge-cli omp-thinking --profile work --session auto --role slow --level high` 会让会话自动选择思考级别，让 `slow` 角色使用 `high`。`--level inherit` 清除角色后缀，`--session inherit` 清除会话设置。模型名 `local/qwen3:8b` 中的版本标签会保留。多个模型组成的回退列表使用各自的级别。

「同步模型目录」和 `carbforge-cli omp-sync --profile work` 都能刷新所选 profile。`enabledModels` 直接列出的 Crabforge 模型若从目录消失，会暂时从列表移除。模型再次可用时，原条目连同思考级别会回到列表末尾。目录为空时保留当前作用域。项目专属列表、通配符和其他供应商的条目按原样保留。通过 `agent omp` 启动客户端时也会同步。

在「客户端连接」选择 `omp` 后，「网关协议」可为一个 profile 的对话模型指定 Chat Completions、Responses、Messages 或 Gemini。`carbforge-cli omp-protocol --profile work` 显示当前选择，命令末尾加 `openai-responses` 可切换到 Responses，加 `auto` 恢复各模型的原生协议。下一次启动 Oh My Pi 时生效。

在「客户端连接」选择 `omp`，打开「角色模型」可以分别给默认会话、子任务、顾问等十个角色选模型。`carbforge-cli omp-roles --profile work` 可查看角色及候选模型。例如，下列命令将新会话指向网关模型，随后恢复接管前的配置。原值可以是单个模型、逗号分隔的模型或 YAML 回退列表。

```powershell
carbforge-cli omp-roles --profile work --role default --model crabforge/local/m
carbforge-cli omp-roles --profile work --role default --reset
```

更换模型时会沿用角色原有的思考级别。给默认角色选模型时，已有的全局 `enabledModels` 会允许该模型。给顾问选模型时，若此前没有显式启停设置，Crabforge 会启用顾问，重置角色时会撤回这次启用。若直接运行 `omp --profile work`，先启动网关，再在该终端设置 `$env:CRABFORGE_GATEWAY_KEY = (carbforge-cli key)`。新启动的 Oh My Pi 会按已保存的默认角色选择模型。

「路由」页在每次尝试旁显示客户端提供的会话 ID。网关优先读取 `X-Crabforge-Session`，也支持部分客户端的原生会话头。带 ID 的已认证请求会在响应中收到 `X-Crabforge-Session`。Pi 和 Oh My Pi 16.0.6 起支持用 `x-session-affinity` 上报会话。路由页保留本网关进程最近 128 次尝试，重启会清空记录。

路由图用虚线连接客户端及请求模型、Crabforge 和供应商。宽窗最多显示四条不同的客户端与供应商路径，窄窗纵向显示一条。点击卡片或在列表中选择一次尝试，可以查看同一请求的回退路径。搜索 `#` 加请求编号可定位该请求，同一供应商的重复尝试保留在列表中。

清空搜索或拉宽窗口后，路由图按当前状态恢复各条路径。仍在等待的请求不会重复播放发送动画。若响应在路径隐藏期间结束，恢复时直接显示最终状态和实测数据。

纸飞机表示请求发出。请求经过网关时，螃蟹图标轻轻抬起并微倾，回复经过时向反方向微倾。只有完整结束且响应体无错误的 2xx 响应才会高亮供应商并显示返回的消息气泡。流式响应收到 HTTP 200 后仍可能中断。供应商卡片按上报情况显示账号、上游模型、耗时、输入和输出词元数、首个词元耗时及生成速度。动画时长仅作示意，开启系统的减少动态效果后仍可查看状态和实测数据。

每次尝试还会显示排队耗时、服务等级和上游停止原因，可按等级或停止原因搜索。用量历史和 CSV 中的 `tier_asked`、`tier_sent`、`tier_served` 分别记录客户端请求、网关提交和上游报告的等级。Claude 的 `speed` 为 `fast` 时优先记录 `fast`。ChatGPT 返回的 `auto` 和 `default` 无法确认实际等级，报告栏留空。`upstream_stop` 保留 `tool_calls`、`end_turn`、`completed` 和 `MAX_TOKENS` 等协议值。未知值留空。费用按配置的价目表估算。

会话路由查询结果中的 `tier_asked` 属于整个请求，`tries` 中每次尝试的 `tier`、`tier_served` 和 `upstream_stop` 分别表示提交等级、报告等级和停止原因。启用 OTLP 后，初次排队时间计入尝试跨度，`crabforge.queued_ms` 汇总该次尝试的所有等待时间，未排队时省略。

原生客户端菜单、已保存的模型方案和 `/agent/CLIENT/v1/models` 只列出对话路由。通用目录 `/v1/models` 还会列出已授权的媒体、向量等专用模型。混合路由组根据对话成员推导上下文和输出上限、图像输入能力及推理档位。已保存的选择会跟随供应商、模型和路由组重命名，当前 ID 的精确匹配优先于历史名称。

在「模型设置」中可编辑目录模型 ID。`crabforge-cli model id relay/vendor-model daily` 将 `relay/vendor-model` 改为 `relay/daily`。供应商的 `model_ids` 将本地名称映射到原始 ID。`model ids` 列出映射，`model id relay/daily --reset` 恢复原名。重命名会更新路由引用，并保留已授权的模型、预算和客户端配置中的旧名称。已占用的名称不能直接覆盖。HTTP 目录同步 `models relay --sync` 会替换所选模型，保留 ID 映射和手动 API 选择，移除已取消选择的模型专属提交名称。目录不完整时同步失败。

`crabforge-cli model apis relay` 列出可选协议。`model api relay/daily responses` 覆盖目录提示，可用 `chat`、`responses`、`anthropic`、`gemini` 或 `decide`，`auto` 或 `--reset` 恢复自动选择。选定 `decide` 的模型用于分类，客户端对话目录会隐藏该模型及仅由决策模型组成的路由组。混合组仍可对话。

显式选择 `gemini` 后，需要协议转换的请求统一调用 `streamGenerateContent?alt=sse`。客户端需要 JSON 时，网关按顺序合并相邻文本、保留工具调用边界、过滤隐藏思考并校验结束原因。转换时读取的事件流总量上限为 16 MiB，包含注释。合并后的内容上限为 2 MiB。响应残缺或超限时，本次尝试失败。

跨协议对话支持 Chat 的 `web_search_options`、Responses 的 `web_search` 或 `web_search_preview`、Messages 的网页搜索工具和 Gemini 的 `googleSearch`。网关根据原始模型 ID 和[实际服务地址](#通过-mcp-搜索和读取网页)判断每个候选能否执行搜索。搜索由上游直接处理，无需启用 MCP。名为 `web_search` 的客户端函数仍由客户端执行。

Responses 和 Messages 可互相转换域名允许列表和强制搜索选项。目标无法保留域名限制、仅离线搜索或强制搜索要求时，网关在提交前跳过该候选。没有兼容目标时返回 HTTP 400。搜索上下文大小仅在支持的协议中传递。

转换后的 JSON 和流式回答在末尾按编号列出引用的 HTTP(S) 链接。去重后最多保留 32 个链接，单个链接不超过 8 KiB，合计不超过 64 KiB。搜索参数、加密结果和隐藏思考不会写入答案。仅收到搜索进度时，网关仍可在失败或超时后回退。首段可见文本或客户端工具调用发出后停止回退。

Responses 客户端可指定 `"include":["web_search_call.action.sources"]`。上游提供有效网址时，转换后的 `web_search_call` 会在 `action.sources` 中列出这些网址。未引用的结果不进入尾注。下一轮转换历史消息时，网关跳过已完成的搜索记录，拒绝未完成的记录。

在 Kimi Code 和 DeepSeek 官方 Messages 接口上，网关将 Claude Code 延迟加载的工具定义按名称合并到 `tools`，优先保留已有声明。工具结果中的定义会改为引用。对 DeepSeek，网关还会移除客户端回放的 `srvtoolu_` 调用及其配对结果，保留原生服务端记录和 `advisor` 调用。关闭读页功能后，这些兼容处理仍然生效。

对其他兼容 Messages 的中转站，首次请求保留延迟工具块。仅当 HTTP 400 或 422 明确指出不支持相应块类型时，网关才将定义合并到 `tools` 并重试一次。每次提交均计入供应商的每分钟请求数。重试成功后，该供应商后续请求会直接转换，直至模型目录重新加载。

`model tier relay/daily fast` 为直连请求设置默认服务等级。加 `--agent codex` 可单独设置 Codex。网关先应用密钥的 OpenAI 等级策略，再应用客户端专属设置或模型默认等级。路由组使用 `group tier review ultrafast` 设置组内默认等级。`group tier review usual --member relay/daily` 让成员跟随请求，`group tier review --reset --member relay/daily` 恢复继承。嵌套组按自身设置选择。回退请求重新计算等级。暂时缺少 Ultrafast 时，可用的账号会降至 Fast。

`/v1/models` 和 Codex 目录按实际可用协议、选定的 API 和上游声明展示等级。仅提供 Ultrafast 的模型不会额外显示 Fast，Priority 请求也不会自动升至 Ultrafast。经过排队的订阅请求在提交前会[复查账号等级](docs/subscription-plugins.md#订阅插件)。

中转服务支持 Fast 但未在目录中声明时，可用 `model fast-offered relay/daily on` 向客户端提供选项。默认等级保持不变。HTTP Chat 或 Responses 明确拒绝顶层 `service_tier` 时，网关会移除该字段，向同一上游重试一次。重试成功后，当前网关配置下该供应商的同一协议会省略该字段。管理接口支持 `provider/model-id`、`provider/model-api`、`provider/model-tier`、`provider/model-fast-offered` 和 `routing-groups/tier`。详见[管理接口](docs/gateway-behavior.md#management-api)。

中转服务使用独立模型名称时，可在模型设置中填写「实际提交模型」。`crabforge-cli model wire 'relay/*' 'vendor/*'` 的 `*` 代表供应商原始 ID。单个模型的规则优先，例如 `model wire relay/daily 'vendor/*-preview'` 提交 `vendor/daily-preview`。`model wire relay/daily --reset` 恢复继承。配置保存在供应商的 `upstream_names` 中，适用于 Chat、Responses、Messages 和 Messages 的 token 计数。图片请求仍使用目录名称。路由、权限、预算和单价以目录 ID 为准。用量记录的 `sent_model` 和会话查询的 `tries[].wire` 仅在提交名称不同时提供。`served_model` 为可识别的回复模型，网关根据实际提交名称判断是否发生模型切换。

模型目录中的 `rate` 和 `rateWas` 表示套餐当前与折扣前的积分费率。实际消耗取自回复的 `usage.credit`，流式回复采用最后一次有效的累计值。CSV 末尾四列为 `credits,sent_model,web_searches,page_reads`。上游明确报告零消耗时记录 `0`，未报告时留空。历史报表仅汇总同一供应商的积分，`credited` 表示上报积分的尝试次数。积分与美元费用分开统计。

`web_searches` 和 `page_reads` 分别统计搜索和读页次数，包含未报告令牌用量的尝试。对于同一轮模型调用，网关按操作类型分别取流式事件、完整消息和累计用量中的最大值。网关代发的读页请求在提交时计数。同一次尝试的所有轮次合并为一条历史记录，结算和历史重算均按每轮实际上下文单独分档。请求取消后保留已收到的用量。计数记录不含查询词和网址。

浏览器页面需要跨来源访问网关时，在「网关 → 网络设置」中每行填一个来源，例如 `https://app.example.com` 或 `http://localhost:3000`，保存并启动网关。对应配置为 `"cors_origins":["https://app.example.com"]`。支持 HTTP、HTTPS 和具有完整 ID 的 Chrome、Firefox、Safari 扩展来源。页面的实际请求需要网关密钥，获得授权后可用 `response.headers.get('X-Crabforge-Session')` 读取会话 ID。Obsidian 的 `app://obsidian.md` 窗口也可以使用网关密钥访问。

OpenCode V2 启动器在 `agents/opencode` 下生成单次运行的供应商配置，从子进程环境读取网关密钥。它通过 `--standalone` 启动私有服务，把本次选定的模型同时用于对话和会话标题，并在退出时清除临时配置。

MiMo Code 和 DevEco Code 使用各自的 `MIMOCODE_CONFIG`、`DEVECO_CONFIG` 加载单次启动配置。主模型和小模型都使用选定的网关模型，密钥通过子进程环境提供。MiMo Code 的可执行文件名为 `mimo`，专属地址为 `/agent/mimocode/v1`。DevEco Code 0.2.6 要求用户在客户端确认产品协议后才能发起对话。

GitHub Copilot CLI 通过 `COPILOT_PROVIDER_*` 环境变量使用所选模型和 `/agent/copilot/v1` 的 Chat Completions 接口。Copilot 会话使用 `agents/copilot` 目录，启动器保留已有的 `providers.json`。

OpenCode Go 与 Zen 也可作为上游供应商。网关从官方地址识别套餐，读取相应的公开模型目录，使用随包 models.dev 数据选择原生协议。只填写一个官方基址即可补齐其他协议的缺省地址。访问 `/inference` 原生接口时使用 Bearer 密钥，并以 `crabforge/0.1.0` 标识对话请求。客户端可以用 `x-opencode-session` 明确区分会话。缺省时，网关优先采用客户端会话头，其次使用 `prompt_cache_key` 或首条用户消息派生本地标识。仅凭相同开场消息派生的两个会话会得到相同标识。[官方推理端点](https://opencode.ai/docs/console/api/inference) · [Go 客户端要求](https://opencode.ai/docs/console/go)

Mistral Vibe 使用 `agents/vibe/config.toml` 中的 `crabforge` 供应商及模型目录，启动参数 `--model crabforge/供应商ID/模型ID` 为本次会话选择模型。网关密钥由子进程环境提供。Vibe 程序化模式要求上游在请求 `stream_options.include_usage` 时提供 token 用量。首个进程使用 Vibe 配置的会话目录，并行进程默认使用 `agents/vibe/logs/parallel-1` 等独立目录。要恢复保存在其中的会话，可用 `VIBE_SESSION_LOGGING__SAVE_DIR` 指定对应的绝对路径。

Kimi Code 2.x 使用 Crabforge 数据目录下的 `agents/kimi/config.toml`。模型选择器列出当前网关模型，`--model` 为本次启动选择模型。启动器保留已有的 `default_model` 和模型窗口设置。新模型缺省使用 128,000 token 的上下文窗口，可在该文件中调整。`api_key_env` 指向子进程环境中的网关密钥。

nanobot 使用 `agents/nanobot` 保存工作区和会话。可以在该目录的 `config.json` 中设置自己的偏好。启动时生成单次运行用的配置副本，选定模型并从环境中读取网关密钥，退出后清除副本。

Crush 使用 `agents/crush/config/crush.json` 中的 `crabforge` 供应商。启动器为主模型与小模型选择同一网关地址，按所选模型分开保存 Crush 的选择记录。默认会话数据库位于项目的 `.crush/crabforge/` 下。显式设置 `CRUSH_DATA_DIR` 或传入 Crush 的 `--data-dir` 可以使用自己的会话目录。`run` 和 `r` 通过本次启动的本地 Crush 服务接收完整回复，结束后释放服务进程。Windows 上两端通过用户专属命名管道连接。

重命名路由组会同步更新父组成员及权重。旧组地址可供已有会话继续请求。其他组接管旧名后，该地址属于新组。自动组的公开拼写取自随包模型目录，Kimi Code 这类省略厂商前缀的模型也可归入同组。

Windows 数据目录默认为 `%LOCALAPPDATA%\com.blue.crabforge`。可通过绝对路径 `CRABFORGE_HOME` 或 CLI 的 `--data-dir` 选择独立目录。配置格式示例如下。

```json
{
  "listen": "127.0.0.1:3330",
  "providers": [{
    "id": "local",
    "endpoints": {"chat": "http://127.0.0.1:11434/v1"},
    "models": ["example-model"]
  }],
  "groups": {"default": ["local/example-model"]}
}
```

### DeepSeek Flash 网页读取

在供应商配置中设置 `native_fetch`，或执行 `crabforge-cli provider set work native-fetch=yes` 为供应商 `work` 启用读页。使用 `native-fetch=no` 恢复默认关闭状态。原始模型 ID 和实际提交名称均须为 `deepseek-flash` 或以 `deepseek-v4.1-flash` 开头，且请求发往 `https://api.deepseek.com/anthropic/v1/messages`。仅当客户端对话使用自动工具选择且只有一个未附加限制的网页搜索声明时生效。内部 MCP 和分类器调用不启用读页。

* 开启思考且没有客户端函数时，网关使用 `deepseek_web_search` 和 `deepseek_read_url`。仅当上游返回 HTTP 400 并明确拒绝这些工具时，才用原搜索声明重试一次。重试成功后，当前目录中该供应商的同一模型将沿用原声明。
* 关闭思考或存在客户端函数时，网关保留搜索工具，可通过 DeepSeek Fetch API 提供 `web_fetch`。客户端声明的 `WebFetch`、`web_fetch`、`fetch_url` 和 `read_url` 优先。模型在同一批次中同时请求客户端函数和网关读页时，网关直接返回客户端调用，跳过该批读页。

网关先验证域名解析结果，再使用同一供应商密钥将公开的 HTTP(S) 地址发给 DeepSeek。单次读取限时 30 秒，响应上限为 2 MiB。默认返回 20,000 个字符，最多 100,000 个。读取失败时返回工具错误。每次对话请求最多执行六轮读页，合计最多十二次。每次实际提交的 HTTP 请求均计入 RPM。整个过程占用一个并发名额，每次后续提交前重新核对权限和预算。

### 网页供应商

安装 Chrome 和匹配版本的 ChromeDriver，将驱动放入 Crabforge 数据目录的 `tools` 文件夹，或按部署需要设置 `CRABFORGE_CHROMEDRIVER`。[驱动安装与查找顺序](docs/subscriptions.md#验证网页登录)

在「供应商」页添加 DeepSeek 网页或 ChatGLM 网页，点击该供应商，在弹出的浏览器中登录，再关闭登录窗口。CLI 也支持 `carbforge-cli web deepseek --login` 和 `carbforge-cli web chatglm --login`。

配置保存后，向 `/v1/chat/completions` 发送文本消息，模型分别为 `deepseek-web` 和 `chatglm-web`。每次请求打开该站点的独立浏览器配置，提交对话文本并等待回复完成。每个配置同时处理一个会话。页面布局或登录流程变化可能导致超时；目前的自动化验收使用本地测试页，线上登录回合待验证。

### P2P

客户端执行 `carbforge-cli peer-id`，把公钥标识交给服务端。服务端在「网关 → 网络设置」填写 QUIC 监听地址，例如 `/ip4/0.0.0.0/udp/3427/quic-v1`，将客户端 Peer ID 加入允许列表，然后启动网关。客户端用从其网络可达的服务端 IP、UDP 端口和服务端 Peer ID 建立隧道。

```powershell
carbforge-cli tunnel /ip4/192.168.1.10/udp/3427/quic-v1/p2p/服务端PeerID --listen 127.0.0.1:3426
```

应用随后访问 `http://127.0.0.1:3426/v1`，使用服务端的网关密钥。桌面端「远端网关隧道」提供相同操作。已验证同机独立进程间的直连，公网直连依赖服务端 UDP 地址可达。

服务端也可以向双方都能访问的 Circuit Relay v2 中继预约。在网络设置的 P2P 监听地址中填写 `/ip6/中继IPv6/udp/端口/quic-v1/p2p/中继PeerID/p2p-circuit`。网关启动后显示的预约地址以 `/p2p/服务端PeerID` 结尾。客户端可以直接拨这个地址，双方会尝试用 DCUtR 升级为直连。

如果已知服务端的直连地址和预约地址，可在连接时同时填写。CLI 接受以下参数，桌面「远端网关隧道」提供相应的可选字段。

```powershell
carbforge-cli tunnel $directAddress --relay-fallback $reservedAddress --listen 127.0.0.1:3426
```

客户端首先校验两个地址指向相同的服务端身份。在首选地址拨号失败后才尝试预约地址。中继中断时，已经升级的直连仍可接受新的 HTTP 请求；中继恢复后，网关自动尝试重新预约。IPv6 回环专项可用 `cargo test --locked -p crabforge-core --test relay` 和 `cargo test --locked -p crabforge-core --lib dcutr_upgrades` 复现。跨机 IPv6 和不同 NAT 后的成功率仍需独立网络实测。

#### 签名邀请与断线恢复（CLI）

在客户端和网关分别执行 `crabforge-cli peer-id`。用独立的可信渠道核对网关 ID，保存为客户端的 `$gatewayId`。网关只为已列入允许列表的 `$clientId` 签发邀请。修改允许列表后，重启网关使其生效。两端应使用相同版本的核验协议，并保持系统时钟同步。

在网关上执行下列命令。`$directAddress` 和 `$reservedAddress` 均须为以 `/p2p/网关PeerID` 结尾的完整地址。只提供实际可用的线路。若已配置固定、可达的监听地址，可以省略所有 `--address` 参数。监听通配地址或端口 `0` 时，请填写客户端可达的 IP 和实际分配的 UDP 端口。

```powershell
crabforge-cli peer-invite $clientId --address $directAddress --address $reservedAddress --ttl 600
```

将单行输出私下交给指定客户端，存入 `$invite`。邀请用网关 Ed25519 身份签名，内容可读，包含客户端 ID、起止时间和线路，不含网关密钥。有效期为 1 至 3,600 秒，默认 600 秒，有效期内可重复使用。签发不会改动允许列表。

`--invite` 可以直接接收邀请字符串。下方使用 `-` 从标准输入读取一行，避免在进程参数中留下邀请。

```powershell
$invite | crabforge-cli peer-check $gatewayId --invite -
$invite | crabforge-cli tunnel $gatewayId --invite - --listen 127.0.0.1:3426
```

`peer-check` 先在本地校验签名、双方 ID 和有效期，再通过独立的 `/crabforge/gateway/verify/1.0.0` 子流发送 NextJSON 挑战。网关按连接的真实身份复核邀请，返回随机数、双方 ID 和 HTTP 流协议。客户端核对回执后输出 JSON 并断开，全程无需 HTTP 密钥。`tunnel` 会独立执行同一核验，成功后才开放本机端口。应用通过 `/crabforge/gateway/1.0.0` 传输原始 HTTP 请求，仍须使用网关密钥，无法取得本机管理权限。

客户端并发尝试最多两条直连地址，选择最先核验成功的路径。仅当直连均不可用时，才拨号至邀请中指定的一条中继线路。`route` 和 `address` 记录核验时选择的入口，后续 DCUtR 升级不会改写这份报告。`--invite` 不能与 `--relay-fallback` 同用。

失去最后一条连接后，隧道关闭原有 HTTP 会话，保留本机端口，并在邀请有效期内退避重连。恢复期间新连接会被关闭，隧道不重放请求。若写操作中途断线，请先确认远端是否已经执行。邀请到期不会切断现有连接，下一次断线后需重新签发。需要撤销节点访问时，请从允许列表移除该节点并重启网关，按需撤销对应的网关密钥。

### 同步供应商目录

在「供应商 → 同步供应商」中预览，或运行 `crabforge-cli provider sync <地址> --user <用户名> --password-env DAV_PASSWORD`。核对 API 地址、模型列表和跳过的供应商后，加上 `--apply <版本号>`。首次上传本机新增的供应商需要手动核对。用 `crabforge-cli sync-schedule providers status` 查看计划。

新建的供应商默认停用。请在接收设备核对完整地址并配置凭据后再启用。同名供应商的各协议地址、模型目录地址和认证头模式全部匹配时，才能合并模型列表、目录标识和上下文限制。Crabforge 格式还支持输出上限和推理档位。两端独立修改同一目录时会报告冲突。删除供应商、更改地址和切换启用状态只影响当前设备。

个人订阅、网页登录、订阅插件、本地模型和不兼容的模型映射会跳过。已有密钥及其环境变量名、账号、请求限制和路由策略保留在原设备。Magpie 备份中已有的密钥及无关字段会原样保留。

### 同步当前模型

在「快速连接客户端 → 同步当前模型」中预览，或运行 `crabforge-cli agents sync <地址> --user <用户名> --password-env DAV_PASSWORD`。首次合并优先展示远端选择。核对后加上 `--apply <版本号>`，即可更新已连接客户端的默认模型和推理强度。两者作为一项比较，双端改动冲突时停止合并。用 `crabforge-cli sync-schedule agents status` 查看计划。新增客户端须先手动预览并应用一次。

Antigravity CLI 的 `agy.subagent` 在每个同步位置单独保存比较记录。即使主模型受本机菜单限制，仍可合并有效的子代理目标。空字符串表示清除，字段缺失时保留本机选择。工作区批量工具的安装和授权留在本机。

未连接的客户端、菜单中缺失的选项和涉及个人账号的路由会跳过，保留两端现有选择。Magpie 备份中其他客户端、WSL 发行版和无关字段会原样保留。`profile sync` 独立同步已保存的模型列表，执行 `profile use <名称>` 才会应用方案。

`crabforge-cli agent <客户端> --saved` 支持 `codex`、`claude`、`agy`、`gemini`、`grok` 和 `qwen`。启动器读取对应客户端的本机选择，通过子进程环境变量传入网关密钥。Codex 可用 `--profile <方案名>` 指定 `CODEX_HOME` 下的 `<方案名>.config.toml`，Claude Code、Grok Build 和 Qwen Code 可用 `--profile <路径>` 指定已配置的文件。当前模型同步只管理默认配置文件。

Codex 会合并 `$CODEX_HOME/config.toml` 和当前方案的供应商配置。配置和启动时，Crabforge 会拒绝 `model_providers.crabforge` 中继承的其他凭据、非空请求头和查询参数。继承的 `model_catalog_url` 必须指向当前网关的 `/v1/codex/models`。网关启动参数、托管方案和门户生成的配置均将 `request_max_retries` 和 `stream_max_retries` 设为零，防止 HTTP 错误或断流后客户端重复提交。

### 使用已保存的 Grok 和 Qwen 配置

`crabforge-cli agent grok --saved` 和 `crabforge-cli agent qwen --saved` 会核对网关地址、供应商和模型，按来源文件分别创建独立目录。启动时会跟随模型和路由组的重命名，只加载仍可用的网关菜单。若所选模型已停用，启动器会提示重新选择。个人供应商配置保留在原文件中。使用自定义文件时，配置阶段加 `--file <路径>`，启动阶段加 `--profile <路径>`，两者指向同一个文件。

运行 `crabforge-cli client-setup grok --model <模型 ID> --effort high` 可同时保存模型和推理强度。可选档位包括 `none`、`minimal`、`low`、`medium`、`high`、`xhigh` 和 `max`，以路由与原生菜单共同支持的档位为准。指定不可用的档位会停止写入。切换模型时省略 `--effort`，会保留兼容的档位，或调整到最接近的可用档位。没有可用档位时会清除原值。也可以在界面选择「自动」清除原值。`--saved` 启动时不能再传入 `--effort` 或 `--reasoning-effort`。明确选择默认模型后会关闭可能覆盖选择的 Grok 活动配置。Grok 可能单独发起一次生成会话标题的请求。

Grok 会检查全局和模型级认证请求头、供应商引用和查询参数中的凭据。Qwen 会检查全局认证、模型凭据以及可能覆盖连接的生成参数。Qwen 0.x 的个人模型与网关模型需要使用不同的 ID。检测到冲突时，原配置及其写入记录会完整保留。

### 同步客户端偏好

在「快速连接客户端 → 同步客户端偏好」中预览，或运行 `crabforge-cli agents sync-settings <地址> --user <用户名> --password-env DAV_PASSWORD`。核对后加上 `--apply <版本号>`。同步读取 Magpie 的 `agentFiles`，仅更新已有的 Claude Code 和 Pi `settings.json`、Codex `config.toml`。每份原生配置最多 1 MiB。登录信息、环境变量、网关配置、模型、插件和钩子保留在本机。

首次合并时，预览会列出远端的主题、界面选项和支持的权限设置。Claude Code 的允许、询问、拒绝和附加目录列表会各自保留原顺序并追加缺少的项目。目录字段仅支持用户主目录下的相对位置。后续按目标地址和本机配置路径比较字段。双端修改同一选项且内容不同时，合并停止。已同步字段在一端消失时，另一端保持原样。

用 `crabforge-cli sync-schedule agent-files status` 查看计划。新增字段、权限、目录、清理期限和沙箱变更须重新预览。写入前会在本机加密保存原文件。运行 `crabforge-cli agents undo-settings claude`、`codex` 或 `pi` 对应的撤销命令，可恢复上一次同步前的文件。路径或文件内容在同步后发生变化时，恢复会停止。撤销只影响本机。

### 同步 MCP 服务器定义

运行 `crabforge-cli project-mcp library sync-definitions <地址> --user <用户名> --password-env DAV_PASSWORD` 预览，核对后加上 `--apply <版本号>`。使用 `crabforge-cli sync-schedule mcp status` 查看计划。新增的本机服务器需要先核对并应用一次，才能自动上传。

下载的服务器默认停用，且未分配项目。核对可执行文件、参数和服务地址后，再在本机启用。已启用、已分配或仍有项目配置记录的本机服务器不会被远端覆盖。`project-mcp library sync` 只负责发布项目分配。

使用 `${TOKEN}` 或 `Bearer ${TOKEN}` 引用环境变量。同步会跳过已登录 OAuth 的服务器、带有查询参数或片段的地址、含明文请求头或环境变量值的配置，以及检测到凭据的命令行参数。备份保留其他资源库内容。预览只显示服务器名、传输方式、程序名或服务来源及配置摘要。

### 同步用户资源库

在「客户端连接」中打开「斜杠命令」「子代理」「规则」「技能」「钩子」「环境变量」或「用户指令 → 指令集」，选择对应的同步操作。命令行使用 `crabforge-cli <commands|subagents|rules|skills|hooks|environment|instruction-sets> sync-definitions <地址>`。每类资源都能独立预览、应用和设定计划。首次上传新增的本机定义需要核对预览并添加 `--apply <版本号>`。

下载的资源保存在用户资源库中，默认不分配。预览显示名称、正文大小和内容指纹，还会列出子代理模型或规则的路径模式。请在本机编辑器中核对正文、技能和 MCP 引用，再分配给客户端或项目。没有路径模式的规则适用于所有对话。`commands sync`、`subagents sync` 和 `rules sync` 用于重新发布本机分配。

远端修改和删除会跳过已分配、已发布、等待发布或关联导入来源的本机定义。同步不会上传项目路径、分配记录和原生文件备份。插件附带的子代理、无法保留的工具限制、涉及个人账号的模型和检测到敏感信息的定义会跳过。

技能按目录整体同步，包括 `SKILL.md`、脚本、模板、二进制附件和 Unix 可执行标记。每个技能最多 16 MiB、1,024 个文件和目录，合并后的技能库最多 32 MiB、32,768 个文件和目录。上传时，远端保留的插件附件也计入总量。同步会跳过文件不完整、需要另行下载、路径不安全或检测到敏感信息的技能。Magpie 备份明确排除技能或 MCP 时，对应的同步会停止，保留本机内容。

在「技能 → 新建组」中搜索并选择成员。每个技能最多属于一组。点击组名旁的编辑按钮可以改名、移动成员或解散分组，技能文件和客户端分配保持不变。命令行使用 `crabforge-cli skills group <组名> <技能名>...` 添加成员，`skills group <新组名> --rename-from <原组名>` 改名，`skills ungroup <组名>` 解散分组。分组与技能一起同步，首次上传新组时需核对预览。遇到缺失成员或不兼容的分组时，两端保留各自的分组，仍可同步符合条件的技能文件。

打开技能编辑器，或运行 `crabforge-cli skills list` 查看 `snapshot` 路径。核对快照中的文件后，使用 `crabforge-cli skills assign <名称> --agent agy` 分配给 Antigravity CLI。`crabforge-cli skills sync` 重试本机分配，`crabforge-cli sync-schedule skills status` 查看加密同步计划。

「钩子 → 同步钩子定义」按名称合并用户钩子。预览显示触发事件和内容指纹。同步会跳过插件附带的钩子、无法识别的事件或匹配条件，以及检测到凭据的定义。同步过程不会运行命令或写入客户端配置。请在编辑器中核对下载的命令、匹配条件和超时时间，再分配给客户端或项目。`crabforge-cli hooks sync` 重试本机分配，`crabforge-cli sync-schedule hooks status` 查看加密同步计划。

「环境变量 → 同步变量名」只交换用户资源库中的名称。新条目的值和客户端列表均为空。已有值、分配和发布记录保留在原设备上。两端出现仅大小写不同的变量名时，同步会停止，以免在 Windows 上混淆。请统一名称后重新预览。`crabforge-cli sync-schedule environment status` 查看计划，`crabforge-cli environment sync` 重试本机分配。

「指令集 → 同步指令集」按 ID 合并名称与 Markdown。下载的指令集按来源顺序追加，默认关闭且不分配客户端。已启用或已分配的指令集受保护，关联外部文件或含有已识别敏感内容的条目会跳过。已有顺序、客户端分配、专属补充和记忆计划保留在本机。指令库最多 1,024 组，含比较记录共 4 MiB。通过 `crabforge-cli sync-schedule instructions status` 查看计划，在[用户指令](#用户指令)中预览并发布。

### 同步插件包

在「客户端连接 → 共享插件库 → 同步插件包」或通过 `crabforge-cli plugin-bundles sync-definitions <地址>` 预览加密备份中的 `library.plugins`。核对名称、大小和文件指纹后，加上 `--apply <版本号>` 应用。`crabforge-cli sync-schedule plugins status` 可查看独立的同步计划。

同步读取本机保存的快照，跳过文件缺失、组件被移除、远端清单有歧义或检测到敏感内容的插件包。Magpie 插件名最多 40 个字符，仅支持英文字母、数字、连字符和下划线，首尾必须是字母或数字。其他名称的插件包保留在本机。名称仅大小写不同时会停止合并。

单个插件包最多 16 MiB、1,024 个文件和目录，远端技能与插件合计最多 32 MiB、32,768 个文件和目录。本机插件索引上限为 8 MiB。Windows 会保留 Unix 可执行标记以供后续同步。

新上传的插件包默认关闭且不分配客户端。同步不会拉取仓库、运行安装程序或写入项目。已分配给项目或正在发布的本机插件包受保护。通过 `crabforge-cli plugin-bundles list` 查看 `folder`，核对文件后再分配给项目。

### 同步网关设置

在「网关 → 同步网关设置」中预览变更，或运行 `crabforge-cli settings sync <地址> --user <用户名> --password-env DAV_PASSWORD`。核对上传、下载和重置的字段后，在原命令末尾加上 `--apply <版本号>`。添加 `--every 0` 保存为手动同步，或选用 3、15、30、60 分钟的自动同步间隔。

供应商目录、记忆、账号组、模型方案、当前模型、MCP 服务器定义、斜杠命令、子代理、规则、技能、钩子、环境变量名、指令集和网关设置可以共用一份加密备份，各自保存同步位置、比较记录和计划。网关设置按字段合并路由超时、媒体模型和搜索偏好。搜索备用项按有序列表整体比较。两台设备对同一字段做了不同修改，或接收设备缺少选定的模型时，合并会停止。凭据、局域网访问、MCP 授权、对话托管搜索、脱敏和用量历史开关均保留本机设置。

执行 `crabforge-cli sync-schedule settings status` 查看计划。将 `status` 换成 `now` 可立即同步，`manual` 暂停自动同步，`off` 移除本机保存的同步位置和凭据。Magpie 的搜索 API 方案独立保存，设置同步会保留该方案。Magpie 不支持单独停用视频生成，尝试写入 `videoGen=off` 时，预览会提示不兼容。

### 跨设备用量与额度历史

在各设备启用「网关 → 本地用量历史」并重启网关。进入「路由 → 本地用量历史 → 同步用量」，为各设备指定同一 WebDAV 或 S3 目录和加密口令。也可以执行 `crabforge-cli usage-sync <地址> --user <用户名> --password-env DAV_PASSWORD` 预览，核对后加上 `--apply <版本号> --every 15`。`sync-schedule usage manual` 暂停定时同步，`sync-schedule usage off` 移除已保存的位置、凭据和对应的下载缓存，保留本机账本和远端文件。

`crabforge-cli usage 30d --shared --by device` 按设备汇总，`this` 代表本机。也可按 `model`、`client` 或 `day` 分组。只有请求发生时和导出时均符合条件的 API 用量可以上传。个人订阅、旧版未标记记录、插件账号、网页服务、转发网关和离线模型的记录保留在本机。下载数据不参与路由、限额结算、CSV 导出或后续上传。

设备标识保存在 `usage-computer.json`，发布校验密钥保存在 `usage-publisher.key`。这两个文件随本机保留。每台设备在成功同步时清理自己发布的超过 90 天的日文件。下载期间远端文件列表或版本发生变化时，保留上一次完整的报表。旧版缓存索引没有签名或签名校验失败时，重新同步用量即可从远端重建索引。

`crabforge-cli quota-history --shared` 展示最近 45 天的额度读数，每个窗口最多保留 6,000 个点。优先使用供应商返回的周期长度，缺失时从 `5-hour`、`Weekly` 等名称推断。月度周期从重置日期向前推算一个自然月。图表在重置处断开，读取历史不会额外请求供应商。

## 构建与验证

Windows 构建需要 Rust MSVC 工具链、Flutter Windows 桌面工具链及 Visual Studio C++ 桌面开发组件。桥接生成文件已纳入工作区。修改桥接 API 后，在 `gui` 目录使用与 `gui/pubspec.yaml` 同版的 `flutter_rust_bridge_codegen generate`。

```powershell
cargo build --locked --release -p crabforge-cli
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cd gui
flutter pub get
flutter analyze --no-pub
flutter build windows --release --no-pub
```

Windows 集成测试使用一个新的 `CRABFORGE_HOME` 目录，目录名以 `crabforge-gui-test-` 开头。`CRABFORGE_TEST_CLI` 指向构建好的 CLI 绝对路径。在 `gui` 目录执行 `flutter test integration_test/console_test.dart -d windows --no-pub`。第一次通过后，复用该目录，设置 `CRABFORGE_RESTART_CHECK=1` 并再次执行，以验证新进程恢复中文以及跟随系统语言。

Oh My Pi 桌面专项另用新的测试目录。将 `PI_CONFIG_DIR` 设为从 Windows 用户主目录到 `$env:CRABFORGE_HOME\omp` 的相对路径，将 `bun` 和 `omp` 加入 `PATH`。`omp --profile work config path` 应指向测试目录下的 `omp\profiles\work\agent`。在相同环境中运行 `flutter test integration_test/omp_settings_test.dart -d windows --no-pub`，再设置 `CRABFORGE_RESTART_CHECK=1` 验证冷启动。

从仓库根目录可以运行以下专项验收。

- 将受测试的客户端加入 `PATH`，执行 `cargo test --locked -p crabforge-cli --test agents -- --include-ignored --test-threads=1`。各客户端测试的运行条件可用 `cargo test --locked -p crabforge-cli --test agents -- --list` 查看。Windows 上的 Oh My Pi npm 入口还需要 Bun。
- 将 `KUBO_TEST_EXE` 设为 Kubo `ipfs` 可执行文件路径，执行 `cargo test --locked -p crabforge-core --test kubo -- --ignored`。测试创建临时 Kubo 仓库，在回环端口上验证两个方向的 QUIC 转发和 HTTP 密钥校验。
- 将 `LLAMA_TEST_SERVER` 和 `LLAMA_TEST_GGUF` 分别设为 llama.cpp 服务程序与模型权重路径，执行 `cargo test --locked -p crabforge-core --test llama local_weights -- --ignored --nocapture`。再将 `OLLAMA_TEST_PYTHON` 指向已安装官方 `ollama` 包的 Python，执行 `cargo test --locked -p crabforge-core --test llama official_ollama -- --ignored --nocapture`，可复现原生客户端的端到端测试。
- 设置 `CRABFORGE_CHROMEDRIVER`，执行 `cargo test --locked -p crabforge-core browser_submits -- --ignored`。

已验证的协议、客户端、内存测量条件和剩余差异见[兼容性与内存记录](docs/crabforge-validation.md)。
