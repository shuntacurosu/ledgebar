# Displays

Ledgebar puts a bar on every taskbar: left of the notification area on the primary one, left of the clock on the others (found with UI Automation on a worker thread). Each bar measures items at its own monitor's DPI and hides on its own when a full-screen app covers that monitor. With taskbar auto-hide on, a bar hides and slides back with its taskbar.

## Sub-features

- `display-all` one bar per taskbar, same items on each.
- `display-clock` on a secondary taskbar the items end left of the clock (or 12 px from the right edge without one).
- `display-menu` menus open and slide on any bar.
- `display-autohide` a bar hides with an auto-hidden taskbar, follows it back, and keeps it shown while the mouse is on the bar.
- `display-foreground` closing a menu hands the foreground back, so an auto-hidden taskbar can hide again.

## How to get to it (user POV)

- Turn on "Show my taskbar on all displays", or "Automatically hide the taskbar", in Settings → Personalization → Taskbar.

## Driving it with drive.py

Preconditions:

- Baseline. More than one monitor for `display-*` except `display-autohide`.

- **All taskbars.** Run `$D bars`. `ok: true`, with a `bar` span on every taskbar. `$D shot second 1` shows `ALPHA`, `BETA 22`, `GAMMA ...` left of the clock.
- **Menu on another display.** Click an item on a secondary bar by coordinates (`bar` span from `bars` plus the item's offset from `items`). `menus` shows a menu above that taskbar. Moving the mouse along that bar switches menus.
- **Auto-hide.** Run `$D autohide`. It turns auto-hide on, checks that the primary bar is hidden, revealed at the bottom edge, held while the mouse is on it, and hidden again, then restores the user's setting. `ok: true` and `restored_state` equals the original.

## Gotchas

- `autohide` changes the user's taskbar setting for about 10 s. It restores it in a `finally`, but say so before running it.
- An auto-hidden taskbar stays up while the foreground window is the taskbar or a window it owns. `autohide` moves the foreground to the desktop first.
- UI Automation calls into Explorer can block for seconds. Made from the UI thread, they turned the bar into a "Not responding" ghost. Keep them in `bar::TrayFinder`'s thread.
- Mixed DPI across monitors hasn't been checked on a real setup (all monitors here are 100 %).
