# Menus

Clicking an item opens its native menu, with the menu's bottom edge on the taskbar's top edge and its left edge at the item. While a menu is open, moving the mouse to another item switches to that item's menu without a click, as on the macOS menu bar. Clicking the open item again, clicking elsewhere, or pressing Esc closes it.

## Sub-features

- `menu-open` click opens the menu, bottom-aligned to the taskbar.
- `menu-slide` moving to another item switches menus.
- `menu-close` Esc, or a click on the open item, closes it.
- `menu-live` the bar keeps updating while a menu is open.

## How to get to it (user POV)

- Left- or right-click any item on the bar.

## Driving it with drive.py

Preconditions:

- Baseline, no menu open.

- **Open.** Run `$D click 2`. `menus` has one entry whose `bottom` equals the taskbar top, which is the `y` of `items` minus half the taskbar height. Then run `$D shot open`.
- **Slide.** Run `$D slide 1`. `menus` has one entry whose `left` moved to near item 1's `x0`. Then run `$D shot slide`.
- **Close.** Run `$D menu-key esc`. `menus` is empty.
- **Live while open.** Run `$D click 1`, wait 6 s, then `$D shot live`. Item 2 reads the other `GAMMA` line from the one before. Close with `$D menu-key esc`.

## Gotchas

- `click` presses the mouse button on the bar. If the bar moved since the last `items` call, the click lands on the wrong item. Re-run `items` after changing plugins.
- Win11 menus don't show in PowerShell's `CopyFromScreen`. `shot` uses ffmpeg, which captures them.
