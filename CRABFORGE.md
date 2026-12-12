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

路由组优先选择可用成员。等待期间，其他可选成员释放名额或结束冷却后可接手请求。指定账号或严格绑定的会话仍受原有约束。首个有效内容的超时按实际尝试顺序生效，最后一个可用成员沿用常规传输超时。

调低上限后，已发出的请求保留并发名额。网关在提交前按预留顺序复核名额。如果并发数或同时使用的账号数已达新上限，失效的预留会返回 HTTP 503。新会话超过调整后的上限时返回 `account_sessions`。这两种情况都不会消耗 RPM 额度。

网关按实际发出的请求计算 RPM。分类、计数、重试、认证协商和媒体下载产生的 HTTP 请求分别计数。同一次尝试中的后续请求保留并发名额，按开始等待的顺序获取频率额度。滚动窗口包含一秒连接时间余量。等待频率额度最长 120 秒，设置了更短的排队超时时间时采用较短值。

队列已满、排队超时、请求频率超限和账号会话数超限均返回 HTTP 429，对应 `queue_full`、`queue_timeout`、`rpm_limit` 和 `account_sessions`。前三种响应提供 `Retry-After`，最后一种提供 `X-Should-Retry: false`。可通过 `GET /v1/crabforge/concurrency` 查看排队和执行状态。`slot` 表示等待并发名额，`rpm` 表示等待频率额度，`upstream` 表示已预留名额或正在处理上游请求。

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
carbforge-cli agent claude deepseek/deepseek-chat -- -p "你好"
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

Qwen Code 和 Grok Build 的启动器分别使用 `agents/qwen` 和 `agents/grok`，通过子进程环境变量 `CRABFORGE_GATEWAY_KEY` 提供网关密钥。可用 `CRABFORGE_QWEN` 和 `CRABFORGE_GROK` 指定客户端的可执行文件。Qwen Code 0.x 在 `modelProviders.openai` 中读取模型列表，1.x 格式使用 `providers.crabforge`。Grok Build 按模型的原生能力选择 Responses、Messages 或 Chat Completions。

直接启动使用原生配置的客户端时，需在客户端环境中设置 `CRABFORGE_GATEWAY_KEY`。同步时会分别核对上下文窗口和输出上限，保留手动修改的数值。更换 Qwen 版本或移除模型时，只有整条配置仍与写入记录一致的生成项才会被清理。项目 MCP 路由关闭时，自动恢复直连会跳过包含明文请求头或可识别内嵌凭证的共享服务。可在服务库中改用 `${变量名}` 引用后重新同步。

Pi、mu、OmO 和 Prime Agent 各用 `agents/<客户端>/models.json`。启动器只更新其中的 `crabforge` 供应商，保留个人供应商条目，并为每个客户端写入它能解析的环境变量引用。

连接另一个模型网关时，用 `carbforge-cli models 供应商 --sync` 或桌面的「读取模型目录」再保存。目录中的 `native_endpoints` 表示模型能直接处理的协议，`preferred_endpoint` 表示上游首选协议。启动器据此配置每个模型。Pi 和 mu 的 Gemini 模型默认经 Chat 转换，OmO 和 Prime Agent 可直接使用 Gemini。Responses 模型支持严格模式，Messages 模型使用网关根地址。

首次同步已有 Pi 格式的配置会建立模型协议记录。此后，在 `models.json` 中给某个模型指定一个此前未由 Crabforge 写入的 `api`，下次同步会保留它及同一条目中的 `baseUrl`、`compat`。删除模型的 `api` 可恢复自动选择。

Oh My Pi 的命令名是 `omp`。Windows 使用 npm 安装的 Oh My Pi 19.2.1 时，需将 Bun 1.4.4 或更高版本加入 `PATH`。启动器按 `models.yml`、`models.yaml`、`models.json` 的顺序读取 `agents/omp` 中的目录，并将旧 JSON 中的供应商带入 YAML。它保留个人供应商，将网关密钥通过子进程的 `CRABFORGE_GATEWAY_KEY` 提供。对话使用 `/agent/omp` 下的协议地址。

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

每次尝试还会显示排队耗时、服务等级和上游停止原因，可按等级或停止原因搜索。用量历史和 CSV 中的 `tier_asked`、`tier_sent`、`tier_served` 分别记录客户端请求、网关提交和上游报告的等级。Claude 的 `speed` 为 `fast` 时优先记录 `fast`。ChatGPT 返回的 `auto` 和 `default` 无法确认实际等级，报告栏留空。`upstream_stop` 保留 `tool_calls`、`end_turn`、`completed` 和 `MAX_TOKENS` 等协议值。未知值留空。费用按配置的价目表估算。

会话路由查询结果中的 `tier_asked` 属于整个请求，`tries` 中每次尝试的 `tier`、`tier_served` 和 `upstream_stop` 分别表示提交等级、报告等级和停止原因。启用 OTLP 后，初次排队时间计入尝试跨度，`crabforge.queued_ms` 汇总该次尝试的所有等待时间，未排队时省略。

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

### 网页供应商

安装 Chrome 和匹配版本的 ChromeDriver，将驱动加入 `PATH` 或设置 `CRABFORGE_CHROMEDRIVER`。在「供应商」页添加 DeepSeek 网页或 ChatGLM 网页，点击该供应商，在弹出的浏览器中登录，再关闭登录窗口。CLI 也支持 `carbforge-cli web deepseek --login` 和 `carbforge-cli web chatglm --login`。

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
