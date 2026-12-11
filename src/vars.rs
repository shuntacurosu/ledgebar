//! Plugin variables, compatible with xbar (pkg/plugins/variables.go): defaults come from
//! `<xbar.var>` lines in the plugin source, overridden by `<plugin file>.vars.json`, and every
//! variable reaches the plugin as an environment variable.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct Declared {
    pub kind: String,
    pub name: String,
    pub default: Option<String>,
    pub description: String,
    pub options: Vec<String>,
}

pub fn declared(source: &str) -> Vec<Declared> {
    let mut out = Vec::new();
    let mut rest = source;
    while let Some(start) = rest.find("<xbar.var>") {
        rest = &rest[start + "<xbar.var>".len()..];
        let Some(end) = rest.find("</xbar.var>") else { break };
        if let Some(d) = parse_declaration(&rest[..end]) {
            out.push(d);
        }
        rest = &rest[end..];
    }
    out
}

fn parse_declaration(s: &str) -> Option<Declared> {
    let open = s.find('(')?;
    let close = s[open..].find("):").map(|i| open + i)?;
    let kind = s[..open].trim().to_string();
    let inner = &s[open + 1..close];
    let (name, default) = match inner.split_once('=') {
        Some((n, d)) => (n.trim(), Some(unquote(d.trim()))),
        None => (inner.trim(), None),
    };
    let mut description = s[close + 2..].trim().to_string();
    let mut options = Vec::new();
    if let (Some(a), true) = (description.rfind('['), description.ends_with(']')) {
        options = description[a + 1..description.len() - 1].split(',').map(|o| o.trim().to_string()).collect();
        description = description[..a].trim().to_string();
    }
    let valid_name = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    valid_name.then(|| Declared { kind, name: name.to_string(), default, description, options })
}

/// xbar's metadata parser trims both quote characters from the ends (`strings.Trim(v, "\"'")`).
fn unquote(s: &str) -> String {
    s.trim_matches(|c| c == '"' || c == '\'').to_string()
}

pub fn json_path(plugin: &Path) -> PathBuf {
    let mut p = plugin.as_os_str().to_owned();
    p.push(".vars.json");
    PathBuf::from(p)
}

pub fn env_for(plugin: &Path) -> Vec<(String, String)> {
    let source = std::fs::read_to_string(plugin).unwrap_or_default();
    let mut vars: Vec<(String, String)> = declared(&source)
        .into_iter()
        .filter_map(|d| d.default.filter(|v| !v.is_empty()).map(|v| (d.name, v)))
        .collect();
    let overrides = std::fs::read_to_string(json_path(plugin)).ok().and_then(|t| parse_flat_object(&t)).unwrap_or_default();
    for (k, v) in overrides {
        match vars.iter_mut().find(|(name, _)| *name == k) {
            Some(slot) => slot.1 = v,
            None => vars.push((k, v)),
        }
    }
    vars
}

/// What the settings window shows: each declared variable with its value in `.vars.json`, else its
/// default, else empty.
pub fn current(plugin: &Path) -> Vec<(Declared, String)> {
    let source = std::fs::read_to_string(plugin).unwrap_or_default();
    let saved = std::fs::read_to_string(json_path(plugin)).ok().and_then(|t| parse_flat_object(&t)).unwrap_or_default();
    declared(&source)
        .into_iter()
        .map(|d| {
            let value = saved.iter().find(|(k, _)| *k == d.name).map(|(_, v)| v.clone());
            let value = value.or_else(|| d.default.clone()).unwrap_or_default();
            (d, value)
        })
        .collect()
}

fn json_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn json_value(d: &Declared, value: &str) -> String {
    match d.kind.as_str() {
        "boolean" if value == "true" || value == "false" => value.to_string(),
        "number" if value.trim().parse::<f64>().is_ok_and(f64::is_finite) => value.trim().to_string(),
        _ => json_string(value),
    }
}

/// Writes the values as xbar's settings do, typed by declaration, keeping any other keys the file has.
pub fn save(plugin: &Path, values: &[(Declared, String)]) -> std::io::Result<()> {
    let path = json_path(plugin);
    let others = std::fs::read_to_string(&path).ok().and_then(|t| entries(&t)).unwrap_or_default();
    let mut lines: Vec<String> = values.iter().map(|(d, v)| format!("  {}: {}", json_string(&d.name), json_value(d, v))).collect();
    lines.extend(
        others
            .into_iter()
            .filter(|e| !values.iter().any(|(d, _)| d.name == e.key))
            .map(|e| format!("  {}: {}", json_string(&e.key), e.raw)),
    );
    std::fs::write(path, format!("{{\n{}\n}}\n", lines.join(",\n")))
}

