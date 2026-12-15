//! The xbar-plugins catalog for the plugin browser: the file list from GitHub's tree API, a
//! plugin's source from raw.githubusercontent.com, its `<xbar.*>` metadata, and what may keep it
//! from running on Windows. xbarapp.com's own catalog stopped updating in 2024 and has broken JSON.

use crate::{json, net, plugin};

const REPO: &str = "matryer/xbar-plugins";
const BRANCH: &str = "main";
const SCRIPT_EXTENSIONS: &[&str] = &[
    "sh", "bash", "zsh", "py", "rb", "js", "mjs", "ts", "pl", "php", "swift", "go", "lua", "rkt", "scpt", "ps1",
];
const MAC_ONLY: &[&str] = &[
    "osascript", "pbcopy", "pbpaste", "defaults read", "defaults write", "system_profiler", "networksetup", "pmset",
    "security find-generic-password", "security find-internet-password", "scutil", "sw_vers", "launchctl",
    "diskutil", "mdfind", "vm_stat", "ioreg", "sysctl", "/Applications/", "~/Library", "terminal-notifier",
    "import AppKit", "import Foundation", "from AppKit", "from Foundation", "import objc",
];
/// Import name, then the name pip installs it under.
const PYTHON_PACKAGES: &[(&str, &str)] = &[
    ("requests", "requests"), ("bs4", "beautifulsoup4"), ("lxml", "lxml"), ("psutil", "psutil"), ("boto3", "boto3"),
    ("PIL", "Pillow"), ("yaml", "PyYAML"), ("dateutil", "python-dateutil"), ("pytz", "pytz"), ("feedparser", "feedparser"),
    ("numpy", "numpy"), ("pandas", "pandas"), ("keyring", "keyring"), ("tzdata", "tzdata"),
];

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub path: String,
    /// A plugin embedded in Ledgebar: its source is at hand, and its page is in Ledgebar's repository.
    pub bundled: Option<Bundled>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bundled {
    pub folder: &'static str,
    pub source: &'static str,
}

pub const BUNDLED_CATEGORY: &str = "Ledgebar for Windows";

/// Every plugin embedded in Ledgebar, the ones a new plugin folder starts with first.
pub fn bundled() -> Vec<Entry> {
    [("plugins", crate::EXAMPLES), ("more-plugins", crate::MORE_EXAMPLES)]
        .iter()
        .flat_map(|(folder, files)| {
            files.iter().map(move |(name, source)| Entry {
                path: format!("{BUNDLED_CATEGORY}/{name}"),
                bundled: Some(Bundled { folder, source }),
            })
        })
        .collect()
}

impl Entry {
    pub fn file_name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }

    pub fn ext(&self) -> String {
        self.file_name().rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
    }

    pub fn page_url(&self) -> String {
        match self.bundled {
            Some(b) => format!("{}/blob/main/examples/{}/{}", env!("CARGO_PKG_REPOSITORY"), b.folder, net::encode_path(self.file_name())),
            None => format!("https://github.com/{REPO}/blob/{BRANCH}/{}", net::encode_path(&self.path)),
        }
    }
}

pub fn parse_tree(text: &str) -> Result<Vec<Entry>, String> {
    let v = json::parse(text).ok_or("GitHub's file list isn't valid JSON")?;
    let tree = v.get("tree").ok_or("GitHub's file list has no tree")?.as_arr();
    let mut out: Vec<Entry> = tree
        .iter()
        .filter(|e| e.get("type").and_then(json::Value::as_str) == Some("blob"))
        .filter_map(|e| e.get("path").and_then(json::Value::as_str))
        .filter(|p| p.contains('/') && !p.split('/').any(|s| s.starts_with('.')) && !p.starts_with("Enabled/"))
        .map(|p| Entry { path: p.to_string(), bundled: None })
        .filter(|e| SCRIPT_EXTENSIONS.contains(&e.ext().as_str()))
        .collect();
    out.sort_by_key(|e| e.path.to_ascii_lowercase());
    Ok(out)
}

pub fn fetch_list() -> Result<Vec<Entry>, String> {
    let body = net::get("api.github.com", &format!("/repos/{REPO}/git/trees/{BRANCH}?recursive=1"))?;
    parse_tree(&String::from_utf8_lossy(&body))
}

pub fn fetch_source(e: &Entry) -> Result<String, String> {
    let body = net::get("raw.githubusercontent.com", &format!("/{REPO}/{BRANCH}/{}", net::encode_path(&e.path)))?;
    Ok(String::from_utf8_lossy(&body).into_owned())
}

#[derive(Debug, Default, PartialEq)]
pub struct Meta {
    pub title: String,
    pub author: String,
    pub desc: String,
    pub dependencies: String,
}

fn tag(source: &str, name: &str) -> String {
    ["xbar", "bitbar"]
        .iter()
        .find_map(|prefix| {
            let open = format!("<{prefix}.{name}>");
            let start = source.find(&open)? + open.len();
            let end = source[start..].find('<')? + start;
            Some(source[start..end].trim().to_string())
        })
        .unwrap_or_default()
}

pub fn meta(source: &str) -> Meta {
    let github = tag(source, "author.github");
    let author = match (tag(source, "author"), github) {
        (a, g) if g.is_empty() => a,
        (a, g) if a.is_empty() => format!("@{g}"),
        (a, g) => format!("{a} (@{g})"),
    };
    Meta { title: tag(source, "title"), author, desc: tag(source, "desc"), dependencies: tag(source, "dependencies") }
}

