# <xbar.title>Keep Awake</xbar.title>
# <xbar.desc>Keeps the PC and the screen from sleeping for a while, or until you turn it off.</xbar.desc>

param([ValidateSet('show', '30', '60', '120', 'on', 'off')] [string]$Action = 'show')

$stateFile = Join-Path ([IO.Path]::GetTempPath()) 'ledgebar-keep-awake.json'

# The process that holds the request, if it is still the one the state file names.
function Get-Holder {
    if (-not (Test-Path $stateFile)) { return $null }
    $state = Get-Content $stateFile -Raw | ConvertFrom-Json
    $process = Get-Process -Id $state.Pid -ErrorAction SilentlyContinue
    if ($process -and $process.StartTime.ToUniversalTime().Ticks -eq $state.StartedTicks) { $state } else { $null }
}

function Stop-Holder {
    $holder = Get-Holder
    if ($holder) { Stop-Process -Id $holder.Pid -Force -ErrorAction SilentlyContinue }
    Remove-Item $stateFile -ErrorAction SilentlyContinue
}

if ($Action -eq 'off') { Stop-Holder; exit }
if ($Action -ne 'show') {
    Stop-Holder
    $minutes = if ($Action -eq 'on') { 0 } else { [int]$Action }
    $seconds = if ($minutes) { $minutes * 60 } else { [int]::MaxValue }
    # Windows honors the request only while the thread that made it lives, so a hidden process makes it and waits.
    $holderScript = @"
Add-Type -Namespace LedgebarKeepAwake -Name Power -MemberDefinition '[DllImport("kernel32.dll")] public static extern uint SetThreadExecutionState(uint flags);'
`$ES_CONTINUOUS, `$ES_SYSTEM_REQUIRED, `$ES_DISPLAY_REQUIRED = [uint32]2147483648, [uint32]1, [uint32]2
[LedgebarKeepAwake.Power]::SetThreadExecutionState(`$ES_CONTINUOUS -bor `$ES_SYSTEM_REQUIRED -bor `$ES_DISPLAY_REQUIRED) | Out-Null
Start-Sleep -Seconds $seconds
"@
    $encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($holderScript))
    $powershell = (Get-Process -Id $PID).Path
    $process = Start-Process $powershell -ArgumentList '-NoProfile', '-WindowStyle', 'Hidden', '-EncodedCommand', $encoded -WindowStyle Hidden -PassThru
    $until = if ($minutes) { (Get-Date).AddMinutes($minutes).ToString('o') } else { $null }
    @{ Pid = $process.Id; StartedTicks = $process.StartTime.ToUniversalTime().Ticks; Until = $until } | ConvertTo-Json | Set-Content $stateFile
    exit
}

# Windows PowerShell reads a script without a BOM in the ANSI code page, so symbols are written as code points.
$cup = [char]0x2615
$holder = Get-Holder
$self = $PSCommandPath
function Write-Choice($label, $action) { '{0} | bash="{1}" param1={2} terminal=false refresh=true' -f $label, $self, $action }

if ($holder) {
    if ($holder.Until) {
        $until = [datetime]::Parse($holder.Until)
        $left = [math]::Max(1, [math]::Ceiling(($until - (Get-Date)).TotalMinutes))
        $leftText = if ($left -ge 60) { '{0}h{1:00}m' -f [math]::Floor($left / 60), ($left % 60) } else { "$($left)m" }
        "$cup $leftText"
        '---'
        "Awake until $($until.ToString('t'))"
    } else {
        $cup
        '---'
        'Awake until you turn it off'
    }
    Write-Choice 'Turn off' 'off'
    '---'
    'Keep awake instead | color=#8b949e'
} else {
    "$cup | color=#8b949e"
    '---'
    'Keep the PC and screen awake | color=#8b949e'
}
Write-Choice 'For 30 minutes' '30'
Write-Choice 'For 1 hour' '60'
Write-Choice 'For 2 hours' '120'
Write-Choice 'Until I turn it off' 'on'
