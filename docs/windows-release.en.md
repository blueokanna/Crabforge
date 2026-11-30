# Windows x64 releases

[简体中文](windows-release.md)

The release workflow builds the release commit and requires native checks on Windows, Linux, macOS, and Android. Windows stages the desktop, CLI, and app-local Visual C++ runtime for the portable EXE, MSI, and setup EXE. The publish job verifies SHA-256 sidecars and GitHub build provenance, then checks uploaded asset digests before publishing. [Build workflow](../.github/workflows/windows-build.yml) · [Release workflow](../.github/workflows/windows-release.yml)

Windows staging checks the required binaries and Flutter's `data/flutter_assets/NativeAssetsManifest.json`. It copies the files listed in CMake's Release install manifest, including any native libraries supplied by Flutter packages. [Staging script](../.github/scripts/stage-windows.ps1)

## Verify and run

Download the package and its `.sha256` sidecar from the same release. Install GitHub CLI and sign in with `gh auth login`. Enter the release tag and package path when prompted. The provenance check applies to the new packages and the ZIP from v0.1.2 and earlier. [GitHub Releases](https://github.com/blueokanna/Crabforge/releases) · [GitHub CLI](https://cli.github.com/)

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

- **Portable EXE** opens Crabforge directly. On first launch it extracts the runtime under `%LOCALAPPDATA%\Crabforge\Portable`. The version-specific directory contains the CLI and manifest.
- **MSI** installs Crabforge for all users and creates a Start menu shortcut.
- **Setup EXE** installs Crabforge for the current user and creates a Start menu shortcut.
- **Legacy ZIP** requires full extraction. Run `desktop\crabforge.exe` from the extracted directory.

From the installed or extracted directory, compare every packaged file to the included `SHA256SUMS`. New Windows releases also publish a copy of this manifest.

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

The CLI binaries are in the package root. The new packages include the Visual C++ runtime. Legacy ZIP releases may require the Microsoft Visual C++ x64 Redistributable. For signed builds, use `Get-AuthenticodeSignature` on the MSI, EXEs, and DLLs to inspect the publisher and timestamp. [Microsoft Visual C++ Redistributable](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist)

## Publish a release

Keep the versions in `Cargo.toml`, `gui/pubspec.yaml`, and `assets/pubspec.yaml` aligned. Run **Crabforge release** from `main` or push the matching version tag. Flutter `0.1.1+1` maps to `v0.1.1`. Higher build numbers are included in the tag, such as `v0.1.1+2`. Select a new version or build number for subsequent releases.

Configure the `android-release` GitHub environment with `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, and `ANDROID_KEY_PASSWORD` as secrets. Use the same publisher key for subsequent APK updates. The release job aligns the dual-ABI APK, signs it, and verifies the signature and alignment before attestation. The environment variable `ANDROID_SIGNING_CERT_SHA256` pins the publisher certificate when set.

To enable Authenticode, configure these settings in the `windows-release` GitHub environment. The package job signs the packaged EXEs and DLLs, portable launcher, both installers, and setup EXE uninstaller with SHA-256 and RFC 3161 timestamps. If any signing setting is supplied, the full certificate configuration is required.

| Setting | Scope | Value |
| --- | --- | --- |
| `WINDOWS_SIGNING_PFX_BASE64` | Secret | Base64-encoded publisher PFX with its private key and intermediate certificates |
| `WINDOWS_SIGNING_PFX_PASSWORD` | Secret | PFX password |
| `WINDOWS_SIGNING_CERT_THUMBPRINT` | Variable | Publisher certificate’s 40-character SHA-1 thumbprint |
| `WINDOWS_SIGNING_REQUIRED` | Variable | `true` to require Authenticode on every release |

The certificate chain must validate under Windows Authenticode policy on the runner. The SHA-1 thumbprint identifies the certificate. File and timestamp digests use SHA-256.
