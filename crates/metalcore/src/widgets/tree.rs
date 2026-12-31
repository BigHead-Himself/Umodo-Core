//! The lines of a tree: from each parent down to its last child, and from there to each child.

use crate::Theme;
use crate::theme::mix;
use egui::{Rect, Stroke, Ui};

/// Which lines go through each row of a tree. The rows are only known by how deep they are.
#[derive(Clone, Debug, Default)]
pub struct Branches {
    /// How deep a row is, and for each level down to its own whether something follows there below it.
    rows: Vec<(u8, u64)>,
}

impl Branches {
    /// `depths`: how deep each row is, from the first to the last. 0 has no parent.
    pub fn new(depths: impl DoubleEndedIterator<Item = usize>) -> Branches {
        let mut open = 0u64;
        let mut rows: Vec<(u8, u64)> = depths
            .rev()
            .map(|d| {
                let d = d.min(62);
                let below = open & ((1 << (d + 1)) - 1);
                // What is deeper ends here: it belongs to something else.
                open = open & ((1 << d) - 1) | 1 << d;
                (d as u8, below)
            })
            .collect();
        rows.reverse();
        Branches { rows }
    }

    pub fn depth(&self, n: usize) -> usize {
        self.rows.get(n).map_or(0, |r| r.0 as usize)
    }

    /// Draws the lines of a row. `r`: all of it, from where a row without a parent begins. `step`: how much further in each
    /// level is. `under`: where the middle of what a parent begins with is, from where it begins. `to`: how far the line to
    /// the row itself goes, from where that one begins.
    pub fn paint(&self, ui: &Ui, t: &Theme, n: usize, r: Rect, step: f32, under: f32, to: f32) {
        let Some((d, below)) = self.rows.get(n).copied() else { return };
        let line = Stroke::new(1.0, ink(t));
        let p = ui.painter();
        let x = |level: usize| (r.min.x + (level - 1) as f32 * step + under).round() + 0.5;
        for level in 1..=d as usize {
            let on = below >> level & 1 == 1;
            if level < d as usize {
                if on {
                    p.vline(x(level), r.y_range(), line);
                }
                continue;
            }
            let mid = r.center().y.round() + 0.5;
            p.vline(x(level), r.min.y..=if on { r.max.y } else { mid }, line);
            let end = r.min.x + d as f32 * step + to;
            if end > x(level) + 1.0 {
                p.hline(x(level)..=end, mid, line);
            }
        }
    }
}

/// The color of the lines: in sight, but behind everything that they join.
pub fn ink(t: &Theme) -> egui::Color32 {
    mix(t.c.panel, t.c.border_strong, if t.dark { 0.85 } else { 0.9 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_goes_down_to_the_last_child_and_no_further() {
        // a, a/b, a/b/c, a/d, e, e/f
        let b = Branches::new([0, 1, 2, 1, 0, 1].into_iter());
        let below = |n: usize, level: usize| b.rows[n].1 >> level & 1 == 1;
        assert!(below(0, 0), "e follows a");
        assert!(below(1, 1), "d follows b, below a");
        assert!(below(2, 1) && !below(2, 2), "the line to d goes past c, which is the last one of b");
        assert!(!below(3, 1), "nothing follows d below a: f belongs to e");
        assert!(!below(5, 1) && !below(5, 0));
        assert_eq!(b.depth(2), 2);
        assert!(Branches::new([0usize; 0].into_iter()).rows.is_empty());
    }
}
