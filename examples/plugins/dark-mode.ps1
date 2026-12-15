# <xbar.title>Dark Mode</xbar.title>
# <xbar.desc>Switch Windows between dark and light mode from the taskbar.</xbar.desc>

param([ValidateSet('show', 'dark', 'light')] [string]$Mode = 'show')

$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'

if ($Mode -ne 'show') {
    $light = [int]($Mode -eq 'light')
    Set-ItemProperty $key -Name AppsUseLightTheme -Value $light -Type DWord
    Set-ItemProperty $key -Name SystemUsesLightTheme -Value $light -Type DWord
    # Windows' Settings app sends this after the same two writes; the taskbar and open apps redraw on it.
    Add-Type -Namespace Ledgebar -Name User32 -MemberDefinition '[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageTimeout(IntPtr hWnd, uint msg, UIntPtr wParam, string lParam, uint flags, uint timeout, out UIntPtr result);'
    $HWND_BROADCAST, $WM_SETTINGCHANGE, $SMTO_ABORTIFHUNG = [IntPtr]0xffff, 0x1A, 2
    $result = [UIntPtr]::Zero
    [Ledgebar.User32]::SendMessageTimeout($HWND_BROADCAST, $WM_SETTINGCHANGE, [UIntPtr]::Zero, 'ImmersiveColorSet', $SMTO_ABORTIFHUNG, 1000, [ref]$result) | Out-Null
    exit
}

# Windows PowerShell reads a script without a BOM in the ANSI code page, so symbols are written as code points.
$moon, $sun = [char]::ConvertFromUtf32(0x1F319), [char]::ConvertFromUtf32(0x2600)
$theme = Get-ItemProperty $key
$isDark = $theme.SystemUsesLightTheme -eq 0
$name = { param($light) if ($light -eq 0) { 'Dark' } else { 'Light' } }

if ($isDark) { $moon } else { $sun }
'---'
$self = $PSCommandPath
if ($isDark) { '{0} Switch to light mode | bash="{1}" param1=light terminal=false refresh=true' -f $sun, $self }
else { '{0} Switch to dark mode | bash="{1}" param1=dark terminal=false refresh=true' -f $moon, $self }
'---'
'Windows: {0}   Apps: {1} | color=#8b949e' -f (& $name $theme.SystemUsesLightTheme), (& $name $theme.AppsUseLightTheme)
'Colors settings | href=ms-settings:colors'
