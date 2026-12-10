//! TrackPopupMenuEx は閉じるまで戻らず、外側の 1 回目のクリックを「閉じる」ために消費する。
//! そのままだと隣の項目を押しても 1 回目は閉じるだけになる。メニュー中のマウスを
//! WH_MSGFILTER フックで覗き、別の項目に乗ったら EndMenu して切り替える (Mac のメニューバーと同じ)。

use crate::image::{self, Image, Kind};
use crate::parse::Item;
use std::cell::RefCell;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

pub enum Action {
    Plugin(Vec<(String, String)>),
    Refresh,
    OpenFolder,
    ToggleAutostart,
    Quit,
}

pub struct HitMap {
    pub left: i32,
    pub top: i32,
    pub height: i32,
    pub slots: Vec<(i32, i32)>,
}

impl HitMap {
    pub fn hit(&self, x: i32, y: i32) -> Option<usize> {
        if y < self.top || y >= self.top + self.height {
            return None;
        }
        let x = x - self.left;
        self.slots.iter().position(|&(a, b)| a <= x && x < b)
    }
}

pub enum Outcome {
    Chose(Action),
    SwitchTo(usize),
    Dismissed,
}

struct Tracking {
    current: usize,
    switch_to: Option<usize>,
}

thread_local! {
    pub static HITMAP: RefCell<HitMap> = RefCell::new(HitMap { left: 0, top: 0, height: 0, slots: vec![] });
    static TRACKING: RefCell<Option<Tracking>> = const { RefCell::new(None) };
}

pub struct Menu {
    root: HMENU,
    actions: Vec<Option<Action>>,
    bitmaps: Vec<HBITMAP>,
}

