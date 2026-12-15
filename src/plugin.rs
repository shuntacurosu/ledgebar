use crate::parse::{Output, parse_output};
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
const RUN_TIMEOUT: Duration = Duration::from_secs(60);
const MIN_INTERVAL: Duration = Duration::from_secs(1);
/// xbar waits this long after an item's other actions before its `refresh=true` (pkg/plugins/action.go).
const SETTLE_BEFORE_REFRESH: Duration = Duration::from_millis(500);

#[derive(Debug, PartialEq)]
pub enum Schedule {
    Every(Duration),
    OnDemand,
}

pub struct RunResult {
    pub output: Output,
    pub error: Option<String>,
    pub at: SystemTime,
}

pub enum Cmd {
    Refresh,
    Stop,
}

pub struct Plugin {
    pub path: PathBuf,
    tx: Sender<Cmd>,
}

impl Plugin {
    pub fn refresh(&self) {
        let _ = self.tx.send(Cmd::Refresh);
    }

    pub fn act(&self, params: &[(String, String)]) {
        let get = |k: &str| params.iter().find(|(pk, _)| pk == k).map(|(_, v)| v.as_str());
        let child = run_shell_action(params, &self.path).filter(|_| get("terminal") == Some("false"));
        if get("refresh") != Some("true") {
            return;
        }
        let settle = ["href", "bash", "shell"].iter().any(|k| get(k).is_some());
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            if let Some(mut c) = child {
                let _ = c.wait();
            }
            let refresh = || {
                let _ = tx.send(Cmd::Refresh);
            };
            refresh();
            if settle {
                std::thread::sleep(SETTLE_BEFORE_REFRESH);
                refresh();
            }
        });
    }
}

impl Drop for Plugin {
    fn drop(&mut self) {
        let _ = self.tx.send(Cmd::Stop);
    }
}

pub fn schedule_from_name(name: &str) -> Schedule {
    interval_in_name(name).map_or(Schedule::OnDemand, |d| Schedule::Every(d.max(MIN_INTERVAL)))
}

fn interval_in_name(name: &str) -> Option<Duration> {
    let mut parts = name.rsplit('.');
    parts.next()?;
    let spec = parts.next()?;
    let digits: String = spec.chars().take_while(|c| c.is_ascii_digit()).collect();
    let n: u64 = digits.parse().ok()?;
    let ms = match &spec[digits.len()..] {
        "ms" => n,
        "s" => n * 1000,
        "m" => n * 60_000,
        "h" => n * 3_600_000,
        "d" => n * 86_400_000,
        _ => return None,
    };
    Some(Duration::from_millis(ms))
}

fn find_in_path(exe: &str) -> Option<PathBuf> {
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .map(|d| d.join(exe))
        .find(|p| p.is_file())
}

/// PATH 上の bash.exe は WSL の System32\bash.exe であることがあるので、git.exe から Git for Windows を辿る
fn git_bash() -> Option<&'static Path> {
    static CACHE: OnceLock<Option<PathBuf>> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            let git = find_in_path("git.exe")?;
            git.ancestors().find_map(|root| {
                let bash = root.join("bin").join("bash.exe");
                (bash.is_file() && root.join("usr").join("bin").is_dir()).then_some(bash)
            })
        })
        .as_deref()
}

fn tool(names: &[&str]) -> Option<PathBuf> {
    names.iter().find_map(|n| find_in_path(n))
}

/// Windows PowerShell scripts are often UTF-16 (the ISE's default) or in the ANSI code page.
fn script_text(bytes: &[u8]) -> String {
    let utf16 = |be: bool| {
        let units: Vec<u16> = bytes[2..].chunks_exact(2).map(|c| if be { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) }).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xFF, 0xFE, ..] => utf16(false),
        [0xFE, 0xFF, ..] => utf16(true),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

fn requires_windows_powershell(source: &str) -> bool {
    source.lines().any(|line| {
        let words: Vec<String> = line.split_whitespace().map(str::to_ascii_lowercase).collect();
        words.first().is_some_and(|w| w == "#requires") && words.windows(2).any(|w| w[0] == "-psedition" && w[1] == "desktop")
    })
}

pub fn runs_extension(ext: &str) -> bool {
    matches!(ext, "sh" | "bash" | "zsh" | "py" | "ps1" | "js" | "rb" | "exe" | "cmd" | "bat")
}

pub fn is_plugin_file(path: &Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if name.starts_with('.') || name.starts_with('_') || !path.is_file() {
        return false;
    }
    runs_extension(&ext(path))
}

