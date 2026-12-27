; The installer for Windows. Build it with installer.sh, which passes the version. Needs Inno Setup 6.7.
; It installs for one user, without administrator rights. Drawings and settings are never touched, also not when removing.

[Setup]
AppId=SketchCraft
AppName=SketchCraft
AppVersion={#Version}
AppPublisher=SketchCraft contributors
VersionInfoVersion={#Version}
; The program holds this name while it runs (main.rs). Setup and removal then ask to close it first.
AppMutex=SketchCraft.Running
PrivilegesRequired=lowest
DefaultDirName={autopf}\SketchCraft
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
ChangesAssociations=yes
UninstallDisplayIcon={app}\sketchcraft.exe
SetupIconFile=crates\app\icon\setup.ico
WizardSmallImageFile=crates\app\icon\96.png
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
OutputDir=dist
OutputBaseFilename=SketchCraft-{#Version}-setup

[Tasks]
Name: desktop; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "target\release\sketchcraft.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "target\release\LICENSES.txt"; DestDir: "{app}"

[Icons]
Name: "{autoprograms}\SketchCraft"; Filename: "{app}\sketchcraft.exe"
Name: "{autodesktop}\SketchCraft"; Filename: "{app}\sketchcraft.exe"; Tasks: desktop

[Registry]
Root: HKA; Subkey: "Software\Classes\.sketchcraft"; ValueType: string; ValueData: "SketchCraft.Drawing"; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKA; Subkey: "Software\Classes\SketchCraft.Drawing"; ValueType: string; ValueData: "SketchCraft drawing"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\SketchCraft.Drawing\DefaultIcon"; ValueType: string; ValueData: "{app}\sketchcraft.exe,0"
Root: HKA; Subkey: "Software\Classes\SketchCraft.Drawing\shell\open\command"; ValueType: string; ValueData: """{app}\sketchcraft.exe"" ""%1"""

[Run]
Filename: "{app}\sketchcraft.exe"; Description: "{cm:LaunchProgram,SketchCraft}"; Flags: nowait postinstall skipifsilent
