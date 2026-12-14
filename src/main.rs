//! Windows のトレイアイコンは文字を出せないので、タスクバーごとに、それを owner にした最前面の
//! layered ウィンドウを通知領域（2 枚目以降のタスクバーでは時計）の左に重ね、プラグインの 1 行目を描く。
//! 所有されたウィンドウは常に owner より上に置かれるので、タスクバーをクリックしても潜らない。

#![windows_subsystem = "windows"]
// match の腕に未 import の定数名を書くと、何にでも一致する変数束縛になって以降の腕が全部死ぬ。
#![deny(unreachable_patterns, non_snake_case)]

mod ansi;
mod autostart;
mod bar;
mod css_colors;
mod emoji;
mod image;
mod layout;
mod menu;
mod menu_draw;
mod parse;
mod plugin;
mod render;
mod settings;
mod ui;
mod json;
mod net;
mod catalog;
mod browser;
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
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

const WM_APP_RESULTS: u32 = WM_APP + 1;
const TIMER_TICK: usize = 1;
const TICK_MS: u32 = 500;
const CYCLE: Duration = Duration::from_secs(5);
const RESCAN: Duration = Duration::from_secs(3);
/// Other always-on-top windows can cover the bar; re-raising every tick cost CPU for nothing.
const RAISE: Duration = Duration::from_secs(2);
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
    styles: Vec<ansi::Style>,
}

impl Label {
    fn font(&self) -> Font<'_> {
        Font { family: self.family.as_deref(), size_pt: self.size_pt, styles: &self.styles }
    }
}

struct Slot {
    key: String,
    x0: i32,
    x1: i32,
}

struct Bar {
    taskbar: HWND,
    hwnd: HWND,
    widths: layout::StickyWidths,
    hover: Option<usize>,
    tracking_leave: bool,
    visible: bool,
    origin: (i32, i32),
    height: i32,
    slots: Vec<Slot>,
    /// What was last drawn; the tick re-renders twice a second, and redrawing the same frame cost
    /// 2.7 % of a core with three taskbars.
    drawn: Option<u64>,
}

impl Bar {
    fn scale(&self) -> f32 {
        let dpi = unsafe { GetDpiForWindow(self.taskbar) };
        if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 }
    }

    fn hit_map(&self) -> HitMap {
        HitMap {
            left: self.origin.0,
            top: self.origin.1,
            height: self.height,
            slots: self.slots.iter().map(|s| (s.x0, s.x1)).collect(),
        }
    }

    fn slot_at(&self, x: i32) -> Option<usize> {
        self.slots.iter().position(|s| s.x0 <= x && x < s.x1)
    }

    fn index_at_screen(&self, p: POINT) -> Option<usize> {
        self.hit_map().hit(p.x, p.y)
    }

    fn hide(&mut self) {
        self.drawn = None;
        if self.visible {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.visible = false;
        }
    }
}

struct App {
    /// Message-only window: the timer, plugin results and Quit. Bars come and go with monitors.
    hwnd: HWND,
    dir: PathBuf,
    dark: bool,
    entries: PluginsByFileName,
    tx: Sender<(PathBuf, RunResult)>,
    rx: Receiver<(PathBuf, RunResult)>,
    renderer: Renderer,
    images: image::Cache,
    bars: Vec<Bar>,
    trays: bar::TrayFinder,
    taskbar_moves: Option<(u32, HWINEVENTHOOK)>,
    open_menu: Option<(HWND, usize)>,
    cycle: usize,
    next_cycle: Instant,
    next_scan: Instant,
    next_raise: Instant,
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

fn fullscreen_on_monitor_of(taskbar: HWND) -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_invalid() {
            return false;
        }
        let mut cls = [0u16; 64];
        let n = GetClassNameW(fg, &mut cls) as usize;
        let cls = String::from_utf16_lossy(&cls[..n]);
        if matches!(cls.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
            return false;
        }
        MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST) == MonitorFromWindow(taskbar, MONITOR_DEFAULTTONEAREST)
            && bar::window_rect(fg) == bar::monitor_rect(fg)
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

pub(crate) fn open_url(url: &str) {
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

const CLASS: PCWSTR = w!("LedgebarWindow");

fn create_bar_window(taskbar: HWND) -> Option<HWND> {
    unsafe {
        let hinst = GetModuleHandleW(None).ok()?;
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            CLASS,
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
        )
        .ok()?;
        SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, taskbar.0 as isize);
        Some(hwnd)
    }
}

