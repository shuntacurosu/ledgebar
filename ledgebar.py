"""Ledgebar: xbar 互換プラグインの出力を Windows のタスクバー上に文字で表示する。

Windows のトレイアイコンは文字を出せないため、タスクバーに重なる最前面の
小さなウィンドウを置き、そこにプラグインの 1 行目を描く。
標準ライブラリのみ（tkinter + ctypes）で動かす。
"""

import ctypes
import os
import queue
import re
import shutil
import subprocess
import sys
import threading
import time
import webbrowser
from ctypes import wintypes as w
from dataclasses import dataclass, field
from pathlib import Path

# Tk を作る前に宣言しないと、座標が DPI 仮想化されてタスクバーとずれる
ctypes.windll.shcore.SetProcessDpiAwareness(2)

import tkinter as tk  # noqa: E402
from tkinter import font as tkfont  # noqa: E402

user32 = ctypes.windll.user32
user32.SetWindowLongPtrW.restype = ctypes.c_void_p
user32.SetWindowLongPtrW.argtypes = [w.HWND, ctypes.c_int, ctypes.c_void_p]
user32.GetAncestor.restype = w.HWND
user32.GetForegroundWindow.restype = w.HWND
user32.MonitorFromWindow.restype = w.HANDLE

PLUGIN_DIR = Path(__file__).resolve().parent / "plugins"
INTERVAL_RE = re.compile(r"\.(\d+)(ms|s|m|h|d)\.[^.]+$")
UNIT_SEC = {"ms": 0.001, "s": 1, "m": 60, "h": 3600, "d": 86400}
PARAM_RE = re.compile(r"""(\w+)=("([^"]*)"|'([^']*)'|(\S+))""")
NO_WINDOW = subprocess.CREATE_NO_WINDOW
GWLP_HWNDPARENT = -8
HWND_TOPMOST = -1
SWP_FLAGS = 0x0001 | 0x0002 | 0x0010  # NOSIZE | NOMOVE | NOACTIVATE


