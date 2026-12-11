//! The settings window for a plugin's `<xbar.var>` variables. Saving writes `<plugin>.vars.json`
//! (vars::save), the file xbar's own settings write, and re-runs the plugin.
//! Themed checkboxes ignore WM_CTLCOLORSTATIC's text color, so each checkbox has no text and a
//! separate label beside it.

use crate::ui::{self, Frame};
use crate::vars::{self, Declared};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::*;
use windows::Win32::UI::Controls::BST_CHECKED;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

const ID_SAVE: usize = 1;
const ID_CANCEL: usize = 2;
const WIDTH_PX_AT_96DPI: i32 = 460;
const MARGIN_PX_AT_96DPI: i32 = 16;
const LABEL_PX_AT_96DPI: i32 = 20;
const CONTROL_PX_AT_96DPI: i32 = 26;
const GAP_PX_AT_96DPI: i32 = 12;
const BUTTON_W_PX_AT_96DPI: i32 = 88;
const BUTTON_H_PX_AT_96DPI: i32 = 28;
/// SS_CENTERIMAGE sits in the windows crate's Win32_System_SystemServices; this one constant
/// instead of that whole feature.
const SS_CENTERIMAGE: u32 = 0x0200;

struct Field {
    declared: Declared,
    control: HWND,
}

struct Window {
    frame: Frame,
    plugin: PathBuf,
    fields: Vec<Field>,
    on_saved: Box<dyn Fn()>,
}

thread_local! {
    static OPEN: RefCell<Vec<Window>> = const { RefCell::new(Vec::new()) };
}

fn label_text(d: &Declared) -> String {
    if d.description.is_empty() { d.name.clone() } else { format!("{} ({})", d.description, d.name) }
}

pub fn open(plugin: &Path, dark: bool, scale: f32, on_saved: Box<dyn Fn()>) {
    if let Some(hwnd) = OPEN.with(|o| o.borrow().iter().find(|w| w.plugin == plugin).map(|w| w.frame.hwnd)) {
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
    let rows: i32 = values
        .iter()
        .map(|(d, _)| if d.kind == "boolean" { CONTROL_PX_AT_96DPI } else { LABEL_PX_AT_96DPI + CONTROL_PX_AT_96DPI })
        .map(|h| px(h + GAP_PX_AT_96DPI))
        .sum();
    let client = (px(WIDTH_PX_AT_96DPI), px(MARGIN_PX_AT_96DPI) * 2 + rows + px(BUTTON_H_PX_AT_96DPI));
    let name = plugin.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let Some(frame) = ui::open(w!("LedgebarSettings"), Some(wndproc), &format!("{name} settings - Ledgebar"), client, dark, scale) else {
        return;
    };
    let (left, inner_w) = (frame.px(MARGIN_PX_AT_96DPI), client.0 - 2 * frame.px(MARGIN_PX_AT_96DPI));
    let control_h = frame.px(CONTROL_PX_AT_96DPI);
    let mut y = frame.px(MARGIN_PX_AT_96DPI);
    let mut fields = Vec::new();
    for (i, (d, value)) in values.into_iter().enumerate() {
        let id = 100 + i;
        let control = unsafe {
            match d.kind.as_str() {
                "boolean" => {
                    let box_w = control_h - frame.px(6);
                    let c = frame.child(w!("BUTTON"), "", WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32, (left, y, box_w, control_h), id);
                    if value == "true" {
                        SendMessageW(c, BM_SETCHECK, Some(WPARAM(BST_CHECKED.0 as usize)), None);
                    }
                    frame.child(w!("STATIC"), &label_text(&d), SS_CENTERIMAGE, (left + box_w + frame.px(4), y, inner_w - box_w, control_h), 0);
                    y += frame.px(CONTROL_PX_AT_96DPI + GAP_PX_AT_96DPI);
                    c
                }
                kind => {
                    frame.child(w!("STATIC"), &label_text(&d), 0, (left, y, inner_w, frame.px(LABEL_PX_AT_96DPI)), 0);
                    y += frame.px(LABEL_PX_AT_96DPI);
                    let c = if kind == "select" && !d.options.is_empty() {
                        let list_h = control_h * (d.options.len() as i32 + 1).min(10);
                        let c = frame.child(w!("COMBOBOX"), "", WS_TABSTOP.0 | WS_VSCROLL.0 | CBS_DROPDOWNLIST as u32, (left, y, inner_w, list_h), id);
                        for o in &d.options {
                            let t = ui::wide(o);
                            SendMessageW(c, CB_ADDSTRING, None, Some(LPARAM(t.as_ptr() as isize)));
                        }
                        let selected = d.options.iter().position(|o| *o == value).unwrap_or(0);
                        SendMessageW(c, CB_SETCURSEL, Some(WPARAM(selected)), None);
                        c
                    } else {
                        frame.child(w!("EDIT"), &value, WS_TABSTOP.0 | WS_BORDER.0 | ES_AUTOHSCROLL as u32, (left, y, inner_w, control_h), id)
                    };
                    y += frame.px(CONTROL_PX_AT_96DPI + GAP_PX_AT_96DPI);
                    c
                }
            }
        };
        fields.push(Field { declared: d, control });
    }
    let (bw, bh) = (frame.px(BUTTON_W_PX_AT_96DPI), frame.px(BUTTON_H_PX_AT_96DPI));
    let by = client.1 - frame.px(MARGIN_PX_AT_96DPI) - bh;
    frame.child(w!("BUTTON"), "Save", WS_TABSTOP.0 | BS_DEFPUSHBUTTON as u32, (client.0 - left - 2 * bw - frame.px(8), by, bw, bh), ID_SAVE);
    frame.child(w!("BUTTON"), "Cancel", WS_TABSTOP.0 | BS_PUSHBUTTON as u32, (client.0 - left - bw, by, bw, bh), ID_CANCEL);
    let (hwnd, first) = (frame.hwnd, fields.first().map(|f| f.control));
    // Registered before the first paint, so it already gets the dark colors
    OPEN.with(|o| o.borrow_mut().push(Window { frame, plugin: plugin.to_path_buf(), fields, on_saved }));
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        if let Some(first) = first {
            let _ = SetFocus(Some(first));
        }
    }
}

