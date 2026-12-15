# Bar text

Each plugin's first output line appears as text on the taskbar, just left of the notification area. Items keep their order by file name. An item with several header lines cycles through them every 5 seconds. The whole bar receives the mouse, including the transparent gaps between items.

## Sub-features

- `bar-order` items appear left to right in file-name order.
- `bar-cycle` multi-line headers cycle every 5 s without moving neighbors.
- `bar-hit` every pixel of the bar receives the mouse.
- `bar-hidden` a plugin that exits cleanly and prints nothing has no item, as on xbar. The fixture `4-quiet` does this, so `items` and `doctor` still count three. A plugin that fails or times out with no output shows `⚠ name` instead.
- `bar-theme` switching Windows between dark and light redraws the text in the new theme's color, re-themes the menus, and re-runs every plugin so `XBARDarkMode` is the new one. Copy `examples/more-plugins/dark-mode.ps1` into the plugin folder to switch from a menu, and switch back afterwards: it changes the maintainer's own theme.
- `bar-font` `font=` and `size=` change the item's text. `size` is macOS points, relative to the 14 pt macOS menu bar, kept between 0.5 and 1.5 times the default. A font that isn't installed (Menlo, Monaco, SF Mono) falls back to Consolas if its name looks monospace, else to Segoe UI.

## How to get to it (user POV)

- Start Ledgebar and look left of the clock and tray icons.

## Driving it with drive.py

Preconditions:

- Baseline.

- **Order.** Run `$D items`. Three items. Then `$D shot bar`. The image shows `ALPHA`, `BETA 22`, `GAMMA ...` from left to right.
- **Cycling.** Run `$D items` and `$D shot cycle-a`, wait 6 s, then run both again as `cycle-b`. The third item reads `GAMMA one` in one shot and `GAMMA two` in the other, and the `x0` values of items 0 and 1 are identical in both `items` outputs.
- **Font and size.** In `$D shot bar`, `BETA 22` (`font=Menlo size=18`) is in Consolas and larger than `ALPHA`.
- **Hit-testing.** Run `$D hit`. `ok: true` with an empty `misses` list.

## Gotchas

- Item detection reads pixels far from the taskbar's own color, so it works on dark and light taskbars. A wallpaper showing through can still merge or split items. Check `items` against `shot` before trusting the indices.
- `hit` checks the bar's extent as detected at that moment. A plugin that just changed width can move the edges.
