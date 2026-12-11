//! TrackPopupMenuEx は閉じるまで戻らず、外側の 1 回目のクリックを「閉じる」ために消費する。
//! そのままだと隣の項目を押しても 1 回目は閉じるだけになる。メニュー中のマウスを
//! WH_MSGFILTER フックで覗き、別の項目に乗ったら EndMenu して切り替える (Mac のメニューバーと同じ)。

use crate::image::{self, Image, Kind};
use crate::menu_draw::{self, Row, Style};
use crate::parse::{Item, parse_color};
use std::cell::RefCell;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{CreateSolidBrush, DeleteObject, HBRUSH, InvalidateRect};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_MENU;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

pub enum Action {
    Plugin(Vec<(String, String)>),
    Refresh,
    Settings,
    OpenFolder,
    Browse,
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

struct Choice {
    action: Option<Action>,
    /// Present when the item has an `alternate=true` line; that line's action, if any.
    alternate: Option<Option<Action>>,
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
    style: Style,
    background: HBRUSH,
    choices: Vec<Choice>,
    rows: Vec<Row>,
}

/// Pairs each `alternate=true` line with the item before it, as xbar does. One with nothing to
/// replace (first in a menu, after a separator or a submenu, or a second alternate) stays an item.
fn with_alternates(items: &[Item]) -> Vec<(&Item, Option<&Item>)> {
    let mut out: Vec<(&Item, Option<&Item>)> = Vec::new();
    for it in items {
        let is_alt = it.param("alternate") == Some("true") && !it.separator;
        match out.last_mut() {
            Some((prev, slot @ None)) if is_alt && !prev.separator && prev.children.is_empty() => *slot = Some(it),
            _ => out.push((it, None)),
        }
    }
    out
}

fn plugin_action(it: &Item) -> Option<Action> {
    let actionable = ["href", "bash", "shell", "refresh"].iter().any(|k| it.param(k).is_some());
    actionable.then(|| Action::Plugin(it.params.clone()))
}

impl Menu {
    pub fn new(style: Style) -> Self {
        let root = unsafe { CreatePopupMenu().unwrap_or_default() };
        let background = unsafe { CreateSolidBrush(style.background()) };
        let none = Choice { action: None, alternate: None };
        Self { root, style, background, choices: vec![none], rows: vec![] }
    }

    pub fn root(&self) -> HMENU {
        self.root
    }

    fn row(&mut self, row: Row) -> PCWSTR {
        self.rows.push(row);
        PCWSTR((self.rows.len() - 1) as *const u16)
    }

    pub fn add(&mut self, menu: HMENU, label: &str, action: Option<Action>, disabled: bool) {
        self.add_with(menu, label, action, disabled, false);
    }

    pub fn add_with(&mut self, menu: HMENU, label: &str, action: Option<Action>, disabled: bool, checked: bool) {
        let row = Row { text: label.to_string(), disabled, ..Default::default() };
        self.append(menu, row, Choice { action, alternate: None }, checked);
    }

    fn append(&mut self, menu: HMENU, row: Row, choice: Choice, checked: bool) {
        let id = self.choices.len();
        self.choices.push(choice);
        let mut flags = MF_OWNERDRAW;
        if row.disabled && row.alternate.as_ref().is_none_or(|a| a.disabled) {
            flags |= MF_GRAYED;
        }
        if checked {
            flags |= MF_CHECKED;
        }
        let data = self.row(row);
        unsafe {
            let _ = AppendMenuW(menu, flags, id, data);
        }
    }

    pub fn separator(&mut self, menu: HMENU) {
        let data = self.row(Row { separator: true, ..Default::default() });
        unsafe {
            let _ = AppendMenuW(menu, MF_SEPARATOR | MF_OWNERDRAW, 0, data);
        }
    }

    fn submenu(&mut self, menu: HMENU, row: Row) -> HMENU {
        let data = self.row(row);
        unsafe {
            let sub = CreatePopupMenu().unwrap_or_default();
            let _ = AppendMenuW(menu, MF_POPUP | MF_OWNERDRAW, sub.0 as usize, data);
            sub
        }
    }

    pub fn fill(&mut self, menu: HMENU, items: &[Item], images: &mut dyn FnMut(&str, &Kind) -> Option<Image>) {
        let mut row_of = |it: &Item| Row {
            text: it.text.clone(),
            color: it.param("color").and_then(parse_color),
            image: image::of(&it.params).and_then(|(b64, kind)| images(b64, &kind)),
            family: it.param("font").map(String::from),
            size_pt: it.size_pt(),
            styles: it.styles.clone(),
            submenu: !it.children.is_empty(),
            disabled: it.param("disabled") == Some("true"),
            ..Default::default()
        };
        let pairs: Vec<(Row, Option<Row>, &Item, Option<&Item>)> = with_alternates(items)
            .into_iter()
            .map(|(it, alt)| (row_of(it), alt.map(&mut row_of), it, alt))
            .collect();
        for (mut row, alt_row, it, alt) in pairs {
            if it.separator {
                self.separator(menu);
            } else if row.submenu {
                let sub = self.submenu(menu, row);
                self.fill(sub, &it.children, images);
            } else {
                row.alternate = alt_row.map(Box::new);
                let choice = Choice { action: plugin_action(it), alternate: alt.map(plugin_action) };
                self.append(menu, row, choice, false);
            }
        }
    }

