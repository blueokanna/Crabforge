[CmdletBinding()]
param(
    [Parameter(Mandatory)][string] $Destination,
    [Parameter(Mandatory)][ValidateSet('windows','linux','macos')][string] $Platform,
    [object[]] $AdditionalPackages = @()
)

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$arch = if ($Platform -eq 'macos') { 'aarch64' } else { 'x86_64' }
$suffix = if ($Platform -eq 'windows') { '.exe' } else { '' }
$version = (cargo metadata --locked --format-version 1 --no-deps --manifest-path (Join-Path $root 'Cargo.toml') | ConvertFrom-Json).packages |
    Where-Object name -EQ 'crabforge-cli' | Select-Object -ExpandProperty version
if (!$version) { throw 'Cannot determine the Crabforge version.' }
$destinationPath = (Resolve-Path -LiteralPath $Destination).Path
$entries = @(
    @{ id = 'workbuddy'; name = 'WorkBuddy'; description = 'WorkBuddy Code (codebuddy --acp)' },
    @{ id = 'zcode'; name = 'ZCode'; description = 'Z.ai / BigModel standard API billing only. Coding Plan is not supported.' },
    @{ id = 'qoder'; name = 'Qoder'; description = 'Qoder CLI (qoder --acp)' },
    @{ id = 'trae'; name = 'Trae'; description = 'TraeCode CLI (traecli acp serve)' },
    @{ id = 'kiro'; name = 'Kiro'; description = 'Kiro CLI 3.9+ (kiro-cli acp)' },
    @{ id = 'opencode-zen-free'; name = 'OpenCode Zen Free'; description = 'OpenCode CLI with zero-price Zen chat models only' }
)
$packages = foreach ($entry in $entries) {
    $file = "crabforge-$($entry.id)$suffix"
    $binary = Join-Path $destinationPath $file
    $source = Join-Path $root "plugins/subscriptions/$($entry.id).zig"
    zig build-exe -O ReleaseSafe -target "$arch-$Platform" "-femit-bin=$binary" $source
    if ($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath $binary -PathType Leaf)) {
        throw "Build failed for $($entry.id)."
    }
    if ($Platform -eq 'windows') {
        Remove-Item -LiteralPath ([IO.Path]::ChangeExtension($binary, '.pdb')) -ErrorAction SilentlyContinue
    }
    if ($Platform -eq 'macos') {
        codesign --force --sign - $binary
        if ($LASTEXITCODE) { throw "Cannot sign $file." }
    }
    $cli = $entry.id -ne 'zcode'
    $entry + @{
        language = 'zig'; version = $version; text_prompt = $cli; requires_runtime = $cli
        artifacts = @(@{
            os = $Platform; arch = $arch; file = $file
            sha256 = (Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash.ToLowerInvariant()
        })
    }
}
$registry = @{ version = 1; packages = @($packages) + $AdditionalPackages } | ConvertTo-Json -Depth 8
[IO.File]::WriteAllText((Join-Path $destinationPath 'native-plugins.json'), $registry, [Text.UTF8Encoding]::new($false))