/// `{"A": "x", "B": 2, "C": true}` with string, number, boolean and null values, rendered as xbar
/// renders them into the environment (Go `%v`). Nested values make the whole file invalid.
pub fn parse_flat_object(text: &str) -> Option<Vec<(String, String)>> {
    entries(text).map(|v| v.into_iter().map(|e| (e.key, e.rendered)).collect())
}

struct Entry {
    key: String,
    rendered: String,
    raw: String,
}

fn entries(text: &str) -> Option<Vec<Entry>> {
    let mut p = Json { s: text.as_bytes(), i: 0 };
    p.ws();
    p.eat(b'{')?;
    let mut out = Vec::new();
    p.ws();
    if p.peek() == Some(b'}') {
        return Some(out);
    }
    loop {
        p.ws();
        let key = p.string()?;
        p.ws();
        p.eat(b':')?;
        p.ws();
        let start = p.i;
        let rendered = match p.peek()? {
            b'"' => p.string()?,
            b't' => p.word("true")?,
            b'f' => p.word("false")?,
            b'n' => p.word("null").map(|_| "<nil>".to_string())?,
            _ => p.number()?,
        };
        let raw = String::from_utf8_lossy(&p.s[start..p.i]).into_owned();
        out.push(Entry { key, rendered, raw });
        p.ws();
        match p.next()? {
            b',' => continue,
            b'}' => return Some(out),
            _ => return None,
        }
    }
}

struct Json<'a> {
    s: &'a [u8],
    i: usize,
}