/// Explorer moves an auto-hidden taskbar in steps; following each move keeps the bar on it.
unsafe extern "system" fn on_location_change(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if id_object == OBJID_WINDOW.0 {
        with_app(|app| {
            if app.bars.iter().any(|b| b.taskbar == hwnd) {
                app.render();
            }
        });
    }
}

impl App {
    fn sync_bars(&mut self) {
        let taskbars = bar::taskbars();
        let (gone, kept): (Vec<Bar>, Vec<Bar>) =
            std::mem::take(&mut self.bars).into_iter().partition(|b| !taskbars.contains(&b.taskbar));
        for b in gone {
            unsafe {
                let _ = DestroyWindow(b.hwnd);
            }
        }
        self.bars = kept;
        for tb in &taskbars {
            if !self.bars.iter().any(|b| b.taskbar == *tb) {
                if let Some(hwnd) = create_bar_window(*tb) {
                    self.bars.push(Bar {
                        taskbar: *tb,
                        hwnd,
                        widths: layout::StickyWidths::default(),
                        hover: None,
                        tracking_leave: false,
                        visible: false,
                        origin: (0, 0),
                        height: 0,
                        slots: vec![],
                        drawn: None,
                    });
                }
            }
        }
        self.trays.watch(taskbars.get(1..).unwrap_or_default());
        self.watch_taskbar_moves(taskbars.first().copied());
    }

    fn watch_taskbar_moves(&mut self, primary: Option<HWND>) {
        let mut pid = 0;
        if let Some(tb) = primary {
            unsafe { GetWindowThreadProcessId(tb, Some(&mut pid)) };
        }
        if self.taskbar_moves.map(|(p, _)| p) == Some(pid) || pid == 0 {
            return;
        }
        if let Some((_, h)) = self.taskbar_moves.take() {
            unsafe {
                let _ = UnhookWinEvent(h);
            }
        }
        let hook = unsafe {
            SetWinEventHook(
                EVENT_OBJECT_LOCATIONCHANGE,
                EVENT_OBJECT_LOCATIONCHANGE,
                None,
                Some(on_location_change),
                pid,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        if !hook.is_invalid() {
            self.taskbar_moves = Some((pid, hook));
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
            for b in &mut self.bars {
                b.widths.forget(k);
            }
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
                styles: vec![],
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
            size_pt: h.size_pt(),
            styles: h.styles.clone(),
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
        let labels: Vec<Label> = self.entries.iter().filter_map(|(k, e)| self.label(k, e)).collect();
        let mut bars = std::mem::take(&mut self.bars);
        for b in &mut bars {
            self.render_bar(b, &labels);
        }
        self.bars = bars;
    }

    fn render_bar(&mut self, b: &mut Bar, labels: &[Label]) {
        let tb = bar::window_rect(b.taskbar);
        let height = tb.bottom - tb.top;
        let shown = bar::visible_height(tb, bar::monitor_rect(b.taskbar));
        if !unsafe { IsWindow(Some(b.taskbar)) }.as_bool() || shown < 8 || fullscreen_on_monitor_of(b.taskbar) {
            b.hide();
            return;
        }
        let scale = b.scale();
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
        let spans: Vec<Span> = b.widths.arrange(&needs);
        let width = spans.last().map_or(0.0, |s| s.x1).ceil() as i32;
        b.origin = layout::origin(self.trays.tray_left(b.taskbar), tb.top, width, (MARGIN_PX * scale) as i32);
        b.height = height;
        b.slots = labels
            .iter()
            .zip(&spans)
            .map(|(l, s)| Slot { key: l.key.clone(), x0: s.x0 as i32, x1: s.x1 as i32 })
            .collect();
        let pressed = self.open_menu.filter(|(h, _)| *h == b.hwnd).map(|(_, i)| i);
        if pressed.is_some() {
            HITMAP.with(|h| *h.borrow_mut() = b.hit_map());
        }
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
                bg: if Some(i) == pressed {
                    Bg::Pressed
                } else if Some(i) == b.hover {
                    Bg::Hover
                } else {
                    Bg::None
                },
            })
            .collect();
        let frame = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            for l in labels {
                let image = l.image.as_ref().map(|(b64, kind)| (b64, matches!(kind, image::Kind::Template)));
                (&l.key, &l.text, l.color, image, &l.family, l.size_pt.map(f32::to_bits), &l.styles).hash(&mut h);
            }
            spans.iter().for_each(|s| (s.x0.to_bits(), s.x1.to_bits()).hash(&mut h));
            (b.origin, width, height, pressed, b.hover, self.dark, scale.to_bits()).hash(&mut h);
            h.finish()
        };
        if b.visible && b.drawn == Some(frame) {
            return;
        }
        if self.renderer.draw_and_place(b.hwnd, b.origin, (width, height), &cells, self.dark, scale).is_ok() {
            b.drawn = Some(frame);
        }
        if !b.visible {
            unsafe {
                let _ = ShowWindow(b.hwnd, SW_SHOWNOACTIVATE);
            }
            b.visible = true;
        }
    }

