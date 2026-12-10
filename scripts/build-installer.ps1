# Build target\installer\ledgebar-setup.exe from target\release\ledgebar.exe.
# The version comes from Cargo.toml. Used locally, by CI and by release.yml.
#
#   cargo build --release; pwsh scripts/build-installer.ps1
$ErrorActionPreference = 'Stop'
$root = Resolve-Path "$PSScriptRoot\.."
$version = (cargo metadata --no-deps --format-version 1 --manifest-path "$root\Cargo.toml" | ConvertFrom-Json).packages[0].version
$iscc = @("$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe") |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) {
    if (-not $env:CI) { throw 'Inno Setup 6 not found. Install it: winget install JRSoftware.InnoSetup' }
    choco install innosetup --no-progress -y | Out-Null
    $iscc = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
}
& $iscc /Q "/DAppVersion=$version" "$root\installer\ledgebar.iss"
if ($LASTEXITCODE -ne 0) { throw "ISCC failed ($LASTEXITCODE)" }
"built target\installer\ledgebar-setup.exe ($version)"
