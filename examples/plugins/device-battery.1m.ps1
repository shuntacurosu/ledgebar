# <xbar.title>Device Battery</xbar.title>
# <xbar.desc>The battery of each connected wireless device, with the lowest one on the bar: Bluetooth devices, and mice and keyboards on a Logitech receiver. It prints nothing when no connected device reports a battery.</xbar.desc>

# PowerShell 7 can't load the Windows Runtime types that list devices.
#Requires -PSEdition Desktop

Add-Type -AssemblyName System.Runtime.WindowsRuntime
$asTask = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
    $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'
} | Select-Object -First 1
function Await($operation, [type]$resultType) {
    $task = $asTask.MakeGenericMethod($resultType).Invoke($null, @($operation))
    $task.Wait(-1) | Out-Null
    $task.Result
}
$infoType = [Windows.Devices.Enumeration.DeviceInformation, Windows.Devices.Enumeration, ContentType = WindowsRuntime]
$listType = [Windows.Devices.Enumeration.DeviceInformationCollection, Windows.Devices.Enumeration, ContentType = WindowsRuntime]
$kind = [Windows.Devices.Enumeration.DeviceInformationKind]
function Find-Devices([string]$selector, [string[]]$keys, $kindName) {
    Await ($infoType::FindAllAsync($selector, [System.Collections.Generic.List[string]]$keys, $kind::$kindName)) $listType | ForEach-Object {
        $properties = @{}
        foreach ($pair in $_.Properties) { $properties[$pair.Key] = $pair.Value }
        [pscustomobject]@{ Id = $_.Id; Name = $_.Name; Properties = $properties }
    }
}

# Windows PowerShell reads a script without a BOM in the ANSI code page, so symbols are written as code points.
$MOUSE, $HEADPHONES, $KEYBOARD, $BATTERY, $PLUG = [char]::ConvertFromUtf32(0x1F5B1), [char]::ConvertFromUtf32(0x1F3A7), [char]0x2328, [char]::ConvertFromUtf32(0x1F50B), [char]0x26A1
$found = [System.Collections.Generic.List[object]]::new()

# Bluetooth: Windows keeps the level a device last reported, so only connected device containers count.
$BLUETOOTH_BATTERY_LEVEL_KEY = '{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2'
$HANDS_FREE = '{0000111e-'
$levels = @{}
foreach ($node in Find-Devices '' @($BLUETOOTH_BATTERY_LEVEL_KEY, 'System.Devices.ContainerId') Device) {
    $level = $node.Properties[$BLUETOOTH_BATTERY_LEVEL_KEY]
    $container = $node.Properties['System.Devices.ContainerId']
    if ($level -ne $null -and $container) {
        $key = "{$container}".ToLower()
        $icon = if ($node.Id.ToLower().Contains($HANDS_FREE)) { $HEADPHONES } else { $BATTERY }
        if (-not $levels.ContainsKey($key) -or $level -lt $levels[$key].Level) { $levels[$key] = @{ Level = [int]$level; Icon = $icon } }
    }
}
foreach ($device in Find-Devices '' @('System.Devices.Connected') DeviceContainer) {
    $key = $device.Id.ToLower()
    if ($device.Properties['System.Devices.Connected'] -and $levels.ContainsKey($key)) {
        $found.Add([pscustomobject]@{ Name = $device.Name; Level = $levels[$key].Level; Icon = $levels[$key].Icon; Charging = $false })
    }
}

# Logitech receivers: the devices answer HID++ 2.0 requests on the receiver's vendor collection for long reports.
Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading.Tasks;
using Microsoft.Win32.SafeHandles;

public sealed class HidPlusPlus : IDisposable {
    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern SafeFileHandle CreateFile(string name, uint access, uint share, IntPtr security, uint disposition, uint flags, IntPtr template);
    [DllImport("kernel32.dll")]
    static extern bool CancelIoEx(SafeFileHandle handle, IntPtr overlapped);

    const byte SHORT_REPORT = 0x10, LONG_REPORT = 0x11, ERROR = 0xFF, RECEIVER_ERROR = 0x8F, SOFTWARE_ID = 0x0B;
    // Separate handles: a FileStream holds a write back while one of its reads is pending.
    // Unbuffered streams: a buffered one holds a 20-byte report back until its buffer fills.
    readonly FileStream writer;
    readonly Reports longReports, shortReports;

