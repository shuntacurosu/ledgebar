//! ANSI SGR escapes in plugin output (xbar's `ansi=true`, the default), split into plain text and
//! styled ranges. Ranges count UTF-16 units because DirectWrite takes them that way.

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Style {
    pub start: u32,
    pub len: u32,
    pub fg: Option<(u8, u8, u8)>,
    pub bg: Option<(u8, u8, u8)>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Pen {
    fg: Option<(u8, u8, u8)>,
    bg: Option<(u8, u8, u8)>,
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
}

const ESC: char = '\u{1b}';

/// The 16 basic colors are Windows Terminal's default scheme (Campbell), readable on the dark
/// taskbar where xterm's (128, 0, 0) red is not; 16-255 are xterm's cube and gray ramp.
pub fn palette(n: u8) -> (u8, u8, u8) {
    const BASIC: [(u8, u8, u8); 16] = [
        (12, 12, 12),
        (197, 15, 31),
        (19, 161, 14),
        (193, 156, 0),
        (0, 55, 218),
        (136, 23, 152),
        (58, 150, 221),
        (204, 204, 204),
        (118, 118, 118),
        (231, 72, 86),
        (22, 198, 12),
        (249, 241, 165),
        (59, 120, 255),
        (180, 0, 158),
        (97, 214, 214),
        (242, 242, 242),
    ];
    const CUBE: [u8; 6] = [0, 95, 135, 175, 215, 255];
    match n {
        0..=15 => BASIC[n as usize],
        16..=231 => {
            let i = n - 16;
            (CUBE[(i / 36) as usize], CUBE[(i / 6 % 6) as usize], CUBE[(i % 6) as usize])
        }
        _ => {
            let g = 8 + 10 * (n - 232);
            (g, g, g)
        }
    }
}

fn apply(pen: &mut Pen, params: &[u32]) {
    let mut i = 0;
    while i < params.len() {
        match params[i] {
            0 => *pen = Pen::default(),
            1 => pen.bold = true,
            3 => pen.italic = true,
            4 => pen.underline = true,
            9 => pen.strike = true,
            22 => pen.bold = false,
            23 => pen.italic = false,
            24 => pen.underline = false,
            29 => pen.strike = false,
            n @ 30..=37 => pen.fg = Some(palette((n - 30) as u8)),
            n @ 90..=97 => pen.fg = Some(palette((n - 90 + 8) as u8)),
            39 => pen.fg = None,
            n @ 40..=47 => pen.bg = Some(palette((n - 40) as u8)),
            n @ 100..=107 => pen.bg = Some(palette((n - 100 + 8) as u8)),
            49 => pen.bg = None,
            kind @ (38 | 48) => {
                let color = match params.get(i + 1) {
                    Some(5) => params.get(i + 2).map(|&n| (palette(n.min(255) as u8), 2)),
                    Some(2) => params.get(i + 2..i + 5).map(|c| ((c[0] as u8, c[1] as u8, c[2] as u8), 4)),
                    _ => None,
                };
                if let Some((rgb, used)) = color {
                    if kind == 38 {
                        pen.fg = Some(rgb);
                    } else {
                        pen.bg = Some(rgb);
                    }
                    i += used;
                }
            }
            _ => {}
        }
        i += 1;
    }
}

/// Plain text and its styled ranges. Escapes other than SGR (`ESC [ ... m`) are dropped.
pub fn parse(s: &str) -> (String, Vec<Style>) {
    let mut text = String::with_capacity(s.len());
    let mut styles: Vec<Style> = Vec::new();
    let mut pen = Pen::default();
    let mut pos = 0u32;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c != ESC {
            let units = c.len_utf16() as u32;
            text.push(c);
            if pen != Pen::default() {
                match styles.last_mut() {
                    Some(last) if last.start + last.len == pos && same_pen(last, &pen) => last.len += units,
                    _ => styles.push(Style {
                        start: pos,
                        len: units,
                        fg: pen.fg,
                        bg: pen.bg,
                        bold: pen.bold,
                        italic: pen.italic,
                        underline: pen.underline,
                        strike: pen.strike,
                    }),
                }
            }
            pos += units;
            continue;
        }
        if chars.peek() != Some(&'[') {
            chars.next();
            continue;
        }
        chars.next();
        let mut body = String::new();
        for c in chars.by_ref() {
            if ('\u{40}'..='\u{7e}').contains(&c) {
                if c == 'm' {
                    let params: Vec<u32> = if body.is_empty() {
                        vec![0]
                    } else {
                        body.split(';').map(|p| p.parse().unwrap_or(0)).collect()
                    };
                    apply(&mut pen, &params);
                }
                break;
            }
            body.push(c);
        }
    }
    (text, styles)
}

fn same_pen(s: &Style, p: &Pen) -> bool {
    s.fg == p.fg && s.bg == p.bg && s.bold == p.bold && s.italic == p.italic && s.underline == p.underline && s.strike == p.strike
}

/// Styles cut to the first `units` UTF-16 units, for `length=` truncation.
pub fn clip(styles: &mut Vec<Style>, units: u32) {
    styles.retain(|s| s.start < units);
    for s in styles {
        s.len = s.len.min(units - s.start);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_and_resets_become_ranges() {
        let (text, styles) = parse("\u{1b}[31mred\u{1b}[0m plain \u{1b}[1;92mOK\u{1b}[39m!");
        assert_eq!(text, "red plain OK!");
        assert_eq!(styles.len(), 3);
        assert_eq!((styles[0].start, styles[0].len, styles[0].fg), (0, 3, Some((197, 15, 31))));
        assert_eq!((styles[1].start, styles[1].len, styles[1].fg, styles[1].bold), (10, 2, Some((22, 198, 12)), true));
        assert_eq!((styles[2].start, styles[2].len, styles[2].fg, styles[2].bold), (12, 1, None, true));
    }

    #[test]
    fn extended_colors_and_backgrounds() {
        let (_, s) = parse("\u{1b}[38;5;208ma\u{1b}[38;2;1;2;3mb\u{1b}[48;5;21;4mc\u{1b}[48;2;9;9;9;3md\u{1b}[49;41me\u{1b}[103;49mf");
        assert_eq!(s[0].fg, Some((255, 135, 0)));
        assert_eq!(s[1].fg, Some((1, 2, 3)));
        assert!(s[2].underline && s[2].fg == Some((1, 2, 3)) && s[2].bg == Some((0, 0, 255)));
        assert!(s[3].italic && s[3].underline && s[3].bg == Some((9, 9, 9)));
        assert_eq!(s[4].bg, Some((197, 15, 31)));
        assert_eq!(s[5].bg, None);
    }

    #[test]
    fn other_escapes_are_dropped_and_ranges_count_utf16() {
        let (text, s) = parse("\u{1b}[2K\u{1b}[34m🍕x\u{1b}[m y");
        assert_eq!(text, "🍕x y");
        assert_eq!((s[0].start, s[0].len), (0, 3));
        let mut s = s;
        clip(&mut s, 2);
        assert_eq!(s[0].len, 2);
    }
}
