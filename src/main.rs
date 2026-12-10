//! Ledgebar: xbar 互換プラグインの出力を、Windows のタスクバー上に文字で表示する。
//!
//! Windows のトレイアイコンは文字を出せないので、タスクバーを owner にした最前面の
//! layered ウィンドウを通知領域の左に重ね、そこにプラグインの 1 行目を描く。
//! owner は常に owner より上に置かれるので、タスクバーをクリックしても潜らない。
//! Explorer には何も注入しない。

#![windows_subsystem = "windows"]
// match の腕に未 import の定数名を書くと、何にでも一致する変数束縛になって以降の腕が全部死ぬ。
// RUSTFLAGS の設定に関係なく、この 2 つは常にエラーにする
#![deny(unreachable_patterns, non_snake_case)]

mod autostart;
mod layout;
mod menu;
mod parse;
mod plugin;
mod render;
mod shortcut;

use menu::{Action, HITMAP, HitMap, Menu};
use plugin::{Plugin, RunResult};
use render::{Bg, Cell, PAD_PX, Renderer};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

const WM_APP_RESULTS: u32 = WM_APP + 1;
// Win32_UI_Controls 機能を丸ごと有効にしないよう、この 1 つだけ定義する
const WM_MOUSELEAVE: u32 = 0x02A3;
const TIMER_TICK: usize = 1;
const TICK_MS: u32 = 250;
const CYCLE: Duration = Duration::from_secs(5);
const RESCAN: Duration = Duration::from_secs(3);
const MARGIN_PX: f32 = 8.0; // 通知領域との隙間
const ERROR_COLOR: (u8, u8, u8) = (255, 138, 128);

// build.rs が examples/plugins/ から生成する EXAMPLES
include!(concat!(env!("OUT_DIR"), "/examples.rs"));

struct Entry {
    plugin: Plugin,
    result: Option<RunResult>,
}

struct App {
    hwnd: HWND,
    dir: PathBuf,
    dark: bool,
    entries: BTreeMap<String, Entry>, // ファイル名順 (xbar と同じ並び)
    tx: Sender<(PathBuf, RunResult)>,
    rx: Receiver<(PathBuf, RunResult)>,
    renderer: Renderer,
    widths: layout::StickyWidths,
    hover: Option<usize>,
    active: Option<usize>, // メニューを開いている項目
    tracking_leave: bool,
    cycle: usize,
    next_cycle: Instant,
    next_scan: Instant,
    taskbar: HWND,
    visible: bool,
    origin: (i32, i32),
    slots: Vec<(i32, i32)>, // 帯内の x 範囲
    keys: Vec<String>,      // slots と同じ並びのファイル名
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// wndproc は UpdateLayeredWindow などから同期的に再入されることがあるので、借用中なら何もしない
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

fn is_dark_mode() -> bool {
    let mut value = 1u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    let ok = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut _),
            Some(&mut size),
        )
    };
    ok.is_err() || value == 0
}

/// uxtheme の序数 135 (SetPreferredAppMode) / 136 (FlushMenuThemes) は非公開 API だが、
/// Notepad++ など多くのアプリがメニューのダーク化に使っている。失敗しても明るいメニューになるだけ
fn enable_dark_menus() {
    unsafe {
        let Ok(ux) = LoadLibraryW(w!("uxtheme.dll")) else { return };
        if let Some(set_mode) = GetProcAddress(ux, PCSTR(135 as *const u8)) {
            let f: extern "system" fn(i32) -> i32 = std::mem::transmute(set_mode);
            f(2); // ForceDark
        }
        if let Some(flush) = GetProcAddress(ux, PCSTR(136 as *const u8)) {
            let f: extern "system" fn() = std::mem::transmute(flush);
            f();
        }
    }
}

fn window_rect(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(h, &mut r);
    }
    r
}

/// 前面のウィンドウがモニター全体を覆っているか (全画面のゲームや動画の上に出ないため)
fn foreground_is_fullscreen() -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_invalid() {
            return false;
        }
        let mut cls = [0u16; 64];
        let n = GetClassNameW(fg, &mut cls) as usize;
        let cls = String::from_utf16_lossy(&cls[..n]);
        if matches!(cls.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd") {
            return false;
        }
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        if !GetMonitorInfoW(mon, &mut mi).as_bool() {
            return false;
        }
        window_rect(fg) == mi.rcMonitor
    }
}

fn plugin_dir() -> PathBuf {
    // 1) 環境変数 2) exe の隣の plugins (ポータブル運用) 3) %APPDATA%\Ledgebar\plugins
    if let Some(d) = std::env::var_os("LEDGEBAR_PLUGINS") {
        return PathBuf::from(d);
    }
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("plugins"))) {
        if d.is_dir() {
            return d;
        }
    }
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("Ledgebar").join("plugins")
}