    // The receiver answers a request for an empty device slot with a short HID++ 1.0 error report,
    // which arrives on the vendor collection for short reports.
    sealed class Reports {
        readonly SafeFileHandle handle;
        readonly FileStream stream;
        readonly int length;
        Task<int> pending;
        byte[] buffer;
        public Reports(string path, int length) {
            handle = Open(path, 0x40000000);
            stream = new FileStream(handle, FileAccess.Read, 1, true);
            this.length = length;
        }
        // A read that timed out stays pending and gets the next report: a second read would block behind it.
        public Task<int> Next() {
            if (pending == null) { buffer = new byte[length]; pending = stream.ReadAsync(buffer, 0, length); }
            return pending;
        }
        public byte[] Take() { var b = buffer; pending = null; return b; }
        public void Close() {
            CancelIoEx(handle, IntPtr.Zero);
            try { if (pending != null) pending.Wait(200); } catch (AggregateException) { }
            stream.Dispose();
        }
    }

    static SafeFileHandle Open(string path, uint flags) {
        var h = CreateFile(path, 0xC0000000, 3, IntPtr.Zero, 3, flags, IntPtr.Zero);
        if (h.IsInvalid) throw new IOException("can't open " + path);
        return h;
    }

    public HidPlusPlus(string longPath, string shortPath) {
        writer = new FileStream(Open(longPath, 0), FileAccess.Write, 1, false);
        longReports = new Reports(longPath, 20);
        shortReports = new Reports(shortPath, 7);
    }

    // The 16 parameter bytes of the reply, or null on an error reply, no reply (a device asleep or absent),
    // or a refused write (a receiver with fewer device slots).
    public byte[] Request(byte device, byte feature, byte function, byte[] args, int timeoutMs) {
        var request = new byte[20];
        request[0] = LONG_REPORT; request[1] = device; request[2] = feature; request[3] = (byte)((function << 4) | SOFTWARE_ID);
        if (args != null) Array.Copy(args, 0, request, 4, Math.Min(args.Length, 16));
        try { writer.Write(request, 0, request.Length); } catch (IOException) { return null; }
        var deadline = DateTime.UtcNow.AddMilliseconds(timeoutMs);
        while (true) {
            var left = (int)(deadline - DateTime.UtcNow).TotalMilliseconds;
            if (left <= 0) return null;
            var arrived = Task.WaitAny(new Task[] { longReports.Next(), shortReports.Next() }, left);
            if (arrived < 0) return null;
            if (arrived == 1) {
                var error = shortReports.Take();
                if (error[0] == SHORT_REPORT && error[1] == device && error[2] == RECEIVER_ERROR) return null;
                continue;
            }
            var reply = longReports.Take();
            if (reply[0] != LONG_REPORT || reply[1] != device) continue;
            if (reply[2] == ERROR && reply[3] == feature) return null;
            if (reply[2] == feature && reply[3] == request[3]) { var p = new byte[16]; Array.Copy(reply, 4, p, 0, 16); return p; }
        }
    }

    public void Dispose() {
        longReports.Close();
        shortReports.Close();
        writer.Dispose();
    }
}
'@

$LOGITECH, $VENDOR_PAGE, $SHORT_REPORTS, $LONG_REPORTS = 0x046D, 0xFF00, 0x0001, 0x0002
$ROOT, $DEVICE_NAME, $BATTERY_STATUS, $BATTERY_VOLTAGE, $UNIFIED_BATTERY = 0x0000, 0x0005, 0x1000, 0x1001, 0x1004
# A device waking from sleep can take a few hundred milliseconds to answer.
$REPLY_MS = 600
$TYPE_ICONS = @{ 0 = $KEYBOARD; 2 = $KEYBOARD; 3 = $MOUSE; 4 = $MOUSE; 5 = $MOUSE; 8 = $HEADPHONES }

# A typical lithium-ion cell's voltage at each 10% of charge, for devices that report only volts.
$VOLTS_AT_PERCENT = @(3500, 3671, 3717, 3751, 3778, 3811, 3859, 3922, 3989, 4067, 4186)
function Convert-MillivoltsToPercent([int]$mv) {
    if ($mv -le $VOLTS_AT_PERCENT[0]) { return 0 }
    for ($i = 1; $i -lt $VOLTS_AT_PERCENT.Count; $i++) {
        $low, $high = $VOLTS_AT_PERCENT[$i - 1], $VOLTS_AT_PERCENT[$i]
        if ($mv -le $high) { return [int](($i - 1) * 10 + ($mv - $low) / ($high - $low) * 10) }
    }
    100
}

