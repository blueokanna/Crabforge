param([Parameter(Mandatory)][string] $Tools)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
New-Item -ItemType Directory -Path $Tools | Out-Null
dotnet tool install wix --tool-path (Join-Path $Tools 'wix') --version 5.0.2
$setup = Join-Path $Tools 'innosetup-6.4.3.exe'
curl.exe --fail --silent --show-error --location --retry 3 --output $setup `
    'https://github.com/jrsoftware/issrc/releases/download/is-6_4_3/innosetup-6.4.3.exe'
if ((Get-FileHash -LiteralPath $setup -Algorithm SHA256).Hash -ne 'F3C42116542C4CC57263C5BA6C4FEABFC49FE771F2F98A79D2F7628B8762723B') {
    throw 'Inno Setup download SHA-256 mismatch.'
}
$inno = Join-Path $Tools 'inno'
$install = Start-Process -FilePath $setup -ArgumentList @('/VERYSILENT', '/NORESTART', '/CURRENTUSER', "/DIR=`"$inno`"") -PassThru -Wait
if ($install.ExitCode -ne 0) { throw "Inno Setup installation failed ($($install.ExitCode))." }
