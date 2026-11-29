<p align="center"><img src="assets/crabforge-mark.png" width="88" alt="Crabforge 标志"></p>

<h1 align="center">Crabforge</h1>

<p align="center">面向 AI 客户端的本地模型网关与控制台。</p>

<p align="center">
  <a href="https://github.com/blueokanna/Crabforge/releases/latest">下载</a> ·
  <a href="docs/windows-release.md">验证 Windows 下载</a> ·
  <a href="README.md">English</a>
</p>

Crabforge 为 AI 客户端提供统一的本地网关地址。在「供应商」中配置上游，在「路由组」中为客户端提供固定的模型 ID，再到「路由」查看每次上游请求的结果。Flutter 控制台和命令行工具共用 Rust 核心和配置。

如需在 **v0.1.1** 中配置供应商，请参阅该版本的 README。[v0.1.1 README](https://github.com/blueokanna/Crabforge/blob/v0.1.1/README.zh-CN.md)

![Windows 深色路由页，展示 Antigravity CLI、Crabforge 网关及两次上游请求](docs/screenshots/windows-b19ead1d/routes-zh.png)

*基于 `b19ead1d` 的 Windows 开发构建。在本地路由测试中，OpenAI 返回 `503`，网关回退到 DeepSeek 并收到 `200`。*

## 快速开始

1. 从同一发行版下载适合当前平台的软件包及对应的 `.sha256` 文件。Windows x64 可直接运行便携 EXE，或使用 MSI 和安装 EXE。使用 v0.1.2 的 Windows ZIP 时，完整解压后运行 `desktop\crabforge.exe`。Linux x64 解压后运行 `crabforge/crabforge`。macOS arm64 打开解压后 `crabforge` 目录中的 `Crabforge.app`。Android 7.0 或更高版本可安装同时支持 `arm64-v8a` 和 `x86_64` 的 APK。[发行版](https://github.com/blueokanna/Crabforge/releases) · [Windows 验证指南](docs/windows-release.md)
2. 打开「供应商 → 添加供应商」，选择预设或填写自定义地址。如果供应商需要密钥，可将密钥粘贴到「API 密钥（可选）」，或在「高级设置」中填写「API 密钥环境变量」。供应商支持时可用「读取模型目录」，也可手动填写上游模型 ID。
3. 在「网关」中点击「启动网关」，再点击「复制客户端密钥」。在兼容 OpenAI 的客户端中填入网关的 API 基址（默认 `http://127.0.0.1:3330/v1`）、复制的客户端密钥，以及「模型」页中的完整 ID。已有配置继续使用保存的端口。

Windows 软件包包含 `crabforge-cli.exe` 及其旧名称 `carbforge-cli.exe`。在安装或解压目录打开能读取上游凭据的终端，运行 `./crabforge-cli.exe serve`。在相同目录另开一个 PowerShell 窗口查询网关的模型列表。v0.1.2 的默认配置使用 `3425`。

```powershell
$gatewayKey = (./crabforge-cli.exe key).Trim()
Invoke-RestMethod -Uri 'http://127.0.0.1:3330/v1/models' `
  -Headers @{ Authorization = "Bearer $gatewayKey" } |
  Select-Object -ExpandProperty data |
  Select-Object -ExpandProperty id
```

网关的 HTTP 服务监听回环地址。浏览器客户端跨源连接时，需将其来源加入允许列表。Windows 上的配置和网关密钥默认存放在 `%LOCALAPPDATA%\com.blue.crabforge`。桌面端和 CLI 都可通过 `CRABFORGE_HOME` 指定绝对路径，CLI 也可使用 `--data-dir`。Android 将配置保存在应用私有目录。

## 供应商、模型与路由

| 使用场景 | 操作方式 |
| --- | --- |
| 连接上游 | 通过预设添加供应商，或填写自定义 API 地址。在「模型」页搜索和复制桌面目录中的模型 ID。 |
| 用一个模型 ID 调度多个上游 | 创建路由组，选择顺序回退、轮询、加权或手动选择。路由组可设置请求匹配规则、首段内容超时和重试时限。 |
| 跟踪请求 | 在「路由」查看进行中和近期尝试的客户端、网关与上游模型。结果显示 HTTP 状态，或响应前取消。 |
| 在不同安装之间迁移配置 | 使用 `import-backup` 从支持的加密备份中选择要导入的条目，或用 `group share` 和 `group import` 导出和导入路由组。 |

网关提供 OpenAI Chat Completions、Responses、Anthropic Messages 和 Gemini Developer API 接口，可转发原生请求，也可转换受支持的生成请求。模型目录刷新、订阅用量和语音、图像、视频及决策接口取决于上游支持情况。[操作手册](CRABFORGE.md)

### 网页会话与离线模型

在桌面端安装 Chrome，并将匹配版本的 ChromeDriver 加入 `PATH`，或设置 `CRABFORGE_CHROMEDRIVER`。在「供应商」中添加 DeepSeek、ChatGLM、Perplexity 或 ChatGPT 网页版，再打开供应商卡片登录。每个站点使用独立的 Crabforge 浏览器配置。Perplexity 登录后会读取当前账号可选的模型。权限变化时，在供应商卡片上点击「读取模型」。ChatGPT 网页版使用其浏览器配置中当前选中的模型。

在 OpenCode 中，将 API 基址设为 `http://127.0.0.1:3330/agent/opencode/`，从「模型」页复制 ID。例如，账号可以使用 GPT-6.2 Sol 时，填入 `perplexity-web/gpt-6.2-sol`。网页请求会携带文本历史开启新对话。客户端执行模型请求的函数并回传结果。函数调用在网页回复完成后返回，模型可能拒绝调用或返回无效格式。使用 Chat Completions 时，成功的流以 `[DONE]` 结束，流开始后发生的错误会以 SSE 错误事件返回。

安装 OpenCode V2 并启动网关后，可运行 `crabforge-cli agent opencode perplexity-web/gpt-6.2-sol` 启动已配置的会话。请求账号模型目录中缺少的 ID 时，网关返回 `model_not_found`。[订阅与客户端配置](docs/subscriptions.md#订阅与客户端)

将 `llama-server` 加入 `PATH`，或将 `CRABFORGE_LLAMA_SERVER` 指向可执行文件。停止网关后，可用「供应商 → 导入 GGUF 模型」，或运行下方第一条命令。Crabforge 就地登记文件，在路由收到首次请求时启动回环地址上的 `llama-server`。第二条命令使用已安装的 llama.cpp 转换器，将受支持的本地 Safetensors 检查点转成 GGUF。Android 客户端可通过点对点隧道连接桌面网关来使用这些模型。[llama.cpp](https://github.com/ggml-org/llama.cpp) · [点对点隧道配置](CRABFORGE.md#p2p)

Windows 测试已从 DeepSeek R1 Distill Qwen 1.5B、Qwen3 4B 和转换后的 SmolLM2-135M-Instruct 检查点收到流式答复。原生文件选择器测试验证了就地登记，以及网关停止后推理进程退出、监听端口关闭。

```sh
crabforge-cli model import offline qwen3-4b "./Qwen3-4B-Q4_K_M.gguf"
crabforge-cli model import-hf local-hf smollm2 "./SmolLM2-135M-Instruct" "./smollm2.gguf" --converter "./llama.cpp/convert_hf_to_gguf.py" --python python
```

## 桌面界面与客户端

![Windows 浅色客户端连接页，展示快速连接客户端入口、本地资源和客户端列表](docs/screenshots/windows-b19ead1d/clients-zh.png)

*基于 `b19ead1d` 的 Windows 开发构建。界面选中了 Claude Code，网关处于停止状态。*

桌面端采用 Material 3 Expressive 配色与 Material Symbols Rounded 图标，跟随 Windows 强调色及系统的浅色、深色和高对比度设置。客户端和供应商预设在有对应素材时显示品牌图标。选择 Google Sans 时，汉字由 HarmonyOS Sans SC 渲染。选择 HarmonyOS Sans SC 时，英文和中文均使用该字体。[字体来源与许可证](assets/fonts/manifest.json)

- **Antigravity CLI。** 安装 `agy` 并将其加入 `PATH`。启动网关后，在项目目录运行 `crabforge-cli agent antigravity '<model-id>'`，填入从「模型」页复制的 ID。请将 `crabforge-cli` 加入 `PATH`，或用完整路径调用。启动器通过 Antigravity 的 Gemini API 密钥模式，为当前会话传入网关密钥和地址。[Antigravity 指南](docs/antigravity.md#简体中文)
- **快速连接客户端。** 打开「客户端连接 → 快速连接客户端」，可检测本机的 Codex、Claude Code 等客户端。网关使用固定端口时，可复制受支持 CLI 的启动命令。使用 DeepSeek Harness 时，按显示的参数在 Harness 中添加 `openai-completions` 自定义供应商，再粘贴 Crabforge 客户端密钥。
- **账号与余额。** 在「供应商 → 账号与余额」查询已配置密钥的 DeepSeek API 余额。点击「Antigravity CLI → 打开 Antigravity CLI」。在已登录的终端输入 `/usage` 查看模型额度和重置时间，或输入 `/credits` 查看 AI 积分余额。[模型额度](https://antigravity.google/docs/cli/commands/usage/) · [AI 积分](https://antigravity.google/docs/cli/commands/credits/)
- **钩子与插件。** 打开「客户端连接 → 钩子」可添加命令钩子，或使用内置的 Rust 隐私钩子。将 `crabforge-cli` 加入客户端的 `PATH`，保存钩子并分配给支持的客户端。使用 Codex 时，在客户端通过 `/hooks` 审核并信任已分配的钩子。自定义 Rust 钩子可编译为可执行文件，从标准输入读取客户端的 JSON 事件，再将其路径填入钩子命令。「共享插件库」可导入包含该可执行文件的客户端原生插件包。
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
