# Plugin variables

Plugins declare settings with `<xbar.var>` lines. Ledgebar passes each non-empty default to the plugin as an environment variable, and `<plugin file>.vars.json` beside the plugin overrides them, as in xbar. Menu actions (`bash=`) get the same variables. There is no settings window.

## Sub-features

- `vars-default` a declared default reaches the plugin (`BETA 22` comes from `VAR_N=22`).
- `vars-override` a value in `.vars.json` replaces the default on the next run.
- `vars-action` a `bash=` action sees the plugin's variables (`_mark.py` writes `VAR_MARK`).
- `vars-not-a-plugin` a `.vars.json` file never becomes an item.

## How to get to it (user POV)

- Create `<plugin file>.vars.json` in the plugin folder, then choose `Refresh` in that plugin's menu or wait for its interval.

## Driving it with drive.py

Preconditions:

- Baseline. No `.vars.json` exists in `target\verify\plugins`.

- **Default.** `$D shot beta-default` shows `BETA 22`.
- **Action.** Run `$D click 0`, `$D menu-key down 1`, `$D menu-key enter`. Within 2 s, `$D collect marker.txt` returns `content` starting with `marked`, the default of `VAR_MARK`.
- **Override.** Write `{"VAR_N": 99}` to `target\verify\plugins\2-beta.30s.py.vars.json`. Run `$D click 1`, `$D menu-key up 4`, `$D menu-key enter`. Within 2 s, `$D shot beta-99` shows `BETA 99`, and `$D doctor` still counts 3 items.

## Gotchas

- Variables are read on every run, so there is nothing to restart. Without Refresh, the change shows after the 30 s interval.
- A `.vars.json` that isn't a flat JSON object is ignored as a whole, and the defaults apply.
