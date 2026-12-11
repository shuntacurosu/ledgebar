//! The settings window for a plugin's `<xbar.var>` variables. Saving writes `<plugin>.vars.json`
//! (vars::save), the file xbar's own settings write, and re-runs the plugin.
//! Themed checkboxes ignore WM_CTLCOLORSTATIC's text color, so each checkbox has no text and a
//! separate label beside it.

use crate::vars::{self, Declared};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{BST_CHECKED, SetWindowTheme};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, SystemParametersInfoForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

const CLASS: PCWSTR = w!("LedgebarSettings");
const ID_SAVE: usize = 1;
const ID_CANCEL: usize = 2;
const WIDTH_PX_AT_96DPI: i32 = 460;
const MARGIN_PX_AT_96DPI: i32 = 16;
const LABEL_PX_AT_96DPI: i32 = 20;
const CONTROL_PX_AT_96DPI: i32 = 26;
const GAP_PX_AT_96DPI: i32 = 12;
const BUTTON_W_PX_AT_96DPI: i32 = 88;
const BUTTON_H_PX_AT_96DPI: i32 = 28;
const DARK_BG: (u8, u8, u8) = (32, 32, 32);
const DARK_FIELD: (u8, u8, u8) = (45, 45, 45);
/// SS_CENTERIMAGE sits in the windows crate's Win32_System_SystemServices; this one constant
/// instead of that whole feature.
const SS_CENTERIMAGE: u32 = 0x0200;

struct Field {
    declared: Declared,
    control: HWND,
}

struct Window {
    hwnd: HWND,
    plugin: PathBuf,
    fields: Vec<Field>,
    on_saved: Box<dyn Fn()>,
    font: HFONT,
    dark: Option<(HBRUSH, HBRUSH)>,
}

thread_local! {
    static OPEN: RefCell<Vec<Window>> = const { RefCell::new(Vec::new()) };
}