$hidType = [Windows.Devices.HumanInterfaceDevice.HidDevice, Windows.Devices.HumanInterfaceDevice, ContentType = WindowsRuntime]
function Find-Collections($usage) {
    $selector = $hidType::GetDeviceSelector($VENDOR_PAGE, $usage, $LOGITECH, 0)
    Find-Devices $selector.Replace(' AND System.DeviceInterface.Hid.ProductId:=0', '') @() DeviceInterface
}
# Both collections of one receiver share the interface path up to the collection number.
function Get-Interface([string]$path) { ($path.ToLower() -split '&col0')[0] }
$shortPaths = @{}
foreach ($collection in Find-Collections $SHORT_REPORTS) { $shortPaths[(Get-Interface $collection.Id)] = $collection.Id }

foreach ($receiver in Find-Collections $LONG_REPORTS) {
    $shortPath = $shortPaths[(Get-Interface $receiver.Id)]
    if (-not $shortPath) { continue }
    try { $hid = [HidPlusPlus]::new($receiver.Id, $shortPath) } catch { continue }
    try {
        foreach ($index in 1..6) {
            $featureIndex = { param($id) $r = $hid.Request($index, $ROOT, 0, [byte[]]@(($id -shr 8), ($id -band 0xFF)), $REPLY_MS); if ($r) { $r[0] } else { 0 } }
            $answer = $hid.Request($index, $ROOT, 0, [byte[]]@(($UNIFIED_BATTERY -shr 8), ($UNIFIED_BATTERY -band 0xFF)), $REPLY_MS)
            if (-not $answer) { continue }
            $unified = $answer[0]
            $status = if (-not $unified) { & $featureIndex $BATTERY_STATUS } else { 0 }
            $voltage = if (-not $unified -and -not $status) { & $featureIndex $BATTERY_VOLTAGE } else { 0 }
            $level, $charging = $null, $false
            if ($unified) {
                $r = $hid.Request($index, $unified, 1, $null, $REPLY_MS)
                if ($r) { $level, $charging = $r[0], ($r[2] -in 1, 2) }
            } elseif ($status) {
                $r = $hid.Request($index, $status, 0, $null, $REPLY_MS)
                if ($r) { $level, $charging = $r[0], ($r[2] -in 1, 2, 4) }
            } elseif ($voltage) {
                $r = $hid.Request($index, $voltage, 0, $null, $REPLY_MS)
                if ($r) { $level, $charging = (Convert-MillivoltsToPercent ($r[0] * 256 + $r[1])), (($r[2] -band 0x80) -ne 0) }
            }
            if ($level -eq $null) { continue }

            $name, $icon = $receiver.Name, $BATTERY
            $naming = & $featureIndex $DEVICE_NAME
            if ($naming) {
                $length = ($hid.Request($index, $naming, 0, $null, $REPLY_MS))[0]
                $name = -join $(for ($at = 0; $at -lt $length; $at += 16) {
                    $chunk = $hid.Request($index, $naming, 1, [byte[]]@($at), $REPLY_MS)
                    if ($chunk) { [Text.Encoding]::ASCII.GetString($chunk, 0, [Math]::Min(16, $length - $at)) }
                })
                $type = $hid.Request($index, $naming, 2, $null, $REPLY_MS)
                if ($type -and $TYPE_ICONS.ContainsKey([int]$type[0])) { $icon = $TYPE_ICONS[[int]$type[0]] }
            }
            $found.Add([pscustomobject]@{ Name = $name; Level = [int]$level; Icon = $icon; Charging = $charging })
        }
    } finally { $hid.Dispose() }
}

$devices = @($found | Sort-Object Level)
if ($devices.Count -eq 0) { exit }

function Get-LevelColor($level) { if ($level -le 20) { '#ff8a80' } elseif ($level -le 40) { '#ffb74d' } else { '' } }
function Write-Line($text, $level) { $color = Get-LevelColor $level; if ($color) { "$text | color=$color" } else { $text } }

$lowest = $devices[0]
Write-Line "$($lowest.Icon) $($lowest.Level)%" $lowest.Level
'---'
foreach ($device in $devices) {
    $charging = if ($device.Charging) { " $PLUG" } else { '' }
    Write-Line ('{0} {1}   {2}%{3}' -f $device.Icon, ($device.Name -replace '\|', [char]0x00A6), $device.Level, $charging) $device.Level
}
'---'
'Bluetooth & devices settings | href=ms-settings:bluetooth'
