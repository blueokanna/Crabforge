[CmdletBinding()]
param(
    [Parameter(Mandatory)][string] $Package,
    [Parameter(Mandatory)][string] $Output,
    [Parameter(Mandatory)][ValidatePattern('^v[0-9]+\.[0-9]+\.[0-9]+(?:\+[0-9]+)?$')][string] $Tag,
    [Parameter(Mandatory)][string] $Tools,
    [switch] $Authenticode
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$Package = (Resolve-Path -LiteralPath $Package).Path
$requiredFiles = @(
    'carbforge-cli.exe', 'crabforge-cli.exe', 'LICENSE', 'THIRD_PARTY_NOTICES',
    'desktop/crabforge.exe', 'desktop/crabforge-antigravity.exe', 'desktop/crabforge_bridge.dll', 'desktop/flutter_windows.dll',
    'desktop/crabforge-copilot.exe', 'desktop/native-plugins.json',
    'desktop/crabforge-workbuddy.exe', 'desktop/crabforge-zcode.exe', 'desktop/crabforge-qoder.exe',
    'desktop/crabforge-trae.exe', 'desktop/crabforge-kiro.exe', 'desktop/crabforge-opencode-zen-free.exe',
    'desktop/file_selector_windows_plugin.dll', 'desktop/vcruntime140_1.dll', 'desktop/msvcp140.dll', 'desktop/data/app.so',
    'desktop/data/icudtl.dat', 'desktop/data/flutter_assets/AssetManifest.bin'
)
foreach ($required in $requiredFiles) {
    if (!(Test-Path -LiteralPath (Join-Path $Package $required) -PathType Leaf)) {
        throw "Release binary is missing: $required"
    }
}

$files = @(Get-ChildItem -LiteralPath $Package -Recurse -File -Force)
if (Test-Path -LiteralPath (Join-Path $Package 'SHA256SUMS')) {
    throw 'Package already contains a SHA-256 manifest.'
}

function Invoke-WithPublisherCertificate([scriptblock] $Action) {
    $thumbprint = $env:WINDOWS_SIGNING_CERT_THUMBPRINT
    if ([string]::IsNullOrWhiteSpace($env:WINDOWS_SIGNING_PFX_BASE64) -or
        [string]::IsNullOrWhiteSpace($env:WINDOWS_SIGNING_PFX_PASSWORD) -or
        $thumbprint -notmatch '^[0-9A-Fa-f]{40}$') {
        throw 'Authenticode requires WINDOWS_SIGNING_PFX_BASE64, WINDOWS_SIGNING_PFX_PASSWORD, and WINDOWS_SIGNING_CERT_THUMBPRINT.'
    }

    $sdkSignTools = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits/10/bin/*/x64/signtool.exe'
    $signTool = Get-ChildItem -Path $sdkSignTools -File |
        Sort-Object { [version]$_.Directory.Parent.Name } -Descending | Select-Object -First 1
    if (!$signTool) { throw 'Windows SDK SignTool is unavailable.' }

    $storePath = "Cert:\CurrentUser\My\$thumbprint"
    if (Test-Path -LiteralPath $storePath) { throw 'The signing certificate is already installed in the runner.' }
    $pfx = Join-Path $env:RUNNER_TEMP ("crabforge-signing-{0}.pfx" -f [Guid]::NewGuid())
    $password = ConvertTo-SecureString $env:WINDOWS_SIGNING_PFX_PASSWORD -AsPlainText -Force
    $pfxBytes = $null
    try {
        $pfxBytes = [Convert]::FromBase64String($env:WINDOWS_SIGNING_PFX_BASE64)
        [IO.File]::WriteAllBytes($pfx, $pfxBytes)
        $endEntities = @((Get-PfxData -FilePath $pfx -Password $password).EndEntityCertificates)
        if ($endEntities.Count -ne 1 -or $endEntities[0].Thumbprint -ne $thumbprint) {
            throw 'The PFX must contain one end-entity certificate matching the configured publisher thumbprint.'
        }
        $certificates = @(Import-PfxCertificate -FilePath $pfx -CertStoreLocation 'Cert:\CurrentUser\My' -Password $password)
        $certificate = $certificates | Where-Object Thumbprint -EQ $thumbprint | Select-Object -First 1
        if (!$certificate -or !$certificate.HasPrivateKey) {
            throw 'The configured publisher certificate and private key were not found in the PFX.'
        }
        Remove-Item -LiteralPath $pfx
        [Array]::Clear($pfxBytes)
        Remove-Item Env:WINDOWS_SIGNING_PFX_BASE64, Env:WINDOWS_SIGNING_PFX_PASSWORD

        & $Action $signTool.FullName $thumbprint
    } finally {
        if (Test-Path -LiteralPath $pfx) { Remove-Item -LiteralPath $pfx -Force }
        if ($null -ne $pfxBytes) { [Array]::Clear($pfxBytes) }
        $password.Dispose()
        if (Test-Path -LiteralPath $storePath) { Remove-Item -LiteralPath $storePath -DeleteKey }
    }
}

function Add-PublisherSignature([string] $SignTool, [string] $Thumbprint, [string] $Path) {
    $status = Get-AuthenticodeSignature -LiteralPath $Path
    $append = if ($status.SignerCertificate) { @('/as') } else { @() }
    & $SignTool sign @append /sha1 $Thumbprint /s My /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 $Path
    & $SignTool verify /pa /all /tw $Path
}

$build = {
    param([string] $SignTool, [string] $Thumbprint)
    if ($SignTool) {
        foreach ($file in $files | Where-Object Extension -In '.exe', '.dll') {
            Add-PublisherSignature $SignTool $Thumbprint $file.FullName
        }
        $registryPath = Join-Path $Package 'desktop/native-plugins.json'
        $registry = Get-Content -LiteralPath $registryPath -Raw | ConvertFrom-Json
        foreach ($entry in $registry.packages) {
            foreach ($artifact in $entry.artifacts) {
                $binary = Join-Path (Split-Path -Parent $registryPath) $artifact.file
                $artifact.sha256 = (Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash.ToLowerInvariant()
            }
        }
        $registry | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $registryPath -Encoding utf8NoBOM
    }

    $manifest = foreach ($file in $files | Sort-Object FullName -CaseSensitive) {
        $relative = [IO.Path]::GetRelativePath($Package, $file.FullName).Replace('\', '/')
        "{0}  {1}" -f (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant(), $relative
    }
    $manifestPath = Join-Path $Package 'SHA256SUMS'
    $manifest | Set-Content -LiteralPath $manifestPath -Encoding utf8NoBOM
    New-Item -ItemType Directory -Path $Output | Out-Null
    $outputPath = (Resolve-Path -LiteralPath $Output).Path
    $stem = "crabforge-$($Tag.Substring(1))-windows-x64"
    $portable = Join-Path $outputPath "$stem-portable.exe"
    $msi = Join-Path $outputPath "$stem.msi"
    $setup = Join-Path $outputPath "$stem-setup.exe"
    $icon = Join-Path $PSScriptRoot '../../gui/windows/runner/resources/app_icon.ico'
    $target = 'x86_64-pc-windows-msvc'
    $staging = Join-Path (Split-Path -Parent $outputPath) "$stem-packaging"
    New-Item -ItemType Directory -Path $staging | Out-Null
    try {
        $tarball = Join-Path $staging 'payload.tar.gz'
        $list = Join-Path $staging 'payload.txt'
        $relativeFiles = ($files.FullName + $manifestPath) | ForEach-Object {
            [IO.Path]::GetRelativePath($Package, $_).Replace('\', '/')
        }
        [IO.File]::WriteAllLines($list, [string[]]$relativeFiles, [Text.UTF8Encoding]::new($false))
        tar.exe -czf $tarball -C $Package -T $list
        $env:CRABFORGE_PORTABLE_PAYLOAD = $tarball
        $env:CRABFORGE_PORTABLE_SHA256 = (Get-FileHash -LiteralPath $tarball -Algorithm SHA256).Hash.ToLowerInvariant()
        Push-Location (Join-Path $PSScriptRoot '../..')
        try {
            cargo rustc --locked --release -p crabforge-windows-portable --target $target --target-dir $staging -- -C target-feature=+crt-static
        } finally {
            Pop-Location
            Remove-Item Env:CRABFORGE_PORTABLE_PAYLOAD, Env:CRABFORGE_PORTABLE_SHA256
        }
        Copy-Item -LiteralPath (Join-Path $staging "$target/release/crabforge-windows-portable.exe") -Destination $portable

        $wix = Join-Path $Tools 'wix/wix.exe'
        $version = $Tag.Substring(1).Split('+')[0]
        & $wix build -arch x64 -d "Payload=$Package" -d "Version=$version" -d "Icon=$icon" `
            -pdbtype none -o $msi (Join-Path $PSScriptRoot '../windows/Crabforge.wxs')
        $inno = Join-Path $Tools 'inno/ISCC.exe'
        $sign = @()
        if ($SignTool) {
            Add-PublisherSignature $SignTool $Thumbprint $portable
            Add-PublisherSignature $SignTool $Thumbprint $msi
            $sign = @('/DSigned=yes', "/DSignedUninstallerPath=$staging", ('/Spublisher=$q{0}$q sign /sha1 {1} /s My /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 $f' -f $SignTool, $Thumbprint))
        }
        & $inno /Qp @sign "/DReleaseVersion=$($Tag.Substring(1))" "/DIconPath=$icon" "/DPayloadPath=$Package" `
            "/DOutputPath=$outputPath" "/DOutputName=$stem-setup" (Join-Path $PSScriptRoot '../windows/Crabforge.iss')
        if ($SignTool) { & $SignTool verify /pa /tw $setup }

        Copy-Item -LiteralPath $manifestPath -Destination (Join-Path $outputPath "$stem-SHA256SUMS")
        foreach ($artifact in $portable, $msi, $setup, (Join-Path $outputPath "$stem-SHA256SUMS")) {
            $digest = (Get-FileHash -LiteralPath $artifact -Algorithm SHA256).Hash.ToLowerInvariant()
            [IO.File]::WriteAllText("$artifact.sha256", "$digest  $([IO.Path]::GetFileName($artifact))`n")
        }
    } finally {
        Remove-Item -LiteralPath $staging -Recurse -Force
    }
}

if ($Authenticode) { Invoke-WithPublisherCertificate $build } else { & $build }
