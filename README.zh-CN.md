<p align="center"><img src="assets/crabforge-mark.png" width="88" alt="Crabforge 标志"></p>

<h1 align="center">Crabforge</h1>

<p align="center">本地模型网关、订阅控制台与 GGUF 智能体。</p>

<p align="center">
  <a href="https://github.com/blueokanna/Crabforge/releases/latest">下载</a> ·
  <a href="docs/windows-release.md">验证 Windows 下载</a> ·
  <a href="README.md">English</a>
</p>

Crabforge 为 AI 客户端提供统一的本地网关地址。在「供应商」接入 API 和订阅账号，在「路由组」发布固定的模型 ID，在「路由」查看每次上游请求的结果。桌面端和 CLI 也能用导入的 GGUF 或已配置的 API 模型运行智能体，调用选定的技能和只读工作区工具。两者共用 Rust 核心及配置。

如需在 **v0.1.1** 中配置供应商，请参阅该版本的 README。[v0.1.1 README](https://github.com/blueokanna/Crabforge/blob/v0.1.1/README.zh-CN.md)

![Windows 路由页，展示 Antigravity CLI、Crabforge 网关及两次上游请求](docs/screenshots/windows-0.1.5/routes-zh.png)

*Windows x64 桌面测试。OpenAI API 夹具返回 `503` 后，DeepSeek API 夹具返回 `200`。*

## 快速开始

1. 从同一发行版下载适合当前平台的软件包及对应的 `.sha256` 文件。Windows x64 可使用便携 EXE、MSI 或安装 EXE。Linux x64 解压后运行 `crabforge/crabforge`。macOS arm64 打开解压后 `crabforge` 目录中的 `Crabforge.app`。Android 7.0 或更高版本支持 `arm64-v8a` 和 `x86_64`。[发行版](https://github.com/blueokanna/Crabforge/releases) · [Windows 验证指南](docs/windows-release.md)
2. 打开「供应商 → 添加供应商」，选择预设或填写自定义地址。如果供应商需要密钥，可将密钥粘贴到「API 密钥（可选）」，或在「高级设置」中填写「API 密钥环境变量」。供应商支持时可用「读取模型目录」，也可手动填写上游模型 ID。
3. 在「网关」中点击「启动网关」，再点击「复制客户端密钥」。从右上角网关菜单进入「模型」并复制完整 ID。在兼容 OpenAI 的客户端中填入该 ID、网关 API 基址（默认 `http://127.0.0.1:3330/v1`）和 `sk-forge-` 开头的密钥。已有配置继续使用保存的端口，已配置的客户端也可以继续使用原来的十六进制密钥。

Windows 软件包包含 `crabforge-cli.exe` 及其旧名称 `carbforge-cli.exe`。在安装或解压目录运行 `./crabforge-cli.exe serve`，再在相同目录另开一个 PowerShell 窗口，用已保存的端口查询网关模型列表。

```powershell
$gatewayKey = (./crabforge-cli.exe key).Trim()
Invoke-RestMethod -Uri 'http://127.0.0.1:3330/v1/models' `
  -Headers @{ Authorization = "Bearer $gatewayKey" } |
  Select-Object -ExpandProperty data |
  Select-Object -ExpandProperty id
```

网关的 HTTP 服务监听回环地址。浏览器客户端跨源连接时，需将其来源加入允许列表。Windows 上的配置和网关密钥默认存放在 `%LOCALAPPDATA%\com.blue.crabforge`。桌面端和 CLI 都可通过 `CRABFORGE_HOME` 指定绝对路径，CLI 也可使用 `--data-dir`。Android 将配置保存在应用私有目录。

![Windows 网关页，右上角的网关状态菜单包含模型入口](docs/screenshots/windows-0.1.5/zh-gateway-menu.png)

## 供应商、模型与路由

| 使用场景 | 操作方式 |
| --- | --- |
| 连接上游 | 桌面网关运行中可添加和编辑供应商。保存后的地址、凭据和模型选择适用于新请求。在「模型」页复制带供应商前缀的模型 ID。 |
| 用一个模型 ID 调度多个上游 | 创建路由组，选择顺序回退、轮询、加权或手动选择。路由组可设置请求匹配规则、首段内容超时和重试时限。 |
| 跟踪请求 | 在「路由」查看进行中和近期尝试的客户端、网关与上游模型。结果显示 HTTP 状态，或响应前取消。 |
| 在不同安装之间迁移配置 | 使用 `import-backup` 从支持的加密备份中选择要导入的条目，或用 `group share` 和 `group import` 导出和导入路由组。 |

网关提供 OpenAI Chat Completions、Responses、Anthropic Messages 和 Gemini Developer API 接口，可转发原生请求，也可转换受支持的生成请求。模型目录刷新、订阅用量和语音、图像、视频及决策接口取决于上游支持情况。[操作手册](CRABFORGE.md)

使用 OpenAI API 密钥时，选择「OpenAI」预设并点击「读取模型目录」。网关会携带密钥请求 `https://api.openai.com/v1/models`。「高级设置」可覆盖目录地址、指定密钥环境变量，并配置定时刷新和模型纳入规则。网络或 HTTP 错误会显示在编辑器内。

Windows 上的 API 目录和推理优先使用代理环境变量，其次使用当前用户配置的手动系统代理。环回地址始终直连，适用的系统绕过规则和 `NO_PROXY` 也会生效。

### 订阅与网页会话

![Windows 供应商页，展示 Antigravity、ChatGPT 和原生订阅插件入口](docs/screenshots/windows-0.1.5/zh-providers.png)

| 接入方式 | 配置 |
| --- | --- |
| ChatGPT 订阅 | 安装官方 Codex CLI 或设置 `CRABFORGE_CODEX`，在「连接 ChatGPT」选择 OpenAI 网页或设备授权。 |
| OpenAI API | 选择「OpenAI」预设，填入 OpenAI Platform 签发的 API 密钥。 |
| Claude | 用 Claude Console 密钥连接 Anthropic Messages。Claude Code 支持自身的订阅登录，第三方 Claude.ai 登录需 Anthropic 许可。 |
| GitHub Copilot | 选择「连接 GitHub Copilot」，选取 Rust 适配器和官方运行时，再在浏览器授权。 |
| Antigravity | 安装 `agy` 1.5.18 或更新版本，在「供应商」中选择「Antigravity 插件」。Windows x64 包内置 Zig 适配器。 |
| Gemini | API 密钥使用「Gemini」预设。Gemini CLI 当前发布包依赖 Node.js，Crabforge 暂未提供其原生订阅适配器。 |
| Kimi Code 与 GLM Coding Plan | 选择与套餐密钥的服务及地区匹配的预设。 |
| 自定义订阅 | 点击「注册订阅插件」，导入 C、Zig、Rust 或汇编可执行文件的清单。 |

订阅插件可提供实时模型目录和可选的账号级或模型级额度。Crabforge 根据额度选择可用账号，登录和退出后会更新目录，正在运行的网关无需重启。[订阅与客户端配置](docs/subscriptions.md#订阅与客户端) · [原生插件](docs/subscription-plugins.md#订阅插件)

![Crabforge 0.1.4 Windows 实机显示两个测试账号的剩余额度及一个额度未知的账号](docs/screenshots/windows-0.1.4/subscription-accounts-zh.png)

*Windows Release 构建，使用 Rust 原生订阅插件提供的三个测试账号。*

「供应商 → 网页反代」支持 DeepSeek、智谱清言、Perplexity、ChatGPT、豆包、千问和腾讯元宝。安装 Chrome 和匹配版本的 ChromeDriver，将驱动加入 `PATH` 或设置 `CRABFORGE_CHROMEDRIVER`。登录后，供应商卡片提供「退出登录」和「切换账号」。豆包在后台复用已验证的标签页。Perplexity 在验证登录或手动刷新目录时读取账号的模型选择器。ChatGPT、豆包、千问和元宝使用各自网页中选中的模型。

使用网页模型时，请从「模型」复制完整 ID。路由组和 API 回退会跳过网页通道。每个站点一次处理一轮。检测到账号限制、验证页或限流时，该站点的自动请求会暂停，重启后仍然有效。在 Crabforge 的网页登录窗口检查站点状态后，点击「验证登录」可恢复。

安装 OpenCode V2 并启动网关后，可运行 `crabforge-cli agent opencode '<模型ID>'`。手动配置时使用 `http://127.0.0.1:3330/agent/opencode/v1`。网关按客户端会话 ID 续接对话和工具结果，新会话独立运行。网关重启、后台对话被回收或历史被编辑后，网关根据客户端提供的历史重建上下文。网页、Codex 和 Antigravity 账号路由支持文本与客户端函数工具。网页和 Antigravity 路由的工具调用取决于模型能否返回约定格式。

### 本地智能体

[本地 Harness 的工具权限与备用路由](docs/harness.md)

使用 GGUF 时，将 `llama-server` 加入 `PATH`，或设置 `CRABFORGE_LLAMA_SERVER`，停止网关后在「供应商 → 导入 GGUF 模型」登记权重文件。在「本地智能体」选择 GGUF 或已配置的 API 模型，再选择技能或允许读取的文件夹并点击「开始会话」。智能体可读取选定技能、列出工作区目录并打开 UTF-8 文本文件。对话历史和工具结果会发给主模型。「停止回复」可取消当前轮次。此功能可在网关停止时使用。[llama.cpp](https://github.com/ggml-org/llama.cpp)

如需咨询已登录的网页模型，可在会话设置中选择「网页模型」，或给 `local-agent` 加上 `--web-model <供应商/模型>`。发送 `/web 你的问题` 时，只有该问题会发给所选网站，网页回复会作为参考资料交给主模型。网页咨询默认关闭。

启动网关后，同一 GGUF 也可作为 API 模型使用，Android 客户端可通过点对点隧道连接桌面网关。CLI 的 `model import-hf` 支持通过已安装的 llama.cpp 转换器导入兼容的 Safetensors 检查点。[点对点隧道配置](CRABFORGE.md#p2p)

```sh
crabforge-cli model import offline qwen3-4b "./Qwen3-4B-Q4_K_M.gguf"
crabforge-cli skills import ./my-review-skill
crabforge-cli local-agent offline/qwen3-4b --workspace . --skill my-review-skill
```

Windows 上的 Qwen3 4B 实测调用了 `read_file` 和 `read_skill`，并在后续轮次复述了工具返回的值。工具调用取决于模型及其对话模板。

![Crabforge 0.1.4 Windows 本地智能体显示 Qwen3 4B 调用 read_skill 并返回审核代码](docs/screenshots/windows-0.1.4/local-agent-zh.png)

*网关停止时，导入的 Qwen3 4B GGUF 通过 `read_skill` 读取所选技能。*

## 桌面界面与客户端

![Windows 浅色客户端连接页，展示快速连接客户端入口、本地资源和客户端列表](docs/screenshots/windows-b19ead1d/clients-zh.png)

*基于 `b19ead1d` 的 Windows 开发构建。界面选中了 Claude Code，网关处于停止状态。*

桌面端采用 Material 3 Expressive 配色与 Material Symbols Rounded 图标，跟随 Windows 强调色及系统的浅色、深色和高对比度设置。客户端和供应商预设在有对应素材时显示品牌图标。选择 Google Sans 时，汉字由 HarmonyOS Sans SC 渲染。选择 HarmonyOS Sans SC 时，英文和中文均使用该字体。[字体来源与许可证](assets/fonts/manifest.json)

- **Antigravity CLI。** 安装 `agy` 并将其加入 `PATH`。启动网关后，在项目目录运行 `crabforge-cli agent antigravity '<model-id>'`，填入从「模型」页复制的 ID。请将 `crabforge-cli` 加入 `PATH`，或用完整路径调用。启动器通过 Antigravity 的 Gemini API 密钥模式，为当前会话传入网关密钥和地址。[Antigravity 指南](docs/antigravity.md#简体中文)
- **快速连接客户端。** 打开「客户端连接 → 快速连接客户端」，先选择模型，再复制 Codex 或 Claude Code 的启动命令、DeepSeek Harness 的供应商设置，或 WorkBuddy 的自定义协议地址。套餐 API 和已登录的网页模型都可使用这套设置。[订阅与客户端配置](docs/subscriptions.md#订阅与客户端)
- **账号与余额。** 在「供应商 → 账号与余额」查询已配置密钥的 DeepSeek API 余额。点击「Antigravity CLI → 打开 Antigravity CLI」。在已登录的终端输入 `/usage` 查看模型额度和重置时间，或输入 `/credits` 查看 AI 积分余额。[模型额度](https://antigravity.google/docs/cli/commands/usage/) · [AI 积分](https://antigravity.google/docs/cli/commands/credits/)
- **钩子与插件。** 打开「客户端连接 → 钩子」可添加命令钩子，或使用内置的 Rust 隐私钩子。将 `crabforge-cli` 加入客户端的 `PATH`，保存钩子并分配给支持的客户端。使用 Codex 时，在客户端通过 `/hooks` 审核并信任已分配的钩子。自定义 Rust 钩子可编译为可执行文件，从标准输入读取客户端的 JSON 事件，再将其路径填入钩子命令。「共享插件库」可导入包含该可执行文件的客户端原生插件包。
- **原生 MCP 工具。** 在客户端的「项目 MCP → MCP 库」中选择「添加原生可执行文件」，再将工具分配给项目。Rust、C 或汇编程序需匹配客户端操作系统和架构，并通过标准输入和输出实现 MCP。对 OpenCode V2，此入口会写入 `mcp.servers`，并使用经典 MCP 握手。工具支持 `2026-07-28` 协议时，可在库条目中修改 `opencode_protocol`。[OpenCode MCP](https://opencode.ai/docs/mcp-servers)
- **请求脱敏。** 停止网关后，在「网关」页开启「发往上游前脱敏」。网关在转发前遮盖 JSON 中已识别的密钥和邮箱地址。开启后，multipart 上传会收到 HTTP 415。
- **本地会话与记忆。** 在「客户端连接」中管理项目指令、MCP 与记忆。可选任务包括提炼记忆、夜间整理、发布到客户端指令和 WebDAV 同步。命令行帮助见 `crabforge-cli memory --help`。[操作手册](CRABFORGE.md)

## 从源码构建

CI 固定使用 Rust `1.99.1` 与 Flutter `3.47.9`。在 Windows 上安装 Visual Studio 的「使用 C++ 的桌面开发」工作负载及 Windows SDK，再从仓库根目录执行以下命令。[Windows CI](.github/workflows/windows-build.yml)

```powershell
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo build --locked --release --package crabforge-cli
Set-Location gui
flutter pub get --enforce-lockfile
flutter analyze --no-pub
flutter test --no-pub
flutter build windows --release --no-pub
```

在相应构建主机的 `gui` 目录先运行 `flutter pub get --enforce-lockfile`，再运行 `flutter build linux --release`、`flutter build macos --release` 或 `flutter build apk --release --target-platform=android-arm64,android-x64`。Android 使用 JDK 17、NDK `28.2.13676358`、`cargo-ndk` `4.1.2`，以及 `aarch64-linux-android` 和 `x86_64-linux-android` 两个 Rust 目标。[平台 CI](.github/workflows/platform-build.yml)

发行前须通过四个平台的原生检查。软件包均附带 SHA-256 校验文件和 GitHub 构建来源证明。Windows 包内含 `SHA256SUMS` 清单，发行时也会单独提供该清单。Android APK 带有配置的发布者签名。Windows 是否包含 Authenticode 签名取决于发布签名配置。[发布工作流](.github/workflows/windows-release.yml)

Crabforge 源码采用 PolyForm Perimeter License 1.0.0。第三方组件与资源适用各自的许可条款。[项目许可证](LICENSE) · [第三方许可证](licenses/)