def is_dark_mode() -> bool:
    import winreg
    try:
        k = winreg.OpenKey(winreg.HKEY_CURRENT_USER,
                           r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        return winreg.QueryValueEx(k, "SystemUsesLightTheme")[0] == 0
    except OSError:
        return True


def find_git_bash() -> str | None:
    # PATH 上の bash.exe は WSL の System32\bash.exe であることがあるので、git.exe から Git for Windows を辿る
    # git.exe は Git\cmd と Git\mingw64\bin のどちらで見つかることもあるので、上へ辿って bin\bash.exe を探す
    git = shutil.which("git")
    if git:
        for root in Path(git).resolve().parents:
            cand = root / "bin" / "bash.exe"
            if cand.exists() and (root / "usr" / "bin").is_dir():
                return str(cand)
    return None


GIT_BASH = find_git_bash()
DEBUG = os.environ.get("LEDGEBAR_DEBUG") == "1"
DARK = is_dark_mode()


def interpreter_for(path: Path) -> list[str] | None:
    ext = path.suffix.lower()
    py = Path(sys.executable).with_name("python.exe")  # pythonw で起動されても子は python.exe で動かす
    if ext in (".sh", ".bash", ".zsh"):
        return [GIT_BASH, str(path)] if GIT_BASH else None
    if ext == ".py":
        return [str(py if py.exists() else sys.executable), str(path)]
    if ext == ".ps1":
        # リダイレクト時の既定出力は OEM コードページなので UTF-8 に固定する
        quoted = str(path).replace("'", "''")
        return ["pwsh", "-NoProfile", "-ExecutionPolicy", "Bypass", "-Command",
                f"[Console]::OutputEncoding=[Text.Encoding]::UTF8; & '{quoted}'"]
    if ext == ".js":
        return ["node", str(path)]
    if ext == ".rb":
        return ["ruby", str(path)]
    return None


def plugin_env() -> dict:
    env = dict(os.environ)
    dark = "true" if DARK else "false"
    env.update(XBARDarkMode=dark, BitBarDarkMode=dark, PYTHONIOENCODING="utf-8", PYTHONUTF8="1")
    return env


# ---------------------------------------------------------------- 出力のパース

@dataclass
class Item:
    text: str
    params: dict = field(default_factory=dict)
    depth: int = 0
    separator: bool = False
    children: list = field(default_factory=list)


def parse_line(raw: str) -> Item:
    line = raw.rstrip("\r\n")
    depth = 0
    while line.startswith("--") and line != "---":
        line, depth = line[2:], depth + 1
    if line.strip() == "---":
        return Item("", depth=depth, separator=True)
    text, sep, rest = line.partition("|")
    params = {}
    if sep:
        for m in PARAM_RE.finditer(rest):
            params[m.group(1).lower()] = next(g for g in m.groups()[2:] if g is not None)
    if params.get("trim", "true") != "false":
        text = text.strip()
    if "length" in params and params["length"].isdigit():
        n = int(params["length"])
        text = text if len(text) <= n else text[: n - 1] + "…"
    return Item(text, params, depth)


def parse_output(out: str) -> tuple[list[Item], list[Item]]:
    header, body, in_body = [], [], False
    for raw in out.splitlines():
        if not in_body and raw.strip() == "---":
            in_body = True
            continue
        if not raw.strip():
            continue
        # 区切り前の複数行は xbar と同じくヘッダとして巡回表示する
        (body if in_body else header).append(parse_line(raw))
    # depth に従って木にする
    root: list[Item] = []
    stack: list[list[Item]] = [root]
    for it in body:
        d = min(it.depth, len(stack) - 1)
        del stack[d + 1:]
        stack[d].append(it)
        stack.append(it.children)
    return header, root


# ---------------------------------------------------------------- プラグイン実行

@dataclass
class Result:
    header: list
    body: list
    error: str | None
    at: float


class Plugin:
    def __init__(self, path: Path, out: queue.Queue):
        self.path = path
        self.name = path.name
        m = INTERVAL_RE.search(path.name)
        self.interval = int(m.group(1)) * UNIT_SEC[m.group(2)] if m else None
        self.out = out
        self.wake = threading.Event()
        self.stopped = False
        self.thread = threading.Thread(target=self._loop, daemon=True)

    def start(self):
        self.thread.start()

    def refresh(self):
        self.wake.set()

    def stop(self):
        self.stopped = True
        self.wake.set()

    def _loop(self):
        while not self.stopped:
            self.out.put((self, self._run_once()))
            if self.interval is None:
                self.wake.wait()
            else:
                self.wake.wait(max(self.interval, 1))
            self.wake.clear()

    def _run_once(self) -> Result:
        cmd = interpreter_for(self.path)
        if not cmd:
            return Result([], [], f"no interpreter for {self.path.suffix}", time.time())
        try:
            p = subprocess.run(cmd, cwd=self.path.parent, env=plugin_env(), capture_output=True,
                               timeout=60, creationflags=NO_WINDOW)
        except (OSError, subprocess.TimeoutExpired) as e:
            return Result([], [], str(e), time.time())
        out = p.stdout.decode("utf-8", "replace")
        err = p.stderr.decode("utf-8", "replace").strip()
        header, body = parse_output(out)
        if p.returncode != 0 or not header:
            return Result(header, body, err or f"exit {p.returncode}, no output", time.time())
        return Result(header, body, None, time.time())


def run_action(params: dict, plugin: Plugin):
    if "href" in params:
        webbrowser.open(params["href"])
    exe = params.get("shell") or params.get("bash")
    if exe:
        args = [params[k] for k in sorted((k for k in params if re.fullmatch(r"param\d+", k)),
                                          key=lambda k: int(k[5:]))]
        cmd = [exe, *args]
        if exe.endswith(".sh") and GIT_BASH:
            cmd = [GIT_BASH, *cmd]
        if params.get("terminal", "true") == "false":
            subprocess.Popen(cmd, cwd=plugin.path.parent, env=plugin_env(), creationflags=NO_WINDOW)
        else:
            subprocess.Popen(cmd, cwd=plugin.path.parent, env=plugin_env(),
                             creationflags=subprocess.CREATE_NEW_CONSOLE)
    if params.get("refresh") == "true":
        plugin.refresh()


# ---------------------------------------------------------------- タスクバー上の表示

def window_rect(hwnd) -> tuple[int, int, int, int]:
    r = w.RECT()
    user32.GetWindowRect(hwnd, ctypes.byref(r))
    return r.left, r.top, r.right, r.bottom


class MONITORINFO(ctypes.Structure):
    _fields_ = [("cbSize", w.DWORD), ("rcMonitor", w.RECT), ("rcWork", w.RECT), ("dwFlags", w.DWORD)]


def foreground_is_fullscreen() -> bool:
    fg = user32.GetForegroundWindow()
    if not fg:
        return False
    cls = ctypes.create_unicode_buffer(256)
    user32.GetClassNameW(fg, cls, 256)
    if cls.value in ("Progman", "WorkerW", "Shell_TrayWnd"):
        return False
    mi = MONITORINFO(cbSize=ctypes.sizeof(MONITORINFO))
    user32.GetMonitorInfoW(user32.MonitorFromWindow(fg, 2), ctypes.byref(mi))
    m = mi.rcMonitor
    return window_rect(fg) == (m.left, m.top, m.right, m.bottom)


# ---------------------------------------------------------------- ネイティブメニュー

# Tk のメニューは高さの見積もりが実際とずれて宙に浮くうえ、ダークモードにもならない。
# Win32 のメニューなら TPM_BOTTOMALIGN で下端をタスクバー上辺にぴたりと揃えられる。
user32.CreatePopupMenu.restype = w.HMENU
user32.AppendMenuW.argtypes = [w.HMENU, w.UINT, ctypes.c_size_t, w.LPCWSTR]
user32.TrackPopupMenuEx.argtypes = [w.HMENU, w.UINT, ctypes.c_int, ctypes.c_int, w.HWND, ctypes.c_void_p]
user32.DestroyMenu.argtypes = [w.HMENU]
MF_GRAYED, MF_POPUP, MF_SEPARATOR = 0x1, 0x10, 0x800
TPM_FLAGS = 0x0100 | 0x0020 | 0x0080  # RETURNCMD | BOTTOMALIGN | NONOTIFY


def enable_dark_menus():
    # uxtheme の序数 135 (SetPreferredAppMode) / 136 (FlushMenuThemes) は非公開 API だが、
    # Notepad++ など多くのアプリがメニューのダーク化に使っている。失敗しても見た目が明るいだけ。
    if not DARK:
        return
    try:
        ux = ctypes.WinDLL("uxtheme")
        ux[135](2)  # ForceDark
        ux[136]()
    except (OSError, AttributeError):
        pass


user32.SetWindowsHookExW.restype = ctypes.c_void_p
user32.SetWindowsHookExW.argtypes = [ctypes.c_int, ctypes.c_void_p, ctypes.c_void_p, w.DWORD]
user32.CallNextHookEx.restype = ctypes.c_ssize_t
user32.CallNextHookEx.argtypes = [ctypes.c_void_p, ctypes.c_int, w.WPARAM, w.LPARAM]
user32.UnhookWindowsHookEx.argtypes = [ctypes.c_void_p]
HOOKPROC = ctypes.WINFUNCTYPE(ctypes.c_ssize_t, ctypes.c_int, w.WPARAM, w.LPARAM)
WH_MSGFILTER, MSGF_MENU = -1, 2
WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_RBUTTONDOWN, WM_TIMER = 0x200, 0x201, 0x204, 0x113
MENU_TIMER_ID = 0x5842
user32.SetTimer.argtypes = [w.HWND, ctypes.c_size_t, w.UINT, ctypes.c_void_p]
user32.KillTimer.argtypes = [w.HWND, ctypes.c_size_t]


class NativeMenu:
    """Win32 のポップアップメニュー。開いている間もタスクバー上の他項目へ切り替えられる。"""

    def __init__(self):
        self.actions: dict[int, callable] = {}
        self.next_id = 1
        self.root = user32.CreatePopupMenu()

    def add(self, menu, label: str, action=None, disabled=False):
        cmd, self.next_id = self.next_id, self.next_id + 1
        if action:
            self.actions[cmd] = action
        # & はアクセラレータ記号として食われるので二重にする
        user32.AppendMenuW(menu, MF_GRAYED if disabled else 0, cmd, label.replace("&", "&&"))

    def separator(self, menu):
        user32.AppendMenuW(menu, MF_SEPARATOR, 0, None)

    def submenu(self, menu, label: str):
        sub = user32.CreatePopupMenu()
        user32.AppendMenuW(menu, MF_POPUP, sub, label.replace("&", "&&"))
        return sub

    def show(self, owner, x: int, y: int, hit_test, current: int, pump):
        """メニューを出し、(選ばれた動作, 切り替え先の項目番号) を返す。

        TrackPopupMenuEx は閉じるまで戻らず、外側のクリックも「閉じる」ために消費する。
        そのままだと隣の項目を押しても 1 回目は閉じるだけになるので、メニュー中の
        マウス移動をフックで覗き、別項目に乗ったら EndMenu して呼び出し元に切り替えを任せる
        (Mac のメニューバーと同じ挙動)。
        また閉じるまで Tk のイベントループが止まるので、タイマーで pump を呼んで
        プラグイン結果の反映と再描画を続ける。
        """
        switch_to = None

        def proc(code, wparam, lparam):
            nonlocal switch_to
            if code == MSGF_MENU:
                msg = ctypes.cast(lparam, ctypes.POINTER(MSG)).contents
                if msg.message == WM_TIMER and msg.wParam == MENU_TIMER_ID:
                    pump()
                    return 1
                if msg.message in (WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_RBUTTONDOWN):
                    idx = hit_test(msg.pt.x, msg.pt.y)
                    if idx is not None and idx != current:
                        switch_to = idx
                        user32.EndMenu()
                        return 1
                    if idx == current and msg.message != WM_MOUSEMOVE:
                        user32.EndMenu()  # 開いている項目をもう一度押したら閉じるだけ
                        return 1
            return user32.CallNextHookEx(None, code, wparam, lparam)

        cb = HOOKPROC(proc)  # GC されるとフック中に落ちるので参照を保持する
        hook = user32.SetWindowsHookExW(WH_MSGFILTER, cb, None, ctypes.windll.kernel32.GetCurrentThreadId())
        # 前面化しておかないと、メニュー外をクリックしても閉じない (TrackPopupMenu の既知の挙動)
        user32.SetForegroundWindow(owner)
        user32.SetTimer(owner, MENU_TIMER_ID, 60, None)
        try:
            cmd = user32.TrackPopupMenuEx(self.root, TPM_FLAGS, x, y, owner, None)
        finally:
            user32.KillTimer(owner, MENU_TIMER_ID)
            user32.UnhookWindowsHookEx(hook)
            user32.PostMessageW(owner, 0, 0, 0)  # WM_NULL
            user32.DestroyMenu(self.root)  # サブメニューもまとめて破棄される
        return self.actions.get(cmd), switch_to


class MSG(ctypes.Structure):
    _fields_ = [("hwnd", w.HWND), ("message", w.UINT), ("wParam", w.WPARAM), ("lParam", w.LPARAM),
                ("time", w.DWORD), ("pt", w.POINT)]


class Bar:
    FG = "#ffffff" if DARK else "#1a1a1a"
    HOVER = "#3b3c41" if DARK else "#d8d8d8"
    PRESSED = "#2c2c2c" if DARK else "#e4e4e4"
    # 透過キー色。文字のアンチエイリアス縁がこの色に寄るので、タスクバーに近い色にしておく
    KEY = "#1d1d1e" if DARK else "#eeeeef"
    FONT = ("Segoe UI", 10)
    PAD = 10      # 文字の左右の余白
    INSET = 4     # ホバー背景の上下の余白 (タスクバーのボタンと同じく少し内側に)

    def __init__(self):
        self.root = tk.Tk()
        self.root.overrideredirect(True)
        self.root.configure(bg=self.KEY)
        self.root.attributes("-topmost", True)
        self.root.attributes("-transparentcolor", self.KEY)
        # 項目ごとに Label (= 子ウィンドウ) を作ると Enter/Leave が Tk 任せになり反応が遅れる。
        # 1 枚の Canvas に描いて、マウス移動ごとに自前で当たり判定する。
        self.canvas = tk.Canvas(self.root, bg=self.KEY, highlightthickness=0, bd=0)
        self.canvas.pack(fill="both", expand=True)
        # 色キーで透明にしたピクセルはマウスも素通りしてタスクバーに届いてしまう (Windows の仕様)。
        # 文字の上でしか反応しなくなるので、不透明度 1% の入力受けウィンドウを真上に重ねて全面で拾う。
        self.catcher = tk.Toplevel(self.root)
        self.catcher.overrideredirect(True)
        self.catcher.configure(bg="black")
        self.catcher.attributes("-alpha", 0.01)
        self.catcher.attributes("-topmost", True)
        self.catcher_hwnd = None
        self.font = tkfont.Font(family=self.FONT[0], size=self.FONT[1])
        self.results: queue.Queue = queue.Queue()
        self.plugins: dict[Path, Plugin] = {}
        self.state: dict[Path, Result] = {}
        self.texts: dict[Path, tuple[str, str]] = {}
        # 項目の幅は広がる方向にだけ追従させる。毎回の文字幅に合わせると、
        # 数字やヘッダの切り替えのたびに左隣の項目が全部ずれてちらついて見える
        self.minw: dict[Path, int] = {}
        self.slots: list[tuple[Path, int, int]] = []  # (plugin, x0, x1) Canvas 座標
        self.hover: int | None = None
        self.active: int | None = None  # メニューを開いている項目
        self.height = 48
        self.cycle = 0
        self.next_cycle = time.monotonic() + 5
        self.last_geom = None
        self.origin = (0, 0)  # 表示ウィンドウ左上の画面座標
        self.hwnd = None
        self.catcher.bind("<Motion>", self._on_motion)
        self.catcher.bind("<ButtonPress-1>", self._on_press)
        self.catcher.bind("<ButtonPress-3>", self._on_press)

    # --- 起動
    def run(self):
        self.root.update_idletasks()
        self.hwnd = user32.GetAncestor(self.root.winfo_id(), 2)  # GA_ROOT
        self.catcher_hwnd = user32.GetAncestor(self.catcher.winfo_id(), 2)
        self._attach_to_taskbar()
        self._scan_plugins()
        self.root.after(100, self._drain)
        self.root.after(500, self._tick)
        self.root.after(16, self._poll_hover)
        self.root.mainloop()

    def _attach_to_taskbar(self):
        # owner は常に owner より上に置かれる。タスクバー → 表示 → 入力受け の順に重ねる
        tb = user32.FindWindowW("Shell_TrayWnd", None)
        if tb and self.hwnd:
            user32.SetWindowLongPtrW(self.hwnd, GWLP_HWNDPARENT, tb)
        if self.catcher_hwnd and self.hwnd:
            user32.SetWindowLongPtrW(self.catcher_hwnd, GWLP_HWNDPARENT, self.hwnd)

    def _scan_plugins(self):
        found = {p for p in PLUGIN_DIR.iterdir()
                 if p.is_file() and not p.name.startswith((".", "_")) and interpreter_for(p) is not None}
        for p in sorted(found - self.plugins.keys()):
            plug = Plugin(p, self.results)
            self.plugins[p] = plug
            plug.start()
        removed = self.plugins.keys() - found
        for p in removed:
            self.plugins.pop(p).stop()
            self.state.pop(p, None)
            self.texts.pop(p, None)
            self.minw.pop(p, None)
        if removed:
            self._redraw()
        self.root.after(5000, self._scan_plugins)

    # --- 結果の反映
    def _drain(self):
        self._apply_results()
        self.root.after(100, self._drain)

    def _apply_results(self):
        changed = False
        try:
            while True:
                plug, res = self.results.get_nowait()
                if plug.path in self.plugins:
                    self.state[plug.path] = res
                    changed |= self._update_text(plug.path)
        except queue.Empty:
            pass
        # ヘッダの巡回も after ではなく時刻で回す。メニュー中は after が止まるため
        if time.monotonic() >= self.next_cycle:
            self.next_cycle = time.monotonic() + 5
            self.cycle += 1
            changed |= any([self._update_text(p) for p, r in self.state.items() if len(r.header) > 1])
        if changed:
            self._redraw()

    def _pump_during_menu(self):
        self._apply_results()
        self.root.update_idletasks()  # Canvas の再描画は idle 処理なので明示的に流す

    def _update_text(self, path: Path) -> bool:
        res = self.state.get(path)
        if not res:
            return False
        if res.error and not res.header:
            new = (f"⚠ {path.stem.split('.')[0]}", "#ff8a80")
        else:
            head = res.header[self.cycle % len(res.header)]
            new = (head.text, head.params.get("color", self.FG))
        if self.texts.get(path) == new:
            return False
        self.texts[path] = new
        self.minw[path] = max(self.minw.get(path, 0), self.font.measure(new[0]) + self.PAD * 2)
        return True

    # --- 描画
    def _redraw(self):
        c = self.canvas
        c.delete("all")
        self.slots = []
        x = 0
        mid = self.height // 2
        for i, p in enumerate(sorted(self.texts)):  # xbar と同じくファイル名順
            text, color = self.texts[p]
            wdt = self.minw[p]
            bg = self.PRESSED if i == self.active else self.HOVER if i == self.hover else None
            if bg:
                self._round_rect(x + 1, self.INSET, x + wdt - 1, self.height - self.INSET, 5, bg)
            c.create_text(x + wdt // 2, mid, text=text, fill=color, font=self.font)
            self.slots.append((p, x, x + wdt))
            x += wdt
        c.configure(width=max(x, 1), height=self.height)
        # 幅が変わった瞬間に位置も合わせないと、次の _tick まで右端が欠けたり隙間が出たりする
        self._place()

    def _round_rect(self, x0, y0, x1, y1, r, fill):
        pts = [x0 + r, y0, x1 - r, y0, x1, y0, x1, y0 + r, x1, y1 - r, x1, y1,
               x1 - r, y1, x0 + r, y1, x0, y1, x0, y1 - r, x0, y0 + r, x0, y0]
        self.canvas.create_polygon(pts, smooth=True, fill=fill, outline="")

    # --- マウス
    def _index_at(self, x: int) -> int | None:
        for i, (_, x0, x1) in enumerate(self.slots):
            if x0 <= x < x1:
                return i
        return None

    def _screen_hit(self, sx: int, sy: int) -> int | None:
        # メニュー表示中は Tk のイベントが止まるので、フックから画面座標で引く
        ox, oy = self.origin
        if not (oy <= sy < oy + self.height):
            return None
        return self._index_at(sx - ox)

    def _set_hover(self, idx, why=""):
        if idx != self.hover:
            if DEBUG:
                pt = w.POINT()
                user32.GetCursorPos(ctypes.byref(pt))
                print(f"{time.monotonic():.3f} hover {self.hover}->{idx} by {why} cursor=({pt.x},{pt.y}) "
                      f"origin={self.origin} h={self.height} slots={[(a, b) for _, a, b in self.slots]}",
                      file=sys.stderr, flush=True)
            self.hover = idx
            self._redraw()

    def _on_motion(self, e):
        self._set_hover(self._index_at(e.x), f"motion x={e.x}")

    def _poll_hover(self):
        # Tk の <Leave> は使わない。layered な overrideredirect ウィンドウでは、カーソルが
        # 中にあっても誤って発火し、ホバーが一瞬で消える (ログで確認済み)。外に出たかは自前で判定する
        # 速く動かすと Motion が間引かれることもあるので、入る側もここで拾う
        pt = w.POINT()
        user32.GetCursorPos(ctypes.byref(pt))
        self._set_hover(self._screen_hit(pt.x, pt.y), "poll")
        self.root.after(16, self._poll_hover)

    def _on_press(self, e):
        idx = self._index_at(e.x)
        while idx is not None and idx < len(self.slots):
            self.active, self.hover = idx, None
            self._redraw()
            self.canvas.update_idletasks()  # メニューで止まる前に押下状態を描いておく
            action, idx = self._show_menu(idx)
            if action:
                self.active = None
                self._redraw()
                action()
                return
        self.active = None
        pt = w.POINT()
        user32.GetCursorPos(ctypes.byref(pt))
        self.hover = self._screen_hit(pt.x, pt.y)
        self._redraw()

    # --- 位置合わせ
    def _taskbar(self):
        tb = user32.FindWindowW("Shell_TrayWnd", None)
        if not tb:
            return None
        tl, tt, tr, tbm = window_rect(tb)
        tray = user32.FindWindowExW(tb, None, "TrayNotifyWnd", None)
        right = window_rect(tray)[0] if tray else tr - 300
        return tt, tbm, right

    def _place(self):
        tb = self._taskbar()
        if not tb or self.root.state() == "withdrawn":
            return
        top, bottom, right = tb
        if bottom - top != self.height and bottom - top >= 8:
            self.height = bottom - top
            self.root.after_idle(self._redraw)
        width = max(self.slots[-1][2] if self.slots else 1, 1)
        self.origin = (right - width - 8, top)
        geom = f"{width}x{self.height}+{self.origin[0]}+{top}"
        if geom != self.last_geom:
            self.root.geometry(geom)
            self.catcher.geometry(geom)
            self.last_geom = geom

    def _tick(self):
        tb = self._taskbar()
        if tb:
            top, bottom, _ = tb
            if foreground_is_fullscreen() or bottom - top < 8:
                if self.root.state() != "withdrawn":
                    self.root.withdraw()
                    self.catcher.withdraw()
            else:
                if self.root.state() == "withdrawn":
                    self.root.deiconify()
                    self.catcher.deiconify()
                    self._attach_to_taskbar()
                self._place()
                user32.SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_FLAGS)
                user32.SetWindowPos(self.catcher_hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_FLAGS)
        self.root.after(500, self._tick)

    # --- メニュー
    def _show_menu(self, idx: int):
        path, x0, _ = self.slots[idx]
        plug, res = self.plugins.get(path), self.state.get(path)
        if not plug:
            return None, None
        m = NativeMenu()
        if res and res.error:
            m.add(m.root, f"Error: {plug.name}", disabled=True)
            for line in res.error.splitlines()[:8]:
                m.add(m.root, line[:120], disabled=True)
            m.separator(m.root)
        if res:
            self._fill(m, m.root, res.body, plug)
            if res.body:
                m.separator(m.root)
            m.add(m.root, f"Updated {time.strftime('%H:%M:%S', time.localtime(res.at))}", disabled=True)
        m.add(m.root, "Refresh", plug.refresh)
        m.add(m.root, "Open Plugin Folder", lambda: os.startfile(PLUGIN_DIR))
        m.separator(m.root)
        m.add(m.root, "Quit", self.quit)
        # 下端をタスクバーの上辺に、左端を項目の左端に揃える
        ox, oy = self.origin
        return m.show(self.hwnd, ox + x0, oy, self._screen_hit, idx, self._pump_during_menu)

    def _fill(self, m: NativeMenu, menu, items: list[Item], plug: Plugin):
        for it in items:
            if it.separator:
                m.separator(menu)
            elif it.children:
                self._fill(m, m.submenu(menu, it.text), it.children, plug)
            else:
                actionable = any(k in it.params for k in ("href", "bash", "shell", "refresh"))
                m.add(menu, it.text,
                      (lambda p=it.params: run_action(p, plug)) if actionable else None,
                      disabled=it.params.get("disabled") == "true")

    def quit(self):
        for p in self.plugins.values():
            p.stop()
        self.root.destroy()


def main():
    # 二重起動するとタスクバー上に重なって表示されるので防ぐ
    ctypes.windll.kernel32.CreateMutexW(None, False, "Local\\ledgebar")
    if ctypes.windll.kernel32.GetLastError() == 183:  # ERROR_ALREADY_EXISTS
        return
    PLUGIN_DIR.mkdir(exist_ok=True)
    enable_dark_menus()
    Bar().run()


if __name__ == "__main__":
    main()
