; Inno Setup script for RustyMind.
; Build with: ISCC.exe RustyMind.iss

#define AppName "RustyMind"

; Read the version straight off the built exe, so the setup program can never
; drift from the application it installs.
#define ExeVersion GetVersionNumbersString(AddBackslash(SourcePath) + "..\target\release\rusty-mind.exe")
; Drop the always-zero build component: 0.1.1.0 becomes 0.1.1.
#define AppVersion Copy(ExeVersion, 1, RPos(".", ExeVersion) - 1)
#define AppPublisher "XenoWorx"
#define AppExe "rusty-mind.exe"
#define SourceRoot "..\target\release"

[Setup]
AppId={{6F2C3A1E-5B84-4D0F-9E6B-2A7C41D83B95}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#AppPublisher}
VersionInfoVersion={#AppVersion}
UninstallDisplayName={#AppName}
UninstallDisplayIcon={app}\{#AppExe}
DefaultDirName={autopf}\{#AppPublisher}\{#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=admin
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=..\icon.ico
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
OutputDir=..\dist
OutputBaseFilename={#AppName}-Setup-{#AppVersion}
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a &desktop shortcut"; Flags: unchecked

[Files]
Source: "{#SourceRoot}\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\icon.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
; Start menu entry, named exactly "RustyMind" so it is findable by typing that.
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"; IconFilename: "{app}\{#AppExe}"; Comment: "Capture ideas"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; IconFilename: "{app}\{#AppExe}"; Tasks: desktopicon

[Run]
; No skipifsilent: an in-app update runs the installer silently and relies on
; this line to bring RustyMind back up on the new version.
Filename: "{app}\{#AppExe}"; Description: "Launch RustyMind"; Flags: nowait postinstall

; Ideas live in the user's %LOCALAPPDATA%\XenoWorx\RustyMind and are
; deliberately left alone by the uninstaller.
