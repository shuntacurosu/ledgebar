# Install and uninstall ledgebar-setup.exe silently and check what is left behind.
#
#   pwsh scripts/test-installer.ps1 [path\to\ledgebar-setup.exe]
#
# Installs into your account and removes everything again; it stops any running Ledgebar first.
param([string]$Setup = "$PSScriptRoot\..\target\installer\ledgebar-setup.exe")
$ErrorActionPreference = 'Stop'

$AppDir   = "$env:LOCALAPPDATA\Programs\Ledgebar"
$RunKey   = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$Shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'Ledgebar.lnk'
$AppId    = ([regex]::Match((Get-Content "$PSScriptRoot\..\installer\ledgebar.iss" -Raw), 'AppId=\{\{([0-9A-Fa-f-]{36})\}')).Groups[1].Value
$Arp      = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{$AppId}_is1"
$Plugins  = "$env:APPDATA\Ledgebar\plugins"
$pluginsExisted = Test-Path $Plugins
$failures = [System.Collections.Generic.List[string]]::new()

function Assert($ok, $what) { if ($ok) { "ok    $what" } else { "FAIL  $what"; $failures.Add($what) } }
function RunValue { (Get-ItemProperty $RunKey -Name Ledgebar -ErrorAction SilentlyContinue).Ledgebar }

# Start-Process -Wait は、インストーラーが最後に起動した Ledgebar の終了まで待って固まる。WaitForExit を使う
function Invoke-Quiet($exe) {
    $p = Start-Process $exe -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -PassThru
    $p.WaitForExit()
    if ($p.ExitCode -ne 0) { throw "$exe exited with $($p.ExitCode)" }
}

Get-Process ledgebar -ErrorAction SilentlyContinue | Stop-Process -Force
Invoke-Quiet $Setup
Start-Sleep -Seconds 2
Assert (Test-Path "$AppDir\ledgebar.exe") 'install: exe in %LOCALAPPDATA%\Programs\Ledgebar'
Assert (Test-Path $Shortcut) 'install: Start Menu shortcut'
Assert (Test-Path $Arp) 'install: registered in Settings > Apps'
Assert (-not (RunValue)) 'install: Start at Login is off by default (no silent autostart)'
Assert (Get-Process ledgebar -ErrorAction SilentlyContinue) 'install: Ledgebar launched'
# winget の検証は入った exe を実行して終了コード 0 を求める。常駐アプリは強制終了で -1 になるので、
# モデレーターが `installationmetadata exe add ledgebar.exe --version` で向け直せるよう、--version は 0 で終わる
$Version = ([regex]::Match((Get-Content "$PSScriptRoot\..\Cargo.toml" -Raw), '(?m)^version = "([^"]+)"')).Groups[1].Value
$printed = & "$AppDir\ledgebar.exe" --version | Out-String
Assert ($LASTEXITCODE -eq 0 -and $printed.Trim() -eq "Ledgebar $Version") "install: ledgebar.exe --version prints 'Ledgebar $Version' and exits 0 (got '$($printed.Trim())', exit $LASTEXITCODE)"

if (-not (Test-Path $RunKey)) { New-Item $RunKey -Force | Out-Null }
Set-ItemProperty $RunKey -Name Ledgebar -Value "`"$AppDir\ledgebar.exe`""

Invoke-Quiet "$AppDir\unins000.exe"
Start-Sleep -Seconds 2
Assert (-not (Test-Path $AppDir)) 'uninstall: app folder removed'
Assert (-not (Test-Path $Shortcut)) 'uninstall: Start Menu shortcut removed'
Assert (-not (Test-Path $Arp)) 'uninstall: Settings > Apps entry removed'
Assert (-not (RunValue)) 'uninstall: Start at Login entry removed (even when set from the menu)'
Assert (-not (Test-Path 'HKCU:\Software\Ledgebar')) 'uninstall: app state key removed'
Assert (Test-Path $Plugins) 'uninstall: user plugins kept'
Assert (-not (Get-Process ledgebar -ErrorAction SilentlyContinue)) 'uninstall: Ledgebar stopped'

if (-not $pluginsExisted) { Remove-Item "$env:APPDATA\Ledgebar" -Recurse -Force }

if ($failures.Count) { throw "$($failures.Count) installer check(s) failed" }
'installer round trip: all checks passed'