/// Menus draw a 32-bit top-down DIB with premultiplied alpha as is, so the PNG's transparency survives.
fn premultiplied_dib(img: &Image) -> Option<HBITMAP> {
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: img.w as i32,
            biHeight: -(img.h as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    unsafe {
        let bmp = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        std::ptr::copy_nonoverlapping(img.premultiplied_bgra.as_ptr(), bits as *mut u8, img.premultiplied_bgra.len());
        Some(bmp)
    }
}

fn wide(s: &str) -> Vec<u16> {
    // & はアクセラレータ記号として食われるので二重にする
    s.replace('&', "&&").encode_utf16().chain(Some(0)).collect()
}

impl Menu {
    pub fn new() -> Self {
        Self { root: unsafe { CreatePopupMenu().unwrap_or_default() }, actions: vec![None], bitmaps: vec![] }
    }

    pub fn root(&self) -> HMENU {
        self.root
    }

    pub fn add(&mut self, menu: HMENU, label: &str, action: Option<Action>, disabled: bool) {
        self.add_with(menu, label, action, disabled, false);
    }

    pub fn add_with(&mut self, menu: HMENU, label: &str, action: Option<Action>, disabled: bool, checked: bool) {
        let id = self.actions.len();
        self.actions.push(action);
        let mut flags = if disabled { MF_STRING | MF_GRAYED } else { MF_STRING };
        if checked {
            flags |= MF_CHECKED;
        }
        let w = wide(label);
        unsafe {
            let _ = AppendMenuW(menu, flags, id, PCWSTR(w.as_ptr()));
        }
    }

    pub fn separator(&mut self, menu: HMENU) {
        unsafe {
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        }
    }

    pub fn submenu(&mut self, menu: HMENU, label: &str) -> HMENU {
        let w = wide(label);
        unsafe {
            let sub = CreatePopupMenu().unwrap_or_default();
            let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, PCWSTR(w.as_ptr()));
            sub
        }
    }

    pub fn fill(&mut self, menu: HMENU, items: &[Item], images: &mut dyn FnMut(&str, &Kind) -> Option<Image>) {
        for it in items {
            if it.separator {
                self.separator(menu);
                continue;
            }
            if !it.children.is_empty() {
                let sub = self.submenu(menu, &it.text);
                self.fill(sub, &it.children, images);
            } else {
                let actionable = ["href", "bash", "shell", "refresh"].iter().any(|k| it.param(k).is_some());
                let action = actionable.then(|| Action::Plugin(it.params.clone()));
                self.add(menu, &it.text, action, it.param("disabled") == Some("true"));
            }
            if let Some(bmp) = image::of(&it.params).and_then(|(b64, kind)| images(b64, &kind)).and_then(|i| premultiplied_dib(&i)) {
                self.set_last_bitmap(menu, bmp);
            }
        }
    }

    fn set_last_bitmap(&mut self, menu: HMENU, bmp: HBITMAP) {
        self.bitmaps.push(bmp);
        let mii = MENUITEMINFOW {
            cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_BITMAP,
            hbmpItem: bmp,
            ..Default::default()
        };
        unsafe {
            let last = (GetMenuItemCount(Some(menu)) - 1).max(0) as u32;
            let _ = SetMenuItemInfoW(menu, last, true, &mii);
        }
    }

    pub fn track(mut self, owner: HWND, x: i32, y: i32, current: usize) -> Outcome {
        TRACKING.with(|t| *t.borrow_mut() = Some(Tracking { current, switch_to: None }));
        unsafe {
            let hook = SetWindowsHookExW(WH_MSGFILTER, Some(msg_filter), None, GetCurrentThreadId()).ok();
            // 前面化しておかないと、メニュー外をクリックしても閉じない (TrackPopupMenu の既知の挙動)
            let _ = SetForegroundWindow(owner);
            let flags = TPM_RETURNCMD | TPM_BOTTOMALIGN | TPM_LEFTALIGN | TPM_NONOTIFY;
            let cmd = TrackPopupMenuEx(self.root, flags.0, x, y, owner, None).0 as usize;
            if let Some(h) = hook {
                let _ = UnhookWindowsHookEx(h);
            }
            let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));
            let switch_to = TRACKING.with(|t| t.borrow_mut().take()).and_then(|t| t.switch_to);
            match (switch_to, self.actions.get_mut(cmd).and_then(Option::take)) {
                (Some(i), _) => Outcome::SwitchTo(i),
                (None, Some(action)) => Outcome::Chose(action),
                (None, None) => Outcome::Dismissed,
            }
        }
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyMenu(self.root); // サブメニューもまとめて破棄されるが、項目の画像は破棄されない
            for b in self.bitmaps.drain(..) {
                let _ = DeleteObject(b.into());
            }
        }
    }
}

unsafe extern "system" fn msg_filter(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == MSGF_MENU as i32 {
        let msg = unsafe { &*(lparam.0 as *const MSG) };
        if matches!(msg.message, WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_RBUTTONDOWN) {
            let hit = HITMAP.with(|h| h.borrow().hit(msg.pt.x, msg.pt.y));
            let consumed = TRACKING.with(|t| {
                let mut t = t.borrow_mut();
                let Some(t) = t.as_mut() else { return false };
                let click_on_open_item = hit == Some(t.current) && msg.message != WM_MOUSEMOVE;
                match hit {
                    Some(i) if i != t.current => {
                        t.switch_to = Some(i);
                        true
                    }
                    _ => click_on_open_item,
                }
            });
            if consumed {
                unsafe {
                    let _ = EndMenu();
                }
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::HitMap;

    fn bar() -> HitMap {
        HitMap { left: 1000, top: 1392, height: 48, slots: vec![(0, 100), (100, 150)] }
    }

    #[test]
    fn hits_the_item_under_the_cursor() {
        assert_eq!(bar().hit(1000, 1392), Some(0));
        assert_eq!(bar().hit(1099, 1439), Some(0));
        assert_eq!(bar().hit(1100, 1416), Some(1));
    }

    #[test]
    fn misses_outside_the_bar() {
        assert_eq!(bar().hit(999, 1416), None);
        assert_eq!(bar().hit(1150, 1416), None);
        assert_eq!(bar().hit(1050, 1391), None);
        assert_eq!(bar().hit(1050, 1440), None);
    }
}
