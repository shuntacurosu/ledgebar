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
    python .claude/skills/verify-ledgebar/drive.py shot <name> [taskbar index]
    python .claude/skills/verify-ledgebar/drive.py bars
    python .claude/skills/verify-ledgebar/drive.py alt <down|up>   # hold or release Alt (the Mac's Option)
    python .claude/skills/verify-ledgebar/drive.py settings                  # fields of the open settings window
    python .claude/skills/verify-ledgebar/drive.py settings-set <i> <value>  # fill field i (text, true/false, option)
    python .claude/skills/verify-ledgebar/drive.py settings-save
    python .claude/skills/verify-ledgebar/drive.py browser                   # status, list size, details of the plugin browser
    python .claude/skills/verify-ledgebar/drive.py browser-search <text>
    python .claude/skills/verify-ledgebar/drive.py browser-select <row>
    python .claude/skills/verify-ledgebar/drive.py browser-install           # clicks Install and answers Yes to its questions
    python .claude/skills/verify-ledgebar/drive.py autohide   # turns taskbar auto-hide on, then restores it
    python .claude/skills/verify-ledgebar/drive.py collect <file in the plugin folder>
    python .claude/skills/verify-ledgebar/drive.py cleanup

Items are numbered from 0, left to right. Every command prints one JSON object.
"""

import ctypes
import json
import os
import shutil
import statistics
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
# How far a pixel must be from the taskbar color to count as text: a dark taskbar is near 30, a light one near 240.
TEXT_CONTRAST = 100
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
u.GetDlgItem.restype = w.HWND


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


def all_taskbars():
    """The primary taskbar first, then the secondary ones."""
    found, prev = [u.FindWindowW("Shell_TrayWnd", None)], None
    while h := u.FindWindowExW(None, prev, "Shell_SecondaryTrayWnd", None):
        found.append(h)
        prev = h
    return found


def ledgebar_span(tb):
    mid = (tb.top + tb.bottom) // 2
    xs = [x for x in range(tb.left, tb.right) if class_at(x, mid) == "LedgebarWindow"]
    return (xs[0], xs[-1]) if xs else None


class APPBARDATA(ctypes.Structure):
    _fields_ = [("cbSize", w.DWORD), ("hWnd", w.HWND), ("uCallbackMessage", w.UINT), ("uEdge", w.UINT),
                ("rc", w.RECT), ("lParam", w.LPARAM)]


def appbar(msg, value=0):
    d = APPBARDATA(cbSize=ctypes.sizeof(APPBARDATA), hWnd=u.FindWindowW("Shell_TrayWnd", None), lParam=value)
    return ctypes.windll.shell32.SHAppBarMessage(msg, ctypes.byref(d))


def ledgebar_windows():
    found = []
    proc = ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)

    def each(h, _):
        buf = ctypes.create_unicode_buffer(64)
        u.GetClassNameW(h, buf, 64)
        if buf.value == "LedgebarWindow":
            r = rect(h)
            found.append({"visible": bool(u.IsWindowVisible(h)), "rect": [r.left, r.top, r.right, r.bottom]})
        return True

    u.EnumWindows(proc(each), 0)
    return found


def cmd_autohide():
    """ABM_GETSTATE / ABM_SETSTATE; bit 1 is auto-hide. The user's setting is restored even on failure."""
    tb = rect(u.FindWindowW("Shell_TrayWnd", None))
    span = ledgebar_span(tb)
    if not span:
        fail("no LedgebarWindow on the primary taskbar")
    away, edge, on_bar = (tb.left + tb.right) // 2, (tb.left + tb.right) // 2, (span[0] + span[1]) // 2
    mid_y = (tb.top + tb.bottom) // 2
    primary = lambda: next(b for b in ledgebar_windows() if tb.left <= b["rect"][0] < tb.right)
    original = appbar(4)
    steps = []
    try:
        u.SetCursorPos(away, tb.top - 600)
        tap(0x12)
        u.SetForegroundWindow(u.FindWindowW("Progman", None))
        appbar(10, original | 1)
        for name, pos, wait in [("hidden", (away, tb.top - 600), 2.5), ("revealed", (edge, tb.bottom - 1), 1.5),
                                ("held on the bar", (on_bar, mid_y), 3.0), ("hidden again", (away, tb.top - 600), 2.5)]:
            u.SetCursorPos(*pos)
            time.sleep(wait)
            t = rect(u.FindWindowW("Shell_TrayWnd", None))
            steps.append({"step": name, "taskbar_top": t.top, "bar": primary()})
    finally:
        appbar(10, original)
        time.sleep(1.5)
    expect = {"hidden": False, "revealed": True, "held on the bar": True, "hidden again": False}
    ok = all(s["bar"]["visible"] == expect[s["step"]] for s in steps) and appbar(4) == original
    out(ok=ok, restored_state=appbar(4), steps=steps)


