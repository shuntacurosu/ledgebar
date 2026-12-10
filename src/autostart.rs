//! ログイン時の自動起動。HKCU の Run キーに exe のパスを書く (管理者権限は要らない)。
//!
//! winget や Scoop で入れた場合も exe の置き場所は更新で変わらないので、パスを直接書けば足りる。
//! 値が別の場所の exe を指していたら (手で移動した等)、オンにし直したときに今の exe で上書きする。

use windows::Win32::System::Registry::*;
use windows::core::*;

const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const VALUE: PCWSTR = w!("Ledgebar");

pub fn enabled() -> bool {
    is_set(VALUE)
}

pub fn set(on: bool) {
    set_value(VALUE, on);
}

fn is_set(name: PCWSTR) -> bool {
    let mut size = 0u32;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, name, RRF_RT_REG_SZ, None, None, Some(&mut size)) }.is_ok()
}

fn set_value(name: PCWSTR, on: bool) {
    unsafe {
        if !on {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, name);
            return;
        }
        let Ok(exe) = std::env::current_exe() else { return };
        let cmd: Vec<u16> = format!("\"{}\"", exe.display()).encode_utf16().chain(Some(0)).collect();
        let _ = RegSetKeyValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            name,
            REG_SZ.0,
            Some(cmd.as_ptr() as *const _),
            (cmd.len() * 2) as u32,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_roundtrip() {
        // 本物の "Ledgebar" の値には触らない
        let name = w!("LedgebarTest");
        set_value(name, true);
        assert!(is_set(name));
        set_value(name, false);
        assert!(!is_set(name));
    }
}
