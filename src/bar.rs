//! One Ledgebar window per taskbar. The primary taskbar has a Win32 notification area
//! (TrayNotifyWnd); a secondary taskbar draws its clock in XAML, so its left edge comes from
//! UI Automation (the buttons with AutomationId "SystemTrayIcon").

use std::collections::HashMap;
use std::mem::ManuallyDrop;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// A UI Automation search through the taskbar costs real CPU (0.6 % of a core when run every 3 s),
/// and the clock's edge rarely moves, so a known taskbar is searched again only this often.
const TRAY_RECHECK: Duration = Duration::from_secs(30);
const NEW_TASKBAR_POLL: Duration = Duration::from_secs(1);
/// Without a clock, keep clear of the Show desktop strip at the far right.
const NO_TRAY_MARGIN_PX: i32 = 12;

pub fn window_rect(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(h, &mut r);
    }
    r
}

pub fn taskbars() -> Vec<HWND> {
    let mut out = Vec::new();
    unsafe {
        if let Ok(primary) = FindWindowW(w!("Shell_TrayWnd"), None) {
            out.push(primary);
        }
        let mut prev = None;
        while let Ok(h) = FindWindowExW(None, prev, w!("Shell_SecondaryTrayWnd"), None) {
            out.push(h);
            prev = Some(h);
        }
    }
    out
}

pub fn monitor_rect(h: HWND) -> RECT {
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi);
    }
    mi.rcMonitor
}

/// Rows of the taskbar on its own monitor. An auto-hidden taskbar slides off-screen and
/// leaves a 2 px strip.
pub fn visible_height(taskbar: RECT, monitor: RECT) -> i32 {
    (taskbar.bottom.min(monitor.bottom) - taskbar.top.max(monitor.top)).max(0)
}

/// UI Automation calls into Explorer can block for seconds, and a blocked UI thread turns the bar
/// into a "Not responding" ghost (seen on the first try). The clock edges come from a worker thread.
pub struct TrayFinder {
    wanted: Arc<Mutex<Vec<isize>>>,
    found: Arc<Mutex<HashMap<isize, i32>>>,
}

impl TrayFinder {
    pub fn start() -> Self {
        let wanted: Arc<Mutex<Vec<isize>>> = Arc::default();
        let found: Arc<Mutex<HashMap<isize, i32>>> = Arc::default();
        let (w, f) = (wanted.clone(), found.clone());
        std::thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            let Ok((uia, cond)) = tray_button_query() else { return };
            let mut checked: HashMap<isize, std::time::Instant> = HashMap::new();
            loop {
                let taskbars = w.lock().map(|v| v.clone()).unwrap_or_default();
                checked.retain(|k, _| taskbars.contains(k));
                for tb in taskbars {
                    if checked.get(&tb).is_some_and(|at| at.elapsed() < TRAY_RECHECK) {
                        continue;
                    }
                    checked.insert(tb, std::time::Instant::now());
                    if let Some(x) = leftmost_tray_button(&uia, &cond, HWND(tb as *mut _)) {
                        if let Ok(mut m) = f.lock() {
                            m.insert(tb, x);
                        }
                    }
                }
                std::thread::sleep(NEW_TASKBAR_POLL);
            }
        });
        Self { wanted, found }
    }

    pub fn watch(&self, secondary: &[HWND]) {
        let keys: Vec<isize> = secondary.iter().map(|h| h.0 as isize).collect();
        if let Ok(mut m) = self.found.lock() {
            m.retain(|k, _| keys.contains(k));
        }
        if let Ok(mut w) = self.wanted.lock() {
            *w = keys;
        }
    }

    /// The x where the bar's items must end: left of the notification area or clock.
    pub fn tray_left(&self, taskbar: HWND) -> i32 {
        let tb = window_rect(taskbar);
        if let Ok(tray) = unsafe { FindWindowExW(Some(taskbar), None, w!("TrayNotifyWnd"), None) } {
            return window_rect(tray).left;
        }
        let found = self.found.lock().ok().and_then(|m| m.get(&(taskbar.0 as isize)).copied());
        found.unwrap_or(tb.right - NO_TRAY_MARGIN_PX)
    }
}

fn leftmost_tray_button(uia: &IUIAutomation, cond: &IUIAutomationCondition, taskbar: HWND) -> Option<i32> {
    let tb = window_rect(taskbar);
    unsafe {
        let found = uia.ElementFromHandle(taskbar).ok()?.FindAll(TreeScope_Descendants, cond).ok()?;
        (0..found.Length().ok()?)
            .filter_map(|i| found.GetElement(i).ok()?.CurrentBoundingRectangle().ok())
            .filter(|r| r.right > r.left && r.left >= tb.left && r.right <= tb.right)
            .map(|r| r.left)
            .min()
    }
}

fn tray_button_query() -> Result<(IUIAutomation, IUIAutomationCondition)> {
    unsafe {
        let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let mut id = VARIANT::default();
        (*id.Anonymous.Anonymous).vt = VT_BSTR;
        (*id.Anonymous.Anonymous).Anonymous.bstrVal = ManuallyDrop::new(BSTR::from("SystemTrayIcon"));
        let cond = uia.CreatePropertyCondition(UIA_AutomationIdPropertyId, &id);
        let _ = VariantClear(&mut id);
        Ok((uia, cond?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(top: i32, bottom: i32) -> RECT {
        RECT { left: 0, top, right: 2560, bottom }
    }

    #[test]
    fn an_auto_hidden_taskbar_shows_only_its_strip() {
        let monitor = r(0, 1440);
        assert_eq!(visible_height(r(1392, 1440), monitor), 48);
        assert_eq!(visible_height(r(1438, 1486), monitor), 2);
        assert_eq!(visible_height(r(1440, 1488), monitor), 0);
    }

    #[test]
    fn finds_every_taskbar_and_a_tray_edge_on_each() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let bars = taskbars();
        if bars.is_empty() {
            return; // CI runners have no taskbar
        }
        let finder = TrayFinder::start();
        finder.watch(&bars[1..]);
        std::thread::sleep(Duration::from_secs(2));
        for tb in bars {
            let rect = window_rect(tb);
            let x = finder.tray_left(tb);
            assert!(rect.left < x && x <= rect.right, "{x} outside {rect:?}");
        }
    }
}
