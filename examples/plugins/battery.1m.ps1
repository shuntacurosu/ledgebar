# <xbar.title>Battery</xbar.title>
# <xbar.desc>Battery charge, time left, power draw and health. On a PC without a battery it prints nothing, which hides it.</xbar.desc>

$battery = Get-CimInstance Win32_Battery | Select-Object -First 1
if (-not $battery) { exit }

function Read-BatteryClass($class) {
    Get-CimInstance -Namespace root/wmi -ClassName $class -ErrorAction SilentlyContinue | Select-Object -First 1
}
$status = Read-BatteryClass BatteryStatus
$fullCapacity = (Read-BatteryClass BatteryFullChargedCapacity).FullChargedCapacity
$designCapacity = (Read-BatteryClass BatteryStaticData).DesignedCapacity
$cycles = (Read-BatteryClass BatteryCycleCount).CycleCount

# Windows PowerShell reads a script without a BOM in the ANSI code page, so symbols are written as code points.
$plug, $cell = [char]0x26A1, [char]::ConvertFromUtf32(0x1F50B)

$percent = $battery.EstimatedChargeRemaining
$DISCHARGING, $FULLY_CHARGED = 1, 3
$onPower = if ($status) { $status.PowerOnline } else { $battery.BatteryStatus -ne $DISCHARGING }
$charging = $status -and $status.Charging

function Format-Duration([double]$minutes) {
    $h, $m = [math]::Floor($minutes / 60), [math]::Round($minutes % 60)
    if ($h -ge 1) { '{0} h {1} min' -f $h, $m } else { '{0} min' -f $m }
}

$color = if ($onPower) { '' } elseif ($percent -le 15) { ' | color=#ff8a80' } elseif ($percent -le 30) { ' | color=#ffb74d' } else { '' }
$icon = if ($onPower) { $plug } else { $cell }
"$icon $percent%$color"
'---'

$state = if ($charging) { 'Charging' }
elseif ($onPower -and $battery.BatteryStatus -eq $FULLY_CHARGED) { 'Fully charged' }
elseif ($onPower) { 'Plugged in, not charging' }
else { 'On battery' }
"$percent%, $state"

# Win32_Battery reports 71582788 minutes while plugged in.
$UNKNOWN_RUNTIME = 71582788
if (-not $onPower -and $battery.EstimatedRunTime -and $battery.EstimatedRunTime -lt $UNKNOWN_RUNTIME) {
    'About {0} left | color=#8b949e' -f (Format-Duration $battery.EstimatedRunTime)
}
if ($charging -and $status.ChargeRate -gt 0 -and $fullCapacity -gt $status.RemainingCapacity) {
    'Full in about {0} | color=#8b949e' -f (Format-Duration (($fullCapacity - $status.RemainingCapacity) / $status.ChargeRate * 60))
}
if ($status -and $status.DischargeRate -gt 0) { 'Using {0:N1} W | color=#8b949e' -f ($status.DischargeRate / 1000) }
if ($status -and $status.ChargeRate -gt 0) { 'Charging at {0:N1} W | color=#8b949e' -f ($status.ChargeRate / 1000) }

if ($fullCapacity -gt 0 -and $designCapacity -gt 0) {
    '---'
    'Health {0:N0}% ({1:N1} of {2:N1} Wh when new)' -f ($fullCapacity / $designCapacity * 100), ($fullCapacity / 1000), ($designCapacity / 1000)
    if ($cycles -gt 0) { "$cycles charge cycles | color=#8b949e" }
}
'---'
'Power & battery settings | href=ms-settings:batterysaver'
