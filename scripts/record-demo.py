"""Record docs/demo.gif: hover the items, open the rightmost menu, slide left to switch menus, close.

Usage (Ledgebar running, ffmpeg on PATH, don't touch the mouse for ~15 s):
    python scripts/record-demo.py [out.gif]

Also writes <out.gif>.sha256; scripts/check-repo.py rejects a docs/demo.gif that doesn't match it.

The official demo uses four plugins, in this order:
    claude-today.2m.py (git show d0e0eff:examples/plugins/claude-today.2m.py), sys.10s.ps1 (examples/plugins),
    ethusd.1m.sh and fuzzyclock.1s.py (from xbar-plugins), all copied into the plugin folder Ledgebar is using
"""

import ctypes
import hashlib
import subprocess
import sys
import tempfile
import threading
import time
import tkinter as tk
from ctypes import wintypes as w
from pathlib import Path

ctypes.windll.shcore.SetProcessDpiAwareness(2)
u = ctypes.windll.user32
u.WindowFromPoint.restype = w.HWND
u.WindowFromPoint.argtypes = [w.POINT]
u.GetAncestor.restype = w.HWND
u.FindWindowW.restype = w.HWND
u.FindWindowExW.restype = w.HWND

REC_W = 570
MENU_ROOM_PX = 280
MENU_OVERHANG_PX = 117
TEXT_LUMA = 140
MAX_GAP_IN_ITEM_PX = 14
SECONDS = 9.5


def rect(h):
    r = w.RECT()
    u.GetWindowRect(h, ctypes.byref(r))
    return r


def class_at(x, y):
    h = u.GetAncestor(u.WindowFromPoint(w.POINT(x, y)), 2)
    buf = ctypes.create_unicode_buffer(64)
    u.GetClassNameW(h, buf, 64)
    return buf.value


def grab_gray(x, y, width, height):
    return subprocess.run(
        ["ffmpeg", "-v", "error", "-f", "gdigrab", "-offset_x", str(x), "-offset_y", str(y),
         "-video_size", f"{width}x{height}", "-i", "desktop", "-frames:v", "1",
         "-f", "rawvideo", "-pix_fmt", "gray", "-"],
        capture_output=True, check=True).stdout


