[CmdletBinding()]
param([Parameter(Mandatory)][string] $Destination)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$root = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$target = 'x86_64-pc-windows-msvc'
$cargoOutput = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }

Push-Location $root
try {
    $build = Join-Path $root 'gui/build/windows/x64'
    $desktop = Join-Path $build 'runner/Release'
    # The runner is linked directly into Release, so CMake may omit it from the install manifest.
    $desktopFiles = @(
        'crabforge.exe'
        'crabforge_bridge.dll'
        'flutter_windows.dll'
        'file_selector_windows_plugin.dll'
        'data\app.so'
        'data\icudtl.dat'
        'data\flutter_assets\NativeAssetsManifest.json'
        foreach ($path in Get-Content -LiteralPath (Join-Path $build 'install_manifest.txt')) {
            $file = [IO.Path]::GetRelativePath($desktop, $path)
            if ([IO.Path]::IsPathRooted($file) -or $file -match '^\.\.(?:[\\/]|$)') {
                throw "CMake installed a file outside the Release desktop: $path"
            }
            $file
        }
    ) | Select-Object -Unique
    foreach ($file in $desktopFiles) {
        if (!(Test-Path -LiteralPath (Join-Path $desktop $file) -PathType Leaf)) {
            throw "Missing desktop output: $file"
        }
    }
    $logo = Join-Path $desktop 'data/flutter_assets/packages/crabforge_assets/crabforge-mark.png'
    if ((Get-FileHash -LiteralPath $logo).Hash -ne (Get-FileHash -LiteralPath 'assets/crabforge-mark.png').Hash) {
        throw 'The packaged Crabforge logo does not match assets/crabforge-mark.png.'
    }
    New-Item -ItemType Directory -Path $Destination | Out-Null
    $Destination = (Resolve-Path -LiteralPath $Destination).Path
    foreach ($file in $desktopFiles) {
        $output = Join-Path $Destination "desktop/$file"
        [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($output)) | Out-Null
        Copy-Item -LiteralPath (Join-Path $desktop $file) -Destination $output
    }
    Write-Output "Staged $($desktopFiles.Count) Release desktop files."
    $adapter = Join-Path $Destination 'desktop/crabforge-antigravity.exe'
    zig build-exe -O ReleaseSafe -target x86_64-windows "-femit-bin=$adapter" plugins/antigravity/src/main.zig
    if ($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath $adapter -PathType Leaf)) {
        throw 'The Antigravity adapter failed to build.'
    }
    Remove-Item -LiteralPath ([IO.Path]::ChangeExtension($adapter, '.pdb')) -ErrorAction SilentlyContinue
    cargo rustc --locked --release --target $target --package crabforge-copilot -- -C target-feature=+crt-static
    $copilot = Join-Path $Destination 'desktop/crabforge-copilot.exe'
    Copy-Item -LiteralPath (Join-Path $cargoOutput "$target/release/crabforge-copilot.exe") -Destination $copilot
    foreach ($name in 'carbforge-cli.exe', 'crabforge-cli.exe') {
        Copy-Item -LiteralPath (Join-Path $cargoOutput "$target/release/$name") -Destination $Destination
    }
    & "$PSScriptRoot/windows-runtime.ps1" -Package $Destination
    Copy-Item -LiteralPath 'LICENSE', 'THIRD_PARTY_NOTICES' -Destination $Destination

    $metadata = cargo metadata --locked --filter-platform $target --format-version 1 | ConvertFrom-Json
    $releaseVersion = ($metadata.packages | Where-Object name -EQ 'crabforge-cli').version
    $packages = @(
        @{ id = 'antigravity-plugin'; name = 'Antigravity'; description = 'Inspect and sign out of existing Antigravity profiles via ACP'; language = 'zig'; path = $adapter; affinity = $false },
        @{ id = 'copilot-subscription'; name = 'GitHub Copilot'; description = 'GitHub Copilot subscription via the official runtime'; language = 'rust'; path = $copilot; affinity = $false }
    ) | ForEach-Object {
        @{
            id = $_.id; name = $_.name; description = $_.description; language = $_.language
            version = $releaseVersion; text_prompt = $true; requires_runtime = $true
            reset_first = $_.affinity; session_affinity = $_.affinity
            artifacts = @(@{
                os = 'windows'; arch = 'x86_64'; file = [IO.Path]::GetFileName($_.path)
                sha256 = (Get-FileHash -LiteralPath $_.path -Algorithm SHA256).Hash.ToLowerInvariant()
            })
        }
    }
    $registry = Join-Path $Destination 'desktop/native-plugins.json'
    & "$PSScriptRoot/stage-subscriptions.ps1" -Destination (Split-Path -Parent $registry) -Platform windows -AdditionalPackages $packages
    & (Join-Path $Destination 'crabforge-cli.exe') subscription-plugin browse $registry | Out-Null
    $graph = cargo tree --locked --target $target --edges normal,build --prefix none --format '{p}' `
        --package crabforge-cli --package crabforge-runner --package crabforge-bridge --package crabforge-copilot
    $enabled = [System.Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($line in $graph) {
        if ($line -match '^([^ ]+) v([^ ]+)') { [void]$enabled.Add("$($Matches[1])-$($Matches[2])") }
    }
    $licenses = Join-Path $Destination 'licenses/rust'
    foreach ($package in $metadata.packages | Where-Object source -Like 'registry+*') {
        $id = "$($package.name)-$($package.version)"
        if (!$enabled.Contains($id)) { continue }
        $dir = New-Item -ItemType Directory -Path (Join-Path $licenses $id) -Force
        $manifestDir = Split-Path -Parent $package.manifest_path
        $licenseFiles = Get-ChildItem -LiteralPath $manifestDir -File | Where-Object {
            $_.Name -match '^(licen[cs]e|copying|copyright|notice)(?:$|[._-])'
        }
        foreach ($file in $licenseFiles) { Copy-Item -LiteralPath $file.FullName -Destination $dir.FullName }
        if ($package.license_file) {
            Copy-Item -LiteralPath (Join-Path $manifestDir $package.license_file) -Destination $dir.FullName
        }
        if (!$licenseFiles -and !$package.license_file) {
            # Some registry packages declare an SPDX expression without shipping license text.
            "SPDX: $($package.license)`nRepository: $($package.repository)" |
                Set-Content -LiteralPath (Join-Path $dir.FullName 'Cargo-license.txt') -Encoding utf8NoBOM
        }
    }
    Copy-Item -LiteralPath 'licenses/rust-upstream.txt' -Destination (Split-Path -Parent $licenses)

    $catalogs = foreach ($name in 'carbforge-cli.exe', 'crabforge-cli.exe') {
        & (Join-Path $Destination $name) catalog | Out-String
    }
    if ($catalogs[0] -cne $catalogs[1] -or ($catalogs[0] | ConvertFrom-Json).Count -eq 0) {
        throw 'Packaged CLI catalogs are empty or disagree.'
    }
} finally {
    Pop-Location
}
