# Plugin folder

Ledgebar watches its plugin folder. A new plugin file appears on the bar within a few seconds, and a removed one disappears. Files starting with `_` or `.` are ignored, so helper scripts can sit beside plugins.

## Sub-features

- `folder-add` a new plugin file shows up without a restart.
- `folder-remove` deleting a plugin removes its item.
- `folder-ignore` `_` and `.` files never become items.
- `folder-error` a failing plugin shows `⚠ <name>`, with the error in its menu.

## How to get to it (user POV)

- Choose `Open Plugin Folder` in any menu and add or delete files there.

## Driving it with drive.py

Preconditions:

- Baseline. The run's plugin folder is `target\verify\plugins`.

- **Add.** Create `target\verify\plugins\4-delta.30s.py` with `print("DELTA")`. Within 5 s, `$D items` has 4 entries, and `$D shot added` shows `DELTA` at the right end.
- **Error.** Create `target\verify\plugins\5-broken.30s.py` with `raise SystemExit(3)`. Within 5 s, `$D shot error` shows `⚠ 5-broken`. Then `$D click 4` and `$D shot error-menu`. The menu starts with `Error: 5-broken.30s.py`. Close with `$D menu-key esc`.
- **Remove.** Delete both files. Within 5 s, `$D items` has 3 entries again.
- **Ignore.** `_mark.py` is in the folder from launch, and the baseline still has exactly 3 items.

## Gotchas

- `doctor` expects exactly 3 items. It reports unhealthy while extra plugins are present, and that is expected here.
- The folder is rescanned every 3 s. Wait at least 5 s before asserting.