fn rgb((r, g, b): (u8, u8, u8)) -> COLORREF {
    COLORREF(r as u32 | (g as u32) << 8 | (b as u32) << 16)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn label_text(d: &Declared) -> String {
    if d.description.is_empty() { d.name.clone() } else { format!("{} ({})", d.description, d.name) }
}

/// Lets Tab, Enter and Esc work in the window; call it for every message before dispatching.
pub fn take_dialog_message(msg: &MSG) -> bool {
    // Copied out first: IsDialogMessageW can run Save, which destroys the window and edits OPEN
    let windows: Vec<HWND> = OPEN.with(|o| o.borrow().iter().map(|w| w.hwnd).collect());
    windows.into_iter().any(|h| unsafe { IsDialogMessageW(h, msg) }.as_bool())
}

pub fn is_open_for(plugin: &Path) -> Option<HWND> {
    OPEN.with(|o| o.borrow().iter().find(|w| w.plugin == plugin).map(|w| w.hwnd))
}

pub fn open(plugin: &Path, dark: bool, scale: f32, on_saved: Box<dyn Fn()>) {
    if let Some(hwnd) = is_open_for(plugin) {
        unsafe {
            let _ = SetForegroundWindow(hwnd);
        }
        return;
    }
    let values = vars::current(plugin);
    if values.is_empty() {
        return;
    }
    let px = |v: i32| (v as f32 * scale).round() as i32;
    let dpi = (96.0 * scale).round() as u32;
    unsafe {
        let Ok(hinst) = GetModuleHandleW(None) else { return };
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            // Static labels paint COLOR_BTNFACE behind their text in light mode; match it
            hbrBackground: GetSysColorBrush(COLOR_BTNFACE),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let rows: i32 = values
            .iter()
            .map(|(d, _)| if d.kind == "boolean" { CONTROL_PX_AT_96DPI } else { LABEL_PX_AT_96DPI + CONTROL_PX_AT_96DPI })
            .map(|h| px(h + GAP_PX_AT_96DPI))
            .sum();
        let client_w = px(WIDTH_PX_AT_96DPI);
        let client_h = px(MARGIN_PX_AT_96DPI) * 2 + rows + px(BUTTON_H_PX_AT_96DPI);
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU;
        let mut frame = RECT { left: 0, top: 0, right: client_w, bottom: client_h };
        let _ = AdjustWindowRectExForDpi(&mut frame, style, false, WINDOW_EX_STYLE(0), dpi);
        let (w, h) = (frame.right - frame.left, frame.bottom - frame.top);
        let work = work_area_at_cursor();
        let (x, y) = ((work.left + work.right - w) / 2, (work.top + work.bottom - h) / 2);
        let name = plugin.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let title = wide(&format!("{name} settings - Ledgebar"));
        let Ok(hwnd) = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            PCWSTR(title.as_ptr()),
            style,
            x,
            y,
            w,
            h,
            None,
            None,
            Some(hinst.into()),
            None,
        ) else {
            return;
        };
        if dark {
            let on = BOOL::from(true);
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &on as *const _ as *const _, 4);
        }
        let font = message_font(dpi);
        let child = |class: PCWSTR, text: &str, style: u32, x: i32, y: i32, w: i32, h: i32, id: usize| {
            let t = wide(text);
            let c = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                PCWSTR(t.as_ptr()),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style),
                x,
                y,
                w,
                h,
                Some(hwnd),
                Some(HMENU(id as *mut _)),
                Some(hinst.into()),
                None,
            )
            .unwrap_or_default();
            SendMessageW(c, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
            c
        };
        let theme = |c: HWND, name: PCWSTR| {
            if dark {
                let _ = SetWindowTheme(c, name, PCWSTR::null());
            }
        };
        let (left, inner_w) = (px(MARGIN_PX_AT_96DPI), client_w - 2 * px(MARGIN_PX_AT_96DPI));
        let mut y = px(MARGIN_PX_AT_96DPI);
        let mut fields = Vec::new();
        for (i, (d, value)) in values.into_iter().enumerate() {
            let id = 100 + i;
            let control = match d.kind.as_str() {
                "boolean" => {
                    let box_w = px(CONTROL_PX_AT_96DPI) - px(6);
                    let c = child(w!("BUTTON"), "", (WS_TABSTOP.0) | BS_AUTOCHECKBOX as u32, left, y, box_w, px(CONTROL_PX_AT_96DPI), id);
                    theme(c, w!("DarkMode_Explorer"));
                    if value == "true" {
                        SendMessageW(c, BM_SETCHECK, Some(WPARAM(BST_CHECKED.0 as usize)), None);
                    }
                    child(w!("STATIC"), &label_text(&d), SS_CENTERIMAGE, left + box_w + px(4), y, inner_w - box_w, px(CONTROL_PX_AT_96DPI), 0);
                    y += px(CONTROL_PX_AT_96DPI + GAP_PX_AT_96DPI);
                    c
                }
                kind => {
                    child(w!("STATIC"), &label_text(&d), 0, left, y, inner_w, px(LABEL_PX_AT_96DPI), 0);
                    y += px(LABEL_PX_AT_96DPI);
                    let c = if kind == "select" && !d.options.is_empty() {
                        let list_h = px(CONTROL_PX_AT_96DPI) * (d.options.len() as i32 + 1).min(10);
                        let c = child(w!("COMBOBOX"), "", WS_TABSTOP.0 | WS_VSCROLL.0 | CBS_DROPDOWNLIST as u32, left, y, inner_w, list_h, id);
                        theme(c, w!("DarkMode_CFD"));
                        for o in &d.options {
                            let t = wide(o);
                            SendMessageW(c, CB_ADDSTRING, None, Some(LPARAM(t.as_ptr() as isize)));
                        }
                        let selected = d.options.iter().position(|o| *o == value).unwrap_or(0);
                        SendMessageW(c, CB_SETCURSEL, Some(WPARAM(selected)), None);
                        c
                    } else {
                        let c = child(w!("EDIT"), &value, WS_TABSTOP.0 | WS_BORDER.0 | ES_AUTOHSCROLL as u32, left, y, inner_w, px(CONTROL_PX_AT_96DPI), id);
                        theme(c, w!("DarkMode_CFD"));
                        c
                    };
                    y += px(CONTROL_PX_AT_96DPI + GAP_PX_AT_96DPI);
                    c
                }
            };
            fields.push(Field { declared: d, control });
        }
        let (bw, bh) = (px(BUTTON_W_PX_AT_96DPI), px(BUTTON_H_PX_AT_96DPI));
        let by = client_h - px(MARGIN_PX_AT_96DPI) - bh;
        let save = child(w!("BUTTON"), "Save", WS_TABSTOP.0 | BS_DEFPUSHBUTTON as u32, client_w - left - 2 * bw - px(8), by, bw, bh, ID_SAVE);
        let cancel = child(w!("BUTTON"), "Cancel", WS_TABSTOP.0 | BS_PUSHBUTTON as u32, client_w - left - bw, by, bw, bh, ID_CANCEL);
        theme(save, w!("DarkMode_Explorer"));
        theme(cancel, w!("DarkMode_Explorer"));
        let dark = dark.then(|| (CreateSolidBrush(rgb(DARK_BG)), CreateSolidBrush(rgb(DARK_FIELD))));
        if let Some(first) = fields.first() {
            let _ = SetFocus(Some(first.control));
        }
        OPEN.with(|o| o.borrow_mut().push(Window { hwnd, plugin: plugin.to_path_buf(), fields, on_saved, font, dark }));
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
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

