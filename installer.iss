; The installer for Windows. Build it with installer.sh, which passes the version. Needs Inno Setup 6.7.
; It installs for one user, without administrator rights. Drawings and settings are never touched, also not when removing.

[Setup]
AppId=DrawCraft
AppName=DrawCraft
AppVersion={#Version}
AppPublisher=DrawCraft contributors
VersionInfoVersion={#Version}
; The program holds this name while it runs (main.rs). Setup and removal then ask to close it first.
AppMutex=DrawCraft.Running
PrivilegesRequired=lowest
DefaultDirName={autopf}\DrawCraft
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
ChangesAssociations=yes
UninstallDisplayIcon={app}\drawcraft.exe
SetupIconFile=crates\app\icon\setup.ico
WizardSmallImageFile=crates\app\icon\96.png
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
OutputDir=dist
OutputBaseFilename=DrawCraft-{#Version}-setup

[Tasks]
Name: desktop; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "target\release\drawcraft.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "target\release\LICENSES.txt"; DestDir: "{app}"

[Icons]
Name: "{autoprograms}\DrawCraft"; Filename: "{app}\drawcraft.exe"
Name: "{autodesktop}\DrawCraft"; Filename: "{app}\drawcraft.exe"; Tasks: desktop

[Registry]
Root: HKA; Subkey: "Software\Classes\.drawcraft"; ValueType: string; ValueData: "DrawCraft.Drawing"; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKA; Subkey: "Software\Classes\DrawCraft.Drawing"; ValueType: string; ValueData: "DrawCraft drawing"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\DrawCraft.Drawing\DefaultIcon"; ValueType: string; ValueData: "{app}\drawcraft.exe,0"
Root: HKA; Subkey: "Software\Classes\DrawCraft.Drawing\shell\open\command"; ValueType: string; ValueData: """{app}\drawcraft.exe"" ""%1"""

[Run]
Filename: "{app}\drawcraft.exe"; Description: "{cm:LaunchProgram,DrawCraft}"; Flags: nowait postinstall skipifsilent
