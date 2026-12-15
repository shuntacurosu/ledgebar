//! Browse Plugins: lists Ledgebar's own Windows plugins, then xbar-plugins from GitHub, shows a
//! plugin's metadata and what may stop it on Windows, and installs it into the plugin folder after the
//! user confirms. Network use happens only here, on the user's request (README, Privacy). Fetches run on worker threads; their results come
//! back through a channel and WM_APP_FETCHED.

use crate::catalog::{self, Entry};
use crate::plugin::{self, Schedule};
use crate::ui::{self, Frame};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

const WM_APP_FETCHED: u32 = WM_APP + 20;
const ID_SEARCH: usize = 10;
const ID_LIST: usize = 11;
const ID_VIEW: usize = 12;
const ID_INSTALL: usize = 13;
const ID_CLOSE: usize = 2;
const CLIENT_PX_AT_96DPI: (i32, i32) = (780, 520);
const MARGIN_PX_AT_96DPI: i32 = 12;
const LIST_W_PX_AT_96DPI: i32 = 320;
const ROW_PX_AT_96DPI: i32 = 26;
const BUTTON_W_PX_AT_96DPI: i32 = 120;
/// winuser.h list box and edit notifications and messages not exported with the features in use.
const LBS_NOTIFY: u32 = 0x0001;
const LBS_NOINTEGRALHEIGHT: u32 = 0x0100;
const LBN_SELCHANGE: usize = 1;
const EN_CHANGE: usize = 0x0300;

enum Fetched {
    List(std::result::Result<Vec<Entry>, String>),
    Source(String, std::result::Result<String, String>),
}

struct Window {
    frame: Frame,
    dir: PathBuf,
    on_installed: Box<dyn Fn(&Path)>,
    tx: Sender<Fetched>,
    rx: Receiver<Fetched>,
    all: Vec<Entry>,
    shown: Vec<usize>,
    sources: HashMap<String, std::result::Result<String, String>>,
    selected: Option<usize>,
    search: HWND,
    list: HWND,
    details: HWND,
    status: HWND,
    install: HWND,
    view: HWND,
}

thread_local! {
    static OPEN: RefCell<Option<Window>> = const { RefCell::new(None) };
    static LIST_CACHE: RefCell<Option<Vec<Entry>>> = const { RefCell::new(None) };
}

fn interval_text(name: &str) -> String {
    match plugin::schedule_from_name(name) {
        Schedule::OnDemand => "only when you choose Refresh".into(),
        Schedule::Every(d) => {
            let s = d.as_secs();
            let (n, unit) = match s {
                s if s % 86_400 == 0 => (s / 86_400, "day"),
                s if s % 3_600 == 0 => (s / 3_600, "hour"),
                s if s % 60 == 0 => (s / 60, "minute"),
                s => (s, "second"),
            };
            if n == 1 { format!("every {unit}") } else { format!("every {n} {unit}s") }
        }
    }
}

fn fetch(hwnd: HWND, tx: &Sender<Fetched>, job: impl FnOnce() -> Fetched + Send + 'static) {
    let (tx, hwnd) = (tx.clone(), hwnd.0 as isize);
    std::thread::spawn(move || {
        if tx.send(job()).is_ok() {
            unsafe {
                let _ = PostMessageW(Some(HWND(hwnd as *mut _)), WM_APP_FETCHED, WPARAM(0), LPARAM(0));
            }
        }
    });
}

