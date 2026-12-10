# Start at Login

The `Start at Login` menu entry turns starting with Windows on or off for this copy of Ledgebar. It is checked only when the Run value points at this exe.

## Sub-features

- `login-on` choosing it writes `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Ledgebar` = `"<this exe>"`.
- `login-off` choosing it again deletes the value.
- `login-other-copy` a value for another exe shows unchecked, and choosing the entry re-points it at this exe.

## How to get to it (user POV)

- Open any item's menu and choose `Start at Login`.

## Driving it with drive.py

Preconditions:

- Baseline. Record the current value first: `reg query HKCU\Software\Microsoft\Windows\CurrentVersion\Run /v Ledgebar`. It may belong to the maintainer's installed copy.

- **Turn on.** Run `$D click 0`, `$D menu-key up 2`, `$D menu-key enter`. `reg query ... /v Ledgebar` shows the path of `target\release\ledgebar.exe`.
- **Checked state.** Run `$D click 0` and `$D shot login-on`. The entry shows a check mark. Close with `$D menu-key esc`.
- **Turn off.** Repeat the three commands from Turn on. `reg query` reports the value is missing.
- **Restore.** If a value existed before the run, put it back exactly as recorded.

## Gotchas

- This changes the maintainer's real login items. Always restore the recorded value.
- `up 2` from the bottom lands on `Start at Login` only while the fixed entries keep their order.
