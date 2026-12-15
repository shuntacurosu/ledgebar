<p align="center"><img src="docs/icon.png" alt="" width="96"></p>

<h1 align="center">Ledgebar</h1>

<p align="center">
  <b>Live numbers on your Windows taskbar, readable at a glance.</b><br>
  CPU, prices, pull requests, the weather, AI usage: anything a script can print.
</p>

<p align="center">
  <img src="docs/demo.gif" alt="Ledgebar on the Windows 11 taskbar: hovering items, opening the CPU menu, and sliding to the song that is playing to switch menus" width="762">
</p>

<p align="center">
  <a href="../../releases/latest/download/ledgebar-setup.exe"><b>⬇ Download for Windows 11</b></a>
  &nbsp;·&nbsp; free and open source &nbsp;·&nbsp; about 820 KB
</p>

<p align="center">
  <img alt="Windows 11" src="https://img.shields.io/badge/Windows-11-0078D4?logo=windows&logoColor=white">
  <img alt="Runs xbar plugins" src="https://img.shields.io/badge/plugins-xbar--compatible-6e40c9">
  <img alt="MIT License" src="https://img.shields.io/badge/license-MIT-green">
</p>

---

Tray icons can only show a picture, so the numbers you care about stay hidden until you click. Ledgebar puts them on the taskbar as text, right next to the clock, and keeps them up to date. Click one for a menu with details and actions.

```
 [apps…]                ✳ 41.8M   𝚵 1469   ten past eleven   CPU 8%  RAM 30%   ^  あ  🔊  23:10
                        └──────────────── Ledgebar ────────────────┘
```

## What you can put there

- **Your PC:** CPU and memory (included), battery, disk space, network speed.
- **Work:** open pull requests, CI status, on-call alerts.
- **Money:** stock and crypto prices, exchange rates.
- **Life:** the weather, the next train, time in other cities, sports scores.