fn message_font(dpi: u32) -> HFONT {
    let mut ncm = NONCLIENTMETRICSW { cbSize: std::mem::size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
    unsafe {
        let _ = SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS.0, ncm.cbSize, Some(&mut ncm as *mut _ as *mut _), 0, dpi);
        CreateFontIndirectW(&ncm.lfMessageFont)
    }
}

fn control_text(hwnd: HWND) -> String {
    unsafe {
        let n = GetWindowTextLengthW(hwnd) as usize;
        let mut buf = vec![0u16; n + 1];
        let got = GetWindowTextW(hwnd, &mut buf) as usize;
        String::from_utf16_lossy(&buf[..got])
    }
}

fn value_of(f: &Field) -> String {
    unsafe {
        match f.declared.kind.as_str() {
            "boolean" => {
                let checked = SendMessageW(f.control, BM_GETCHECK, None, None).0 as u32 == BST_CHECKED.0;
                checked.to_string()
            }
            "select" if !f.declared.options.is_empty() => {
                let i = SendMessageW(f.control, CB_GETCURSEL, None, None).0;
                f.declared.options.get(i.max(0) as usize).cloned().unwrap_or_default()
            }
            _ => control_text(f.control),
        }
    }
}

fn save_and_close(hwnd: HWND) {
    let saved = OPEN.with(|o| {
        let o = o.borrow();
        let w = o.iter().find(|w| w.hwnd == hwnd)?;
        let values: Vec<(Declared, String)> = w.fields.iter().map(|f| (f.declared.clone(), value_of(f))).collect();
        Some(vars::save(&w.plugin, &values).map_err(|e| e.to_string()))
    });
    match saved {
        Some(Ok(())) => {
            let callback = OPEN.with(|o| o.borrow().iter().position(|w| w.hwnd == hwnd));
            if let Some(i) = callback {
                OPEN.with(|o| (o.borrow()[i].on_saved)());
            }
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
        Some(Err(e)) => unsafe {
            let text = wide(&format!("Couldn't save the settings: {e}"));
            MessageBoxW(Some(hwnd), PCWSTR(text.as_ptr()), w!("Ledgebar"), MB_ICONERROR);
        },
        None => {}
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            match wparam.0 & 0xffff {
                ID_SAVE => save_and_close(hwnd),
                ID_CANCEL => unsafe {
                    let _ = DestroyWindow(hwnd);
                },
                _ => {}
            }
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX | WM_CTLCOLORBTN | WM_CTLCOLORDLG => {
            let brushes = OPEN.with(|o| o.borrow().iter().find(|w| w.hwnd == hwnd).and_then(|w| w.dark));
            let Some((bg, field)) = brushes else { return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) } };
            let dc = HDC(wparam.0 as *mut _);
            let is_field = matches!(msg, WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX);
            unsafe {
                SetTextColor(dc, rgb((255, 255, 255)));
                SetBkColor(dc, rgb(if is_field { DARK_FIELD } else { DARK_BG }));
            }
            LRESULT((if is_field { field } else { bg }).0 as isize)
        }
        WM_ERASEBKGND => {
            let bg = OPEN.with(|o| o.borrow().iter().find(|w| w.hwnd == hwnd).and_then(|w| w.dark.map(|d| d.0)));
            let Some(bg) = bg else { return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) } };
            let mut rc = RECT::default();
            unsafe {
                let _ = GetClientRect(hwnd, &mut rc);
                FillRect(HDC(wparam.0 as *mut _), &rc, bg);
            }
            LRESULT(1)
        }
        WM_CLOSE => {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            let closed = OPEN.with(|o| {
                let mut o = o.borrow_mut();
                o.iter().position(|w| w.hwnd == hwnd).map(|i| o.remove(i))
            });
            if let Some(w) = closed {
                unsafe {
                    let _ = DeleteObject(w.font.into());
                    if let Some((a, b)) = w.dark {
                        let _ = DeleteObject(a.into());
                        let _ = DeleteObject(b.into());
                    }
                }
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