    pub fn track(mut self, owner: HWND, x: i32, y: i32, current: usize) -> Outcome {
        TRACKING.with(|t| *t.borrow_mut() = Some(Tracking { current, switch_to: None }));
        menu_draw::begin(self.style, std::mem::take(&mut self.rows));
        unsafe {
            let info = MENUINFO {
                cbSize: std::mem::size_of::<MENUINFO>() as u32,
                fMask: MIM_BACKGROUND | MIM_APPLYTOSUBMENUS,
                hbrBack: self.background,
                ..Default::default()
            };
            let _ = SetMenuInfo(self.root, &info);
            let hook = SetWindowsHookExW(WH_MSGFILTER, Some(msg_filter), None, GetCurrentThreadId()).ok();
            // 前面化しておかないと、メニュー外をクリックしても閉じない (TrackPopupMenu の既知の挙動)
            let before = GetForegroundWindow();
            let _ = SetForegroundWindow(owner);
            let flags = TPM_RETURNCMD | TPM_BOTTOMALIGN | TPM_LEFTALIGN | TPM_NONOTIFY;
            let cmd = TrackPopupMenuEx(self.root, flags.0, x, y, owner, None).0 as usize;
            menu_draw::end();
            if let Some(h) = hook {
                let _ = UnhookWindowsHookEx(h);
            }
            let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));
            // タスクバーが所有するウィンドウが前面に残ると、自動で隠れるタスクバーが隠れなくなる
            if GetForegroundWindow() == owner && !before.is_invalid() && before != owner {
                let _ = SetForegroundWindow(before);
            }
            let switch_to = TRACKING.with(|t| t.borrow_mut().take()).and_then(|t| t.switch_to);
            let chosen = self.choices.get_mut(cmd).and_then(|c| match c.alternate.as_mut() {
                Some(alt) if menu_draw::alt_held() => alt.take(),
                _ => c.action.take(),
            });
            match (switch_to, chosen) {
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
            let _ = DestroyMenu(self.root); // サブメニューもまとめて破棄される
            let _ = DeleteObject(self.background.into());
        }
    }
}

unsafe extern "system" fn msg_filter(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == MSGF_MENU as i32 {
        let msg = unsafe { &*(lparam.0 as *const MSG) };
        if matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP) && msg.wParam.0 == VK_MENU.0 as usize {
            // Alt would otherwise close the menu; here it shows the alternate items while held
            if menu_draw::set_alt_held(matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN)) {
                repaint_open_menus();
            }
            return LRESULT(1);
        }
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

fn repaint_open_menus() {
    unsafe extern "system" fn each(hwnd: HWND, _: LPARAM) -> BOOL {
        let mut cls = [0u16; 16];
        let n = unsafe { GetClassNameW(hwnd, &mut cls) } as usize;
        if cls[..n].iter().copied().eq("#32768".encode_utf16()) {
            unsafe {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
        }
        TRUE
    }
    unsafe {
        let _ = EnumThreadWindows(GetCurrentThreadId(), Some(each), LPARAM(0));
    }
}

#[cfg(test)]
mod tests {
    use super::{HitMap, with_alternates};
    use crate::parse::parse_output;

    fn texts(body: &str) -> Vec<(String, Option<String>)> {
        let out = parse_output(&format!("t\n---\n{body}"));
        with_alternates(&out.body).into_iter().map(|(a, b)| (a.text.clone(), b.map(|b| b.text.clone()))).collect()
    }

    #[test]
    fn an_alternate_replaces_the_item_before_it() {
        let pairs = texts("Copy | bash=a\nCopy all | bash=b alternate=true\nOther\n");
        assert_eq!(pairs, vec![("Copy".into(), Some("Copy all".into())), ("Other".into(), None)]);
    }

    #[test]
    fn an_alternate_with_nothing_to_replace_stays_an_item() {
        let pairs = texts("Lone | alternate=true\n---\nAfter separator | alternate=true\nA\nB | alternate=true\nC | alternate=true\n");
        let names: Vec<_> = pairs.iter().map(|(a, b)| (a.as_str(), b.as_deref())).collect();
        assert_eq!(
            names,
            vec![("Lone", None), ("", None), ("After separator", None), ("A", Some("B")), ("C", None)]
        );
    }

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
