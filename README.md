<p align="center"><img src="docs/icon.png" alt="" width="96"></p>

<h1 align="center">Ledgebar</h1>

<p align="center">
  <b>Put any script's output on your Windows taskbar, as text you can read at a glance.</b><br>
  Runs <a href="https://github.com/matryer/xbar">xbar</a> plugins on Windows 11.
</p>

<p align="center">
  <img src="docs/demo.gif" alt="Ledgebar on the Windows 11 taskbar: hovering items, opening the CPU menu, and sliding to the clock to switch menus" width="570">
</p>

<p align="center">
  <img alt="Windows 11" src="https://img.shields.io/badge/Windows-11-0078D4?logo=windows&logoColor=white">
  <img alt="xbar-compatible" src="https://img.shields.io/badge/plugins-xbar--compatible-6e40c9">
  <img alt="MIT License" src="https://img.shields.io/badge/license-MIT-green">
  <img alt="Status: early preview" src="https://img.shields.io/badge/status-early%20preview-orange">
</p>

---

On a Mac, [xbar](https://github.com/matryer/xbar) (formerly BitBar) turns any script into a live item in the menu bar: unread PRs, CI status, prices, the weather. Write `echo`, get a dashboard.

Windows users have asked for it [since 2021](https://github.com/matryer/xbar/issues/691), but a port isn't simple: **a Windows tray icon can't show text**, only an icon. Ledgebar works around that. It adds a small, transparent **ledge** on top of your taskbar, and your plugins sit on it as text.

```
 [apps…]                ✳ 41.8M   𝚵 1469   ten past eleven   CPU 8%  RAM 30%   ^  あ  🔊  23:10
                        └──────────────── Ledgebar ────────────────┘
```

- **Text, not icons.** You see the numbers without clicking anything.
- **Your xbar plugins, unchanged.** Bash, Python, Node, Ruby, plus PowerShell and batch files.
- **Menus that feel native.** These are real Win32 menus, drawn to match Windows 11 in dark or light mode, with color emoji and colored items. As on a Mac menu bar, you can slide the mouse from one item to the next to switch menus.
- **Nothing gets hacked into Explorer.** There is no DLL injection and no taskbar patching. Ledgebar is a separate window that stays above the taskbar.
- **One tiny exe.** It's written in Rust, about 690 KB, and needs no runtime. Text is drawn with DirectWrite, so color emoji work.

## 🙏 Standing on the shoulders of xbar

Ledgebar exists because of xbar, and it is meant as a tribute to it, not a replacement.

- **[Mat Ryer](https://github.com/matryer)** created BitBar and xbar, and with them the plugin format that Ledgebar speaks: a script, a refresh interval in the filename, and `---` to start the menu. That format is simple and powerful, and it is the whole reason this project is possible.
- **[Lea Anthony](https://github.com/leaanthony)** (creator of [Wails](https://wails.io)) built xbar with Mat. Lea also mapped out, in [#691](https://github.com/matryer/xbar/issues/691), exactly why Windows is hard. That discussion shaped Ledgebar's design.
- **Hundreds of plugin authors** in [xbar-plugins](https://github.com/matryer/xbar-plugins) wrote the scripts that make all of this useful.
- **[p3ddd](https://github.com/p3ddd)**'s taskbar prototype in #691, and **[TrafficMonitor](https://github.com/zhongyang219/TrafficMonitor)**, showed that text on the Windows taskbar is possible.
- **[Argos](https://github.com/p-e-w/argos)**, **[kargos](https://github.com/lipido/kargos)** and **[SwiftBar](https://github.com/swiftbar/SwiftBar)** keep the same format alive on other desktops.

Ledgebar is an **independent, unofficial project**. It is not affiliated with or endorsed by xbar or its authors. **If you're on a Mac, use xbar, and please give it a ⭐.**

## Quick start

Download **[`ledgebar-setup.exe`](../../releases/latest/download/ledgebar-setup.exe)** and run it. It runs on Windows 11 and installs for your account only, so no admin rights are needed. The installer isn't code-signed yet, so SmartScreen may warn you. Click **More info → Run anyway**.

Two example plugins appear next to the clock: today's Claude Code token usage and CPU/RAM. Click any item for its menu. Choose **Start at Login** there to turn starting with Windows on or off, and **Quit Ledgebar** to stop it. After quitting, press the Windows key and type *Ledgebar* to bring it back.

To uninstall, use **Settings → Apps**. It removes Ledgebar, its Start Menu shortcut and the Start at Login entry. Your plugins in `%APPDATA%\Ledgebar\plugins` are kept.

Prefer no installer? [`ledgebar.exe`](../../releases/latest/download/ledgebar.exe) (about 690 KB) runs on its own too. On its first run it adds a Start Menu shortcut so you can find it again; delete the shortcut if you don't want it, and Ledgebar won't recreate it.

Release files are built by GitHub Actions from this repository. See the [code signing policy](#code-signing-policy).

Your plugins live in **`%APPDATA%\Ledgebar\plugins`**. The folder is created on first run. If you'd rather keep everything together (on a USB stick, say), create a `plugins` folder next to `ledgebar.exe` and Ledgebar uses that instead.

<details>
<summary>Build from source</summary>

You need [Rust](https://rustup.rs/) and the MSVC build tools.

```powershell
git clone https://github.com/shuntacurosu/ledgebar
cd ledgebar
cargo build --release   # target\release\ledgebar.exe
```
</details>

## Using xbar plugins

Choose **Browse Plugins…** in any menu. It lists every plugin in [xbar-plugins](https://github.com/matryer/xbar-plugins), shows what one does and anything that keeps it from running on Windows (a macOS-only command, a missing Python package), and installs it after you confirm. A plugin with settings opens its settings window right away.

You can also add plugins by hand:

1. Find a plugin on **[xbarapp.com](https://xbarapp.com/docs/plugins/)** or in **[xbar-plugins](https://github.com/matryer/xbar-plugins)**.
2. Drop the file into your plugin folder (**Open Plugin Folder** in any menu). Keep its name: `ethusd.1m.sh` means "run every minute".
3. That's it. Ledgebar checks the folder every few seconds.

Many plugins only call an API and print the result, so they run as they are. Plugins that rely on macOS-only tools such as `osascript`, `pmset` or `defaults` won't work. We read all 772 plugins in xbar-plugins (December 2026): about 70% don't use any of them. We also ran 43 that looked ready; 24 worked as they were, and the rest called services that no longer answer or needed an API key, which would fail on a Mac too.

Two things many plugins expect, and how to get them on Windows:

- Python plugins often use `requests`: `pip install requests`.
- Shell plugins often use `jq`: `winget install jqlang.jq`.

Some plugins have settings, declared as `<xbar.var>` lines (an API key, a currency). Choose **Plugin Settings…** in that plugin's menu to change them: text boxes, checkboxes and dropdowns, as the plugin declares. Saving writes the same file xbar uses, next to the plugin (for `prices.5m.sh`, `prices.5m.sh.vars.json`), and runs the plugin again. You can also edit that file by hand:

```json
{ "VAR_CURRENCY": "EUR" }
```

> Ledgebar doesn't bundle plugins from xbar-plugins. Each one belongs to its author, so please get them from the source.

## Writing a plugin

A plugin is any executable script. Everything before `---` is shown on the taskbar; if there are several lines, Ledgebar cycles through them. Everything after `---` becomes the menu.

```bash
#!/bin/bash
# plugins/hello.10s.sh
echo "👋 $(date +%H:%M:%S)"
echo "---"
echo "Open xbar on GitHub | href=https://github.com/matryer/xbar"
echo "Submenu"
echo "--Nested item | color=#ff8a80"
```

Windows-native plugins work too, as `.ps1`:

```powershell
# plugins/battery.1m.ps1
$b = Get-CimInstance Win32_Battery
if ($b) { "🔋 $($b.EstimatedChargeRemaining)%" } else { '🔌 AC' }
'---'
'Power settings | href=ms-settings:powersleep'
```

| Extension | Runs with |
|---|---|
| `.sh` `.bash` `.zsh` | `bash` from [Git for Windows](https://gitforwindows.org/) |
| `.py` | `python` (or `py`) on your PATH |
| `.ps1` | PowerShell 7 (`pwsh`), or the built-in Windows PowerShell if it isn't installed |
| `.js` | `node` |
| `.rb` | `ruby` |
| `.bat` `.cmd` `.exe` | Windows itself |

You only need an interpreter for the plugins that use it. Ledgebar itself needs nothing.

## Compatibility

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
| `XBARDarkMode` / `BitBarDarkMode` env vars |
| `<xbar.var>` settings window, defaults and `.vars.json` values |
| `image=` / `templateImage=` (PNG, JPEG, GIF) on the taskbar and in menus |
| `:emoji:` shortcodes (xbar's table), `emojize=false` |
| ANSI colors (16, 256 and 24-bit) for text and background, bold, italic, underline, strikethrough; `ansi=false` |
| Every monitor's taskbar, auto-hide taskbars |
| `font=` / `size=` on the taskbar and in menus (Mac-only fonts such as Menlo fall back to Consolas) |

Not supported: `key=` shortcuts, the full-text tooltip on lines shortened by `length=`, and plugins that call macOS-only tools (Browse Plugins… flags those).

Something you rely on is missing? Please [open an issue](../../issues). Plugin compatibility is the top priority.

## How it works

Windows has three obstacles here. These are the workarounds, in short:

1. **No text in the tray, so there's a window above the taskbar instead.** Ledgebar sets the taskbar as the *owner* of its window. Windows always keeps an owned window above its owner, so Ledgebar stays visible even when you click the taskbar. Explorer isn't modified at all.
2. **Transparency without losing the mouse.** Fully transparent pixels let clicks fall through to the taskbar, so hover and click would only work on the letters themselves. Ledgebar draws with Direct2D into a per-pixel-alpha layered window and paints the background at alpha 1/255. It still looks transparent, but every pixel receives the mouse.
3. **Menus that behave like a menu bar.** A Win32 popup menu blocks until it closes and swallows the first click outside it. A thread-local message hook watches the mouse while a menu is open. When the mouse slides to another item, Ledgebar switches menus. Plugins keep updating on the taskbar while a menu is open.

Ledgebar puts a bar on every taskbar if you have several monitors, and follows an auto-hiding taskbar. It also hides itself on a monitor where a full-screen app is in front, so it won't cover your games or videos.

## Roadmap

- [x] Single `.exe`, no runtime required
- [x] Color emoji
- [x] Multiple monitors and auto-hide taskbars
- [x] `image=` support
- [ ] Code signing
- [x] `<xbar.var>` settings window
- [x] Browse and install plugins from xbar-plugins

## FAQ

**Why not just use tray icons?**
A tray icon can't show text, and Windows 11 hides most of them behind the `^` overflow. The point of xbar is seeing information *without clicking*.

**Why not embed into the taskbar like TrafficMonitor does?**
Embedding means hooking into Explorer's window tree, which tends to break on Windows updates. A separate owned window is less clever, but much harder to break.

**Is this an official xbar port?**
No. See [Standing on the shoulders of xbar](#-standing-on-the-shoulders-of-xbar).

## Contributing

Ledgebar is an early preview. Bug reports, plugin compatibility reports ("plugin X doesn't work"), and PRs are very welcome.

If Ledgebar is useful to you, a ⭐ helps other Windows users find it. And please star [xbar](https://github.com/matryer/xbar) too. None of this would exist without it.

## Code signing policy

Releases are built from this repository by [GitHub Actions](.github/workflows/release.yml), and every release is approved by hand. The workflow records SHA-256 checksums for each file in `SHA256SUMS.txt`.

The Windows binaries are **not code-signed yet**. We plan to apply to the [SignPath Foundation](https://signpath.org) for free code signing for open-source projects. This section will be updated if that happens.

**Team roles**

- Committers and reviewers: [shuntacurosu](https://github.com/shuntacurosu). Pull requests from other contributors are reviewed before they are merged.
- Approvers: [shuntacurosu](https://github.com/shuntacurosu).

**Privacy**

Ledgebar will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it. Ledgebar itself only runs the plugin scripts in your plugin folder and opens links you click. When you open **Browse Plugins…**, it downloads the list of xbar-plugins from GitHub (`api.github.com`), and the plugins you select or install (`raw.githubusercontent.com`); these requests carry nothing about you beyond what any web request does. Ledgebar sends no usage data or telemetry. What a plugin does, including any network access, is defined by that plugin's script, which you choose to install. The two bundled example plugins only read local information: Claude Code logs on your disk, and CPU and memory usage.

## License

[MIT](LICENSE). Plugins from xbar-plugins are not included and remain under their authors' terms. The `:emoji:` table comes from xbar, see [THIRD-PARTY-NOTICES](THIRD-PARTY-NOTICES.md).
