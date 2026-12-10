#ifndef AppVersion
  #error Pass the version: ISCC /DAppVersion=x.y.z installer\ledgebar.iss
#endif

[Setup]
; AppId はアップグレード判定と winget の ProductCode ({AppId}_is1) に使う。絶対に変えない
AppId={{6E090AF2-A38F-41B4-BFE4-A50CA5E44C0F}
AppName=Ledgebar
AppVersion={#AppVersion}
AppVerName=Ledgebar {#AppVersion}
AppPublisher=shuntacurosu
AppPublisherURL=https://github.com/shuntacurosu/ledgebar
AppSupportURL=https://github.com/shuntacurosu/ledgebar/issues
AppUpdatesURL=https://github.com/shuntacurosu/ledgebar/releases
PrivilegesRequired=lowest
; Windows 11 (build 22000) だけに対応する
MinVersion=10.0.22000
DefaultDirName={localappdata}\Programs\Ledgebar
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\target\installer
OutputBaseFilename=ledgebar-setup
SetupIconFile=..\assets\ledgebar.ico
UninstallDisplayIcon={app}\ledgebar.exe
UninstallDisplayName=Ledgebar
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
LicenseFile=..\LICENSE

[Tasks]
Name: optin_start_at_login; Description: "Start Ledgebar when I sign in"; Flags: unchecked

[Files]
Source: "..\target\release\ledgebar.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\THIRD-PARTY-NOTICES.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Ledgebar"; Filename: "{app}\ledgebar.exe"; Comment: "Put any script's output on your Windows taskbar"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Ledgebar"; ValueData: """{app}\ledgebar.exe"""; Tasks: optin_start_at_login; Flags: uninsdeletevalue

[Run]
; winget の silent インストールでも起動する。入れた直後にタスクバーに出ていないと、入ったかどうかわからない
Filename: "{app}\ledgebar.exe"; Description: "Launch Ledgebar"; Flags: nowait postinstall

[Code]
function LedgebarRunning(): Boolean;
var
  Code: Integer;
begin
  Exec(ExpandConstant('{cmd}'), '/c tasklist /FI "IMAGENAME eq ledgebar.exe" /NH | find /I "ledgebar.exe"', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Result := Code = 0;
end;

procedure StopLedgebar();
var
  Code, Waited: Integer;
begin
  { 起動中だと exe を上書き・削除できない。taskkill /F はプロセスの終了を待たずに戻るので、消えるまで待つ }
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM ledgebar.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Waited := 0;
  while LedgebarRunning() and (Waited < 5000) do
  begin
    Sleep(100);
    Waited := Waited + 100;
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  StopLedgebar();
  Result := '';
end;

function InitializeUninstall(): Boolean;
begin
  StopLedgebar();
  Result := True;
end;

procedure DeleteStartAtLoginValue();
begin
  RegDeleteValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Ledgebar');
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
  begin
    DeleteStartAtLoginValue();
    RegDeleteKeyIncludingSubkeys(HKEY_CURRENT_USER, 'Software\Ledgebar');
  end;
end;
