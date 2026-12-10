//! xbar プラグイン出力のパーサー。
//! 書式: https://github.com/matryer/xbar-plugins/blob/main/CONTRIBUTING.md

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Item {
    pub text: String,
    pub params: Vec<(String, String)>,
    pub separator: bool,
    pub children: Vec<Item>,
}

impl Item {
    pub fn param(&self, key: &str) -> Option<&str> {
        self.params.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
}

#[derive(Debug, Clone, Default)]
pub struct Output {
    /// 区切り `---` より前の行。複数あればタスクバー上で巡回表示する
    pub header: Vec<Item>,
    /// 区切り以降。`--` の数で入れ子になる
    pub body: Vec<Item>,
}

fn parse_params(s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut chars = s.char_indices().peekable();
    while let Some(&(start, c)) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
            continue;
        }
        // key
        let mut end = start;
        while let Some(&(i, c)) = chars.peek() {
            if c.is_ascii_alphanumeric() || c == '_' {
                end = i + c.len_utf8();
                chars.next();
            } else {
                break;
            }
        }
        let key = s[start..end].to_ascii_lowercase();
        if chars.peek().map(|&(_, c)| c) != Some('=') {
            // key=value でない語は読み飛ばす
            while let Some(&(_, c)) = chars.peek() {
                if c.is_whitespace() {
                    break;
                }
                chars.next();
            }
            continue;
        }
        chars.next(); // '='
        let value = match chars.peek().map(|&(_, c)| c) {
            Some(q @ ('"' | '\'')) => {
                chars.next();
                let mut v = String::new();
                for (_, c) in chars.by_ref() {
                    if c == q {
                        break;
                    }
                    v.push(c);
                }
                v
            }
            _ => {
                let mut v = String::new();
                while let Some(&(_, c)) = chars.peek() {
                    if c.is_whitespace() {
                        break;
                    }
                    v.push(c);
                    chars.next();
                }
                v
            }
        };
        if !key.is_empty() {
            out.push((key, value));
        }
    }
    out
}

/// 1 行を (入れ子の深さ, 項目) にする
pub fn parse_line(raw: &str) -> (usize, Item) {
    let mut line = raw.trim_end_matches(['\r', '\n']);
    let mut depth = 0;
    while line.starts_with("--") && line != "---" {
        line = &line[2..];
        depth += 1;
    }
    if line.trim() == "---" {
        return (depth, Item { separator: true, ..Default::default() });
    }
    let (text, params) = match line.split_once('|') {
        Some((t, p)) => (t, parse_params(p)),
        None => (line, Vec::new()),
    };
    let mut item = Item { text: text.to_string(), params, ..Default::default() };
    if item.param("trim") != Some("false") {
        item.text = item.text.trim().to_string();
    }
    if let Some(n) = item.param("length").and_then(|v| v.parse::<usize>().ok()) {
        if item.text.chars().count() > n && n > 0 {
            item.text = item.text.chars().take(n - 1).collect::<String>() + "…";
        }
    }
    (depth, item)
}

fn insert(list: &mut Vec<Item>, depth: usize, item: Item) {
    // 親が無いのに深い行が来ても、xbar と同じく入れられる一番深い所に置く
    match list.last_mut() {
        Some(parent) if depth > 0 && !parent.separator => insert(&mut parent.children, depth - 1, item),
        _ => list.push(item),
    }
}

pub fn parse_output(out: &str) -> Output {
    let mut result = Output::default();
    let mut in_body = false;
    for raw in out.lines() {
        if raw.trim().is_empty() {
            continue;
        }
        if !in_body && raw.trim() == "---" {
            in_body = true;
            continue;
        }
        let (depth, item) = parse_line(raw);
        if in_body {
            insert(&mut result.body, depth, item);
        } else {
            result.header.push(item);
        }
    }
    result
}

/// `color=` の値を RGB にする。xbar は CSS の色名も受け付けるので主なものに対応する
pub fn parse_color(s: &str) -> Option<(u8, u8, u8)> {
    let s = s.trim();
    if let Some(hex) = s.strip_prefix('#') {
        let v = |h: &str| u8::from_str_radix(h, 16).ok();
        return match hex.len() {
            6 => Some((v(&hex[0..2])?, v(&hex[2..4])?, v(&hex[4..6])?)),
            3 => {
                let d = |i: usize| v(&hex[i..i + 1]).map(|x| x * 17);
                Some((d(0)?, d(1)?, d(2)?))
            }
            _ => None,
        };
    }
    Some(match s.to_ascii_lowercase().as_str() {
        "black" => (0, 0, 0),
        "white" => (255, 255, 255),
        "red" => (255, 69, 58),
        "green" => (48, 209, 88),
        "blue" => (10, 132, 255),
        "yellow" => (255, 214, 10),
        "orange" => (255, 159, 10),
        "purple" => (191, 90, 242),
        "pink" => (255, 55, 95),
        "cyan" => (100, 210, 255),
        "gray" | "grey" => (152, 152, 157),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_and_nested_body() {
        let o = parse_output("A\nB | color=red\n---\nx | href=\"https://e.com/a b\"\nsub\n--c1\n----c2\n--c3\n---\nlast\n");
        assert_eq!(o.header.len(), 2);
        assert_eq!(o.header[1].param("color"), Some("red"));
        assert_eq!(o.body[0].param("href"), Some("https://e.com/a b"));
        assert_eq!(o.body[1].children.len(), 2);
        assert_eq!(o.body[1].children[0].children[0].text, "c2");
        assert!(o.body[2].separator);
        assert_eq!(o.body[3].text, "last");
    }

    #[test]
    fn params_and_length() {
        let (_, i) = parse_line("Hello world | bash='/x y.sh' param1=a terminal=false length=5");
        assert_eq!(i.text, "Hell…");
        assert_eq!(i.param("bash"), Some("/x y.sh"));
        assert_eq!(i.param("param1"), Some("a"));
        assert_eq!(i.param("terminal"), Some("false"));
    }

    #[test]
    fn nested_separator() {
        let o = parse_output("t\n---\nsub\n--a\n-----\n--b\n");
        let c = &o.body[0].children;
        assert_eq!(c.len(), 3);
        assert!(c[1].separator);
    }

    #[test]
    fn colors() {
        assert_eq!(parse_color("#ff8a80"), Some((255, 138, 128)));
        assert_eq!(parse_color("#fff"), Some((255, 255, 255)));
        assert_eq!(parse_color("Red"), Some((255, 69, 58)));
        assert_eq!(parse_color("nope"), None);
    }
}
