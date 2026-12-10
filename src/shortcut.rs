//! スタートメニューのショートカット。Quit した後、Windows キー → 「Ledgebar」で戻れるようにする。
//!
//! 直接ダウンロードした exe や winget の portable 版は、スタートメニューに何も残らない。
//! トレイアイコンも無いので、一度 Quit すると Ledgebar の存在ごと見失う。

use std::path::{Path, PathBuf};
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::*;
use windows::core::*;

const STATE_KEY: PCWSTR = w!(r"Software\Ledgebar");
const CREATED: PCWSTR = w!("StartMenuShortcutCreated");

fn programs_dir() -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Programs, KNOWN_FOLDER_FLAG(0), None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}

fn created_before() -> bool {
    let mut v = 0u32;
    let mut size = 4u32;
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, STATE_KEY, CREATED, RRF_RT_REG_DWORD, None, Some(&mut v as *mut u32 as *mut _), Some(&mut size))
    }
    .is_ok()
        && v == 1
}

fn mark_created() {
    let v = 1u32;
    unsafe {
        let _ = RegSetKeyValueW(HKEY_CURRENT_USER, STATE_KEY, CREATED, REG_DWORD.0, Some(&v as *const u32 as *const _), 4);
    }
}

fn write_link(lnk: &Path, exe: &Path) -> Result<()> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(exe.as_os_str()))?;
        if let Some(dir) = exe.parent() {
            link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
        }
        link.SetDescription(w!("Put any script's output on your Windows taskbar"))?;
        let file: IPersistFile = link.cast()?;
        file.Save(&HSTRING::from(lnk.as_os_str()), true)
    }
}

/// 初回はショートカットを作る。2 回目以降は、残っていれば今の exe を指すように付け直し、
/// ユーザーが消していたら作り直さない (消した意思を尊重する)。
pub fn ensure() {
    let Ok(exe) = std::env::current_exe() else { return };
    let Some(dir) = programs_dir() else { return };
    let lnk = dir.join("Ledgebar.lnk");
    if lnk.exists() || !created_before() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        if write_link(&lnk, &exe).is_ok() {
            mark_created();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_a_link_file() {
        // 本物のスタートメニューには書かない
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let lnk = std::env::temp_dir().join(format!("ledgebar-test-{}.lnk", std::process::id()));
        let exe = std::env::current_exe().unwrap();
        write_link(&lnk, &exe).unwrap();
        assert!(std::fs::metadata(&lnk).unwrap().len() > 0);
        std::fs::remove_file(&lnk).unwrap();
        assert!(programs_dir().is_some_and(|d| d.ends_with(r"Start Menu\Programs")));
    }
}
