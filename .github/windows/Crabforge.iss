[Setup]
AppId=Crabforge
AppName=Crabforge
AppVersion={#ReleaseVersion}
AppPublisher=Crabforge
DefaultDirName={localappdata}\Programs\Crabforge
DefaultGroupName=Crabforge
UninstallDisplayIcon={app}\desktop\crabforge.exe
SetupIconFile={#IconPath}
OutputDir={#OutputPath}
OutputBaseFilename={#OutputName}
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
DisableProgramGroupPage=yes
LicenseFile={#PayloadPath}\LICENSE
#ifdef Signed
SignTool=publisher
SignedUninstaller=yes
SignedUninstallerDir={#SignedUninstallerPath}
#endif

[Files]
Source: "{#PayloadPath}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\Crabforge"; Filename: "{app}\desktop\crabforge.exe"; WorkingDir: "{app}\desktop"

[Run]
Filename: "{app}\desktop\crabforge.exe"; Description: "{cm:LaunchProgram,Crabforge}"; Flags: postinstall nowait skipifsilent
