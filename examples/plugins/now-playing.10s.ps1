# <xbar.title>Now Playing</xbar.title>
# <xbar.desc>The song or video playing in any app that shows in the Windows media overlay (Spotify, a browser, Media Player), with play/pause, next and previous.</xbar.desc>

# PowerShell 7 can't load the Windows Runtime types that read the media session.
#Requires -PSEdition Desktop

param([ValidateSet('show', 'toggle', 'next', 'previous')] [string]$Action = 'show')

# Windows PowerShell reads a script without a BOM in the ANSI code page, so symbols are written as code points.
$play, $pause, $next, $previous, $note, $dash, $bar = [char]0x25B6, [char]0x23F8, [char]0x23ED, [char]0x23EE, [char]0x266A, [char]0x2014, [char]0x00A6

Add-Type -AssemblyName System.Runtime.WindowsRuntime
$asTask = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
    $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'
} | Select-Object -First 1
function Await($operation, [type]$resultType) {
    $task = $asTask.MakeGenericMethod($resultType).Invoke($null, @($operation))
    $task.Wait(-1) | Out-Null
    $task.Result
}

$managerType = [Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager, Windows.Media.Control, ContentType = WindowsRuntime]
$session = (Await ($managerType::RequestAsync()) $managerType).GetCurrentSession()

if ($Action -ne 'show') {
    if ($session) {
        $operation = switch ($Action) {
            'toggle' { $session.TryTogglePlayPauseAsync() }
            'next' { $session.TrySkipNextAsync() }
            'previous' { $session.TrySkipPreviousAsync() }
        }
        Await $operation ([bool]) | Out-Null
    }
    exit
}

if (-not $session) {
    "$note | color=#8b949e"
    '---'
    'Nothing is playing | color=#8b949e'
    exit
}

$media = Await ($session.TryGetMediaPropertiesAsync()) ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionMediaProperties])
$isPlaying = $session.GetPlaybackInfo().PlaybackStatus -eq 'Playing'
$app = ($session.SourceAppUserModelId -split '[.!]')[0]
$title = if ($media.Title) { $media.Title } else { $app }

function Clean([string]$text) { $text -replace '\|', $bar }

$icon = if ($isPlaying) { $play } else { $pause }
$line = if ($media.Artist) { "$title $dash $($media.Artist)" } else { $title }
"$icon $(Clean $line) | length=40"
'---'
"$(Clean $title)"
if ($media.Artist) { "$(Clean $media.Artist) | color=#8b949e" }
if ($media.AlbumTitle) { "$(Clean $media.AlbumTitle) | color=#8b949e" }
'---'
$self = $PSCommandPath
$playPause = if ($isPlaying) { "$pause Pause" } else { "$play Play" }
# Windows paths can't hold a double quote, but they can hold an apostrophe.
'{0} | bash="{1}" param1=toggle terminal=false refresh=true' -f $playPause, $self
'{0} Next | bash="{1}" param1=next terminal=false refresh=true' -f $next, $self
'{0} Previous | bash="{1}" param1=previous terminal=false refresh=true' -f $previous, $self
'---'
"Playing in $app | color=#8b949e"
