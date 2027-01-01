//! A list without an end: things of any height below each other, each with a number. Only those in sight are drawn.

use egui::{Id, Layout, Rect, ScrollArea, Ui, UiBuilder, pos2, vec2};
use std::collections::BTreeMap;

pub struct Reel {
    /// The number of the first and of the last one.
    pub from: i64,
    pub to: i64,
    /// How high one is taken for until it was seen.
    pub guess: f32,
}

/// What is in sight.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ReelShown {
    pub first: i64,
    pub last: i64,
    /// The one in the middle.
    pub mid: i64,
    /// A button of the mouse was pressed in this one just now.
    pub pressed: Option<i64>,
}

#[derive(Clone, Default)]
struct Kept {
    from: i64,
    /// Where it is scrolled to, and how much that has to change.
    at: f32,
    by: f32,
    high: BTreeMap<i64, f32>,
    /// It is on its way to this one: to its end, or to its beginning. For so many pictures at most.
    going: Option<(i64, bool, u8)>,
}

impl Reel {
    /// Goes to one: its beginning to the upper edge of the place, or its end to the lower one.
    pub fn go(ui: &Ui, id: Id, n: i64, end: bool) {
        ui.data_mut(|d| d.get_temp_mut_or_default::<Kept>(id).going = Some((n, end, 60)));
    }

    /// `draw` draws one of them. False: it isn't there yet.
    pub fn show(&self, ui: &mut Ui, id: Id, mut draw: impl FnMut(&mut Ui, i64) -> bool) -> ReelShown {
        let mut k: Kept = ui.data(|d| d.get_temp(id)).unwrap_or_else(|| Kept { from: self.from, ..Default::default() });
        let (from, to, guess) = (self.from, self.to.max(self.from), self.guess.max(8.0));
        let high = |k: &Kept, n: i64| k.high.get(&n).copied().unwrap_or(guess);
        let above = |k: &Kept, n: i64| (from..n).map(|m| high(k, m)).sum::<f32>();
        // What came in front of it, or went there, doesn't move what is in sight.
        k.by += if k.from < from { -(k.from..from).map(|n| high(&k, n)).sum::<f32>() } else { above(&k, k.from) };
        k.from = from;
        let all = above(&k, to + 1);
        let place = ui.available_height();
        let end = (all - place).max(0.0);
        let mut area = ScrollArea::vertical().id_salt(id).auto_shrink([false, false]);
        if let Some((n, at_end, _)) = k.going {
            let n = n.clamp(from, to);
            area = area.vertical_scroll_offset(if at_end { above(&k, n + 1) - place } else { above(&k, n) }.clamp(0.0, end));
        } else if k.by != 0.0 {
            area = area.vertical_scroll_offset((k.at + k.by).clamp(0.0, end));
        }
        k.by = 0.0;
        let mut out = ReelShown { first: to, last: from, ..Default::default() };
        let (mut new, mut shift, mut waits, mut near) = (vec![], 0.0, false, f32::MAX);
        let pressed = ui.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()).flatten());
        let o = area.show_viewport(ui, |ui, sight| {
            ui.set_height(all);
            let (o, wide) = (ui.max_rect().min, ui.available_width());
            let clip = ui.clip_rect();
            let mut y = 0.0;
            for n in from..=to {
                let h = high(&k, n);
                let r = Rect::from_min_size(pos2(o.x, o.y + y), vec2(wide, h));
                if y + h > sight.min.y && y < sight.max.y {
                    (out.first, out.last) = (out.first.min(n), out.last.max(n));
                    let far = (y + h / 2.0 - sight.center().y).abs() - h / 2.0;
                    if far < near {
                        (near, out.mid) = (far, n);
                    }
                    let mut one = ui.new_child(UiBuilder::new().id_salt(("reel", n)).max_rect(r).layout(Layout::top_down(egui::Align::Min)));
                    if draw(&mut one, n) {
                        let is = one.min_rect().height();
                        if (is - h).abs() > 0.5 || !k.high.contains_key(&n) {
                            new.push((n, is));
                            // What begins above the place grows upwards: what is in sight stays where it is.
                            shift += if y < sight.min.y { is - h } else { 0.0 };
                        }
                    } else {
                        waits = true;
                    }
                    if pressed.is_some_and(|p| r.contains(p) && clip.contains(p)) {
                        out.pressed = Some(n);
                    }
                }
                y += h;
            }
        });
        let grown = new.iter().any(|(n, h)| (high(&k, *n) - h).abs() > 0.5);
        k.high.extend(new);
        k.at = o.state.unclamped_offset().y;
        if let Some((_, _, left)) = &mut k.going {
            *left = left.saturating_sub(1);
            if !grown && !waits || *left == 0 {
                k.going = None;
            }
        } else {
            k.by = shift;
        }
        if grown {
            ui.ctx().request_discard("how high things in a list are");
            ui.ctx().request_repaint();
        } else if k.going.is_some() {
            ui.ctx().request_repaint();
        }
        ui.data_mut(|d| d.insert_temp(id, k));
        out
    }
}
