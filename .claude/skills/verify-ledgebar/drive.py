"""Drive a Ledgebar instance started for verification, the way a user does.

    python .claude/skills/verify-ledgebar/drive.py launch
    python .claude/skills/verify-ledgebar/drive.py doctor
    python .claude/skills/verify-ledgebar/drive.py items
    python .claude/skills/verify-ledgebar/drive.py hit
    python .claude/skills/verify-ledgebar/drive.py hover <i>
    python .claude/skills/verify-ledgebar/drive.py click <i>
    python .claude/skills/verify-ledgebar/drive.py slide <i>
    python .claude/skills/verify-ledgebar/drive.py menus
    python .claude/skills/verify-ledgebar/drive.py menu-key <down|up|enter|esc> [count]
    python .claude/skills/verify-ledgebar/drive.py shot <name>
    python .claude/skills/verify-ledgebar/drive.py collect <file in the plugin folder>
    python .claude/skills/verify-ledgebar/drive.py cleanup

Items are numbered from 0, left to right. Every command prints one JSON object.
"""

import ctypes
import json
import os
import shutil
import subprocess
import sys
import time
from ctypes import wintypes as w
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
EXE = ROOT / "target" / "release" / "ledgebar.exe"
FIXTURES = Path(__file__).resolve().parent / "fixtures"
WORK = ROOT / "target" / "verify"
PLUGINS = WORK / "plugins"
RUN = WORK / "run.json"
EVIDENCE_ROOT = WORK / "evidence"
EXPECTED_ITEMS = 3
TEXT_LUMA = 140
MAX_GAP_IN_ITEM_PX = 14
MENU_ROOM_PX = 320
MENU_OVERHANG_PX = 160
VK = {"down": 0x28, "up": 0x26, "enter": 0x0D, "esc": 0x1B}

ctypes.windll.shcore.SetProcessDpiAwareness(2)
u = ctypes.windll.user32
u.WindowFromPoint.restype = w.HWND
u.WindowFromPoint.argtypes = [w.POINT]
u.GetAncestor.restype = w.HWND
u.FindWindowW.restype = w.HWND
u.FindWindowExW.restype = w.HWND


def out(**kv):
    print(json.dumps(kv, ensure_ascii=False))


def fail(msg, **kv):
    out(ok=False, error=msg, **kv)
    sys.exit(1)


def rect(h):
    r = w.RECT()
    u.GetWindowRect(h, ctypes.byref(r))
    return r


def class_at(x, y):
    buf = ctypes.create_unicode_buffer(64)
    u.GetClassNameW(u.GetAncestor(u.WindowFromPoint(w.POINT(x, y)), 2), buf, 64)
    return buf.value


def taskbar():
    tb = u.FindWindowW("Shell_TrayWnd", None)
    return rect(tb), rect(u.FindWindowExW(tb, None, "TrayNotifyWnd", None)).left


def ledgebar_processes():
    rows = subprocess.run(["powershell", "-NoProfile", "-Command",
                           "Get-Process ledgebar -ErrorAction SilentlyContinue | ForEach-Object { \"$($_.Id)|$($_.Path)\" }"],
                          capture_output=True, text=True).stdout.split()
    return [(int(r.split("|", 1)[0]), r.split("|", 1)[1]) for r in rows if "|" in r]


def load_run():
    if not RUN.exists():
        fail("no verification run; start one with `launch`")
    return json.loads(RUN.read_text(encoding="utf-8"))


def bar_extent():
    tb, _ = taskbar()
    mid = (tb.top + tb.bottom) // 2
    xs = [x for x in range(tb.left, tb.right) if class_at(x, mid) == "LedgebarWindow"]
    return (xs[0], xs[-1], tb) if xs else None


