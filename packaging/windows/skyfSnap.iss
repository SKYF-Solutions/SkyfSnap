; skyfSnap (ss) — Official Inno Setup 6 Windows Installer Script
; Installs per-user into %LOCALAPPDATA%\skyfSnap (zero UAC admin prompt needed),
; registers quick-launch alias 'ss' (Win+R -> ss & Windows Search -> ss),
; and cleanly stops any running instance on upgrade or uninstall.

#define MyAppName "SkyfSnap"
#define MyAppAlias "ss"
#define MyAppVersion "0.1.1"
#define MyAppPublisher "@skyf.vn"
#define MyAppURL "https://skyf.vn"
#define MyAppCopyright "Copyright (C) 2027 @skyf.vn"
#define MyAppExeName "skyfSnap.exe"

[Setup]
AppId={{8F5E3B4A-91D2-4C7A-B62E-5A91C8D3E41F}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion} ({#MyAppAlias})
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
AppUpdatesURL={#MyAppURL}
AppCopyright={#MyAppCopyright}
VersionInfoCompany={#MyAppPublisher}
VersionInfoCopyright={#MyAppCopyright}
VersionInfoProductName={#MyAppName}
VersionInfoProductVersion={#MyAppVersion}
DefaultDirName={localappdata}\{#MyAppName}
DefaultGroupName={#MyAppName}
PrivilegesRequired=lowest
OutputDir=..\..\dist
OutputBaseFilename=skyfSnap-v{#MyAppVersion}-windows-x64-setup
SetupIconFile=..\..\assets\skyfSnap.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "autostart"; Description: "Start skyfSnap automatically when signing in to Windows"; GroupDescription: "Additional options:"
Name: "desktopicon"; Description: "Create a Desktop shortcut"; GroupDescription: "Additional options:"; Flags: unchecked

[Files]
Source: "..\..\target\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\{#MyAppName} ({#MyAppAlias})"; Filename: "{app}\{#MyAppExeName}"; Comment: "skyfSnap (ss) - Ultra-fast Screenshot & Screen Recorder"
Name: "{userdesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon; Comment: "skyfSnap (ss) - Ultra-fast Screenshot & Screen Recorder"

[Registry]
; Register 'ss.exe' App Path so Win+R -> ss and Windows Search -> ss launch instantly
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\ss.exe"; ValueType: string; ValueName: ""; ValueData: "{app}\{#MyAppExeName}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\ss.exe"; ValueType: string; ValueName: "Path"; ValueData: "{app}"; Flags: uninsdeletekey
; Optional auto-start in background tray mode
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "skyfSnap"; ValueData: """{app}\{#MyAppExeName}"" --background"; Tasks: autostart; Flags: uninsdeletevalue

[Run]
Filename: "{app}\{#MyAppExeName}"; Parameters: "--background"; Description: "Launch skyfSnap in background tray (PrintScreen ready)"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{app}\{#MyAppExeName}"; Parameters: "--quit"; RunOnceId: "QuitSkyfSnap"; Flags: runhidden skipifdoesntexist

[Code]
function InitializeSetup(): Boolean;
var
  ResultCode: Integer;
  ExistingExe: String;
begin
  ExistingExe := ExpandConstant('{localappdata}\{#MyAppName}\{#MyAppExeName}');
  if FileExists(ExistingExe) then
  begin
    Exec(ExistingExe, '--quit', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
    Sleep(300);
  end;
  Result := True;
end;
