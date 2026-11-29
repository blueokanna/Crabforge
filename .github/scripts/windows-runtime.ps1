param([Parameter(Mandatory)][string] $Package)

$ErrorActionPreference = 'Stop'
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
$vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (!$vs) { throw 'Visual Studio with the x64 C++ redistributable is required.' }
$runtime = Get-ChildItem -LiteralPath (Join-Path $vs 'VC/Redist/MSVC') -Directory |
    Where-Object Name -Match '^\d+\.\d+\.\d+$' |
    Sort-Object { [version]$_.Name } -Descending |
    ForEach-Object { Get-ChildItem -Path (Join-Path $_.FullName 'x64/Microsoft.VC*.CRT') -Directory } |
    Select-Object -First 1
if (!$runtime) { throw 'Missing the Visual C++ app-local redistributable.' }
$dlls = @(Get-ChildItem -LiteralPath $runtime.FullName -File -Filter '*.dll')
if (!$dlls -or 'vcruntime140_1.dll' -notin $dlls.Name -or 'msvcp140.dll' -notin $dlls.Name) {
    throw 'The Visual C++ app-local redistributable is incomplete.'
}
foreach ($destination in $Package, (Join-Path $Package 'desktop')) {
    Copy-Item -LiteralPath $dlls.FullName -Destination $destination
}
