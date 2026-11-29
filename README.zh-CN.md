<p align="center"><img src="assets/crabforge-mark.png" width="88" alt="Crabforge 标志"></p>

<h1 align="center">Crabforge</h1>

<p align="center">面向 AI 客户端的本地模型网关与控制台。</p>

<p align="center">
  <a href="https://github.com/blueokanna/Crabforge/releases/latest">下载</a> ·
  <a href="docs/windows-release.md">验证下载</a> ·
  <a href="README.md">English</a>
</p>

![Crabforge 的 Windows 紧凑布局，展示 Antigravity CLI 请求经网关回退到 DeepSeek](docs/screenshots/routes-zh.png)

*Windows `0.1.1` 开发构建，使用本地路由测试服务。*

在「供应商」中配置上游模型，在「路由组」中为客户端提供固定的模型 ID，再到「路由」查看网关的请求尝试记录。客户端使用同一个本地网关地址，上游连接由 Crabforge 统一管理。Flutter 桌面端和命令行工具共用 Rust 核心和配置。

## 快速开始

1. 从同一发行版下载适合当前平台的软件包及对应的 `.sha256` 文件。Windows x64 完整解压 ZIP 后运行 `desktop\crabforge.exe`。Linux x64 解压后运行 `crabforge/crabforge`。macOS arm64 解压后打开 `Crabforge.app`。Android 安装 arm64/x86_64 APK。[发行版](https://github.com/blueokanna/Crabforge/releases) · [Windows 验证指南](docs/windows-release.md)
2. 打开「供应商 → 添加供应商」，选择预设或填写自定义地址，粘贴上游 API 密钥，然后加载或填写模型 ID。若密钥已设置在启动环境中，请在「高级设置」中填写「API 密钥环境变量」。
3. 在「网关」中点击「启动网关」，再点击「复制客户端密钥」。如果没有修改监听地址，兼容 OpenAI 的客户端使用 `http://127.0.0.1:3425/v1`。填入刚才复制的客户端密钥，并在「模型」页复制要使用的模型 ID。

ZIP 根目录包含 `crabforge-cli.exe` 和 `carbforge-cli.exe`，两者提供相同的命令。也可以在能读取上游凭据的终端中运行 `./crabforge-cli.exe serve`。随后在解压目录另开一个 PowerShell 窗口，向默认地址的网关查询模型列表。

```powershell
$gatewayKey = (./crabforge-cli.exe key).Trim()
Invoke-RestMethod -Uri 'http://127.0.0.1:3425/v1/models' `
  -Headers @{ Authorization = "Bearer $gatewayKey" } |
  Select-Object -ExpandProperty data |
  Select-Object -ExpandProperty id
```

网关的 HTTP 服务监听回环地址。浏览器客户端跨源连接时，需将其来源加入允许列表。Windows 上的配置和网关密钥默认存放在 `%LOCALAPPDATA%\com.blue.crabforge`。桌面端可将 `CRABFORGE_HOME` 设为绝对路径，或为 CLI 指定 `--data-dir` 以隔离配置。Android 将配置保存在应用私有目录。

## 供应商、模型与路由

| 使用场景 | 操作方式 |
| --- | --- |
| 连接上游 | 通过预设添加供应商，或填写自定义 API 地址。在「模型」页搜索和复制桌面目录中的模型 ID。 |
| 用一个模型 ID 调度多个上游 | 创建路由组，选择顺序回退、轮询、加权或手动选择。路由组可设置请求匹配规则、首段内容超时和重试时限。 |
| 跟踪请求 | 在「路由」查看进行中和近期尝试的客户端、网关与上游模型。结果显示 HTTP 状态，或响应前取消。 |
| 在不同安装之间迁移配置 | 使用 `import-backup` 从支持的加密备份中选择要导入的条目，或用 `group share` 和 `group import` 导出和导入路由组。 |

网关提供 OpenAI Chat Completions、Responses、Anthropic Messages 和 Gemini Developer API 接口，可转发原生请求，也可转换受支持的生成请求。模型目录刷新、订阅用量和语音、图像、视频及决策接口取决于上游支持情况。[操作手册](CRABFORGE.md)

### 网页会话与离线模型

在桌面端安装 Chrome，并将匹配版本的 ChromeDriver 加入 `PATH`，或设置 `CRABFORGE_CHROMEDRIVER`。在「供应商」中添加 DeepSeek 网页版、ChatGLM 网页版或 Perplexity 网页版，然后从供应商卡片登录。每个站点使用独立的 Crabforge 浏览器配置。向 `/v1/chat/completions` 发送 `model` 和内容为字符串的 `messages`，可选 `stream`。每次请求开启新对话并带上请求中的历史消息。成功的流以 `[DONE]` 结束，上游在开始流式返回后失败时会收到 SSE 错误事件。Windows 测试使用三个站点的真实登录会话，验证了分段答复、完成、取消，以及关闭供应商标签页后返回的 SSE 错误。各段内容的返回时间取决于网页何时显示稳定的答复文本。

将 `llama-server` 加入 `PATH`，或将 `CRABFORGE_LLAMA_SERVER` 指向可执行文件。停止网关后，可用「供应商 → 导入 GGUF 模型」，或运行下方第一条命令。Crabforge 就地登记文件，在路由收到首次请求时启动回环地址上的 `llama-server`。第二条命令使用已安装的 llama.cpp 转换器，将受支持的本地 Safetensors 检查点转成 GGUF。Android 客户端可通过连接桌面网关使用离线模型。[llama.cpp](https://github.com/ggml-org/llama.cpp)

Windows 测试已从 DeepSeek R1 Distill Qwen 1.5B、Qwen3 4B 和转换后的 SmolLM2-135M-Instruct 检查点收到流式答复。原生文件选择器测试验证了就地登记，以及网关停止后推理进程退出、监听端口关闭。

```sh
crabforge-cli model import offline qwen3-4b "./Qwen3-4B-Q4_K_M.gguf"
crabforge-cli model import-hf local-hf smollm2 "./SmolLM2-135M-Instruct" "./smollm2.gguf" --converter "./llama.cpp/convert_hf_to_gguf.py" --python python
```

## 桌面界面与客户端

![Crabforge 的 Windows 客户端连接页，展示客户端设置、本地资源与网格中的客户端列表](docs/screenshots/clients-zh.png)

*Windows 源码构建 `7ee1760` 的客户端连接页。*

桌面端采用 Material 3 Expressive 配色与 Material Symbols Rounded 图标，跟随 Windows 强调色及系统的浅色、深色和高对比度设置。客户端和供应商预设在有对应素材时显示品牌图标。选择 Google Sans 时，汉字由 HarmonyOS Sans SC 渲染。选择 HarmonyOS Sans SC 时，英文和中文均使用该字体。[字体来源与许可证](assets/fonts/manifest.json)

- **Antigravity CLI。** 安装 `agy` 并将其加入 `PATH`。启动网关后，在项目目录运行 `crabforge-cli agent antigravity '<model-id>'`，填入从「模型」页复制的 ID。请将 `crabforge-cli` 加入 `PATH`，或用完整路径调用。启动器通过 Antigravity 的 Gemini API 密钥模式，为当前会话传入网关密钥和地址。[Antigravity 指南](docs/antigravity.md#简体中文)
- **快速连接客户端。** 打开「客户端连接 → 快速连接客户端」，可检测本机客户端、复制启动命令或查看 DeepSeek Harness 的自定义供应商参数。「供应商 → 账号与余额」可查询已配置密钥的 DeepSeek API 余额，也可打开 Antigravity CLI。登录 Antigravity 后，用 `/usage` 查看额度，或用 `/credits` 查看 AI 积分余额。[Antigravity 额度面板](https://antigravity.google/docs/cli/commands/usage/)
- **钩子与插件。** 打开「客户端连接 → 钩子」可添加命令钩子，或使用内置的 Rust 隐私钩子。将 `crabforge-cli` 加入客户端的 `PATH`，保存钩子并分配给支持的客户端。使用 Codex 时，在客户端通过 `/hooks` 审核并信任已分配的钩子。自定义 Rust 钩子可编译为可执行文件，从标准输入读取客户端的 JSON 事件，再将其路径填入钩子命令。「共享插件库」可导入包含该可执行文件的客户端原生插件包。
- **请求脱敏。** 在「网关」开启「发往上游前脱敏」，可遮盖发往上游的 JSON 中已识别的密钥和邮箱地址。开启后，multipart 上传会收到 HTTP 415。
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

在相应构建主机的 `gui` 目录运行 `flutter build linux --release`、`flutter build macos --release` 或 `flutter build apk --release --target-platform=android-arm64,android-x64`。Android 使用 JDK 17、NDK `28.2.13676358` 和 `cargo-ndk`。发布工作流在四个平台的原生冒烟测试通过后，将可验证的软件包附加到发行版。[平台 CI](.github/workflows/platform-build.yml) · [发布工作流](.github/workflows/windows-release.yml)

Crabforge 源码采用 PolyForm Perimeter License 1.0.0。第三方组件与资源适用各自的许可条款。[项目许可证](LICENSE) · [第三方许可证](licenses/)
