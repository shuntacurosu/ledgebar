# Images

`image=` and `templateImage=` carry a base64 PNG, JPEG or GIF. On the taskbar the image sits left of the text, and in a menu it sits in the icon column. A template image is drawn in the text color (white in dark mode), as macOS draws template images. Sizes follow the file's DPI like on macOS (a 144-DPI 32 px image shows at 16 px at 100 % scale), capped at 16 px at 100 %.

## Sub-features

- `image-bar` ALPHA's header shows an orange circle before `ALPHA`.
- `image-menu` BETA's `Picture item` has the orange circle.
- `image-template` BETA's `Template item` has a triangle in the menu's text color, though the file is black.
- `image-invalid` data that isn't a decodable image is dropped and the text still shows (unit test `image::tests`).

## How to get to it (user POV)

- A plugin prints `Text | image=<base64>` or `templateImage=<base64>`.

## Driving it with drive.py

Preconditions:

- Baseline.

- **Bar.** `$D shot bar-image` shows an orange circle left of `ALPHA`, vertically centered.
- **Menu.** Run `$D click 1` and `$D shot beta-menu-images`. `Picture item` has the orange circle, and `Template item` has a white triangle in dark mode or a dark one in light mode. Close with `$D menu-key esc`.

## Gotchas

- `items` finds items by the pixels that stand out from the taskbar, so ALPHA's span starts at the circle, not the text.
- The fixtures keep the base64 inline in the `.py` files. Writing it through a Windows text file adds `\r`, which breaks the Python string.