fn uses_word(source: &str, word: &str) -> bool {
    source.match_indices(word).any(|(i, _)| {
        let before = source[..i].chars().next_back().is_none_or(|c| !c.is_alphanumeric() && c != '_');
        let after = source[i + word.len()..].chars().next().is_none_or(|c| !c.is_alphanumeric() && c != '_');
        before && after
    })
}

/// Reasons the plugin may not run on Windows, most serious first. The first `blocking` ones mean it won't.
pub fn hints(e: &Entry, source: &str) -> Vec<(bool, String)> {
    let ext = e.ext();
    let mut out = Vec::new();
    if !plugin::runs_extension(&ext) {
        out.push((true, format!("Ledgebar can't run .{ext} files.")));
        return out;
    }
    if let Some(word) = MAC_ONLY.iter().find(|w| uses_word(source, w)) {
        out.push((true, format!("Uses `{word}`, which only exists on macOS.")));
    }
    if let Some(runtime) = plugin::missing_runtime(&ext) {
        out.push((false, format!("Needs {runtime}, which isn't installed.")));
    }
    if ext == "py" {
        if uses_word(source, "urllib2") || source.lines().any(|l| l.trim_start().starts_with("print ")) {
            out.push((true, "Written for Python 2; it won't run on Python 3.".into()));
        }
        for (module, pip) in PYTHON_PACKAGES.iter().filter(|(m, _)| source.lines().any(|l| {
            let l = l.trim_start();
            l.starts_with(&format!("import {m}")) || l.starts_with(&format!("from {m}"))
        })) {
            out.push((false, format!("Needs the Python package `{module}`: pip install {pip}")));
        }
    }
    if matches!(ext.as_str(), "sh" | "bash" | "zsh") {
        if uses_word(source, "jq") {
            out.push((false, "Uses `jq`: winget install jqlang.jq".into()));
        }
        if source.lines().any(|l| l.contains("| bc") || l.trim_start().starts_with("bc ")) {
            out.push((false, "Uses `bc`, which Git for Windows doesn't include.".into()));
        }
    }
    if crate::vars::declared(source).iter().any(|d| d.default.as_deref().unwrap_or("").is_empty()) {
        out.push((false, "Has settings to fill in after installing (Plugin Settings…).".into()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(p: &str) -> Entry {
        Entry { path: p.into(), bundled: None }
    }

    #[test]
    fn every_embedded_plugin_is_offered_once_with_its_page_in_ledgebars_repository() {
        let offered = bundled();
        assert_eq!(offered.len(), crate::EXAMPLES.len() + crate::MORE_EXAMPLES.len());
        let mut names: Vec<&str> = offered.iter().map(Entry::file_name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), offered.len());
        for e in &offered {
            let b = e.bundled.expect("bundled");
            assert!(e.path.starts_with(BUNDLED_CATEGORY));
            assert_eq!(e.page_url(), format!("{}/blob/main/examples/{}/{}", env!("CARGO_PKG_REPOSITORY"), b.folder, e.file_name()));
        }
    }

    #[test]
    fn the_list_keeps_scripts_in_categories_only() {
        let tree = r#"{"tree":[
            {"path":"README.md","type":"blob"},{"path":"Dev","type":"tree"},
            {"path":"Dev/git.5m.sh","type":"blob"},{"path":"Dev/shot.png","type":"blob"},
            {"path":"Enabled/x.sh","type":"blob"},{"path":".github/ci.sh","type":"blob"},
            {"path":"Web/a b.1h.PY","type":"blob"},{"path":"Web/old.php","type":"blob"}]}"#;
        let paths: Vec<_> = parse_tree(tree).unwrap().into_iter().map(|e| e.path).collect();
        assert_eq!(paths, ["Dev/git.5m.sh", "Web/a b.1h.PY", "Web/old.php"]);
        assert_eq!(entry("Web/a b.1h.PY").page_url(), "https://github.com/matryer/xbar-plugins/blob/main/Web/a%20b.1h.PY");
    }

    #[test]
    fn metadata_comes_from_xbar_or_bitbar_tags() {
        let m = meta("# <xbar.title>Clock</xbar.title>\n# <bitbar.author>Ann</bitbar.author>\n# <xbar.author.github>ann</xbar.author.github>\n# <xbar.desc>Shows time.</xbar.desc>");
        assert_eq!(m, Meta { title: "Clock".into(), author: "Ann (@ann)".into(), desc: "Shows time.".into(), dependencies: "".into() });
    }

    #[test]
    fn hints_name_what_stops_a_plugin_on_windows() {
        assert!(hints(&entry("Web/x.php"), "")[0].0);
        let mac = hints(&entry("Dev/x.sh"), "osascript -e 'display notification'");
        assert!(mac.iter().any(|(blocking, h)| *blocking && h.contains("osascript")));
        assert!(hints(&entry("Dev/x.sh"), "echo hi").iter().all(|(b, _)| !b));
        let py = hints(&entry("Web/x.py"), "import requests\nfrom bs4 import X\n# <xbar.var>string(VAR_KEY=\"\"): key</xbar.var>");
        let text: Vec<_> = py.iter().map(|(_, h)| h.as_str()).collect();
        assert!(text.iter().any(|h| h.contains("pip install requests")));
        assert!(text.iter().any(|h| h.contains("`bs4`: pip install beautifulsoup4")));
        assert!(text.iter().any(|h| h.contains("Plugin Settings")));
        assert!(hints(&entry("Dev/x.sh"), "echo $(ljq)").is_empty());
    }
}
