# <xbar.title>CPU / RAM</xbar.title>
# <xbar.desc>Windows ネイティブ（PowerShell）でもプラグインが書けることの確認用</xbar.desc>

$os = Get-CimInstance Win32_OperatingSystem
$cpu = (Get-CimInstance Win32_Processor | Measure-Object LoadPercentage -Average).Average
$mem = ($os.TotalVisibleMemorySize - $os.FreePhysicalMemory) / $os.TotalVisibleMemorySize * 100
$color = if ($cpu -ge 80) { ' | color=#ff8a80' } else { '' }

"CPU {0:N0}%  RAM {1:N0}%{2}" -f $cpu, $mem, $color
'---'
'Top memory'
Get-Process | Sort-Object WorkingSet64 -Descending | Select-Object -First 8 | ForEach-Object {
    '--{0}  {1:N0} MB' -f $_.ProcessName, ($_.WorkingSet64 / 1MB)
}
'Resource Monitor | bash=perfmon.exe param1=/res terminal=false'
