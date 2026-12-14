[CmdletBinding()]
param(
    [Parameter(Mandatory)][string] $Packages,
    [Parameter(Mandatory)][string] $Scratch,
    [Parameter(Mandatory)][string] $Tag,
    [string] $PublisherThumbprint,
    [switch] $InstallMsi
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$Packages = (Resolve-Path -LiteralPath $Packages).Path
$Scratch = (New-Item -Path $Scratch -ItemType Directory).FullName
$stem = "crabforge-$($Tag.Substring(1))-windows-x64"
$portable = Join-Path $Packages "$stem-portable.exe"
$msi = Join-Path $Packages "$stem.msi"
$setup = Join-Path $Packages "$stem-setup.exe"
$manifest = Join-Path $Packages "$stem-SHA256SUMS"

function Test-Digest([string] $Path, [string] $Expected) {
    if ((Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash -ne $Expected) {
        throw "SHA-256 mismatch for $Path"
    }
}

foreach ($file in $portable, $msi, $setup, $manifest) {
    $digest, $name = (Get-Content -LiteralPath "$file.sha256" -Raw).TrimEnd() -split '  ', 2
    if ($name -cne [IO.Path]::GetFileName($file)) { throw "Unexpected filename in $file.sha256" }
    Test-Digest $file $digest
}
$entries = Get-Content -LiteralPath $manifest
$manifestDigest = (Get-FileHash -LiteralPath $manifest -Algorithm SHA256).Hash

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public static class CrabforgeWindows {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string className, string title);
    [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
    public static extern uint ExtractIconEx(string file, int index, IntPtr large, IntPtr small, uint count);
    [DllImport("user32.dll")]
    public static extern uint GetWindowThreadProcessId(IntPtr window, out uint processId);
    [DllImport("user32.dll")]
    public static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool PostMessage(IntPtr window, uint message, IntPtr wParam, IntPtr lParam);
}
'@

if ([CrabforgeWindows]::ExtractIconEx($portable, -1, [IntPtr]::Zero, [IntPtr]::Zero, 0) -ne 1) {
    throw 'The portable launcher is missing its application icon.'
}

function Test-Payload([string] $Folder) {
    Test-Digest (Join-Path $Folder 'SHA256SUMS') $manifestDigest
    foreach ($line in $entries) {
        $digest, $name = $line -split '  ', 2
        Test-Digest (Join-Path $Folder $name) $digest
    }
    foreach ($cli in 'crabforge-cli.exe', 'carbforge-cli.exe') {
        $catalog = & (Join-Path $Folder $cli) catalog | ConvertFrom-Json
        if (!$catalog.Count) { throw "Empty CLI catalog from $cli" }
    }
    $registryPath = Join-Path $Folder 'desktop/native-plugins.json'
    $registry = & (Join-Path $Folder 'crabforge-cli.exe') subscription-plugin browse $registryPath | ConvertFrom-Json
    foreach ($id in 'antigravity-plugin', 'copilot-subscription', 'workbuddy', 'zcode', 'qoder', 'trae', 'kiro', 'opencode-zen-free') {
        $package = $registry.packages | Where-Object id -EQ $id
        $artifact = $package.artifacts | Where-Object { $_.os -eq 'windows' -and $_.arch -eq 'x86_64' }
        if (!$artifact) { throw "Missing native plugin for $id" }
        Test-Digest (Join-Path (Split-Path -Parent $registryPath) $artifact.file) $artifact.sha256
    }
    Write-Output "Verified $($entries.Count) payload files and both CLI entry points in $Folder"
}

function Wait-ForDesktop([string] $Executable) {
    $deadline = [DateTime]::UtcNow.AddSeconds(30)
    do {
        $window = [IntPtr]::Zero
        while (($window = [CrabforgeWindows]::FindWindowEx([IntPtr]::Zero, $window, 'FLUTTER_RUNNER_WIN32_WINDOW', 'Crabforge')) -ne [IntPtr]::Zero) {
            [uint32] $owner = 0
            $null = [CrabforgeWindows]::GetWindowThreadProcessId($window, [ref] $owner)
            $app = Get-Process -Id $owner -ErrorAction SilentlyContinue
            if ($app.Path -eq $Executable -and [CrabforgeWindows]::IsWindowVisible($window)) {
                return @{ Process = $app; Window = $window }
            }
        }
        Start-Sleep -Milliseconds 250
    } while ([DateTime]::UtcNow -lt $deadline)
    Get-Process crabforge -ErrorAction SilentlyContinue | Where-Object Path -EQ $Executable | Stop-Process
    throw "Desktop did not open a window from $Executable"
}

function Test-Desktop([string] $Executable) {
    $desktop = Wait-ForDesktop $Executable
    $app = $desktop.Process
    try {
        foreach ($name in 'msvcp140.dll', 'vcruntime140_1.dll') {
            $expected = Join-Path (Split-Path -Parent $Executable) $name
            if ($expected -notin $app.Modules.FileName) { throw "Desktop did not load $expected" }
        }
    } finally {
        $posted = [CrabforgeWindows]::PostMessage($desktop.Window, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
        if (!$app.WaitForExit(10000)) {
            $app.Kill()
            throw "Desktop did not shut down normally (WM_CLOSE posted: $posted)."
        }
    }
    if ($app.ExitCode) { throw "Desktop exited with code $($app.ExitCode)." }
    Write-Output "Verified the desktop window, app-local runtime, and shutdown in $Executable"
}

function Invoke-Installer([string] $Executable, [string] $Arguments) {
    $process = Start-Process -FilePath $Executable -ArgumentList $Arguments -PassThru -Wait
    if ($process.ExitCode) { throw "$Executable exited with code $($process.ExitCode)" }
}

$originalHome = $env:CRABFORGE_HOME
$env:CRABFORGE_HOME = Join-Path $Scratch 'data'
try {
    $portableLocal = Join-Path $Scratch 'local'
    $launcher = Start-Process -FilePath $portable -Environment @{ LOCALAPPDATA = $portableLocal } -PassThru
    if (!$launcher.WaitForExit(30000)) { $launcher.Kill(); throw 'Portable launcher timed out.' }
    if ($launcher.ExitCode) { throw "Portable launcher exited with code $($launcher.ExitCode)" }
    $cache = @(Get-ChildItem -LiteralPath (Join-Path $portableLocal 'Crabforge/Portable') -Directory)
    if ($cache.Count -ne 1 -or $cache[0].Name -notmatch '^[a-f0-9]{64}$') { throw 'Invalid portable cache.' }
    Test-Desktop (Join-Path $cache[0].FullName 'desktop/crabforge.exe')
    Test-Payload $cache[0].FullName

    $expanded = Join-Path $Scratch 'msi-image'
    Invoke-Installer msiexec.exe "/a `"$msi`" /qn TARGETDIR=`"$expanded`" /L*v `"$Scratch/msi-image.log`""
    $unpacked = @(Get-ChildItem -LiteralPath $expanded -Filter 'SHA256SUMS' -Recurse -File)
    if ($unpacked.Count -ne 1) { throw 'The MSI does not have one payload manifest.' }
    Test-Payload $unpacked[0].DirectoryName

    if ($InstallMsi) {
        $msiInstall = Join-Path $Scratch 'msi-install'
        Invoke-Installer msiexec.exe "/i `"$msi`" /qn /norestart INSTALLFOLDER=`"$msiInstall`" /L*v `"$Scratch/msi-install.log`""
        try {
            Test-Payload $msiInstall
            $desktop = Join-Path $msiInstall 'desktop/crabforge.exe'
            Start-Process -FilePath $desktop
            Test-Desktop $desktop
        } finally {
            Invoke-Installer msiexec.exe "/x `"$msi`" /qn /norestart /L*v `"$Scratch/msi-uninstall.log`""
        }
        if (Test-Path -LiteralPath $desktop) { throw 'MSI uninstall left the executable behind.' }
    }

    $setupInstall = Join-Path $Scratch 'setup-install'
    $uninstallKey = 'HKCU:/Software/Microsoft/Windows/CurrentVersion/Uninstall/Crabforge_is1'
    if (Test-Path $uninstallKey) { throw 'The package test requires a fresh per-user install.' }
    $quiet = '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART'
    Invoke-Installer $setup "$quiet /DIR=`"$setupInstall`" /LOG=`"$Scratch/setup-install.log`""
    $uninstaller = Join-Path $setupInstall 'unins000.exe'
    try {
        if ($PublisherThumbprint) {
            $signature = Get-AuthenticodeSignature -LiteralPath $uninstaller
            if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Thumbprint -ne $PublisherThumbprint -or !$signature.TimeStamperCertificate) {
                throw 'The setup uninstaller lacks the timestamped publisher signature.'
            }
        }
        Test-Payload $setupInstall
        $desktop = Join-Path $setupInstall 'desktop/crabforge.exe'
        Start-Process -FilePath $desktop
        Test-Desktop $desktop
    } finally {
        Invoke-Installer $uninstaller $quiet
    }
    if ((Test-Path $uninstallKey) -or (Test-Path -LiteralPath $desktop)) {
        throw 'Setup uninstall left an executable or registration behind.'
    }
} finally {
    $env:CRABFORGE_HOME = $originalHome
}
