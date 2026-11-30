# Windows x64 发行版

[English](windows-release.en.md)

发行工作流从发行提交构建，要求 Windows、Linux、macOS 和 Android 的原生检查全部通过。Windows 构建暂存桌面应用、命令行工具及随应用提供的 Visual C++ 运行库，再打包为便携 EXE、MSI 和安装 EXE。发布任务验证 SHA-256 文件与 GitHub 构建来源证明，核对上传后的摘要，再公开发行版。[构建工作流](../.github/workflows/windows-build.yml) · [发行工作流](../.github/workflows/windows-release.yml)

Windows 暂存步骤会检查必需的二进制文件及 Flutter 的 `data/flutter_assets/NativeAssetsManifest.json`，并按 CMake 的 Release 安装清单复制文件，包括 Flutter 依赖提供的原生库。[暂存脚本](../.github/scripts/stage-windows.ps1)

## 验证与运行

从同一发行版下载软件包和对应的 `.sha256` 文件。安装 GitHub CLI 并用 `gh auth login` 登录，然后按提示输入发行标签和下载路径。新版软件包及 v0.1.2 和更早版本的 ZIP 均可按此验证。[GitHub 发行版](https://github.com/blueokanna/Crabforge/releases) · [GitHub CLI](https://cli.github.com/)

```powershell
$repo = 'blueokanna/Crabforge'
$tag = Read-Host 'Release tag'
$archive = Read-Host 'Path to downloaded package'
$expected = (Get-Content -LiteralPath "$archive.sha256" -Raw).Trim().Split(' ')[0]
if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $expected) {
    throw 'Package SHA-256 mismatch'
}
$commit = gh api "repos/$repo/commits/$tag" --jq .sha
if ($LASTEXITCODE -or $commit -notmatch '^[0-9a-f]{40}$') { throw 'Cannot resolve release commit' }
gh attestation verify $archive --repo $repo --signer-workflow "$repo/.github/workflows/windows-release.yml" --source-digest $commit --deny-self-hosted-runners
if ($LASTEXITCODE) { throw 'Build provenance verification failed' }
```

- **便携 EXE** 可直接启动 Crabforge。首次启动会将运行文件解压到 `%LOCALAPPDATA%\Crabforge\Portable`，各版本的子目录中包含命令行工具和清单。
- **MSI** 为所有用户安装，并创建开始菜单快捷方式。
- **安装 EXE** 为当前用户安装，并创建开始菜单快捷方式。
- **旧版 ZIP** 需完整解压，再运行 `desktop\crabforge.exe`。

在安装或解压目录中执行以下命令，按包内的 `SHA256SUMS` 清单逐个校验文件。新版 Windows 发行也会单独提供该清单。

```powershell
foreach ($entry in Get-Content -LiteralPath '.\SHA256SUMS' -Encoding UTF8 -ErrorAction Stop) {
    if ($entry -notmatch '^([0-9a-f]{64})  (.+)$') { throw 'Invalid SHA256SUMS entry' }
    $digest = $Matches[1]
    $path = $Matches[2]
    if ((Get-FileHash -LiteralPath $path -Algorithm SHA256 -ErrorAction Stop).Hash -ne $digest) {
        throw "File SHA-256 mismatch for $path"
    }
}
```

CLI 位于软件包根目录。新版软件包自带 Visual C++ 运行库。旧版 ZIP 可能需要安装 Microsoft Visual C++ x64 Redistributable。对于已签名的软件包，可用 `Get-AuthenticodeSignature` 查看 MSI、EXE 和 DLL 的发布者与时间戳。[Microsoft Visual C++ Redistributable](https://learn.microsoft.com/zh-cn/cpp/windows/latest-supported-vc-redist)

## 发布新版本

保持 `Cargo.toml`、`gui/pubspec.yaml` 和 `assets/pubspec.yaml` 中的产品版本一致。从 `main` 手动运行 **Crabforge release**，或推送匹配的版本标签。Flutter `0.1.1+1` 对应 `v0.1.1`。更高的构建号会写入标签，例如 `v0.1.1+2`。后续发行请使用新的版本号或构建号。

在 GitHub 的 `android-release` 环境中设置 `ANDROID_KEYSTORE_BASE64`、`ANDROID_KEYSTORE_PASSWORD`、`ANDROID_KEY_ALIAS` 和 `ANDROID_KEY_PASSWORD` 四项密钥。后续 APK 更新须使用同一发布者密钥。发布任务对双 ABI APK 进行对齐和签名，并在生成构建来源证明前验证对齐与签名。可用环境变量 `ANDROID_SIGNING_CERT_SHA256` 固定发布者证书指纹。

如需启用 Authenticode，在 GitHub 的 `windows-release` 环境中配置以下项目。打包任务为包内 EXE 和 DLL、便携启动器、两种安装程序及安装 EXE 的卸载程序应用 SHA-256 签名和 RFC 3161 时间戳。提供任一签名项后，必须一并提供完整的证书配置。

| 配置 | 类型 | 值 |
| --- | --- | --- |
| `WINDOWS_SIGNING_PFX_BASE64` | Secret | 以 Base64 编码的发布者 PFX，包含私钥和中间证书 |
| `WINDOWS_SIGNING_PFX_PASSWORD` | Secret | PFX 密码 |
| `WINDOWS_SIGNING_CERT_THUMBPRINT` | Variable | 发布者证书的 40 字符 SHA-1 指纹 |
| `WINDOWS_SIGNING_REQUIRED` | Variable | 设置为 `true` 时，每个发行版均须通过 Authenticode 签名 |

证书链必须通过运行器的 Windows Authenticode 策略验证。SHA-1 指纹用于选择证书，文件和时间戳摘要均使用 SHA-256。