pub fn open(dir: &Path, dark: bool, scale: f32, on_installed: Box<dyn Fn(&Path)>) {
    if let Some(hwnd) = OPEN.with(|o| o.borrow().as_ref().map(|w| w.frame.hwnd)) {
        unsafe {
            let _ = SetForegroundWindow(hwnd);
        }
        return;
    }
    let px = |v: i32| (v as f32 * scale).round() as i32;
    let client = (px(CLIENT_PX_AT_96DPI.0), px(CLIENT_PX_AT_96DPI.1));
    let Some(frame) = ui::open(w!("LedgebarBrowser"), Some(wndproc), "Browse plugins - Ledgebar", client, dark, scale) else {
        return;
    };
    let (m, row, list_w, bw) = (frame.px(MARGIN_PX_AT_96DPI), frame.px(ROW_PX_AT_96DPI), frame.px(LIST_W_PX_AT_96DPI), frame.px(BUTTON_W_PX_AT_96DPI));
    let search = frame.child(w!("EDIT"), "", WS_TABSTOP.0 | WS_BORDER.0 | ES_AUTOHSCROLL as u32, (m, m, list_w, row), ID_SEARCH);
    let list_style = WS_TABSTOP.0 | WS_BORDER.0 | WS_VSCROLL.0 | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT;
    let list = frame.child(w!("LISTBOX"), "", list_style, (m, m + row + m / 2, list_w, client.1 - 3 * m - 2 * row - m / 2), ID_LIST);
    let right = m + list_w + m;
    let details_style = WS_BORDER.0 | WS_VSCROLL.0 | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32;
    let details = frame.child(w!("EDIT"), "", details_style, (right, m, client.0 - right - m, client.1 - 3 * m - row), 0);
    let by = client.1 - m - row;
    let status = frame.child(w!("STATIC"), "Loading the plugin list from GitHub…", 0, (m, by + frame.px(4), list_w, row), 0);
    let view = frame.child(w!("BUTTON"), "View on GitHub", WS_TABSTOP.0 | WS_DISABLED.0, (client.0 - m - 3 * bw - 2 * m / 2, by, bw, row), ID_VIEW);
    let install = frame.child(w!("BUTTON"), "Install…", WS_TABSTOP.0 | WS_DISABLED.0 | BS_DEFPUSHBUTTON as u32, (client.0 - m - 2 * bw - m / 2, by, bw, row), ID_INSTALL);
    frame.child(w!("BUTTON"), "Close", WS_TABSTOP.0, (client.0 - m - bw, by, bw, row), ID_CLOSE);
    ui::set_text(details, "Pick a plugin on the left to see what it does and whether it runs on Windows.\r\n\r\nThe ones under Ledgebar for Windows come with Ledgebar. The rest come from github.com/matryer/xbar-plugins and belong to their authors.");
    let hwnd = frame.hwnd;
    let (tx, rx) = mpsc::channel();
    let cached = LIST_CACHE.with(|c| c.borrow().clone());
    match cached {
        Some(list) => {
            let _ = tx.send(Fetched::List(Ok(list)));
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_APP_FETCHED, WPARAM(0), LPARAM(0));
            }
        }
        None => fetch(hwnd, &tx, || Fetched::List(catalog::fetch_list())),
    }
    let bundled = catalog::bundled();
    let sources = bundled.iter().filter_map(|e| Some((e.path.clone(), Ok(e.bundled?.source.to_string())))).collect();
    let mut window = Window {
        frame,
        dir: dir.to_path_buf(),
        on_installed,
        tx,
        rx,
        all: bundled,
        shown: vec![],
        sources,
        selected: None,
        search,
        list,
        details,
        status,
        install,
        view,
    };
    window.refilter();
    ui::set_text(status, "Loading the plugin list from GitHub…");
    OPEN.with(|o| *o.borrow_mut() = Some(window));
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(search));
    }
}

impl Window {
    fn refilter(&mut self) {
        let query = ui::text_of(self.search).to_lowercase();
        self.shown = (0..self.all.len()).filter(|&i| self.all[i].path.to_lowercase().contains(&query)).collect();
        unsafe {
            SendMessageW(self.list, LB_RESETCONTENT, None, None);
            for &i in &self.shown {
                let t = ui::wide(&self.all[i].path);
                SendMessageW(self.list, LB_ADDSTRING, None, Some(LPARAM(t.as_ptr() as isize)));
            }
        }
        self.selected = None;
        self.show_details();
        ui::set_text(self.status, &format!("{} of {} plugins", self.shown.len(), self.all.len()));
    }

    fn select(&mut self) {
        let row = unsafe { SendMessageW(self.list, LB_GETCURSEL, None, None).0 };
        self.selected = usize::try_from(row).ok().and_then(|r| self.shown.get(r).copied());
        if let Some(e) = self.selected.map(|i| self.all[i].clone()) {
            if !self.sources.contains_key(&e.path) {
                let path = e.path.clone();
                fetch(self.frame.hwnd, &self.tx, move || Fetched::Source(path, catalog::fetch_source(&e)));
            }
        }
        self.show_details();
    }

    fn show_details(&self) {
        let enable = |h: HWND, on: bool| unsafe {
            let _ = EnableWindow(h, on);
        };
        let Some(e) = self.selected.map(|i| &self.all[i]) else {
            enable(self.install, false);
            enable(self.view, false);
            return;
        };
        enable(self.view, true);
        let mut text = format!("{}\r\nRuns {}.\r\n\r\n", e.path, interval_text(e.file_name()));
        match self.sources.get(&e.path) {
            None => text.push_str("Loading…"),
            Some(Err(err)) => text.push_str(&format!("Couldn't load it: {err}")),
            Some(Ok(source)) => {
                let m = catalog::meta(source);
                text = format!("{}\r\n", if m.title.is_empty() { e.file_name() } else { &m.title });
                if !m.author.is_empty() {
                    text.push_str(&format!("by {}\r\n", m.author));
                }
                if !m.desc.is_empty() {
                    text.push_str(&format!("\r\n{}\r\n", m.desc));
                }
                text.push_str(&format!("\r\n{}\r\nRuns {}.\r\n", e.path, interval_text(e.file_name())));
                if !m.dependencies.is_empty() {
                    text.push_str(&format!("Dependencies: {}\r\n", m.dependencies));
                }
                let hints = catalog::hints(e, source);
                if hints.is_empty() {
                    text.push_str("\r\nNothing in it looks macOS-only.\r\n");
                }
                for (blocking, h) in hints {
                    text.push_str(&format!("\r\n{} {h}", if blocking { "✖" } else { "•" }));
                }
            }
        }
        ui::set_text(self.details, &text);
        enable(self.install, matches!(self.sources.get(&e.path), Some(Ok(_))));
    }