Ledgebar runs plugins written for [xbar](https://github.com/matryer/xbar), the Mac menu bar app, so **hundreds of ready-made plugins** already exist. Pick one from a list inside Ledgebar, or write your own in a few lines of Bash, Python, PowerShell or anything else that prints text.

## Get started

1. **Install.** Download [`ledgebar-setup.exe`](../../releases/latest/download/ledgebar-setup.exe) and run it. It installs for your account, without admin rights. Windows may say "Windows protected your PC" because the file isn't code-signed yet ([why](#is-it-safe)): click **More info → Run anyway**.
2. **Look next to the clock.** Example plugins appear: CPU/RAM, the song or video playing in any app, the battery of your wireless mouse, headphones and other devices, and on a laptop its own battery. Click one to see its menu.
3. **Add more.** In any menu, choose **Browse Plugins…**, pick one, and click **Install…**. It shows up on the taskbar a few seconds later. At the top, **Ledgebar for Windows** has a dark/light mode switch, a keep-awake switch, a network status and a screenshot button, which come with Ledgebar.

That's it. In any menu you'll also find **Start at Login** (off until you turn it on), **Open Plugin Folder** and **Quit Ledgebar**. After quitting, press the Windows key and type *Ledgebar* to start it again.

## Adding plugins

**Browse Plugins…** lists Ledgebar's own Windows plugins, then every plugin in [xbar-plugins](https://github.com/matryer/xbar-plugins), with a search box. Select one to see what it does, how often it runs, and anything that would stop it on Windows: a command that only exists on macOS, or something to install first. Ledgebar asks before installing, since a plugin is a script that runs on your PC. Only install plugins you trust; **View on GitHub** shows the source.

Some plugins need a little setup:

- **Settings**, such as an API key or a currency. Choose **Plugin Settings…** in that plugin's menu (it opens by itself right after you install a plugin that has settings).
- **Python plugins** often use `requests`: run `pip install requests`.
- **Shell plugins** often use `jq`: run `winget install jqlang.jq`. Shell plugins also need [Git for Windows](https://gitforwindows.org/), which provides `bash`.

Plugins written for the Mac that call macOS-only tools (`osascript`, `pmset`, ...) can't work on Windows, and Browse Plugins… marks them with ✖. We read all 772 plugins in xbar-plugins (December 2026): about 70% don't use any macOS-only tool. Of 43 we ran, 24 worked as they were; the rest called services that no longer answer or needed an API key, which would fail on a Mac too.

You can also add a plugin by hand: put the file in your plugin folder (**Open Plugin Folder** in any menu) and keep its name, which says how often it runs (`prices.5m.sh` runs every 5 minutes). Ledgebar picks it up within a few seconds.

## Make your own

A plugin is any script that prints text. The first line goes on the taskbar; lines after `---` become its menu.

```powershell
# battery.1m.ps1  (runs every minute)
$b = Get-CimInstance Win32_Battery
if ($b) { "🔋 $($b.EstimatedChargeRemaining)%" } else { '🔌 AC' }
'---'
'Power settings | href=ms-settings:powersleep'
```

```bash
#!/bin/bash
# hello.10s.sh  (runs every 10 seconds)
echo "👋 $(date +%H:%M:%S)"
echo "---"
echo "Open xbar on GitHub | href=https://github.com/matryer/xbar"
echo "Submenu"
echo "--Nested item | color=#ff8a80"
```

Save it in your plugin folder and it appears. Colors, images, emoji, submenus and clickable actions all work; the [xbar plugin guide](https://github.com/matryer/xbar-plugins/blob/main/CONTRIBUTING.md) lists every option, and the [compatibility list](#for-plugin-authors) below says what Ledgebar supports.

| File | Runs with |
|---|---|
| `.ps1` | PowerShell 7 (`pwsh`), or the Windows PowerShell that comes with Windows. A script with `#Requires -PSEdition Desktop` always runs in Windows PowerShell |
| `.bat` `.cmd` `.exe` | Windows itself |
| `.py` | Python |
| `.sh` `.bash` `.zsh` | `bash` from [Git for Windows](https://gitforwindows.org/) |
| `.js` | Node.js |
| `.rb` | Ruby |

You only need what your plugins use. Ledgebar itself needs nothing else.

## FAQ

### Is it safe?

- **Ledgebar doesn't touch Windows itself.** It's an ordinary window that sits above the taskbar: no code injected into Explorer, no system files changed.
- **The "Windows protected your PC" warning** appears because the files aren't code-signed yet, which costs money for a free project. We plan to apply for free signing for open-source projects ([code signing policy](#code-signing-policy)). Every release is built from this repository's source by GitHub Actions, with checksums in `SHA256SUMS.txt`.
- **It doesn't phone home.** No telemetry. The only time Ledgebar goes online is when you use Browse Plugins… ([privacy](#privacy)).
- **Plugins are scripts that run on your PC,** like any program you install. Ledgebar asks before installing one and shows where it comes from.

### Will it slow my PC down?

No. With three plugins on three monitors, Ledgebar used about 0.4% of one CPU core and 60 MB of memory in our tests. Each plugin runs only as often as its file name says.

### What about games and full-screen videos?

Ledgebar hides on a monitor while a full-screen app is in front of it.

### Several monitors? Auto-hide taskbar?

Both work. Every taskbar gets the same items, and Ledgebar hides and reappears with an auto-hiding taskbar.

### Where are my plugins?

In `%APPDATA%\Ledgebar\plugins` (**Open Plugin Folder** in any menu). For a portable setup, create a `plugins` folder next to `ledgebar.exe` and Ledgebar uses that instead.

### How do I uninstall it?

**Settings → Apps → Ledgebar → Uninstall.** That removes the app, its Start Menu entry and Start at Login. Your plugins folder is kept.

### Can I use it without the installer?

Yes: [`ledgebar.exe`](../../releases/latest/download/ledgebar.exe) runs on its own. On its first run it adds a Start Menu entry so you can find it again; delete it if you don't want it, and it won't come back.

### I'm on a Mac.

Use [xbar](https://github.com/matryer/xbar), the original. Ledgebar exists to bring the same idea to Windows.

## For plugin authors

<details>
<summary>What Ledgebar supports from the xbar plugin format</summary>

| Supported |
|---|
| Refresh interval in the filename (`ms` `s` `m` `h` `d`) |
| Multi-line titles, cycled |
| Color emoji on the taskbar and in menus (DirectWrite) |
| `---` menu, `--` submenus, separators |
| `color` (taskbar and menu text), `length`, `trim`, `disabled`, `dropdown=false` |
| `href`, `bash` / `shell` + `paramN`, `terminal`, `refresh` |
| `alternate=true` (hold **Alt**, the Mac's Option, while a menu is open) |
| `color` names: hex and the 148 CSS names (`teal`, `indianred`) |
| `XBARDarkMode` / `BitBarDarkMode` env vars, re-run when Windows switches between dark and light |
| A plugin that prints nothing has no item (a battery plugin on a desktop PC) |
| `<xbar.var>` settings window, defaults and `.vars.json` values |
| `image=` / `templateImage=` (PNG, JPEG, GIF) on the taskbar and in menus |
| `:emoji:` shortcodes (xbar's table), `emojize=false` |
| ANSI colors (16, 256 and 24-bit) for text and background, bold, italic, underline, strikethrough; `ansi=false` |
| Every monitor's taskbar, auto-hide taskbars |
| `font=` / `size=` on the taskbar and in menus (Mac-only fonts such as Menlo fall back to Consolas) |

Not supported: `key=` shortcuts, the full-text tooltip on lines shortened by `length=`, and plugins that call macOS-only tools (Browse Plugins… flags those).

Plugin settings are saved where xbar saves them, next to the plugin: for `prices.5m.sh`, in `prices.5m.sh.vars.json`, such as `{ "VAR_CURRENCY": "EUR" }`.

</details>

<details>
<summary>How it works</summary>

Windows has three obstacles here. These are the workarounds, in short:

1. **No text in the tray, so there's a window above the taskbar instead.** Ledgebar sets the taskbar as the *owner* of its window. Windows always keeps an owned window above its owner, so Ledgebar stays visible even when you click the taskbar. Explorer isn't modified at all.
2. **Transparency without losing the mouse.** Fully transparent pixels let clicks fall through to the taskbar, so hover and click would only work on the letters themselves. Ledgebar draws with Direct2D into a per-pixel-alpha layered window and paints the background at alpha 1/255. It still looks transparent, but every pixel receives the mouse.
3. **Menus that behave like a menu bar.** A Win32 popup menu blocks until it closes and swallows the first click outside it. A thread-local message hook watches the mouse while a menu is open. When the mouse slides to another item, Ledgebar switches menus. Plugins keep updating on the taskbar while a menu is open.

Why not embed into the taskbar like TrafficMonitor does? Embedding means hooking into Explorer's window tree, which tends to break on Windows updates. A separate owned window is less clever, but much harder to break.

</details>

<details>
<summary>Build from source</summary>

You need [Rust](https://rustup.rs/) and the MSVC build tools.

```powershell
git clone https://github.com/shuntacurosu/ledgebar
cd ledgebar
cargo build --release   # target\release\ledgebar.exe
```
</details>

## 🙏 Standing on the shoulders of xbar

Ledgebar exists because of xbar, and it is meant as a tribute to it, not a replacement.

- **[Mat Ryer](https://github.com/matryer)** created BitBar and xbar, and with them the plugin format that Ledgebar speaks: a script, a refresh interval in the filename, and `---` to start the menu. That format is simple and powerful, and it is the whole reason this project is possible.
- **[Lea Anthony](https://github.com/leaanthony)** (creator of [Wails](https://wails.io)) built xbar with Mat. Lea also mapped out, in [#691](https://github.com/matryer/xbar/issues/691), exactly why Windows is hard. That discussion shaped Ledgebar's design.
- **Hundreds of plugin authors** in [xbar-plugins](https://github.com/matryer/xbar-plugins) wrote the scripts that make all of this useful.
- **[p3ddd](https://github.com/p3ddd)**'s taskbar prototype in #691, and **[TrafficMonitor](https://github.com/zhongyang219/TrafficMonitor)**, showed that text on the Windows taskbar is possible.
- **[Argos](https://github.com/p-e-w/argos)**, **[kargos](https://github.com/lipido/kargos)** and **[SwiftBar](https://github.com/swiftbar/SwiftBar)** keep the same format alive on other desktops.

Ledgebar is an **independent, unofficial project**. It is not affiliated with or endorsed by xbar or its authors. **If you're on a Mac, use xbar, and please give it a ⭐.** Ledgebar doesn't bundle plugins from xbar-plugins; each one belongs to its author, and Browse Plugins… gets them from the source.

## Contributing

Bug reports, plugin compatibility reports ("plugin X doesn't work"), and pull requests are very welcome: [open an issue](../../issues).

If Ledgebar is useful to you, a ⭐ helps other Windows users find it. And please star [xbar](https://github.com/matryer/xbar) too. None of this would exist without it.

## Code signing policy

Releases are built from this repository by [GitHub Actions](.github/workflows/release.yml), and every release is approved by hand. The workflow records SHA-256 checksums for each file in `SHA256SUMS.txt`.

The Windows binaries are **not code-signed yet**. We plan to apply to the [SignPath Foundation](https://signpath.org) for free code signing for open-source projects. This section will be updated if that happens.

**Team roles**

- Committers and reviewers: [shuntacurosu](https://github.com/shuntacurosu). Pull requests from other contributors are reviewed before they are merged.
- Approvers: [shuntacurosu](https://github.com/shuntacurosu).

## Privacy

Ledgebar will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it. Ledgebar itself only runs the plugin scripts in your plugin folder and opens links you click. When you open **Browse Plugins…**, it downloads the list of xbar-plugins from GitHub (`api.github.com`), and the xbar plugins you select or install (`raw.githubusercontent.com`); the plugins under Ledgebar for Windows come with Ledgebar and need no download; these requests carry nothing about you beyond what any web request does. Ledgebar sends no usage data or telemetry. What a plugin does, including any network access, is defined by that plugin's script, which you choose to install. The plugins that come with Ledgebar only read local information: CPU and memory usage, the battery's charge and health, the battery levels of connected wireless devices (from Windows for Bluetooth, and by asking Logitech receivers), what Windows' media controls say is playing, and the dark/light setting, which the Dark Mode plugin changes only when you choose it from its menu. Network reads how Windows says you're connected (names, signal, addresses) and contacts nothing. Keep Awake, when you turn it on, starts a hidden PowerShell that asks Windows not to sleep and ends when the time is up or you turn it off.

## License

[MIT](LICENSE). Plugins from xbar-plugins are not included and remain under their authors' terms. The `:emoji:` table comes from xbar, see [THIRD-PARTY-NOTICES](THIRD-PARTY-NOTICES.md).
