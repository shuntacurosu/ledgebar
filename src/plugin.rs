use crate::parse::{Output, parse_output};
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
const RUN_TIMEOUT: Duration = Duration::from_secs(60);
const MIN_INTERVAL: Duration = Duration::from_secs(1);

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
            let ps = tool(&["pwsh.exe", "powershell.exe"]).ok_or_else(|| need("PowerShell"))?;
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

fn plugin_env(cmd: &mut Command, plugin: &Path, dark: bool) {
    let dark = if dark { "true" } else { "false" };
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

pub fn run_once(path: &Path, dark: bool) -> RunResult {
    let fail = |e: String| RunResult { output: Output::default(), error: Some(e), at: SystemTime::now() };
    let mut cmd = match command_for(path) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    plugin_env(&mut cmd, path, dark);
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
        Some(s) if !s.success() || output.header.is_empty() => Some(if stderr.is_empty() {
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
    dark: bool,
    results: Sender<(PathBuf, RunResult)>,
    notify: impl Fn() + Send + 'static,
) -> Plugin {
    let (tx, rx) = mpsc::channel();
    let schedule = schedule_from_name(path.file_name().and_then(|n| n.to_str()).unwrap_or(""));
    let p = path.clone();
    std::thread::spawn(move || {
        loop {
            let res = run_once(&p, dark);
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

pub fn run_shell_action(params: &[(String, String)], plugin: &Path, dark: bool) {
    let get = |k: &str| params.iter().find(|(pk, _)| pk == k).map(|(_, v)| v.as_str());
    let Some(exe) = get("shell").or(get("bash")) else { return };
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
    plugin_env(&mut cmd, plugin, dark);
    let terminal = get("terminal") != Some("false");
    cmd.creation_flags(if terminal { CREATE_NEW_CONSOLE } else { CREATE_NO_WINDOW });
    let _ = cmd.spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intervals() {
        assert_eq!(schedule_from_name("a.5m.sh"), Schedule::Every(Duration::from_secs(300)));
        assert_eq!(schedule_from_name("a.b.10s.py"), Schedule::Every(Duration::from_secs(10)));
        assert_eq!(schedule_from_name("a.500ms.sh"), Schedule::Every(MIN_INTERVAL));
        assert_eq!(schedule_from_name("a.sh"), Schedule::OnDemand);
        assert_eq!(schedule_from_name("a.x.sh"), Schedule::OnDemand);
    }
}