    fn install(&mut self) {
        let Some(e) = self.selected.map(|i| self.all[i].clone()) else { return };
        let Some(Ok(source)) = self.sources.get(&e.path).cloned() else { return };
        let name = e.file_name().to_string();
        let warnings: Vec<String> = catalog::hints(&e, &source).into_iter().map(|(b, h)| format!("{} {h}", if b { "✖" } else { "•" })).collect();
        let mut question = format!(
            "Install {name}?\n\nIt will run on this PC {}. Only install plugins you trust; View on GitHub shows its source.",
            interval_text(&name)
        );
        if !warnings.is_empty() {
            question.push_str(&format!("\n\n{}", warnings.join("\n")));
        }
        if !confirm(self.frame.hwnd, &question) {
            return;
        }
        let target = self.dir.join(&name);
        if target.exists() && !confirm(self.frame.hwnd, &format!("{name} is already in your plugin folder. Replace it?")) {
            return;
        }
        match std::fs::write(&target, source.as_bytes()) {
            Ok(()) => {
                ui::set_text(self.status, &format!("Installed {name}. It appears on the taskbar in a few seconds."));
                (self.on_installed)(&target);
            }
            Err(err) => ui::set_text(self.status, &format!("Couldn't write {name}: {err}")),
        }
    }

    fn drain(&mut self) {
        while let Ok(f) = self.rx.try_recv() {
            match f {
                Fetched::List(Ok(list)) => {
                    LIST_CACHE.with(|c| *c.borrow_mut() = Some(list.clone()));
                    self.all = catalog::bundled().into_iter().chain(list).collect();
                    self.refilter();
                }
                Fetched::List(Err(err)) => {
                    let limit = if err.contains("HTTP 403") { " GitHub allows 60 list requests an hour; try again later." } else { "" };
                    ui::set_text(self.status, &format!("Couldn't load the list: {err}.{limit}"));
                }
                Fetched::Source(path, result) => {
                    self.sources.insert(path, result);
                    self.show_details();
                }
            }
        }
    }
}

fn confirm(owner: HWND, text: &str) -> bool {
    let t = ui::wide(text);
    unsafe { MessageBoxW(Some(owner), PCWSTR(t.as_ptr()), w!("Ledgebar"), MB_YESNO | MB_ICONQUESTION) == IDYES }
}

fn with_window(f: impl FnOnce(&mut Window)) {
    // Taken out while it runs: a message box inside `f` pumps messages back into wndproc
    let Some(mut w) = OPEN.with(|o| o.borrow_mut().take()) else { return };
    f(&mut w);
    if unsafe { IsWindow(Some(w.frame.hwnd)) }.as_bool() {
        OPEN.with(|o| *o.borrow_mut() = Some(w));
    } else {
        w.frame.on_destroy();
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(r) = ui::paint_message(hwnd, msg, wparam) {
        return r;
    }
    match msg {
        WM_APP_FETCHED => {
            with_window(Window::drain);
            LRESULT(0)
        }
        WM_COMMAND => {
            let (id, code) = (wparam.0 & 0xffff, (wparam.0 >> 16) & 0xffff);
            match (id, code) {
                (ID_SEARCH, EN_CHANGE) => with_window(Window::refilter),
                (ID_LIST, LBN_SELCHANGE) => with_window(Window::select),
                (ID_VIEW, _) => with_window(|w| {
                    if let Some(e) = w.selected.map(|i| &w.all[i]) {
                        crate::open_url(&e.page_url());
                    }
                }),
                (ID_INSTALL, _) => with_window(Window::install),
                (ID_CLOSE, _) => unsafe {
                    let _ = DestroyWindow(hwnd);
                },
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            // While with_window holds the state, it cleans up itself once IsWindow turns false
            if let Some(w) = OPEN.with(|o| o.borrow_mut().take()) {
                w.frame.on_destroy();
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests {
    use super::interval_text;

    #[test]
    fn intervals_read_as_words() {
        assert_eq!(interval_text("a.5m.sh"), "every 5 minutes");
        assert_eq!(interval_text("a.1h.py"), "every hour");
        assert_eq!(interval_text("a.30s.js"), "every 30 seconds");
        assert_eq!(interval_text("a.sh"), "only when you choose Refresh");
    }
}
