# Menu actions

Menu items from a plugin can run a command (`bash=` with `paramN`), open a link (`href=`), be disabled, or open a submenu (`--` lines). Every menu also has Refresh, Open Plugin Folder, Start at Login and Quit Ledgebar.

## Sub-features

- `action-bash` choosing an item with `bash=` runs that script with its parameters in the plugin folder.
- `action-alternate` an `alternate=true` line replaces the item before it while Alt (the Mac's Option) is held, and choosing it runs the alternate's action. Alt doesn't close the menu. ALPHA's `Write alt marker` writes `alt.txt`.
- `action-disabled` a `disabled=true` item is grayed out and can't be chosen.
- `action-submenu` `--` lines form a submenu.
- `menu-emoji` `:zap:` style names become emoji from xbar's table (`data/emoji-shortcodes.txt`), unless the line has `emojize=false`. The same applies to the bar text. Emoji render in color.
- `action-refresh` Refresh re-runs the plugin at once (GAMMA counts its runs in `runs.txt`).
- `item-refresh` an item with `refresh=true` re-runs the plugin after its `bash=` command ends (`terminal=false`), plus half a second, in xbar's order. `plugin::tests::refresh_waits_for_the_command_then_settles` checks the timing.

## How to get to it (user POV)

- Open an item's menu and choose an entry.

## Driving it with drive.py

Preconditions:

- Baseline. `marker.txt` does not exist in the plugin folder.

- **Run a bash= action.** Run `$D click 0`, `$D menu-key down 1`, `$D menu-key enter`. `menus` is empty after `enter`. Within 2 s, `$D collect marker.txt` returns `content` starting with `marked`.
- **Alternate.** Run `$D click 0`, `$D alt down` (the first item reads `Write alt marker` in `$D shot alt`), `$D menu-key down 1`, `$D menu-key enter`, `$D alt up`. Within 2 s, `$D collect alt.txt` succeeds and `marker.txt` was not written. `$D alt up` before any failure handling; `cleanup` also releases Alt.
- **Disabled item and submenu.** Run `$D click 1` and `$D shot beta-menu`. The image shows `Submenu` with an arrow and `Disabled item` in gray. Close with `$D menu-key esc`.
- **Emoji names.** In `$D shot beta-menu` (BETA's menu), `Emoji ⚡ item` shows the emoji and `Literal :zap: item` keeps the text.
- **Refresh.** Run `$D collect runs.txt` and note `content`. Run `$D click 2`, `$D menu-key up 5` (from the bottom: Quit, Start at Login, Browse Plugins…, Open Plugin Folder, Refresh), `$D menu-key enter`. Within 2 s, `$D collect runs.txt` returns one more than before.

## Gotchas

- Don't drive `Project page` (`href=`). It opens the default browser on the maintainer's desktop.
- Keyboard order from the top of ALPHA's menu: `Write marker`, `Project page`, then the fixed entries. `up` from the bottom starts at `Quit Ledgebar`. Choosing it ends the run. Use `doctor` to confirm Ledgebar is still running.