WM_SETTEXT, WM_GETTEXT, WM_COMMAND, BM_GETCHECK, BM_SETCHECK, CB_SELECTSTRING, CB_GETCURSEL = 0x0C, 0x0D, 0x111, 0xF0, 0xF1, 0x14D, 0x147
u.SendMessageW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM]
u.SendMessageW.restype = w.LPARAM


def settings_window():
    h = u.FindWindowW("LedgebarSettings", None)
    if not h:
        fail("no settings window is open")
    return h


def settings_fields(h):
    """Value controls in tab order: Edit, checkbox Button, ComboBox (labels and Save/Cancel left out)."""
    found = []
    proc = ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)

    def each(c, _):
        cls = ctypes.create_unicode_buffer(32)
        u.GetClassNameW(c, cls, 32)
        if u.GetDlgCtrlID(c) >= 100:
            text = ctypes.create_unicode_buffer(256)
            u.SendMessageW(c, WM_GETTEXT, 256, ctypes.cast(text, ctypes.c_void_p).value)
            value = {"Edit": text.value, "Button": u.SendMessageW(c, BM_GETCHECK, 0, 0) == 1,
                     "ComboBox": text.value}.get(cls.value)
            found.append({"hwnd": c, "class": cls.value, "value": value})
        return True

    u.EnumChildWindows(h, proc(each), 0)
    return found


LB_GETCOUNT, LB_SETCURSEL, LB_GETTEXT, LB_GETTEXTLEN = 0x18B, 0x186, 0x189, 0x18A
BROWSER_IDS = {"search": 10, "list": 11, "view": 12, "install": 13}


def browser_window():
    h = u.FindWindowW("LedgebarBrowser", None)
    if not h:
        fail("no plugin browser is open")
    return h


def window_text(h):
    # GetWindowTextW doesn't read another process's controls; WM_GETTEXT does
    n = u.SendMessageW(h, 0x000E, 0, 0)  # WM_GETTEXTLENGTH
    buf = ctypes.create_unicode_buffer(n + 1)
    u.SendMessageW(h, WM_GETTEXT, n + 1, ctypes.addressof(buf))
    return buf.value


def browser_state(h):
    statics, details = [], ""
    proc = ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)

    def each(c, _):
        nonlocal details
        cls = ctypes.create_unicode_buffer(32)
        u.GetClassNameW(c, cls, 32)
        if cls.value == "Static":
            statics.append(window_text(c))
        elif cls.value == "Edit" and u.GetDlgCtrlID(c) == 0:
            details = window_text(c)
        return True

    u.EnumChildWindows(h, proc(each), 0)
    lst = u.GetDlgItem(h, BROWSER_IDS["list"])
    install = u.GetDlgItem(h, BROWSER_IDS["install"])
    return {"status": statics[0] if statics else "", "rows": u.SendMessageW(lst, LB_GETCOUNT, 0, 0),
            "install_enabled": bool(u.IsWindowEnabled(install)), "details": details}


def answer_yes_to_message_boxes(owner_pid, seconds=3.0):
    """Presses Yes (IDYES = 6) on Ledgebar's message boxes (#32770) until none shows for a moment."""
    answered, deadline = 0, time.time() + seconds
    while time.time() < deadline:
        box = u.FindWindowW("#32770", "Ledgebar")
        if box:
            u.SendMessageW(box, WM_COMMAND, 6, 0)
            answered += 1
            deadline = time.time() + 1.0
        time.sleep(0.2)
    return answered