/// The runtime a plugin with this extension needs, when it isn't installed (for the plugin browser).
pub fn missing_runtime(ext: &str) -> Option<&'static str> {
    let found = match ext {
        "sh" | "bash" | "zsh" => git_bash().is_some(),
        "py" => tool(&["python.exe", "py.exe"]).is_some(),
        "js" => tool(&["node.exe"]).is_some(),
        "rb" => tool(&["ruby.exe"]).is_some(),
        _ => true,
    };
    (!found).then_some(match ext {
        "py" => "Python",
        "js" => "Node.js",
        "rb" => "Ruby",
        _ => "Git for Windows (for bash)",
    })
}

fn ext(path: &Path) -> String {
    path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase()
}

fn command_for(path: &Path) -> Result<Command, String> {
    let p = path.as_os_str();
    let need = |what: &str| format!("{what} not found (needed for .{} plugins)", ext(path));
    let cmd = match ext(path).as_str() {
        "sh" | "bash" | "zsh" => {
            let mut c = Command::new(git_bash().ok_or_else(|| need("Git for Windows bash"))?);
            c.arg(p);
            c
        }
        "py" => {
            let mut c = Command::new(tool(&["python.exe", "py.exe"]).ok_or_else(|| need("Python"))?);
            c.arg(p);
            c
        }
        "ps1" => {
            // リダイレクト時の出力は OEM コードページになるので UTF-8 に固定する
            let desktop = std::fs::read(path).is_ok_and(|b| requires_windows_powershell(&script_text(&b)));
            let ps = if desktop { tool(&["powershell.exe"]) } else { tool(&["pwsh.exe", "powershell.exe"]) };
            let ps = ps.ok_or_else(|| need("PowerShell"))?;
            let quoted = path.to_string_lossy().replace('\'', "''");
            let mut c = Command::new(ps);
            c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command"]);
            c.arg(format!("[Console]::OutputEncoding=[Text.Encoding]::UTF8; & '{quoted}'"));
            c
        }
        "js" => {
            let mut c = Command::new(tool(&["node.exe"]).ok_or_else(|| need("Node.js"))?);
            c.arg(p);
            c
        }
        "rb" => {
            let mut c = Command::new(tool(&["ruby.exe"]).ok_or_else(|| need("Ruby"))?);
            c.arg(p);
            c
        }
        "cmd" | "bat" => {
            let mut c = Command::new("cmd.exe");
            c.arg("/d").arg("/c").arg(p);
            c
        }
        "exe" => Command::new(p),
        other => return Err(format!("unsupported plugin type .{other}")),
    };
    Ok(cmd)
}

fn plugin_env(cmd: &mut Command, plugin: &Path) {
    let dark = if crate::is_dark_mode() { "true" } else { "false" };
    cmd.envs(crate::vars::env_for(plugin))
        .env("XBARDarkMode", dark)
        .env("BitBarDarkMode", dark)
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUTF8", "1");
}

fn read_all(mut r: impl Read + Send + 'static) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = r.read_to_end(&mut buf);
        buf
    })
}

pub fn run_once(path: &Path) -> RunResult {
    let fail = |e: String| RunResult { output: Output::default(), error: Some(e), at: SystemTime::now() };
    let mut cmd = match command_for(path) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    plugin_env(&mut cmd, path);
    cmd.current_dir(path.parent().unwrap_or(Path::new(".")))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW);
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return fail(e.to_string()),
    };
    let out = read_all(child.stdout.take().unwrap());
    let err = read_all(child.stderr.take().unwrap());
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if start.elapsed() > RUN_TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => break None,
        }
    };
    let stdout = String::from_utf8_lossy(&out.join().unwrap_or_default()).into_owned();
    let stderr = String::from_utf8_lossy(&err.join().unwrap_or_default()).trim().to_string();
    let output = parse_output(&stdout);
    let error = match status {
        None => Some(format!("timed out after {}s", RUN_TIMEOUT.as_secs())),
        Some(s) if !s.success() => Some(if stderr.is_empty() {
            format!("exit {}, no output", s.code().unwrap_or(-1))
        } else {
            stderr
        }),
        _ => None,
    };
    RunResult { output, error, at: SystemTime::now() }
}

