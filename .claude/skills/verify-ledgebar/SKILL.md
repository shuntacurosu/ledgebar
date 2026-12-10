---
name: verify-ledgebar
description: Drive the real Ledgebar app on the Windows taskbar the way a user does (hover, click, slide between menus, menu actions) with deterministic fixture plugins, and capture evidence. Use after changing src/, before a release, or when a bug report concerns what the bar or its menus do.
---

# Verify Ledgebar

Ledgebar draws plugin output as text on the Windows 10/11 taskbar and opens native Win32 menus. There is no
browser or accessibility tree; the harness drives it with the real mouse and keyboard and observes windows
(`WindowFromPoint`, `EnumWindows`) and pixels (ffmpeg `gdigrab`). Every command below prints one JSON line.

`D = python .claude/skills/verify-ledgebar/drive.py` (run from the repository root, in PowerShell or Git Bash).

## Launch

1. `cargo build --release --locked` (a running `target\release\ledgebar.exe` locks the file; stop it first).
2. `$D launch` — refuses if any Ledgebar is already running (single-instance mutex `Local\ledgebar`; it may be
   the maintainer's own copy, so ask before stopping it). Copies `fixtures/` into `target/verify/plugins`, starts
   the exe with `LEDGEBAR_PLUGINS` pointing there, and waits until the three fixture items are on the bar.
   Ready means the items are drawn, not just that the process exists.

## Doctor

`$D doctor` — read-only. Healthy when exactly one Ledgebar runs, it is the pid and exe this run started, and
3 items are visible. Run it first whenever anything looks off.

## Drive

Items are numbered 0, 1, 2 from the left: `ALPHA`, `BETA 22`, `GAMMA one` / `GAMMA two` (cycles every 5 s).

- `$D items` / `$D hit` — item positions; hit-test every 5 px of the bar on three rows (no mouse movement).
- `$D hover <i>`, `$D click <i>` (opens that item's menu), `$D slide <i>` (moves along the bar with a menu open).
- `$D menus` — visible native menus (`#32768`) and their screen rectangles.
- `$D menu-key down|up|enter|esc [count]` — keyboard inside an open menu.
- `$D shot <name>`, `$D collect <file>` — evidence (below).

Mouse-moving commands take over the cursor for a moment; run the non-moving checks (`doctor`, `items`, `hit`) first.

## Evidence

Saved under `target/verify/evidence/<run-id>/` (printed by `launch`; `target/` is never committed).

- Capture the action and the result: e.g. `menus` output after `click`, then `shot`.
- Verify side effects, not just pixels: `collect marker.txt` after the `Write marker` action proves a `bash=`
  action ran.
- Screenshots include whatever desktop is behind the menus. Keep them local; public images come only from
  `scripts/record-demo.py`.

## Cleanup

`$D cleanup` — stops only the pid this run started, restores the cursor, deletes `target/verify/plugins`, and
keeps the evidence. Run it after every run, including failed ones. Never kill Ledgebar by name.

## Features

The map in `features/` is the verification source: read `features/README.md`, then the feature file you need.