def cmd_bars():
    rows = []
    for h in all_taskbars():
        tb = rect(h)
        span = ledgebar_span(tb)
        rows.append({"taskbar": [tb.left, tb.top, tb.right, tb.bottom],
                     "bar": list(span) if span else None})
    out(ok=all(r["bar"] for r in rows), bars=rows)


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
    background = statistics.median(raw)
    lit = [max(abs(raw[y * width + x] - background) for y in range(10, height - 10)) > TEXT_CONTRAST for x in range(width)]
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
    # A bar still filling in can also show 3 runs of bright pixels (ALPHA's circle and text split
    # before BETA arrives), so wait until the same 3 items hold still for 3 polls.
    deadline, seen = time.time() + 20, []
    while time.time() < deadline:
        now = items()
        seen = (seen + [[i["x0"] for i in now]])[-3:]
        if len(now) == EXPECTED_ITEMS and len(seen) == 3 and seen[0] == seen[1] == seen[2]:
            out(ok=True, pid=proc.pid, plugins=str(PLUGINS), evidence=str(evidence), items=now)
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


def cmd_shot(name, taskbar_index=0):
    run = load_run()
    tb, tray_left = taskbar()
    if taskbar_index:
        tb = rect(all_taskbars()[taskbar_index])
        tray_left = tb.right - MENU_OVERHANG_PX
    x0 = max(tray_left - 700, tb.left)
    x1 = min(tray_left + MENU_OVERHANG_PX, tb.right)
    path = Path(run["evidence"]) / f"{name}.png"
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "gdigrab", "-offset_x", str(x0),
                    "-offset_y", str(tb.top - MENU_ROOM_PX), "-video_size", f"{x1 - x0}x{tb.bottom - tb.top + MENU_ROOM_PX}",
                    "-i", "desktop", "-frames:v", "1", str(path)], check=True)
    out(ok=True, path=str(path))


def cmd_cleanup():
    u.keybd_event(0x12, 0, 2, 0)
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
    sys.stdout.reconfigure(encoding="utf-8")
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
        cmd_shot(args[0], int(args[1]) if len(args) > 1 else 0)
    elif c == "bars":
        cmd_bars()
    elif c == "settings":
        h = settings_window()
        title = ctypes.create_unicode_buffer(256)
        u.GetWindowTextW(h, title, 256)
        out(ok=True, title=title.value, fields=[{k: v for k, v in f.items() if k != "hwnd"} for f in settings_fields(h)])
    elif c == "settings-set":
        f = settings_fields(settings_window())[int(args[0])]
        value = args[1]
        buf = ctypes.create_unicode_buffer(value)  # kept alive across the call; a temporary pointer was freed early
        if f["class"] == "Edit":
            u.SendMessageW(f["hwnd"], WM_SETTEXT, 0, ctypes.addressof(buf))
        elif f["class"] == "Button":
            u.SendMessageW(f["hwnd"], BM_SETCHECK, 1 if value == "true" else 0, 0)
        else:
            u.SendMessageW(f["hwnd"], CB_SELECTSTRING, -1 & 0xFFFFFFFF, ctypes.addressof(buf))
        out(ok=True, field=int(args[0]), set=value)
    elif c == "settings-save":
        u.SendMessageW(settings_window(), WM_COMMAND, 1, 0)
        time.sleep(0.4)
        out(ok=True, still_open=bool(u.FindWindowW("LedgebarSettings", None)))
    elif c == "browser":
        out(ok=True, **browser_state(browser_window()))
    elif c == "browser-search":
        h = browser_window()
        buf = ctypes.create_unicode_buffer(args[0])
        u.SendMessageW(u.GetDlgItem(h, BROWSER_IDS["search"]), WM_SETTEXT, 0, ctypes.addressof(buf))
        time.sleep(0.3)
        out(ok=True, **browser_state(h))
    elif c == "browser-select":
        h = browser_window()
        lst = u.GetDlgItem(h, BROWSER_IDS["list"])
        u.SendMessageW(lst, LB_SETCURSEL, int(args[0]), 0)
        u.SendMessageW(h, WM_COMMAND, (1 << 16) | BROWSER_IDS["list"], lst)
        deadline = time.time() + 15
        while time.time() < deadline and "Loading" in browser_state(h)["details"]:
            time.sleep(0.3)
        out(ok=True, **browser_state(h))
    elif c == "browser-install":
        h = browser_window()
        u.PostMessageW(h, WM_COMMAND, BROWSER_IDS["install"], 0)
        answered = answer_yes_to_message_boxes(None)
        out(ok=True, answered=answered, **browser_state(h))
    elif c == "alt":
        u.keybd_event(0x12, 0, 0 if args[0] == "down" else 2, 0)
        time.sleep(0.4)
        out(ok=True, alt=args[0], menus=visible_menus())
    elif c == "autohide":
        cmd_autohide()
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