fn value_of(f: &Field) -> String {
    unsafe {
        match f.declared.kind.as_str() {
            "boolean" => (SendMessageW(f.control, BM_GETCHECK, None, None).0 as u32 == BST_CHECKED.0).to_string(),
            "select" if !f.declared.options.is_empty() => {
                let i = SendMessageW(f.control, CB_GETCURSEL, None, None).0;
                f.declared.options.get(i.max(0) as usize).cloned().unwrap_or_default()
            }
            _ => ui::text_of(f.control),
        }
    }
}

fn save_and_close(hwnd: HWND) {
    let saved = OPEN.with(|o| {
        let o = o.borrow();
        let w = o.iter().find(|w| w.frame.hwnd == hwnd)?;
        let values: Vec<(Declared, String)> = w.fields.iter().map(|f| (f.declared.clone(), value_of(f))).collect();
        Some(vars::save(&w.plugin, &values).map_err(|e| e.to_string()))
    });
    match saved {
        Some(Ok(())) => {
            OPEN.with(|o| {
                if let Some(w) = o.borrow().iter().find(|w| w.frame.hwnd == hwnd) {
                    (w.on_saved)();
                }
            });
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
        Some(Err(e)) => unsafe {
            let text = ui::wide(&format!("Couldn't save the settings: {e}"));
            MessageBoxW(Some(hwnd), PCWSTR(text.as_ptr()), w!("Ledgebar"), MB_ICONERROR);
        },
        None => {}
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(r) = ui::paint_message(hwnd, msg, wparam) {
        return r;
    }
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
        WM_DESTROY => {
            let closed = OPEN.with(|o| {
                let mut o = o.borrow_mut();
                o.iter().position(|w| w.frame.hwnd == hwnd).map(|i| o.remove(i))
            });
            if let Some(w) = closed {
                w.frame.on_destroy();
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
