; Ledgebar のインストーラー (Inno Setup 6)。
;
;   ISCC /DAppVersion=0.1.2 installer\ledgebar.iss   ->  target\installer\ledgebar-setup.exe
;
; portable の exe だけだと、winget uninstall がアプリの作ったもの (スタートメニューのショートカット、
; Start at Login のレジストリ値) を消せない。インストーラーとして登録しておけば、winget uninstall も
; 「設定 → アプリ」からの削除も、このアンインストーラーを実行して全部片付く。
; ユーザーが書いたプラグイン (%APPDATA%\Ledgebar\plugins) は消さない。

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
; 管理者権限なしで、ユーザーごとに入れる (タスクバーもプラグインもユーザー単位なので)
PrivilegesRequired=lowest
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
; 初期値はオフ。winget の silent インストールでは画面が出ないので、オンだと黙って自動起動を仕込むことになる
; (SignPath の規約「警告なしにシステム設定を変えない」にも反する)。後からメニューの Start at Login で選べる
Name: startup; Description: "Start Ledgebar when I sign in"; Flags: unchecked

[Files]
Source: "..\target\release\ledgebar.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
; アプリ自身も初回起動で同じ場所に Ledgebar.lnk を作る。同じパスなので重複しない
Name: "{userprograms}\Ledgebar"; Filename: "{app}\ledgebar.exe"; Comment: "Put any script's output on your Windows taskbar"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Ledgebar"; ValueData: """{app}\ledgebar.exe"""; Tasks: startup; Flags: uninsdeletevalue

[Run]
; winget の silent インストールでも起動する。入れた直後にタスクバーに出ていないと、入ったかどうかわからない
Filename: "{app}\ledgebar.exe"; Description: "Launch Ledgebar"; Flags: nowait postinstall

[Code]
procedure StopLedgebar();
var
  Code: Integer;
begin
  { 起動中だと exe を上書き・削除できない }
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM ledgebar.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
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

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
  begin
    { インストール時に選ばなくても、後でメニューの Start at Login でオンにしていることがある }
    RegDeleteValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Ledgebar');
    RegDeleteKeyIncludingSubkeys(HKEY_CURRENT_USER, 'Software\Ledgebar');
  end;
end;