fn ensure_plugin_dir(dir: &Path) {
    if dir.is_dir() {
        return;
    }
    // 初回だけサンプルを置く。空のままだと起動しても何も見えず、動いているのかわからない
    if std::fs::create_dir_all(dir).is_ok() {
        for (name, body) in EXAMPLES {
            let _ = std::fs::write(dir.join(name), body);
        }
    }
}

fn open_path(p: &Path) {
    let w: Vec<u16> = p.as_os_str().to_string_lossy().encode_utf16().chain(Some(0)).collect();
    unsafe {
        ShellExecuteW(None, w!("open"), PCWSTR(w.as_ptr()), None, None, SW_SHOWNORMAL);
    }
}

fn open_url(url: &str) {
    let w: Vec<u16> = url.encode_utf16().chain(Some(0)).collect();
    unsafe {
        ShellExecuteW(None, w!("open"), PCWSTR(w.as_ptr()), None, None, SW_SHOWNORMAL);
    }
}

fn cursor_pos() -> POINT {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    p
}

impl App {
    fn scale(&self) -> f32 {
        let dpi = unsafe { GetDpiForWindow(self.taskbar) };
        if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 }
    }

    fn attach_to_taskbar(&mut self) {
        let tb = unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.unwrap_or_default();
        if !tb.is_invalid() && tb != self.taskbar {
            // Explorer が再起動するとタスクバーのハンドルが変わるので、そのたびに付け直す
            self.taskbar = tb;
            unsafe {
                SetWindowLongPtrW(self.hwnd, GWLP_HWNDPARENT, tb.0 as isize);
            }
        }
    }

    fn scan(&mut self) {
        let found: Vec<PathBuf> = std::fs::read_dir(&self.dir)
            .map(|rd| rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| plugin::is_plugin_file(p)).collect())
            .unwrap_or_default();
        let names: Vec<String> =
            found.iter().filter_map(|p| p.file_name()?.to_str().map(String::from)).collect();
        let gone: Vec<String> = self.entries.keys().filter(|k| !names.contains(k)).cloned().collect();
        for k in &gone {
            self.entries.remove(k);
            self.widths.forget(k);
        }
        let removed = !gone.is_empty();
        for (path, name) in found.into_iter().zip(names) {
            if self.entries.contains_key(&name) {
                continue;
            }
            let hwnd = self.hwnd.0 as isize;
            let p = plugin::spawn(path, self.dark, self.tx.clone(), move || unsafe {
                let _ = PostMessageW(Some(HWND(hwnd as *mut _)), WM_APP_RESULTS, WPARAM(0), LPARAM(0));
            });
            self.entries.insert(name, Entry { plugin: p, result: None });
        }
        if removed {
            self.render();
        }
    }

    fn drain(&mut self) -> bool {
        let mut changed = false;
        while let Ok((path, res)) = self.rx.try_recv() {
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
            if let Some(e) = self.entries.get_mut(name) {
                if e.plugin.path == path {
                    e.result = Some(res);
                    changed = true;
                }
            }
        }
        if Instant::now() >= self.next_cycle {
            self.next_cycle = Instant::now() + CYCLE;
            self.cycle += 1;
            changed |= self.entries.values().any(|e| e.result.as_ref().is_some_and(|r| r.output.header.len() > 1));
        }
        changed
    }

    /// タスクバーに出す文字と色
    fn label(&self, name: &str, e: &Entry) -> Option<(String, (u8, u8, u8))> {
        let r = e.result.as_ref()?;
        let fg = if self.dark { (255, 255, 255) } else { (26, 26, 26) };
        if r.output.header.is_empty() {
            let stem = name.split('.').next().unwrap_or(name);
            return Some((format!("⚠ {stem}"), ERROR_COLOR));
        }
        let h = &r.output.header[self.cycle % r.output.header.len()];
        let color = h.param("color").and_then(parse::parse_color).unwrap_or(fg);
        Some((h.text.clone(), color))
    }

    fn render(&mut self) {
        self.attach_to_taskbar();
        let tb = window_rect(self.taskbar);
        let height = tb.bottom - tb.top;
        let hidden = self.taskbar.is_invalid() || height < 8 || foreground_is_fullscreen();
        if hidden {
            if self.visible {
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
                self.visible = false;
            }
            return;
        }
        let tray = unsafe { FindWindowExW(Some(self.taskbar), None, w!("TrayNotifyWnd"), None) }.unwrap_or_default();
        let right = if tray.is_invalid() { tb.right - 300 } else { window_rect(tray).left };
        let scale = self.scale();

        let labels: Vec<(String, String, (u8, u8, u8))> = self
            .entries
            .iter()
            .filter_map(|(k, e)| self.label(k, e).map(|(t, c)| (k.clone(), t, c)))
            .collect();
        let needs: Vec<(String, f32)> = labels
            .iter()
            .map(|(key, text, _)| (key.clone(), self.renderer.measure(text, scale) + 2.0 * PAD_PX * scale))
            .collect();
        let spans = self.widths.arrange(&needs);
        let width = spans.last().map_or(0.0, |s| s.1).ceil() as i32;
        self.origin = layout::origin(right, tb.top, width, (MARGIN_PX * scale) as i32);
        self.slots = spans.iter().map(|&(a, b)| (a as i32, b as i32)).collect();
        let cells_src: Vec<_> = labels.iter().zip(&spans).map(|((_, t, c), &(a, b))| (t, *c, a, b)).collect();
        self.keys = labels.iter().map(|l| l.0.clone()).collect();
        HITMAP.with(|h| {
            *h.borrow_mut() = HitMap { left: self.origin.0, top: self.origin.1, height, slots: self.slots.clone() }
        });

        let cells: Vec<Cell> = cells_src
            .iter()
            .enumerate()
            .map(|(i, (text, color, x0, x1))| Cell {
                text,
                color: *color,
                x0: *x0,
                x1: *x1,
                bg: if Some(i) == self.active {
                    Bg::Pressed
                } else if Some(i) == self.hover {
                    Bg::Hover
                } else {
                    Bg::None
                },
            })
            .collect();
        let _ = self.renderer.draw(self.hwnd, self.origin, (width, height), &cells, self.dark, scale);
        if !self.visible {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
            self.visible = true;
        }
    }

    fn index_at_screen(&self, p: POINT) -> Option<usize> {
        HITMAP.with(|h| h.borrow().hit(p.x, p.y))
    }

    fn set_hover(&mut self, idx: Option<usize>) {
        if idx != self.hover {
            self.hover = idx;
            self.render();
        }
    }

    fn tick(&mut self) {
        self.drain();
        // 結果が無くても描き直す。タスクバーの大きさ・通知領域の幅・全画面の有無が変わるため
        self.render();
        if Instant::now() >= self.next_scan {
            self.next_scan = Instant::now() + RESCAN;
            self.scan();
        }
        if self.visible {
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
        // WM_MOUSELEAVE を取りこぼしても、カーソル位置でホバーを正す
        if self.hover.is_some() && self.index_at_screen(cursor_pos()).is_none() {
            self.set_hover(None);
        }
    }

    fn build_menu(&self, idx: usize) -> Option<Menu> {
        let key = self.keys.get(idx)?;
        let e = self.entries.get(key)?;
        let mut m = Menu::new();
        let root = m.root();
        if let Some(r) = &e.result {
            if let Some(err) = &r.error {
                m.add(root, &format!("Error: {key}"), None, true);
                for line in err.lines().take(8) {
                    m.add(root, &line.chars().take(120).collect::<String>(), None, true);
                }
                m.separator(root);
            }
            m.fill(root, &r.output.body);
            if !r.output.body.is_empty() {
                m.separator(root);
            }
            let secs = r.at.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            m.add(root, &format!("Updated {}", local_hms(secs)), None, true);
        }
        m.add(root, "Refresh", Some(Action::Refresh), false);
        m.add(root, "Open Plugin Folder", Some(Action::OpenFolder), false);
        m.separator(root);
        m.add_with(root, "Start at Login", Some(Action::ToggleAutostart), false, autostart::enabled());
        m.add(root, "Quit Ledgebar", Some(Action::Quit), false);
        Some(m)
    }

    fn run(&mut self, idx: usize, action: Action) {
        let Some(key) = self.keys.get(idx).cloned() else { return };
        match action {
            Action::Refresh => {
                if let Some(e) = self.entries.get(&key) {
                    e.plugin.refresh();
                }
            }
            Action::OpenFolder => open_path(&self.dir),
            Action::ToggleAutostart => autostart::set(!autostart::enabled()),
            Action::Quit => unsafe {
                let _ = DestroyWindow(self.hwnd);
            },
            Action::Plugin(params) => {
                let get = |k: &str| params.iter().find(|(pk, _)| pk == k).map(|(_, v)| v.clone());
                if let Some(href) = get("href") {
                    open_url(&href);
                }
                plugin::run_shell_action(&params, &self.dir, self.dark);
                if get("refresh").as_deref() == Some("true") {
                    if let Some(e) = self.entries.get(&key) {
                        e.plugin.refresh();
                    }
                }
            }
        }
    }
}

