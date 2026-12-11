//! HTTPS GET through WinHTTP, which follows the system proxy settings. Used only by the plugin
//! browser, on the user's request (README, Privacy).

use std::ffi::c_void;
use windows::Win32::Networking::WinHttp::*;
use windows::core::*;

const TIMEOUT_MS: i32 = 15_000;
const MAX_BYTES: usize = 8 << 20;

struct Handle(*mut c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn open(h: *mut c_void, what: &str) -> std::result::Result<Handle, String> {
    if h.is_null() { Err(format!("{what}: {}", Error::from_thread().message())) } else { Ok(Handle(h)) }
}

/// Characters other than unreserved ones and `/` become %XX, so plugin paths with spaces work.
pub fn encode_path(path: &str) -> String {
    path.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub fn get(host: &str, path: &str) -> std::result::Result<Vec<u8>, String> {
    let agent = HSTRING::from(format!("Ledgebar/{}", env!("CARGO_PKG_VERSION")));
    unsafe {
        let session = open(WinHttpOpen(&agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0), "open")?;
        let _ = WinHttpSetTimeouts(session.0, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS);
        let connect = open(WinHttpConnect(session.0, &HSTRING::from(host), INTERNET_DEFAULT_HTTPS_PORT, 0), host)?;
        let request = open(
            WinHttpOpenRequest(connect.0, w!("GET"), &HSTRING::from(path), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE),
            path,
        )?;
        let fail = |e: Error| format!("{host}: {}", e.message());
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(fail)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(fail)?;
        let (mut status, mut len) = (0u32, 4u32);
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut c_void),
            &mut len,
            std::ptr::null_mut(),
        )
        .map_err(fail)?;
        if status != 200 {
            return Err(format!("{host}{path}: HTTP {status}"));
        }
        let mut body = Vec::new();
        loop {
            let mut available = 0u32;
            WinHttpQueryDataAvailable(request.0, &mut available).map_err(fail)?;
            if available == 0 {
                return Ok(body);
            }
            let start = body.len();
            body.resize(start + available as usize, 0);
            let mut read = 0u32;
            WinHttpReadData(request.0, body[start..].as_mut_ptr() as *mut c_void, available, &mut read).map_err(fail)?;
            body.truncate(start + read as usize);
            if body.len() > MAX_BYTES {
                return Err(format!("{host}{path}: larger than {} MB", MAX_BYTES >> 20));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::encode_path;

    #[test]
    fn spaces_and_non_ascii_are_escaped_but_slashes_stay() {
        assert_eq!(encode_path("Dev/My Plugin/é.1m.sh"), "Dev/My%20Plugin/%C3%A9.1m.sh");
    }
}
