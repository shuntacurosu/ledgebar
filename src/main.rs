//! Windows のトレイアイコンは文字を出せないので、タスクバーを owner にした最前面の
//! layered ウィンドウを通知領域の左に重ね、そこにプラグインの 1 行目を描く。
//! 所有されたウィンドウは常に owner より上に置かれるので、タスクバーをクリックしても潜らない。

#![windows_subsystem = "windows"]
// match の腕に未 import の定数名を書くと、何にでも一致する変数束縛になって以降の腕が全部死ぬ。
#![deny(unreachable_patterns, non_snake_case)]

mod autostart;
mod emoji;
mod image;
mod layout;
mod menu;
mod menu_draw;
mod parse;
mod plugin;
mod render;
mod shortcut;
mod vars;

use menu::{Action, HITMAP, HitMap, Menu, Outcome};
use plugin::{Plugin, RunResult};
use layout::{Need, Span};
use render::{Bg, Cell, Font, PAD_PX_AT_96DPI, Renderer};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

const WM_APP_RESULTS: u32 = WM_APP + 1;
const TIMER_TICK: usize = 1;
const TICK_MS: u32 = 250;
const CYCLE: Duration = Duration::from_secs(5);
const RESCAN: Duration = Duration::from_secs(3);
const MARGIN_PX: f32 = 8.0;
const ERROR_COLOR: (u8, u8, u8) = (255, 138, 128);

include!(concat!(env!("OUT_DIR"), "/examples.rs"));

struct Entry {
    plugin: Plugin,
    result: Option<RunResult>,
}

type PluginsByFileName = BTreeMap<String, Entry>;

struct Label {
    key: String,
    text: String,
    color: (u8, u8, u8),
    image: Option<(String, image::Kind)>,
    family: Option<String>,
    size_pt: Option<f32>,
}

impl Label {
    fn font(&self) -> Font<'_> {
        Font { family: self.family.as_deref(), size_pt: self.size_pt }
    }
}

struct Slot {
    key: String,
    x0: i32,
    x1: i32,
}

