//! 書式: https://github.com/matryer/xbar-plugins/blob/main/CONTRIBUTING.md

use crate::ansi;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Item {
    pub text: String,
    pub params: Vec<(String, String)>,
    pub separator: bool,
    pub children: Vec<Item>,
    pub styles: Vec<ansi::Style>,
}

impl Item {
    pub fn param(&self, key: &str) -> Option<&str> {
        self.params.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    pub fn size_pt(&self) -> Option<f32> {
        self.param("size").and_then(|s| s.parse().ok()).filter(|s: &f32| *s > 0.0)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Output {
    pub header: Vec<Item>,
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
            while let Some(&(_, c)) = chars.peek() {
                if c.is_whitespace() {
                    break;
                }
                chars.next();
            }
            continue;
        }
        chars.next();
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

pub struct Line {
    pub depth: usize,
    pub item: Item,
}

pub fn parse_line(raw: &str) -> Line {
    let mut line = raw.trim_end_matches(['\r', '\n']);
    let mut depth = 0;
    while line.starts_with("--") && line != "---" {
        line = &line[2..];
        depth += 1;
    }
    if line.trim() == "---" {
        return Line { depth, item: Item { separator: true, ..Default::default() } };
    }
    let (text, params) = match line.split_once('|') {
        Some((t, p)) => (t, parse_params(p)),
        None => (line, Vec::new()),
    };
    let mut item = Item { text: text.to_string(), params, ..Default::default() };
    if item.param("trim") != Some("false") {
        item.text = item.text.trim().to_string();
    }
    if item.param("emojize") != Some("false") {
        item.text = crate::emoji::emojize(&item.text);
    }
    if item.param("ansi") != Some("false") && item.text.contains('\u{1b}') {
        (item.text, item.styles) = ansi::parse(&item.text);
    }
    if let Some(n) = item.param("length").and_then(|v| v.parse::<usize>().ok()) {
        if item.text.chars().count() > n && n > 0 {
            let kept: String = item.text.chars().take(n - 1).collect();
            ansi::clip(&mut item.styles, kept.encode_utf16().count() as u32);
            item.text = kept + "…";
        }
    }
    Line { depth, item }
}

fn insert_at_deepest_parent(list: &mut Vec<Item>, depth: usize, item: Item) {
    match list.last_mut() {
        Some(parent) if depth > 0 && !parent.separator => insert_at_deepest_parent(&mut parent.children, depth - 1, item),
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
        let line = parse_line(raw);
        let hidden = line.depth == 0 && line.item.param("dropdown") == Some("false") && line.item.param("alternate") != Some("true");
        if in_body && hidden {
            continue;
        }
        if in_body {
            insert_at_deepest_parent(&mut result.body, line.depth, line.item);
        } else {
            result.header.push(line.item);
        }
    }
    result
}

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
        other => {
            let css = crate::css_colors::BY_NAME;
            return css.binary_search_by(|(n, _)| (*n).cmp(other)).ok().map(|i| css[i].1);
        }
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
        let i = parse_line("Hello world | bash='/x y.sh' param1=a terminal=false length=5").item;
        assert_eq!(i.text, "Hell…");
        assert_eq!(i.param("bash"), Some("/x y.sh"));
        assert_eq!(i.param("param1"), Some("a"));
        assert_eq!(i.param("terminal"), Some("false"));
    }

    #[test]
    fn emoji_names_are_converted_unless_disabled_and_count_as_one_char() {
        assert_eq!(parse_line(":zap: on").item.text, "⚡️ on");
        assert_eq!(parse_line(":zap: on | emojize=false").item.text, ":zap: on");
        assert_eq!(parse_line(":pizza: slice | length=3").item.text, "🍕 …");
    }

    #[test]
    fn ansi_escapes_become_styles_unless_disabled_and_survive_length() {
        let i = parse_line("\u{1b}[31mred\u{1b}[0m and more | length=6").item;
        assert_eq!(i.text, "red a…");
        assert_eq!((i.styles[0].start, i.styles[0].len), (0, 3));
        let raw = parse_line("\u{1b}[31mred | ansi=false").item;
        assert_eq!(raw.text, "\u{1b}[31mred");
        assert!(raw.styles.is_empty());
    }

    #[test]
    fn parameters_after_extra_pipes_still_count() {
        let i = parse_line("Open website | href=https://xbarapp.com | color=red | key=CmdOrCtrl+o").item;
        assert_eq!(i.text, "Open website");
        assert_eq!(i.param("href"), Some("https://xbarapp.com"));
        assert_eq!(i.param("color"), Some("red"));
    }

    #[test]
    fn dropdown_false_lines_stay_out_of_the_menu() {
        let o = parse_output("T | dropdown=false\n---\nshown\nhidden | dropdown=false\nsub\n--child | dropdown=false\n");
        assert_eq!(o.header.len(), 1);
        let texts: Vec<_> = o.body.iter().map(|i| i.text.as_str()).collect();
        assert_eq!(texts, ["shown", "sub"]);
        assert_eq!(o.body[1].children.len(), 1);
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
        assert_eq!(parse_color("IndianRed"), Some((205, 92, 92)));
        assert_eq!(parse_color("teal"), Some((0, 128, 128)));
        assert!(crate::css_colors::BY_NAME.windows(2).all(|w| w[0].0 < w[1].0));
    }
}
