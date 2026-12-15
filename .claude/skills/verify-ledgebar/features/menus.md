# Menus

Clicking an item opens its menu (a native Win32 menu whose items Ledgebar draws itself, so emoji keep their color and `color=` applies), with the menu's bottom edge on the taskbar's top edge and its left edge at the item. While a menu is open, moving the mouse to another item switches to that item's menu without a click, as on the macOS menu bar. Clicking the open item again, clicking elsewhere, or pressing Esc closes it.

## Sub-features

- `menu-open` click opens the menu, bottom-aligned to the taskbar.
- `menu-slide` moving to another item switches menus.
- `menu-close` Esc, or a click on the open item, closes it.
- `menu-live` the bar keeps updating while a menu is open.
- `menu-look` items match the native Windows 11 dark menu: 22 px rows at 100 %, rounded hover, gray disabled text, separators, a check mark for Start at Login, a chevron on submenus. Light mode uses its own palette.
- `menu-color` `color=` colors a menu item's text, and emoji render in color. Names are the 148 CSS colors (`teal`, `indianred`), except the basic ones (`red`, `green`, ...) which keep macOS-like values.
- `menu-dropdown` a top-level line after `---` with `dropdown=false` stays out of the menu, as in xbar. Header lines never appear in the menu (xbar shows only the lines after `---`).
- `menu-ansi` ANSI escapes color and style text on the bar and in menus: 16 colors from Windows Terminal's default scheme, 256 and 24-bit colors, for text and background, bold, italic, underline, strikethrough. `ansi=false` keeps the escapes as text.
- `menu-font` `font=` and `size=` work on menu items with the bar's rules (size relative to 14 pt, 0.5 to 1.5 times; Mac-only monospace fonts become Consolas). A taller line makes its row taller.

## How to get to it (user POV)

- Left- or right-click any item on the bar.

## Driving it with drive.py

Preconditions:

- Baseline, no menu open.

- **Open.** Run `$D click 2`. `menus` has one entry whose `bottom` equals the taskbar top, which is the `y` of `items` minus half the taskbar height. Then run `$D shot open`.
- **Slide.** Run `$D slide 1`. `menus` has one entry whose `left` moved to near item 1's `x0`. Then run `$D shot slide`.
- **Close.** Run `$D menu-key esc`. `menus` is empty.
- **Look.** Run `$D click 1`, move the mouse over `Red item`, and `$D shot menu-look`. `Emoji ⚡ item` has a color emoji, `Red item` is red with a rounded hover behind it, `Disabled item` and `Updated ...` are gray, `Submenu` has one chevron. Close with `$D menu-key esc`.
- **CSS colors and dropdown=false.** In the same shot, `Teal item` is teal and `Hidden item` is absent.
- **ANSI.** In the same shot, `ANSI red bold green under orange` shows red, bold green, underlined and orange words, and `Backgrounds red green` has a red and a dark green box behind those words. On the bar, `GAMMA two` has `GAMMA` in cyan and `two` on blue (`$D shot` after the header cycles).
- **Font and size.** In the same shot, `Mono big item` (`font=Menlo size=18`) is in Consolas and larger, and `Small item` (`size=9`) is smaller. Neither overlaps its neighbors.
- **Light mode.** Launch with `LEDGEBAR_THEME=light` set. On a dark taskbar the bar text is dark too, so `items` finds nothing; click the bar by coordinates from a dark-mode `items` run instead. The menu has a light background and dark text.
- **Live while open.** Run `$D click 1`, wait 6 s, then `$D shot live`. Item 2 reads the other `GAMMA` line from the one before. Close with `$D menu-key esc`.

## Gotchas

- `click` presses the mouse button on the bar. If the bar moved since the last `items` call, the click lands on the wrong item. Re-run `items` after changing plugins.
- The menu's 1 px outer border stays the light classic color: win32k draws it for owner-drawn menus, and neither a subclass nor `DWMWA_BORDER_COLOR` changes it.
- `LEDGEBAR_THEME=dark|light` overrides the system theme for testing.
- Win11 menus don't show in PowerShell's `CopyFromScreen`. `shot` uses ffmpeg, which captures them.
