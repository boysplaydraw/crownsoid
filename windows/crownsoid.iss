[Setup]
AppId={{B8F6A2E3-4E5F-4A92-8B1E-3C9A7F2D1E04}
AppName=Crownsoid
AppVersion=0.1.20
AppPublisher=Crownsoid
AppPublisherURL=https://github.com/boysplaydraw/crownsoid
AppSupportURL=https://github.com/boysplaydraw/crownsoid/issues
AppUpdatesURL=https://github.com/boysplaydraw/crownsoid/releases
DefaultDirName={autopf}\Crownsoid
DefaultGroupName=Crownsoid
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir=..\target\installer
OutputBaseFilename=Crownsoid-Setup-0.1.20
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayIcon={app}\crownsoid.exe
LicenseFile=..\LICENSE

[Languages]
Name: "turkish"; MessagesFile: "compiler:Languages\Turkish.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\crownsoid.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\OFL.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "..\assets\raylib-LICENSE"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "..\assets\qrcodegen-LICENSE"; DestDir: "{app}\licenses"; Flags: ignoreversion

[Icons]
Name: "{group}\Crownsoid"; Filename: "{app}\crownsoid.exe"
Name: "{group}\{cm:UninstallProgram,Crownsoid}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\Crownsoid"; Filename: "{app}\crownsoid.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\crownsoid.exe"; Description: "{cm:LaunchProgram,Crownsoid}"; Flags: nowait postinstall skipifsilent
