# <xbar.title>Network</xbar.title>
# <xbar.desc>How this PC is connected: wired or Wi-Fi, the network's name and signal, internet access, IP addresses and any VPN. It reads only what Windows knows and sends nothing anywhere.</xbar.desc>

# PowerShell 7 can't load the Windows Runtime types that describe connections.
#Requires -PSEdition Desktop

param([string]$Action = 'show', [string]$Text = '')

if ($Action -eq 'copy') { Set-Clipboard -Value $Text; exit }

$networking = [Windows.Networking.Connectivity.NetworkInformation, Windows.Networking.Connectivity, ContentType = WindowsRuntime]
$connection = $networking::GetInternetConnectionProfile()
$interfaces = [System.Net.NetworkInformation.NetworkInterface]::GetAllNetworkInterfaces() | Where-Object { $_.OperationalStatus -eq 'Up' }
function Get-IPv4($interface) {
    $interface.GetIPProperties().UnicastAddresses | Where-Object { $_.Address.AddressFamily -eq 'InterNetwork' } | ForEach-Object { "$($_.Address)" }
}

# Windows PowerShell reads a script without a BOM in the ANSI code page, so symbols are written as code points.
$GLOBE, $ANTENNA, $LOCK, $WARNING = [char]::ConvertFromUtf32(0x1F310), [char]::ConvertFromUtf32(0x1F4F6), [char]::ConvertFromUtf32(0x1F512), [char]0x26A0
$GRAY, $ORANGE, $RED = '#8b949e', '#ffb74d', '#ff8a80'

$VPN_ADAPTER = 'WireGuard|Wintun|TAP-Windows|OpenVPN|Tailscale|ZeroTier|AnyConnect|Fortinet|PANGP|GlobalProtect|NordLynx|Mullvad|ProtonVPN|WAN Miniport \((SSTP|IKEv2|L2TP|PPTP)\)'
$VIRTUAL_ADAPTER = 'Hyper-V|VMware|VirtualBox|WSL'
$vpns = @($interfaces | Where-Object {
    ($_.NetworkInterfaceType -in 'Ppp', 'Tunnel' -or $_.Description -match $VPN_ADAPTER) -and (Get-IPv4 $_)
})
$vpnMark = if ($vpns.Count) { "$LOCK " } else { '' }

function Format-Speed([double]$bitsPerSecond) {
    if ($bitsPerSecond -ge 1e9) { '{0:0.#} Gbps' -f ($bitsPerSecond / 1e9) } else { '{0:0} Mbps' -f ($bitsPerSecond / 1e6) }
}
function Get-Description($connection) {
    $isWifi = $connection.IsWlanConnectionProfile
    $name = $connection.ProfileName
    if ($isWifi) {
        $ssid = $connection.WlanConnectionProfileDetails.GetConnectedSsid()
        if ($ssid) { $name = $ssid }
    }
    $speed = Format-Speed $connection.NetworkAdapter.InboundMaxBitsPerSecond
    $how = if ($isWifi) { "Wi-Fi, signal $($connection.GetSignalBars()) of 5, $speed" } else { "Wired, $speed" }
    [pscustomobject]@{
        Name = $name -replace '\|', [char]0x00A6; IsWifi = $isWifi; Speed = $speed; How = $how
        AdapterId = "{$($connection.NetworkAdapter.NetworkAdapterId)}".ToLower()
    }
}
$self = $PSCommandPath
function Write-Copyable($label, $value) {
    '{0}  {1} | bash="{2}" param1=copy param2={1} terminal=false' -f $label, $value, $self
}

if (-not $connection) {
    "$vpnMark$WARNING Offline | color=$RED"
    '---'
    "No network connection | color=$RED"
} else {
    $primary = Get-Description $connection
    $access, $accessColor = switch ("$($connection.GetNetworkConnectivityLevel())") {
        'InternetAccess' { 'Internet access', '' }
        'ConstrainedInternetAccess' { 'Sign-in needed (captive portal)', $ORANGE }
        'LocalAccess' { 'No internet, local network only', $ORANGE }
        default { 'No connection', $RED }
    }
    $header = if ($primary.IsWifi) { "$ANTENNA $($primary.Name)" } else { "$GLOBE $($primary.Speed)" }
    if ($accessColor) { "$vpnMark$WARNING $header | color=$accessColor length=24" } else { "$vpnMark$header | length=24" }
    '---'
    $primary.Name
    "$($primary.How) | color=$GRAY"
    if ($accessColor) { "$access | color=$accessColor" } else { "$access | color=$GRAY" }
    $interface = $interfaces | Where-Object { $_.Id.ToLower() -eq $primary.AdapterId } | Select-Object -First 1
    if ($interface) {
        '---'
        $properties = $interface.GetIPProperties()
        foreach ($address in Get-IPv4 $interface) { Write-Copyable 'IPv4' $address }
        foreach ($gateway in $properties.GatewayAddresses | Where-Object { $_.Address.AddressFamily -eq 'InterNetwork' }) { Write-Copyable 'Gateway' $gateway.Address }
        foreach ($dns in $properties.DnsAddresses | Where-Object { $_.AddressFamily -eq 'InterNetwork' } | Select-Object -First 2) { Write-Copyable 'DNS' $dns }
        "$($interface.Description) | color=$GRAY"
    }

    $others = @($networking::GetConnectionProfiles() | Where-Object {
        $_.NetworkAdapter -and "$($_.GetNetworkConnectivityLevel())" -ne 'None'
    } | ForEach-Object { Get-Description $_ } | Where-Object {
        $adapterId = $_.AdapterId
        $description = ($interfaces | Where-Object { $_.Id.ToLower() -eq $adapterId } | Select-Object -First 1).Description
        $adapterId -ne $primary.AdapterId -and $description -notmatch $VIRTUAL_ADAPTER
    })
    if ($others.Count) {
        '---'
        "Also connected | color=$GRAY"
        foreach ($other in $others) {
            $icon = if ($other.IsWifi) { $ANTENNA } else { $GLOBE }
            "$icon $($other.Name)"
            $otherInterface = $interfaces | Where-Object { $_.Id.ToLower() -eq $other.AdapterId } | Select-Object -First 1
            "--$($other.How) | color=$GRAY"
            if ($otherInterface) { foreach ($address in Get-IPv4 $otherInterface) { '--' + (Write-Copyable 'IPv4' $address) } }
        }
    }
}
if ($vpns.Count) {
    '---'
    foreach ($vpn in $vpns) { Write-Copyable "$LOCK $($vpn.Name)" ((Get-IPv4 $vpn) | Select-Object -First 1) }
}
'---'
'Network settings | href=ms-settings:network-status'
