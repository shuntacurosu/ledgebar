# <xbar.title>CPU / RAM</xbar.title>
# <xbar.desc>CPU and memory load, written in PowerShell to show that Windows-native plugins work too.</xbar.desc>

$os = Get-CimInstance Win32_OperatingSystem
$cpu = (Get-CimInstance Win32_Processor | Measure-Object LoadPercentage -Average).Average
$totalGb = $os.TotalVisibleMemorySize / 1MB
$usedGb = ($os.TotalVisibleMemorySize - $os.FreePhysicalMemory) / 1MB
$mem = $usedGb / $totalGb * 100

function Load-Color($percent) {
    if ($percent -ge 80) { '#ff8a80' } elseif ($percent -ge 50) { '#ffb74d' } else { '#7ee787' }
}

$header = if ($cpu -ge 80) { ' | color=#ff8a80' } else { '' }
"CPU {0:N0}%  RAM {1:N0}%{2}" -f $cpu, $mem, $header
'---'
"⚙️ CPU {0:N0}% | color={1}" -f $cpu, (Load-Color $cpu)
"🧠 Memory {0:N1} / {1:N1} GB | color={2}" -f $usedGb, $totalGb, (Load-Color $mem)
'📊 Top memory'
Get-Process | Sort-Object WorkingSet64 -Descending | Select-Object -First 8 | ForEach-Object {
    '--{0}  {1:N0} MB' -f $_.ProcessName, ($_.WorkingSet64 / 1MB)
}
'---'
'📈 Resource Monitor | bash=perfmon.exe param1=/res terminal=false'
'🗂️ Task Manager | bash=taskmgr.exe terminal=false'