    fn bar_mut(&mut self, hwnd: HWND) -> Option<&mut Bar> {
        self.bars.iter_mut().find(|b| b.hwnd == hwnd)
    }

    fn set_hover(&mut self, hwnd: HWND, idx: Option<usize>) {
        let Some(b) = self.bar_mut(hwnd) else { return };
        if idx != b.hover {
            b.hover = idx;
            self.render();
        }
    }

    fn tick(&mut self) {
        self.drain();
        self.sync_bars();
        self.render();
        if Instant::now() >= self.next_raise {
            self.next_raise = Instant::now() + RAISE;
            self.keep_bars_on_top();
        }
        if Instant::now() >= self.next_scan {
            self.next_scan = Instant::now() + RESCAN;
            self.scan();
        }
        self.clear_stale_hover();
    }

    fn keep_bars_on_top(&self) {
        for b in self.bars.iter().filter(|b| b.visible) {
            unsafe {
                let _ = SetWindowPos(b.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }

    fn clear_stale_hover(&mut self) {
        let p = cursor_pos();
        let mut changed = false;
        for b in &mut self.bars {
            if b.hover.is_some() && b.index_at_screen(p).is_none() {
                b.hover = None;
                changed = true;
            }
        }
        if changed {
            self.render();
        }
    }

    fn build_menu(&mut self, hwnd: HWND, idx: usize) -> Option<(Menu, String)> {
        let fg = self.fg();
        let b = self.bars.iter().find(|b| b.hwnd == hwnd)?;
        let scale = b.scale();
        let key = b.slots.get(idx)?.key.clone();
        let e = self.entries.get(&key)?;
        let images = &mut self.images;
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
        let has_settings = !vars::declared(&std::fs::read_to_string(&e.plugin.path).unwrap_or_default()).is_empty();
        if has_settings {
            m.add(root, "Plugin Settings…", Some(Action::Settings), false);
        }
        m.add(root, "Refresh", Some(Action::Refresh), false);
        m.add(root, "Open Plugin Folder", Some(Action::OpenFolder), false);
        m.add(root, "Browse Plugins…", Some(Action::Browse), false);
        m.separator(root);
        m.add_with(root, "Start at Login", Some(Action::ToggleAutostart), false, autostart::enabled_for_this_exe());
        m.add(root, "Quit Ledgebar", Some(Action::Quit), false);
        Some((m, key))
    }

    fn run(&mut self, key: &str, action: Action) {
        match action {
            Action::Refresh => {
                if let Some(e) = self.entries.get(key) {
                    e.plugin.refresh();
                }
            }
            Action::Settings => {
                let Some(e) = self.entries.get(key) else { return };
                let scale = self.bars.first().map_or(1.0, Bar::scale);
                let key = key.to_string();
                let refresh = move || {
                    with_app(|app| {
                        if let Some(e) = app.entries.get(&key) {
                            e.plugin.refresh();
                        }
                    });
                };
                settings::open(&e.plugin.path, self.dark, scale, Box::new(refresh));
            }
            Action::OpenFolder => open_path(&self.dir),
            Action::Browse => {
                let (dark, scale) = (self.dark, self.bars.first().map_or(1.0, Bar::scale));
                let installed = move |path: &Path| {
                    with_app(App::scan);
                    let Some(name) = path.file_name().and_then(|n| n.to_str()).map(String::from) else { return };
                    let refresh = move || {
                        with_app(|app| {
                            if let Some(e) = app.entries.get(&name) {
                                e.plugin.refresh();
                            }
                        });
                    };
                    settings::open(path, dark, scale, Box::new(refresh));
                };
                browser::open(&self.dir, dark, scale, Box::new(installed));
            }
            Action::ToggleAutostart => autostart::set_for_this_exe(!autostart::enabled_for_this_exe()),
            Action::Quit => unsafe {
                let _ = DestroyWindow(self.hwnd);
            },
            Action::Plugin(params) => {
                let get = |k: &str| params.iter().find(|(pk, _)| pk == k).map(|(_, v)| v.clone());
                if let Some(href) = get("href") {
                    open_url(&href);
                }
                if let Some(e) = self.entries.get(key) {
                    plugin::run_shell_action(&params, &e.plugin.path, self.dark);
                }
                if get("refresh").as_deref() == Some("true") {
                    if let Some(e) = self.entries.get(key) {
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
            app.open_menu = Some((hwnd, idx));
            if let Some(b) = app.bar_mut(hwnd) {
                b.hover = None;
            }
            app.render();
            let b = app.bars.iter().find(|b| b.hwnd == hwnd)?;
            HITMAP.with(|h| *h.borrow_mut() = b.hit_map());
            let (x, y) = (b.origin.0 + b.slots.get(idx)?.x0, b.origin.1);
            let (menu, key) = app.build_menu(hwnd, idx)?;
            Some((menu, key, x, y))
        })
        .flatten();
        let Some((menu, key, x, y)) = prepared else { break };
        // 借用を手放してから表示する。TrackPopupMenuEx は自前のメッセージループで wndproc を呼び続けるため
        match menu.track(hwnd, x, y, idx) {
            Outcome::SwitchTo(next) => idx = next,
            Outcome::Chose(action) => {
                with_app(|app| {
                    app.open_menu = None;
                    app.render();
                    app.run(&key, action);
                });
                return;
            }
            Outcome::Dismissed => break,
        }
    }
    with_app(|app| {
        app.open_menu = None;
        let p = cursor_pos();
        if let Some(b) = app.bar_mut(hwnd) {
            b.hover = b.index_at_screen(p);
        }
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
                let Some(b) = app.bar_mut(hwnd) else { return };
                if !b.tracking_leave {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    unsafe {
                        let _ = TrackMouseEvent(&mut tme);
                    }
                    b.tracking_leave = true;
                }
                let x = (lparam.0 & 0xffff) as i16 as i32;
                let idx = b.slot_at(x);
                app.set_hover(hwnd, idx);
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            with_app(|app| {
                if let Some(b) = app.bar_mut(hwnd) {
                    b.tracking_leave = false;
                }
                app.set_hover(hwnd, None);
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            let x = (lparam.0 & 0xffff) as i16 as i32;
            let idx = with_app(|app| app.bar_mut(hwnd).and_then(|b| b.slot_at(x))).flatten();
            if let Some(i) = idx {
                show_menus_until_closed(hwnd, i);
            }
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_MEASUREITEM if menu_draw::on_measure(lparam) => LRESULT(1),
        WM_DRAWITEM if menu_draw::on_draw(lparam) => LRESULT(1),
        WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => {
            with_app(|app| {
                app.sync_bars();
                app.render();
            });
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_DESTROY => {
            if with_app(|app| app.hwnd == hwnd).unwrap_or(true) {
                unsafe { PostQuitMessage(0) };
            }
            LRESULT(0)
        }
        m if m == taskbar_created => {
            with_app(|app| {
                app.sync_bars();
                app.render();
            });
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

/// `ledgebar.exe --version` prints the version and exits 0 without starting the bar. winget's validation
/// runs every installed exe and wants exit code 0; run bare, a resident app with no main window is only
/// ever killed (-1), so moderators point the check at `--version` instead.
fn wants_version(mut args: impl Iterator<Item = String>) -> bool {
    args.any(|a| a == "--version")
}

fn main() -> Result<()> {
    if wants_version(std::env::args().skip(1)) {
        // A GUI-subsystem exe has no console: this reaches a pipe or a file (`ledgebar.exe --version | Write-Output`).
        println!("Ledgebar {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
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
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            w!("Ledgebar"),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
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
            bars: vec![],
            trays: bar::TrayFinder::start(),
            taskbar_moves: None,
            open_menu: None,
            cycle: 0,
            next_cycle: Instant::now() + CYCLE,
            next_scan: Instant::now() + RESCAN,
            next_raise: Instant::now(),
        };
        APP.with(|a| *a.borrow_mut() = Some(app));
        with_app(|app| {
            app.sync_bars();
            app.scan();
        });
        SetTimer(Some(hwnd), TIMER_TICK, TICK_MS, None);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if ui::take_dialog_message(&msg) {
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        stop_plugins();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::wants_version;

    fn args(a: &[&str]) -> impl Iterator<Item = String> {
        a.iter().map(|s| s.to_string()).collect::<Vec<_>>().into_iter()
    }

    #[test]
    fn version_flag_anywhere_but_not_bare_or_lookalikes() {
        assert!(wants_version(args(&["--version"])));
        assert!(wants_version(args(&["/foo", "--version"])));
        assert!(!wants_version(args(&[])));
        assert!(!wants_version(args(&["--versions", "-v", "version"])));
    }
}
