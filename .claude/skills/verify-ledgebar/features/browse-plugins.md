# Browse plugins

**Browse Plugins…** in any menu opens a window listing the plugins embedded in Ledgebar under `Ledgebar for Windows/` (at once, offline too), then xbar-plugins from GitHub (the tree API, one request, cached for the session). Selecting one fetches its source and shows its metadata, how often it runs, and what may keep it from running on Windows. **Install…** asks for confirmation (with those warnings), writes the file into the plugin folder, rescans it at once, and opens the plugin's settings window when it declares variables. This is Ledgebar's only network use (README, Privacy).

## Sub-features

- `browse-bundled` the embedded plugins (`examples/first-run/` and `examples/browse-only/`) head the list before GitHub answers; their details and Install… need no download, and View on GitHub opens the file in Ledgebar's repository.
- `browse-list` the list fills from GitHub, about 776 entries; the search box filters by path.
- `browse-details` title, author, description, interval, dependencies, and hints: ✖ for blockers (macOS-only command, unsupported language, Python 2), • for fixable needs (pip package with its pip name, `jq`, `bc`, settings to fill in).
- `browse-install` confirmation, then the file in the plugin folder and a new item on the bar; a second confirmation before replacing a file.
- `browse-settings` installing a plugin with variables opens its settings window, with quotes stripped from `'…'` defaults as xbar does.

## How to get to it (user POV)

- Open any item's menu and choose **Browse Plugins…** (third from the bottom).

## Driving it with drive.py

Preconditions:

- Baseline, network access to GitHub.

- **List.** Run `$D click 2`, `$D menu-key up 3`, `$D menu-key enter`, wait 4 s, `$D browser`. `status` reads `N of N plugins` with N over 700.
- **Bundled.** `$D browser-search ledgebar for windows` lists only the embedded plugins. `$D browser-search keep-awake`, `$D browser-select 0`: `details` starts with `Keep Awake` and says `Nothing in it looks macOS-only.`. `$D browser-install` writes `keep-awake.1m.ps1` into `target\verify\plugins`, and within 5 s `$D items` has 4 entries.
- **Details.** `$D browser-search timezonesplus`, `$D browser-select 0`. `details` starts with `Timezones+`, says `Runs every 30 seconds.` and `Nothing in it looks macOS-only.`. `$D browser-search spotify`, `$D browser-select 0` shows `✖ Uses `osascript``.
- **Install.** With `timezonesplus` selected, `$D browser-install`. `answered` is 1, `status` starts with `Installed`, the file is in `target\verify\plugins`, and within 5 s `$D items` has 4 entries.
- **Settings after install.** `$D browser-search openrouter`, `$D browser-select 0` (details list `jq`, `bc` and settings to fill in), `$D browser-install`, then `$D settings` shows the plugin's fields with `🤖` (no quotes) and an empty API key.

## Gotchas

- These recipes reach GitHub. The tree API allows 60 unauthenticated requests an hour per IP; the list is cached for the session, so reopening the window doesn't spend another.
- `drive.py` prints UTF-8. Piping it into `python -c` that reads stdin decodes it as cp932 and garbles emoji; read it with `encoding="utf-8"`.
- Installed plugins in `target\verify\plugins` run for real until `cleanup`. The recipes use ones that only print text or fail without a key.
- The EDIT control draws emoji in one color; that's Windows' standard control.