def find_items(tb):
    mid = (tb.top + tb.bottom) // 2
    xs = [x for x in range(tb.left, tb.right) if class_at(x, mid) == "LedgebarWindow"]
    if not xs:
        sys.exit("Ledgebar isn't on the taskbar. Start it first.")
    left, right = xs[0], xs[-1]
    width, height = right - left + 1, tb.bottom - tb.top
    raw = grab_gray(left, tb.top, width, height)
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
    return [left + (a + b) // 2 for a, b in runs]


def without_private_first_item(items):
    return items[1:]


def hide_desktop_behind(x, y, width, height, seconds):
    def run():
        r = tk.Tk()
        r.overrideredirect(True)
        r.attributes("-topmost", True)
        r.geometry(f"{width}x{height}+{x}+{y}")
        c = tk.Canvas(r, width=width, height=height, highlightthickness=0)
        c.pack()
        top, bot = (0x3A, 0x40, 0x55), (0x1B, 0x1E, 0x29)
        for i in range(height):
            t = i / max(height - 1, 1)
            c.create_line(0, i, width, i, fill="#%02x%02x%02x" % tuple(int(a + (b - a) * t) for a, b in zip(top, bot)))
        r.after(int(seconds * 1000), r.destroy)
        r.mainloop()

    th = threading.Thread(target=run, daemon=True)
    th.start()
    return th


def cursor():
    p = w.POINT()
    u.GetCursorPos(ctypes.byref(p))
    return p.x, p.y


def smoothstep(t):
    return t * t * (3 - 2 * t)


def glide(x, y, dur):
    x0, y0 = cursor()
    n = max(int(dur / 0.012), 1)
    for i in range(1, n + 1):
        t = smoothstep(i / n)
        u.SetCursorPos(int(x0 + (x - x0) * t), int(y0 + (y - y0) * t))
        time.sleep(0.012)


def click():
    u.mouse_event(0x0002, 0, 0, 0, 0)
    time.sleep(0.05)
    u.mouse_event(0x0004, 0, 0, 0, 0)


def esc():
    u.keybd_event(0x1B, 0, 0, 0)
    time.sleep(0.03)
    u.keybd_event(0x1B, 0, 2, 0)


def mask_tray_and_encode(mkv, out, rec_h, tray_x, bar_h):
    color = subprocess.run(
        ["ffmpeg", "-v", "error", "-ss", "0.5", "-i", str(mkv), "-frames:v", "1",
         "-vf", f"crop=1:1:6:{rec_h - bar_h // 2}", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"],
        capture_output=True, check=True).stdout.hex()
    vf = (f"drawbox=x={tray_x}:y={rec_h - bar_h}:w={REC_W - tray_x}:h={bar_h}:color=0x{color}:t=fill,"
          "fps=20,split[a][b];[a]palettegen=stats_mode=diff:max_colors=128[p];"
          "[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle")
    out.parent.mkdir(parents=True, exist_ok=True)
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", str(mkv), "-vf", vf, "-loop", "0", str(out)], check=True)


def record_hash(out):
    digest = hashlib.sha256(out.read_bytes()).hexdigest()
    out.with_name(out.name + ".sha256").write_text(digest + "\n", encoding="ascii")


def main():
    out = Path(sys.argv[1] if len(sys.argv) > 1 else Path(__file__).resolve().parent.parent / "docs" / "demo.gif")
    tbw = u.FindWindowW("Shell_TrayWnd", None)
    tb = rect(tbw)
    tray_left = rect(u.FindWindowExW(tbw, None, "TrayNotifyWnd", None)).left
    items = find_items(tb)
    if len(items) < 3:
        sys.exit(f"Need at least 3 items on the bar, found {len(items)}.")
    bar_y = (tb.top + tb.bottom) // 2
    bar_h = tb.bottom - tb.top
    rec_h = bar_h + MENU_ROOM_PX
    rx, ry = tray_left + MENU_OVERHANG_PX - REC_W, tb.bottom - rec_h
    rest = (rx + REC_W // 2, ry + MENU_ROOM_PX // 2)
    hover = without_private_first_item(items)
    target, neighbor = items[-1], items[-2]
    print(f"items at {items}; recording {REC_W}x{rec_h} at ({rx},{ry})")

    orig = cursor()
    th = hide_desktop_behind(rx, ry, REC_W, MENU_ROOM_PX, SECONDS + 3)
    u.SetCursorPos(*rest)
    time.sleep(1.2)
    with tempfile.TemporaryDirectory() as tmp:
        mkv = Path(tmp) / "rec.mkv"
        rec = subprocess.Popen(
            ["ffmpeg", "-v", "error", "-y", "-f", "gdigrab", "-framerate", "30", "-draw_mouse", "1",
             "-offset_x", str(rx), "-offset_y", str(ry), "-video_size", f"{REC_W}x{rec_h}", "-t", str(SECONDS),
             "-i", "desktop", "-c:v", "libx264rgb", "-crf", "0", "-preset", "ultrafast", str(mkv)])
        try:
            time.sleep(0.9)
            glide(hover[0], bar_y, 0.45)
            time.sleep(0.55)
            for x in hover[1:]:
                glide(x, bar_y, 0.3)
                time.sleep(0.5)
            click()
            time.sleep(1.3)
            glide(neighbor, bar_y, 0.35)
            time.sleep(1.0)
            glide(target, bar_y, 0.35)
            time.sleep(1.3)
            esc()
            time.sleep(0.4)
            glide(*rest, 0.45)
            rec.wait()
        finally:
            u.SetCursorPos(*orig)
        th.join()

        mask_tray_and_encode(mkv, out, rec_h, tray_x=tray_left - rx, bar_h=bar_h)
    record_hash(out)
    print(f"wrote {out} ({out.stat().st_size // 1024} KB) and its .sha256")


if __name__ == "__main__":
    main()