def items():
    ext = bar_extent()
    if not ext:
        return []
    left, right, tb = ext
    width, height = right - left + 1, tb.bottom - tb.top
    raw = subprocess.run(["ffmpeg", "-v", "error", "-f", "gdigrab", "-offset_x", str(left), "-offset_y", str(tb.top),
                          "-video_size", f"{width}x{height}", "-i", "desktop", "-frames:v", "1",
                          "-f", "rawvideo", "-pix_fmt", "gray", "-"], capture_output=True, check=True).stdout
    lit = [max(raw[y * width + x] for y in range(10, height - 10)) > TEXT_LUMA for x in range(width)]
    runs, start, last = [], None, 0
    for x, on in enumerate(lit):
        if on:
            start = x if start is None else start
            last = x
        elif start is not None and x - last > MAX_GAP_IN_ITEM_PX:
            runs.append((start, last))
            start = None
    if start is not None:
        runs.append((start, last))
    mid = (tb.top + tb.bottom) // 2
    return [{"x": left + (a + b) // 2, "y": mid, "x0": left + a, "x1": left + b} for a, b in runs]


def item(i):
    found = items()
    if not 0 <= i < len(found):
        fail(f"item {i} not found", items=found)
    return found[i]


def visible_menus():
    found = []

    @ctypes.WINFUNCTYPE(ctypes.c_bool, w.HWND, w.LPARAM)
    def cb(h, _):
        buf = ctypes.create_unicode_buffer(64)
        u.GetClassNameW(h, buf, 64)
        if buf.value == "#32768" and u.IsWindowVisible(h):
            r = rect(h)
            found.append({"left": r.left, "top": r.top, "right": r.right, "bottom": r.bottom})
        return True

    u.EnumWindows(cb, 0)
    return found


def glide(x, y, seconds=0.3):
    p = w.POINT()
    u.GetCursorPos(ctypes.byref(p))
    steps = max(int(seconds / 0.012), 1)
    for k in range(1, steps + 1):
        t = k / steps
        u.SetCursorPos(int(p.x + (x - p.x) * t), int(p.y + (y - p.y) * t))
        time.sleep(0.012)


def tap(vk):
    u.keybd_event(vk, 0, 0, 0)
    time.sleep(0.03)
    u.keybd_event(vk, 0, 2, 0)
    time.sleep(0.12)


def cmd_launch():
    if not EXE.exists():
        fail(f"{EXE} is missing; run `cargo build --release` first")
    others = ledgebar_processes()
    if others:
        fail("another Ledgebar is running; it owns the single-instance mutex. Ask before stopping it.", running=others)
    shutil.rmtree(PLUGINS, ignore_errors=True)
    PLUGINS.mkdir(parents=True)
    for f in FIXTURES.iterdir():
        shutil.copy(f, PLUGINS / f.name)
    run_id = time.strftime("%Y%m%d-%H%M%S")
    evidence = EVIDENCE_ROOT / run_id
    evidence.mkdir(parents=True)
    p = w.POINT()
    u.GetCursorPos(ctypes.byref(p))
    proc = subprocess.Popen([str(EXE)], env={**os.environ, "LEDGEBAR_PLUGINS": str(PLUGINS)})
    RUN.write_text(json.dumps({"pid": proc.pid, "exe": str(EXE), "evidence": str(evidence),
                               "cursor": [p.x, p.y]}), encoding="utf-8")
    deadline = time.time() + 20
    while time.time() < deadline:
        if len(items()) >= EXPECTED_ITEMS:
            out(ok=True, pid=proc.pid, plugins=str(PLUGINS), evidence=str(evidence), items=items())
            return
        time.sleep(0.5)
    fail("Ledgebar did not show the fixture items within 20 s", pid=proc.pid, items=items())


def cmd_doctor():
    run = load_run()
    procs = ledgebar_processes()
    ours = [p for p in procs if p[0] == run["pid"] and Path(p[1]) == Path(run["exe"])]
    found = items()
    healthy = bool(ours) and len(procs) == 1 and len(found) == EXPECTED_ITEMS
    out(ok=healthy, pid_alive=bool(ours), ledgebar_processes=procs, items=len(found), expected=EXPECTED_ITEMS,
        evidence=run["evidence"])
    sys.exit(0 if healthy else 1)


def cmd_hit():
    ext = bar_extent()
    if not ext:
        fail("no LedgebarWindow on the taskbar")
    left, right, tb = ext
    rows = [tb.top + 1, (tb.top + tb.bottom) // 2, tb.bottom - 2]
    misses = [(x, y) for x in range(left, right + 1, 5) for y in rows if class_at(x, y) != "LedgebarWindow"]
    out(ok=not misses, left=left, right=right, rows=rows, misses=misses[:10])


def cmd_shot(name):
    run = load_run()
    tb, tray_left = taskbar()
    x0 = max(tray_left - 700, 0)
    x1 = min(tray_left + MENU_OVERHANG_PX, tb.right)
    path = Path(run["evidence"]) / f"{name}.png"
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "gdigrab", "-offset_x", str(x0),
                    "-offset_y", str(tb.top - MENU_ROOM_PX), "-video_size", f"{x1 - x0}x{tb.bottom - tb.top + MENU_ROOM_PX}",
                    "-i", "desktop", "-frames:v", "1", str(path)], check=True)
    out(ok=True, path=str(path))


def cmd_cleanup():
    if not RUN.exists():
        out(ok=True, note="nothing to clean")
        return
    run = json.loads(RUN.read_text(encoding="utf-8"))
    for pid, path in ledgebar_processes():
        if pid == run["pid"] and Path(path) == Path(run["exe"]):
            subprocess.run(["taskkill", "/PID", str(pid), "/F"], capture_output=True)
    u.SetCursorPos(*run["cursor"])
    shutil.rmtree(PLUGINS, ignore_errors=True)
    RUN.unlink()
    out(ok=True, evidence_kept=run["evidence"])


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    c, args = sys.argv[1], sys.argv[2:]
    if c == "launch":
        cmd_launch()
    elif c == "doctor":
        cmd_doctor()
    elif c == "items":
        out(ok=True, items=items())
    elif c == "hit":
        cmd_hit()
    elif c == "hover":
        it = item(int(args[0]))
        glide(it["x"], it["y"])
        time.sleep(0.2)
        out(ok=True, hovered=it)
    elif c == "click":
        it = item(int(args[0]))
        glide(it["x"], it["y"])
        u.mouse_event(0x0002, 0, 0, 0, 0)
        time.sleep(0.05)
        u.mouse_event(0x0004, 0, 0, 0, 0)
        time.sleep(0.6)
        out(ok=True, clicked=it, menus=visible_menus())
    elif c == "slide":
        it = item(int(args[0]))
        glide(it["x"], it["y"], 0.4)
        time.sleep(0.6)
        out(ok=True, slid_to=it, menus=visible_menus())
    elif c == "menus":
        out(ok=True, menus=visible_menus())
    elif c == "menu-key":
        for _ in range(int(args[1]) if len(args) > 1 else 1):
            tap(VK[args[0]])
        time.sleep(0.4)
        out(ok=True, menus=visible_menus())
    elif c == "shot":
        cmd_shot(args[0])
    elif c == "collect":
        run = load_run()
        src = PLUGINS / args[0]
        if not src.exists():
            fail(f"{src} does not exist", plugin_folder=sorted(p.name for p in PLUGINS.iterdir()))
        dst = Path(run["evidence"]) / args[0]
        shutil.copy(src, dst)
        out(ok=True, path=str(dst), content=dst.read_text(encoding="utf-8", errors="replace").strip())
    elif c == "cleanup":
        cmd_cleanup()
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
