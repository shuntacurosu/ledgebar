use windows::Win32::System::Registry::*;
use windows::core::*;

const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const VALUE: PCWSTR = w!("Ledgebar");

pub fn enabled_for_this_exe() -> bool {
    std::env::current_exe().is_ok_and(|exe| read(VALUE).as_deref() == Some(command_for(&exe).as_str()))
}

pub fn set_for_this_exe(on: bool) {
    match std::env::current_exe() {
        Ok(exe) if on => write(VALUE, &command_for(&exe)),
        _ => delete(VALUE),
    }
}

fn command_for(exe: &std::path::Path) -> String {
    format!("\"{}\"", exe.display())
}

fn read(name: PCWSTR) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut size = std::mem::size_of_val(&buf) as u32;
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, name, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut size))
            .ok()
            .ok()?;
    }
    let len = (size as usize / 2).saturating_sub(1);
    Some(String::from_utf16_lossy(&buf[..len]))
}

fn write(name: PCWSTR, value: &str) {
    let data: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN_KEY, name, REG_SZ.0, Some(data.as_ptr() as *const _), (data.len() * 2) as u32);
    }
}

fn delete(name: PCWSTR) {
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_reads_and_deletes_a_run_value() {
        let name = w!("LedgebarTest");
        write(name, "\"C:\\x\\ledgebar.exe\"");
        assert_eq!(read(name).as_deref(), Some("\"C:\\x\\ledgebar.exe\""));
        delete(name);
        assert_eq!(read(name), None);
    }

    #[test]
    fn the_command_quotes_the_exe_path() {
        assert_eq!(command_for(std::path::Path::new(r"C:\Program Files\L\ledgebar.exe")), r#""C:\Program Files\L\ledgebar.exe""#);
    }
}