pub fn spawn(
    path: PathBuf,
    results: Sender<(PathBuf, RunResult)>,
    notify: impl Fn() + Send + 'static,
) -> Plugin {
    let (tx, rx) = mpsc::channel();
    let schedule = schedule_from_name(path.file_name().and_then(|n| n.to_str()).unwrap_or(""));
    let p = path.clone();
    std::thread::spawn(move || {
        loop {
            let res = run_once(&p);
            if results.send((p.clone(), res)).is_err() {
                return;
            }
            notify();
            let cmd = match schedule {
                Schedule::Every(d) => rx.recv_timeout(d),
                Schedule::OnDemand => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match cmd {
                Ok(Cmd::Refresh) | Err(RecvTimeoutError::Timeout) => {}
                Ok(Cmd::Stop) | Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });
    Plugin { path, tx }
}

fn is_script(path: &Path) -> bool {
    path.extension().is_some() && ext(path) != "exe"
}

fn run_shell_action(params: &[(String, String)], plugin: &Path) -> Option<Child> {
    let get = |k: &str| params.iter().find(|(pk, _)| pk == k).map(|(_, v)| v.as_str());
    let exe = get("shell").or(get("bash"))?;
    let mut args: Vec<(u32, &str)> = params
        .iter()
        .filter_map(|(k, v)| k.strip_prefix("param")?.parse::<u32>().ok().map(|n| (n, v.as_str())))
        .collect();
    args.sort_by_key(|(n, _)| *n);
    let exe_path = Path::new(exe);
    let mut cmd = match command_for(exe_path) {
        Ok(c) if is_script(exe_path) => c,
        _ => Command::new(exe),
    };
    cmd.args(args.iter().map(|(_, v)| *v)).current_dir(plugin.parent().unwrap_or(Path::new(".")));
    plugin_env(&mut cmd, plugin);
    let terminal = get("terminal") != Some("false");
    cmd.creation_flags(if terminal { CREATE_NEW_CONSOLE } else { CREATE_NO_WINDOW });
    cmd.spawn().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_powershell_only_when_the_script_requires_it() {
        assert!(requires_windows_powershell("# <xbar.title>x</xbar.title>\r\n#Requires -PSEdition Desktop\r\n'hi'"));
        assert!(requires_windows_powershell("#requires -Version 5.1 -PSEdition desktop"));
        assert!(!requires_windows_powershell("#Requires -PSEdition Core"));
        assert!(!requires_windows_powershell("'#Requires -PSEdition Desktop' is how you ask for it"));
        assert!(!requires_windows_powershell("Get-Date"));
    }

    #[test]
    fn finds_requires_in_utf16_and_ansi_scripts() {
        let line = "# \u{30e1}\u{30e2}\r\n#Requires -PSEdition Desktop\r\n";
        let le: Vec<u8> = [0xFF, 0xFE].into_iter().chain(line.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        let be: Vec<u8> = [0xFE, 0xFF].into_iter().chain(line.encode_utf16().flat_map(u16::to_be_bytes)).collect();
        let shift_jis = b"# \x83\x81\x83\x82\r\n#Requires -PSEdition Desktop\r\n";
        for bytes in [&le[..], &be[..], &shift_jis[..]] {
            assert!(requires_windows_powershell(&script_text(bytes)));
        }
    }

    #[test]
    fn refreshes_when_the_command_ends_and_again_after_the_settle() {
        let dir = std::env::temp_dir().join(format!("ledgebar-act-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let marker = dir.join("done.txt");
        let p = |k: &str, v: &str| (k.to_string(), v.to_string());
        let (tx, rx) = mpsc::channel();
        let plugin = Plugin { path: dir.join("x.10s.cmd"), tx };
        plugin.act(
            &[p("bash", "cmd.exe"), p("param1", "/c"), p("param2", "ping -n 2 127.0.0.1 >nul & echo done>done.txt"), p("terminal", "false"), p("refresh", "true")],
        );
        let since_command_ended = || {
            assert!(matches!(rx.recv_timeout(Duration::from_secs(10)), Ok(Cmd::Refresh)));
            let finished = std::fs::metadata(&marker).expect("refreshed before the command finished").modified().unwrap();
            SystemTime::now().duration_since(finished).unwrap()
        };
        let first = since_command_ended();
        assert!(first < SETTLE_BEFORE_REFRESH, "first refresh {first:?} after the command finished");
        let second = since_command_ended();
        assert!(second >= SETTLE_BEFORE_REFRESH, "second refresh {second:?} after the command finished");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn printing_nothing_is_not_an_error_but_failing_is() {
        let dir = std::env::temp_dir().join(format!("ledgebar-run-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let quiet = dir.join("quiet.cmd");
        let failing = dir.join("failing.cmd");
        std::fs::write(&quiet, "@exit /b 0\r\n").unwrap();
        std::fs::write(&failing, "@exit /b 3\r\n").unwrap();
        let q = run_once(&quiet);
        assert!(q.output.header.is_empty() && q.error.is_none(), "{:?}", q.error);
        assert!(run_once(&failing).error.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn intervals() {
        assert_eq!(schedule_from_name("a.5m.sh"), Schedule::Every(Duration::from_secs(300)));
        assert_eq!(schedule_from_name("a.b.10s.py"), Schedule::Every(Duration::from_secs(10)));
        assert_eq!(schedule_from_name("a.500ms.sh"), Schedule::Every(MIN_INTERVAL));
        assert_eq!(schedule_from_name("a.sh"), Schedule::OnDemand);
        assert_eq!(schedule_from_name("a.x.sh"), Schedule::OnDemand);
    }
}