impl Json<'_> {
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }
    fn next(&mut self) -> Option<u8> {
        let c = self.peek()?;
        self.i += 1;
        Some(c)
    }
    fn eat(&mut self, c: u8) -> Option<()> {
        (self.next()? == c).then_some(())
    }
    fn ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.i += 1;
        }
    }
    fn word(&mut self, w: &str) -> Option<String> {
        self.s[self.i..].starts_with(w.as_bytes()).then(|| {
            self.i += w.len();
            w.to_string()
        })
    }
    fn number(&mut self) -> Option<String> {
        let start = self.i;
        while matches!(self.peek(), Some(b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')) {
            self.i += 1;
        }
        let n: f64 = std::str::from_utf8(&self.s[start..self.i]).ok()?.parse().ok()?;
        Some(if n.fract() == 0.0 && n.abs() < 1e15 { format!("{}", n as i64) } else { format!("{n}") })
    }
    fn string(&mut self) -> Option<String> {
        self.eat(b'"')?;
        let mut out = String::new();
        loop {
            match self.next()? {
                b'"' => return Some(out),
                b'\\' => match self.next()? {
                    b'n' => out.push('\n'),
                    b't' => out.push('\t'),
                    b'r' => out.push('\r'),
                    b'b' => out.push('\u{8}'),
                    b'f' => out.push('\u{c}'),
                    b'u' => {
                        let hex = std::str::from_utf8(self.s.get(self.i..self.i + 4)?).ok()?;
                        self.i += 4;
                        out.push(char::from_u32(u32::from_str_radix(hex, 16).ok()?)?);
                    }
                    c => out.push(c as char),
                },
                c if c < 0x80 => out.push(c as char),
                c => {
                    let len = match c {
                        0xC0..=0xDF => 2,
                        0xE0..=0xEF => 3,
                        _ => 4,
                    };
                    let start = self.i - 1;
                    self.i = start + len;
                    out.push_str(std::str::from_utf8(self.s.get(start..self.i)?).ok()?);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_declaration_form_used_in_xbar_plugins() {
        let src = r#"
# <xbar.var>string(VAR_HF_CRITICAL="1.30"): Critical health factor.</xbar.var>
# <xbar.var>boolean(VAR_SHOWAVG=true): Show your average hashrate</xbar.var>
# <xbar.var>number(VAR_DECIMALS=2): Decimal places.</xbar.var>
# <xbar.var>string(CSRFTOKEN): Your csrf token</xbar.var>
# <xbar.var>select(VAR_STYLE="normal"): Which style to use. [small, normal, big]</xbar.var>
#  <xbar.var>string(VAR_MENU_BAR_TEXT='🤖'): The text that will appear in the Menu Bar</xbar.var>
#  <xbar.var>string(VAR_OPEN_ROUTER_API_KEY=''): Your OpenRouter API Key</xbar.var>
"#;
        let d = declared(src);
        assert_eq!(d.len(), 7);
        assert_eq!(d[5].default.as_deref(), Some("🤖"));
        assert_eq!(d[6].default.as_deref(), Some(""));
        assert_eq!((d[0].name.as_str(), d[0].default.as_deref()), ("VAR_HF_CRITICAL", Some("1.30")));
        assert_eq!(d[1].default.as_deref(), Some("true"));
        assert_eq!(d[2].default.as_deref(), Some("2"));
        assert_eq!(d[3].default, None);
        assert_eq!(d[4].options, vec!["small", "normal", "big"]);
        assert_eq!(d[4].description, "Which style to use.");
    }

    #[test]
    fn json_values_become_env_strings_like_xbar() {
        let v = parse_flat_object(r#"{"A": "x \"q\" é 日本", "B": 2, "C": 2.5, "D": true, "E": null}"#).unwrap();
        assert_eq!(
            v,
            vec![
                ("A".into(), "x \"q\" é 日本".into()),
                ("B".into(), "2".into()),
                ("C".into(), "2.5".into()),
                ("D".into(), "true".into()),
                ("E".into(), "<nil>".into()),
            ]
        );
        assert_eq!(parse_flat_object("{}"), Some(vec![]));
        assert_eq!(parse_flat_object(r#"{"A": {"nested": 1}}"#), None);
    }

    #[test]
    fn the_vars_file_overrides_defaults_and_empty_defaults_are_skipped() {
        let dir = std::env::temp_dir().join(format!("ledgebar-vars-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let plugin = dir.join("p.5m.sh");
        std::fs::write(&plugin, "# <xbar.var>number(VAR_N=22): n</xbar.var>\n# <xbar.var>string(VAR_TOKEN=\"\"): t</xbar.var>\n# <xbar.var>string(VAR_KEEP=\"k\"): k</xbar.var>\n").unwrap();
        assert_eq!(env_for(&plugin), vec![("VAR_N".into(), "22".into()), ("VAR_KEEP".into(), "k".into())]);
        std::fs::write(json_path(&plugin), r#"{"VAR_N": 99, "VAR_TOKEN": "secret"}"#).unwrap();
        assert_eq!(
            env_for(&plugin),
            vec![("VAR_N".into(), "99".into()), ("VAR_KEEP".into(), "k".into()), ("VAR_TOKEN".into(), "secret".into())]
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn saving_types_values_by_declaration_and_keeps_other_keys() {
        let dir = std::env::temp_dir().join(format!("ledgebar-vars-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let plugin = dir.join("p.5m.sh");
        std::fs::write(
            &plugin,
            "# <xbar.var>number(VAR_N=22): n</xbar.var>\n# <xbar.var>boolean(VAR_B=true): b</xbar.var>\n\
             # <xbar.var>string(VAR_S=\"x\"): s</xbar.var>\n# <xbar.var>select(VAR_C=\"a\"): c [a, b]</xbar.var>\n",
        )
        .unwrap();
        std::fs::write(json_path(&plugin), r#"{"VAR_N": 5, "EXTRA": 3.5}"#).unwrap();
        let mut values = current(&plugin);
        assert_eq!(values.iter().map(|(_, v)| v.as_str()).collect::<Vec<_>>(), ["5", "true", "x", "a"]);
        values[0].1 = "7".into();
        values[1].1 = "false".into();
        values[2].1 = "say \"hi\"\\n".into();
        values[3].1 = "b".into();
        save(&plugin, &values).unwrap();
        let text = std::fs::read_to_string(json_path(&plugin)).unwrap();
        assert!(text.contains(r#""VAR_N": 7"#) && text.contains(r#""VAR_B": false"#), "{text}");
        assert!(text.contains(r#""EXTRA": 3.5"#), "{text}");
        let env = env_for(&plugin);
        let get = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
        assert_eq!(get("VAR_S").as_deref(), Some("say \"hi\"\\n"));
        assert_eq!(get("VAR_C").as_deref(), Some("b"));
        values[0].1 = "not a number".into();
        save(&plugin, &values).unwrap();
        assert_eq!(current(&plugin)[0].1, "not a number");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