/// SystemTime を現地時刻の HH:MM:SS にする (追加のクレートを使わずに)
fn local_hms(unix_secs: u64) -> String {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let ft_val = (unix_secs + 11_644_473_600) * 10_000_000;
    let ft = FILETIME { dwLowDateTime: ft_val as u32, dwHighDateTime: (ft_val >> 32) as u32 };
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    unsafe {
        if FileTimeToSystemTime(&ft, &mut utc).is_err() || SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_err() {
            return String::new();
        }
    }
    format!("{:02}:{:02}:{:02}", local.wHour, local.wMinute, local.wSecond)
}

/// 項目を押したときのメニュー。開いている間に別の項目へマウスが移ったら、そのメニューに切り替える
fn menu_loop(hwnd: HWND, mut idx: usize) {
    loop {
        let prepared = with_app(|app| {
            app.active = Some(idx);
            app.hover = None;
            app.render();
            let (x0, _) = *app.slots.get(idx)?;
            Some((app.build_menu(idx)?, app.origin.0 + x0, app.origin.1))
        })
        .flatten();
        let Some((menu, x, y)) = prepared else { break };
        // 借用を手放してから表示する。メニュー中も wndproc が結果の反映や再描画を続けるため
        let (action, switch_to) = menu.track(hwnd, x, y, idx);
        if let Some(next) = switch_to {
            idx = next;
            continue;
        }
        if let Some(action) = action {
            with_app(|app| {
                app.active = None;
                app.render();
                app.run(idx, action);
            });
            return;
        }
        break;
    }
    with_app(|app| {
        app.active = None;
        app.hover = app.index_at_screen(cursor_pos());
        app.render();
    });
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    static TASKBAR_CREATED: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    let taskbar_created = *TASKBAR_CREATED.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });
    match msg {
        WM_APP_RESULTS => {
            with_app(|app| {
                if app.drain() {
                    app.render();
                }
            });
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_TICK => {
            with_app(App::tick);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            with_app(|app| {
                if !app.tracking_leave {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    unsafe {
                        let _ = TrackMouseEvent(&mut tme);
                    }
                    app.tracking_leave = true;
                }
                let x = (lparam.0 & 0xffff) as i16 as i32;
                let idx = app.slots.iter().position(|&(a, b)| a <= x && x < b);
                app.set_hover(idx);
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            with_app(|app| {
                app.tracking_leave = false;
                app.set_hover(None);
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            // メニューは離したときではなく押した瞬間に開く (メニューバーと同じ反応速度)
            let x = (lparam.0 & 0xffff) as i16 as i32;
            let idx = with_app(|app| app.slots.iter().position(|&(a, b)| a <= x && x < b)).flatten();
            if let Some(i) = idx {
                menu_loop(hwnd, i);
            }
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => {
            with_app(App::render);
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        m if m == taskbar_created => {
            with_app(App::render);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn main() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // 二重起動するとタスクバー上に重なって表示されるので防ぐ
        let _mutex = CreateMutexW(None, false, w!("Local\\ledgebar"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        let dark = is_dark_mode();
        if dark {
            enable_dark_menus();
        }

        let hinst = GetModuleHandleW(None)?;
        let class = w!("LedgebarWindow");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class,
            w!("Ledgebar"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(hinst.into()),
            None,
        )?;

        let dir = plugin_dir();
        ensure_plugin_dir(&dir);
        shortcut::ensure();
        let (tx, rx) = mpsc::channel();
        let app = App {
            hwnd,
            dir,
            dark,
            entries: BTreeMap::new(),
            tx,
            rx,
            renderer: Renderer::new()?,
            widths: layout::StickyWidths::default(),
            hover: None,
            active: None,
            tracking_leave: false,
            cycle: 0,
            next_cycle: Instant::now() + CYCLE,
            next_scan: Instant::now() + RESCAN,
            taskbar: HWND::default(),
            visible: false,
            origin: (0, 0),
            slots: vec![],
            keys: vec![],
        };
        APP.with(|a| *a.borrow_mut() = Some(app));
        with_app(|app| {
            app.attach_to_taskbar();
            app.scan();
        });
        SetTimer(Some(hwnd), TIMER_TICK, TICK_MS, None);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        // プラグインのスレッドは止める (子プロセスは実行中なら最後まで走らせる)
        APP.with(|a| a.borrow_mut().take());
    }
    Ok(())
}
