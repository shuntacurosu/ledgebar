include!(concat!(env!("OUT_DIR"), "/emoji.rs"));

fn lookup(name: &str) -> Option<&'static str> {
    BY_NAME.binary_search_by(|(n, _)| (*n).cmp(name)).ok().map(|i| BY_NAME[i].1)
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '+' | '-')
}

pub fn emojize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find(':') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let name_len = after.find(|c: char| !is_name_char(c)).unwrap_or(after.len());
        let emoji = after[name_len..].starts_with(':').then(|| lookup(&after[..name_len])).flatten();
        match emoji {
            Some(e) => {
                out.push_str(e);
                rest = &after[name_len + 1..];
            }
            None => {
                out.push(':');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_sorted_for_binary_search() {
        assert!(BY_NAME.windows(2).all(|w| w[0].0 < w[1].0));
        assert_eq!(BY_NAME.len(), 870);
    }

    #[test]
    fn replaces_known_names_and_leaves_the_rest() {
        assert_eq!(emojize(":pizza: 12:30"), "🍕 12:30");
        assert_eq!(emojize("t:z:+1:"), "t:z👍");
        assert_eq!(emojize(":uk::jp:"), "🇬🇧🇯🇵");
        assert_eq!(emojize(":nope: :Pizza:"), ":nope: :Pizza:");
        assert_eq!(emojize("::"), "::");
    }
}