struct App {
    hwnd: HWND,
    dir: PathBuf,
    dark: bool,
    entries: PluginsByFileName,
    tx: Sender<(PathBuf, RunResult)>,
    rx: Receiver<(PathBuf, RunResult)>,
    renderer: Renderer,
    images: image::Cache,
    widths: layout::StickyWidths,
    hover: Option<usize>,
    open_menu: Option<usize>,
    tracking_leave: bool,
    cycle: usize,
    next_cycle: Instant,
    next_scan: Instant,
    taskbar: HWND,
    visible: bool,
    origin: (i32, i32),
    slots: Vec<Slot>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// wndproc は UpdateLayeredWindow などから同期的に再入されることがあるので、借用中なら何もしない
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

fn is_dark_mode() -> bool {
    match std::env::var("LEDGEBAR_THEME").as_deref() {
        Ok("dark") => return true,
        Ok("light") => return false,
        _ => {}
    }
    match std::env::var("LEDGEBAR_THEME").as_deref() {
        Ok("dark") => return true,
        Ok("light") => return false,
        _ => {}
    }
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

/// uxtheme の序数 135 (SetPreferredAppMode) / 136 (FlushMenuThemes) は非公開 API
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

fn create_plugin_dir_with_examples(dir: &Path) {
    if dir.is_dir() {
        return;
    }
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

    fn fg(&self) -> (u8, u8, u8) {
        if self.dark { (255, 255, 255) } else { (26, 26, 26) }
    }

    fn label(&self, name: &str, e: &Entry) -> Option<Label> {
        let r = e.result.as_ref()?;
        if r.output.header.is_empty() {
            let stem = name.split('.').next().unwrap_or(name);
            return Some(Label {
                key: name.to_string(),
                text: format!("⚠ {stem}"),
                color: ERROR_COLOR,
                image: None,
                family: None,
                size_pt: None,
            });
        }
        let h = &r.output.header[self.cycle % r.output.header.len()];
        let color = h.param("color").and_then(parse::parse_color).unwrap_or(self.fg());
        let image = image::of(&h.params).map(|(b64, kind)| (b64.to_string(), kind));
        Some(Label {
            key: name.to_string(),
            text: h.text.clone(),
            color,
            image,
            family: h.param("font").map(String::from),
            size_pt: h.param("size").and_then(|s| s.parse().ok()).filter(|s: &f32| *s > 0.0),
        })
    }

    fn image(&mut self, b64: &str, kind: &image::Kind, scale: f32) -> Option<Rc<image::Image>> {
        let img = self.images.get(b64, scale)?;
        Some(match kind {
            image::Kind::Color => img,
            image::Kind::Template => Rc::new(img.tinted(self.fg())),
        })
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

        let labels: Vec<Label> = self.entries.iter().filter_map(|(k, e)| self.label(k, e)).collect();
        let images: Vec<Option<Rc<image::Image>>> = labels
            .iter()
            .map(|l| l.image.as_ref().and_then(|(b64, kind)| self.image(b64, kind, scale)))
            .collect();
        let needs: Vec<Need> = labels
            .iter()
            .zip(&images)
            .map(|(l, img)| Need {
                key: l.key.clone(),
                width: render::content_width(self.renderer.measure_px(&l.text, l.font(), scale), img.as_deref(), scale)
                    + 2.0 * PAD_PX_AT_96DPI * scale,
            })
            .collect();
        let spans: Vec<Span> = self.widths.arrange(&needs);
        let width = spans.last().map_or(0.0, |s| s.x1).ceil() as i32;
        self.origin = layout::origin(right, tb.top, width, (MARGIN_PX * scale) as i32);
        self.slots = labels
            .iter()
            .zip(&spans)
            .map(|(l, s)| Slot { key: l.key.clone(), x0: s.x0 as i32, x1: s.x1 as i32 })
            .collect();
        HITMAP.with(|h| {
            *h.borrow_mut() = HitMap {
                left: self.origin.0,
                top: self.origin.1,
                height,
                slots: self.slots.iter().map(|s| (s.x0, s.x1)).collect(),
            }
        });

        let cells: Vec<Cell> = labels
            .iter()
            .zip(&spans)
            .zip(&images)
            .enumerate()
            .map(|(i, ((l, s), img))| Cell {
                text: &l.text,
                font: l.font(),
                color: l.color,
                image: img.as_deref(),
                x0: s.x0,
                x1: s.x1,
                bg: if Some(i) == self.open_menu {
                    Bg::Pressed
                } else if Some(i) == self.hover {
                    Bg::Hover
                } else {
                    Bg::None
                },
            })
            .collect();
        let _ = self.renderer.draw_and_place(self.hwnd, self.origin, (width, height), &cells, self.dark, scale);
        if !self.visible {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
            self.visible = true;
        }
    }

    fn slot_at(&self, x: i32) -> Option<usize> {
        self.slots.iter().position(|s| s.x0 <= x && x < s.x1)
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
        self.follow_taskbar();
        if Instant::now() >= self.next_scan {
            self.next_scan = Instant::now() + RESCAN;
            self.scan();
        }
        self.clear_stale_hover();
    }

    fn follow_taskbar(&mut self) {
        self.render();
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
    }

    fn clear_stale_hover(&mut self) {
        if self.hover.is_some() && self.index_at_screen(cursor_pos()).is_none() {
            self.set_hover(None);
        }
    }

    fn build_menu(&mut self, idx: usize) -> Option<Menu> {
        let scale = self.scale();
        let fg = self.fg();
        let images = &mut self.images;
        let key = &self.slots.get(idx)?.key;
        let e = self.entries.get(key)?;
        let mut m = Menu::new(menu_draw::Style { scale, dark: self.dark });
        let root = m.root();
        if let Some(r) = &e.result {
            if let Some(err) = &r.error {
                m.add(root, &format!("Error: {key}"), None, true);
                for line in err.lines().take(8) {
                    m.add(root, &line.chars().take(120).collect::<String>(), None, true);
                }
                m.separator(root);
            }
            m.fill(root, &r.output.body, &mut |b64, kind| {
                let img = images.get(b64, scale)?;
                Some(match kind {
                    image::Kind::Color => (*img).clone(),
                    image::Kind::Template => img.tinted(fg),
                })
            });
            if !r.output.body.is_empty() {
                m.separator(root);
            }
            let secs = r.at.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            m.add(root, &format!("Updated {}", local_hms(secs)), None, true);
        }
        m.add(root, "Refresh", Some(Action::Refresh), false);
        m.add(root, "Open Plugin Folder", Some(Action::OpenFolder), false);
        m.separator(root);
        m.add_with(root, "Start at Login", Some(Action::ToggleAutostart), false, autostart::enabled_for_this_exe());
        m.add(root, "Quit Ledgebar", Some(Action::Quit), false);
        Some(m)
    }

    fn run(&mut self, idx: usize, action: Action) {
        let Some(key) = self.slots.get(idx).map(|s| s.key.clone()) else { return };
        match action {
            Action::Refresh => {
                if let Some(e) = self.entries.get(&key) {
                    e.plugin.refresh();
                }
            }
            Action::OpenFolder => open_path(&self.dir),
            Action::ToggleAutostart => autostart::set_for_this_exe(!autostart::enabled_for_this_exe()),
            Action::Quit => unsafe {
                let _ = DestroyWindow(self.hwnd);
            },
            Action::Plugin(params) => {
                let get = |k: &str| params.iter().find(|(pk, _)| pk == k).map(|(_, v)| v.clone());
                if let Some(href) = get("href") {
                    open_url(&href);
                }
                if let Some(e) = self.entries.get(&key) {
                    plugin::run_shell_action(&params, &e.plugin.path, self.dark);
                }
                if get("refresh").as_deref() == Some("true") {
                    if let Some(e) = self.entries.get(&key) {
                        e.plugin.refresh();
                    }
                }
            }
        }
    }
}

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

fn show_menus_until_closed(hwnd: HWND, mut idx: usize) {
    loop {
        let prepared = with_app(|app| {
            app.open_menu = Some(idx);
            app.hover = None;
            app.render();
            let x0 = app.slots.get(idx)?.x0;
            Some((app.build_menu(idx)?, app.origin.0 + x0, app.origin.1))
        })
        .flatten();
        let Some((menu, x, y)) = prepared else { break };
        // 借用を手放してから表示する。TrackPopupMenuEx は自前のメッセージループで wndproc を呼び続けるため
        match menu.track(hwnd, x, y, idx) {
            Outcome::SwitchTo(next) => idx = next,
            Outcome::Chose(action) => {
                with_app(|app| {
                    app.open_menu = None;
                    app.render();
                    app.run(idx, action);
                });
                return;
            }
            Outcome::Dismissed => break,
        }
    }
    with_app(|app| {
        app.open_menu = None;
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
                let idx = app.slot_at(x);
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
            let x = (lparam.0 & 0xffff) as i16 as i32;
            let idx = with_app(|app| app.slot_at(x)).flatten();
            if let Some(i) = idx {
                show_menus_until_closed(hwnd, i);
            }
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_MEASUREITEM if menu_draw::on_measure(lparam) => LRESULT(1),
        WM_DRAWITEM if menu_draw::on_draw(lparam) => LRESULT(1),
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

fn another_instance_running() -> bool {
    unsafe { CreateMutexW(None, false, w!("Local\\ledgebar")).is_ok() && GetLastError() == ERROR_ALREADY_EXISTS }
}

fn stop_plugins() {
    APP.with(|a| a.borrow_mut().take());
}

fn main() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if another_instance_running() {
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
        create_plugin_dir_with_examples(&dir);
        shortcut::create_once_then_repoint();
        let (tx, rx) = mpsc::channel();
        let app = App {
            hwnd,
            dir,
            dark,
            entries: BTreeMap::new(),
            tx,
            rx,
            renderer: Renderer::new()?,
            images: image::Cache::default(),
            widths: layout::StickyWidths::default(),
            hover: None,
            open_menu: None,
            tracking_leave: false,
            cycle: 0,
            next_cycle: Instant::now() + CYCLE,
            next_scan: Instant::now() + RESCAN,
            taskbar: HWND::default(),
            visible: false,
            origin: (0, 0),
            slots: vec![],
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
        stop_plugins();
    }
    Ok(())
}
