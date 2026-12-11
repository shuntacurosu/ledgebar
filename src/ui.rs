//! Shared pieces of Ledgebar's ordinary windows (plugin settings, plugin browser): the message font,
//! dark-mode colors, child controls, and dialog keyboard handling.

use std::cell::RefCell;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::SetWindowTheme;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, SystemParametersInfoForDpi};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

const DARK_BG: (u8, u8, u8) = (32, 32, 32);
const DARK_FIELD: (u8, u8, u8) = (45, 45, 45);

type Brushes = Option<(HBRUSH, HBRUSH)>;

thread_local! {
    /// Each open window and its dark-mode brushes, kept apart from the window's own state so painting
    /// works even while that state is busy (a message box inside a click handler pumps messages).
    static DIALOGS: RefCell<Vec<(HWND, Brushes)>> = const { RefCell::new(Vec::new()) };
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn rgb((r, g, b): (u8, u8, u8)) -> COLORREF {
    COLORREF(r as u32 | (g as u32) << 8 | (b as u32) << 16)
}

/// Lets Tab, Enter and Esc work in Ledgebar's windows; call it for every message before dispatching.
pub fn take_dialog_message(msg: &MSG) -> bool {
    // Copied out first: IsDialogMessageW can run Save, which destroys a window and edits DIALOGS
    let windows: Vec<HWND> = DIALOGS.with(|d| d.borrow().iter().map(|(h, _)| *h).collect());
    windows.into_iter().any(|h| unsafe { IsDialogMessageW(h, msg) }.as_bool())
}

/// Handles the WM_CTLCOLOR* and WM_ERASEBKGND messages of a window opened with `open`, in dark mode.
pub fn paint_message(hwnd: HWND, msg: u32, wparam: WPARAM) -> Option<LRESULT> {
    let (bg, field) = DIALOGS.with(|d| d.borrow().iter().find(|(h, _)| *h == hwnd).and_then(|(_, b)| *b))?;
    let dc = HDC(wparam.0 as *mut _);
    match msg {
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX | WM_CTLCOLORBTN | WM_CTLCOLORDLG => {
            let is_field = matches!(msg, WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX);
            unsafe {
                SetTextColor(dc, rgb((255, 255, 255)));
                SetBkColor(dc, rgb(if is_field { DARK_FIELD } else { DARK_BG }));
            }
            Some(LRESULT((if is_field { field } else { bg }).0 as isize))
        }
        WM_ERASEBKGND => {
            let mut rc = RECT::default();
            unsafe {
                let _ = GetClientRect(hwnd, &mut rc);
                FillRect(dc, &rc, bg);
            }
            Some(LRESULT(1))
        }
        _ => None,
    }
}

/// A top-level window's look and lifetime: register it with `open`, call `on_destroy` from WM_DESTROY.
pub struct Frame {
    pub hwnd: HWND,
    pub font: HFONT,
    pub scale: f32,
    dark: Option<(HBRUSH, HBRUSH)>,
}

impl Frame {
    pub fn px(&self, v: i32) -> i32 {
        (v as f32 * self.scale).round() as i32
    }

    pub fn child(&self, class: PCWSTR, text: &str, style: u32, rect: (i32, i32, i32, i32), id: usize) -> HWND {
        let t = wide(text);
        unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let c = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                PCWSTR(t.as_ptr()),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
                rect.0,
                rect.1,
                rect.2,
                rect.3,
                Some(self.hwnd),
                Some(HMENU(id as *mut _)),
                Some(hinst.into()),
                None,
            )
            .unwrap_or_default();
            SendMessageW(c, WM_SETFONT, Some(WPARAM(self.font.0 as usize)), Some(LPARAM(1)));
            if self.dark.is_some() {
                let theme = if class == w!("EDIT") || class == w!("COMBOBOX") || class == w!("LISTBOX") {
                    w!("DarkMode_CFD")
                } else {
                    w!("DarkMode_Explorer")
                };
                let _ = SetWindowTheme(c, theme, PCWSTR::null());
            }
            c
        }
    }

    pub fn on_destroy(&self) {
        DIALOGS.with(|d| d.borrow_mut().retain(|(h, _)| *h != self.hwnd));
        unsafe {
            let _ = DeleteObject(self.font.into());
            if let Some((a, b)) = self.dark {
                let _ = DeleteObject(a.into());
                let _ = DeleteObject(b.into());
            }
        }
    }
}

/// A captioned window of the given client size, centered on the monitor under the cursor.
pub fn open(class: PCWSTR, wndproc: WNDPROC, title: &str, client: (i32, i32), dark: bool, scale: f32) -> Option<Frame> {
    let dpi = (96.0 * scale).round() as u32;
    unsafe {
        let hinst = GetModuleHandleW(None).ok()?;
        let wc = WNDCLASSW {
            lpfnWndProc: wndproc,
            hInstance: hinst.into(),
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            // Static labels paint COLOR_BTNFACE behind their text in light mode; match it
            hbrBackground: GetSysColorBrush(COLOR_BTNFACE),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU;
        let mut frame = RECT { left: 0, top: 0, right: client.0, bottom: client.1 };
        let _ = AdjustWindowRectExForDpi(&mut frame, style, false, WINDOW_EX_STYLE(0), dpi);
        let (w, h) = (frame.right - frame.left, frame.bottom - frame.top);
        let work = work_area_at_cursor();
        let t = wide(title);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            PCWSTR(t.as_ptr()),
            style,
            (work.left + work.right - w) / 2,
            (work.top + work.bottom - h) / 2,
            w,
            h,
            None,
            None,
            Some(hinst.into()),
            None,
        )
        .ok()?;
        if dark {
            let on = BOOL::from(true);
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &on as *const _ as *const _, 4);
        }
        let mut ncm = NONCLIENTMETRICSW { cbSize: std::mem::size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
        let _ = SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS.0, ncm.cbSize, Some(&mut ncm as *mut _ as *mut _), 0, dpi);
        let font = CreateFontIndirectW(&ncm.lfMessageFont);
        let dark = dark.then(|| (CreateSolidBrush(rgb(DARK_BG)), CreateSolidBrush(rgb(DARK_FIELD))));
        DIALOGS.with(|d| d.borrow_mut().push((hwnd, dark)));
        Some(Frame { hwnd, font, scale, dark })
    }
}

fn work_area_at_cursor() -> RECT {
    let mut p = POINT::default();
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let _ = GetCursorPos(&mut p);
        let _ = GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTOPRIMARY), &mut mi);
    }
    mi.rcWork
}

pub fn text_of(hwnd: HWND) -> String {
    unsafe {
        let n = GetWindowTextLengthW(hwnd) as usize;
        let mut buf = vec![0u16; n + 1];
        let got = GetWindowTextW(hwnd, &mut buf) as usize;
        String::from_utf16_lossy(&buf[..got])
    }
}

pub fn set_text(hwnd: HWND, text: &str) {
    let t = wide(text);
    unsafe {
        let _ = SetWindowTextW(hwnd, PCWSTR(t.as_ptr()));
    }
}
