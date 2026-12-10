//! 帯の上の項目の並び。

use std::collections::HashMap;

/// 項目ごとの、これまでで一番広かった幅。文字が短くなっても縮めないので、
/// 数字やヘッダの巡回で左隣の項目がずれない。
#[derive(Default)]
pub struct StickyWidths(HashMap<String, f32>);

impl StickyWidths {
    /// `items` は (項目のキー, 今の文字に必要な幅)。各項目の (x0, x1) を左から詰めて返す
    pub fn arrange(&mut self, items: &[(String, f32)]) -> Vec<(f32, f32)> {
        let mut x = 0.0;
        items
            .iter()
            .map(|(key, need)| {
                let w = self.0.entry(key.clone()).or_insert(0.0);
                *w = w.max(need.ceil());
                let slot = (x, x + *w);
                x += *w;
                slot
            })
            .collect()
    }

    pub fn forget(&mut self, key: &str) {
        self.0.remove(key);
    }
}

/// 帯の左上の画面座標。通知領域の左端から `margin` 空けて右寄せにする
pub fn origin(tray_left: i32, taskbar_top: i32, width: i32, margin: i32) -> (i32, i32) {
    (tray_left - width - margin, taskbar_top)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(v: &[(&str, f32)]) -> Vec<(String, f32)> {
        v.iter().map(|(k, w)| (k.to_string(), *w)).collect()
    }

    #[test]
    fn shorter_text_does_not_move_its_neighbors() {
        let mut s = StickyWidths::default();
        let before = s.arrange(&items(&[("clock", 100.0), ("cpu", 50.0)]));
        let after = s.arrange(&items(&[("clock", 60.0), ("cpu", 50.0)]));
        assert_eq!(before, after);
    }

    #[test]
    fn longer_text_widens_and_pushes_neighbors() {
        let mut s = StickyWidths::default();
        s.arrange(&items(&[("clock", 100.0), ("cpu", 50.0)]));
        let after = s.arrange(&items(&[("clock", 120.0), ("cpu", 50.0)]));
        assert_eq!(after, vec![(0.0, 120.0), (120.0, 170.0)]);
    }

    #[test]
    fn a_removed_plugin_starts_fresh() {
        let mut s = StickyWidths::default();
        s.arrange(&items(&[("a", 100.0)]));
        s.forget("a");
        assert_eq!(s.arrange(&items(&[("a", 40.0)])), vec![(0.0, 40.0)]);
    }

    #[test]
    fn bar_sits_left_of_the_tray() {
        assert_eq!(origin(2283, 1392, 400, 8), (1875, 1392));
    }
}
