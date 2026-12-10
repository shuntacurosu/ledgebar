use std::collections::HashMap;

pub struct Need {
    pub key: String,
    pub width: f32,
}

/// Where an item sits on the bar, in pixels from the bar's left edge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    pub x0: f32,
    pub x1: f32,
}

#[derive(Default)]
pub struct StickyWidths(HashMap<String, f32>);

impl StickyWidths {
    pub fn arrange(&mut self, needs: &[Need]) -> Vec<Span> {
        let mut x = 0.0;
        needs
            .iter()
            .map(|need| {
                let w = self.0.entry(need.key.clone()).or_insert(0.0);
                *w = w.max(need.width.ceil());
                let span = Span { x0: x, x1: x + *w };
                x += *w;
                span
            })
            .collect()
    }

    pub fn forget(&mut self, key: &str) {
        self.0.remove(key);
    }
}

pub fn origin(tray_left: i32, taskbar_top: i32, width: i32, margin: i32) -> (i32, i32) {
    (tray_left - width - margin, taskbar_top)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn needs(v: &[(&str, f32)]) -> Vec<Need> {
        v.iter().map(|(k, w)| Need { key: k.to_string(), width: *w }).collect()
    }

    fn spans(v: &[(f32, f32)]) -> Vec<Span> {
        v.iter().map(|&(x0, x1)| Span { x0, x1 }).collect()
    }

    #[test]
    fn shorter_text_does_not_move_its_neighbors() {
        let mut s = StickyWidths::default();
        let before = s.arrange(&needs(&[("clock", 100.0), ("cpu", 50.0)]));
        let after = s.arrange(&needs(&[("clock", 60.0), ("cpu", 50.0)]));
        assert_eq!(before, after);
    }

    #[test]
    fn longer_text_widens_and_pushes_neighbors() {
        let mut s = StickyWidths::default();
        s.arrange(&needs(&[("clock", 100.0), ("cpu", 50.0)]));
        let after = s.arrange(&needs(&[("clock", 120.0), ("cpu", 50.0)]));
        assert_eq!(after, spans(&[(0.0, 120.0), (120.0, 170.0)]));
    }

    #[test]
    fn a_removed_plugin_starts_fresh() {
        let mut s = StickyWidths::default();
        s.arrange(&needs(&[("a", 100.0)]));
        s.forget("a");
        assert_eq!(s.arrange(&needs(&[("a", 40.0)])), spans(&[(0.0, 40.0)]));
    }

    #[test]
    fn bar_sits_left_of_the_tray() {
        assert_eq!(origin(2283, 1392, 400, 8), (1875, 1392));
    }
}
