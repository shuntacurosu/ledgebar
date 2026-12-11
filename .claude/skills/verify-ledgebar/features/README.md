# Ledgebar verification map

The maintained source for verifying what a Ledgebar user sees and does. Read this index, then use the feature file as the recipe.

## Baseline preconditions

- `target\release\ledgebar.exe` is built from the code under test.
- No other Ledgebar is running. `$D launch` refuses otherwise.
- `$D launch` has started Ledgebar with the fixture plugins, and `$D doctor` reports `ok: true`.
- `$D` means `python .claude/skills/verify-ledgebar/drive.py`.
- `launch` returns once the 3 items hold still for 3 polls. Before that wait, a bar still filling in (ALPHA's circle and text read as 2 items) made `click 1` open the wrong menu. Twice since then, the first `click` after `launch` opened no menu; both times it was the first run of an exe whose code had just changed, and it never happened in 20 runs of an unchanged exe. If it happens, click again and note it.

## Driving conventions

- Start from the baseline. Close any open menu with `$D menu-key esc` before the next recipe.
- Address items by index, left to right: 0 `ALPHA`, 1 `BETA 22`, 2 `GAMMA one`/`GAMMA two`.
- Run `$D cleanup` at the end, even after a failure.

## Proof and skip reporting

- Capture the action and the resulting state: command output, then `$D shot <name>`.
- Prove side effects with `$D collect` or a read of the registry or files, not with a screenshot alone.
- Report an unreachable step with the command you ran and the unmet precondition. Do not report it as verified through another path.

## Feature entry contract

Each file has an H1, one paragraph, then `Sub-features`, `How to get to it (user POV)`, `Driving it with drive.py`, `Gotchas`.

## Features

- [Bar text](./bar-text.md): plugin output on the taskbar, header cycling, hit-testing.
- [Menus](./menus.md): opening, bottom alignment, sliding between items, closing.
- [Menu actions](./menu-actions.md): `bash=` actions, disabled items, submenus, Refresh.
- [Start at Login](./start-at-login.md): the menu toggle and its registry value.
- [Plugin folder](./plugin-folder.md): adding and removing plugins while running.
- [Browse plugins](./browse-plugins.md): the xbar-plugins browser and installer (uses the network).
- [Displays](./displays.md): a bar on every taskbar, auto-hide.
- [Images](./images.md): `image=` and `templateImage=` on the bar and in menus.
- [Plugin variables](./plugin-vars.md): `<xbar.var>` defaults, `.vars.json` overrides, variables in actions.
