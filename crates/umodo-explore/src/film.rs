//! A film made of pictures, such as those of a screen that was recorded: what is to be seen at a moment of it.

use crate::pictures::Pictures;
use egui::{Align2, Color32, Rect, Response, Sense, Ui, pos2, vec2};
use metalcore::{icons, th};

/// All moments are in seconds from its beginning.
pub struct Film<'a> {
    /// Each is to be seen from its moment on.
    pub pictures: &'a [(f64, String)],
    /// Where a pointer is from a moment on, as a part of the width and the height.
    pub points: &'a [(f64, f32, f32)],
    /// What is written below it, from when to when.
    pub says: &'a [(f64, f64, String)],
    pub at: f64,
    pub on: bool,
    /// What stands there as long as there is no picture.
    pub none: (&'a str, &'a str),
}

/// The last one that begins before a moment, or else the first one.
fn last<T>(all: &[T], at: f64, of: impl Fn(&T) -> f64) -> Option<&T> {
    all.get(all.partition_point(|x| of(x) <= at).saturating_sub(1))
}

impl Film<'_> {
    /// In how many seconds something else is to be seen.
    pub fn next(&self) -> Option<f64> {
        let all = [
            self.pictures.get(self.pictures.partition_point(|x| x.0 <= self.at)).map(|x| x.0),
            self.points.get(self.points.partition_point(|x| x.0 <= self.at)).map(|x| x.0),
            self.says.iter().flat_map(|s| [s.0, s.1]).filter(|x| *x > self.at).min_by(f64::total_cmp),
        ];
        all.into_iter().flatten().min_by(f64::total_cmp).map(|x| x - self.at)
    }

    /// In all the room there is.
    pub fn show(&self, ui: &mut Ui, pics: &mut Pictures) -> Response {
        let t = th(ui);
        let room = ui.available_rect_before_wrap();
        let resp = ui.allocate_rect(room, Sense::click());
        ui.painter().rect_filled(room, t.round_small(), t.c.inset);
        let say = |icon: &str, s: &str| {
            icons::beside(ui.painter(), room.center(), Align2::CENTER_CENTER, icon, s, t.size.text, t.c.muted);
        };
        let path = last(self.pictures, self.at, |x| x.0).map(|x| &x.1);
        let want = room.width().max(room.height()).max(800.0);
        let tex = path.and_then(|p| pics.get(ui.ctx(), p, want));
        // The next one is there when it is needed.
        if let Some((_, n)) = self.pictures.get(self.pictures.partition_point(|x| x.0 <= self.at)) {
            let _ = pics.get(ui.ctx(), n, want);
        }
        let p = ui.painter();
        let mut r = room;
        if let Some(tex) = &tex {
            let size = tex.size_vec2();
            r = Rect::from_center_size(room.center(), size * (room.width() / size.x).min(room.height() / size.y));
            p.image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            if let Some((_, x, y)) = last(self.points, self.at, |x| x.0) {
                let at = r.min + vec2(x * r.width(), y * r.height());
                if r.contains(at) {
                    icons::paint(p, at + vec2(6.5, 8.5), "mouse-pointer-2", 19.0, Color32::BLACK);
                    icons::paint(p, at + vec2(6.0, 8.0), "mouse-pointer-2", 16.0, Color32::WHITE);
                }
            }
        } else if path.is_none() {
            say(self.none.0, self.none.1);
        } else if path.is_some_and(|p| pics.is_none(p)) {
            say("image-off", "This picture is gone");
        }
        // As below any film.
        if let Some((.., text)) = self.says.iter().find(|s| (s.0..=s.1).contains(&self.at)) {
            let g = p.layout(text.clone(), t.font(), Color32::WHITE, (r.width() - 40.0).max(80.0));
            let b = Rect::from_center_size(pos2(r.center().x, r.max.y - g.size().y / 2.0 - 12.0), g.size() + vec2(16.0, 8.0));
            p.rect_filled(b, 4.0, Color32::from_black_alpha(190));
            p.galley(b.min + vec2(8.0, 4.0), g, Color32::WHITE);
        }
        if !self.on && resp.hovered() && tex.is_some() {
            p.circle_filled(r.center(), 26.0, Color32::from_black_alpha(150));
            icons::paint(p, r.center(), "play", 26.0, Color32::WHITE);
        }
        if self.on && let Some(s) = self.next() {
            ui.ctx().request_repaint_after_secs(s.max(0.0) as f32);
        }
        resp
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_comes_next() {
        let pictures = [(0.0, "a".to_string()), (4.0, "b".to_string())];
        let says = [(1.0, 2.5, "Hello".to_string())];
        let mut f = Film { pictures: &pictures, points: &[(0.0, 0.5, 0.5), (3.0, 0.1, 0.1)], says: &says, at: 0.5, on: true, none: ("", "") };
        assert_eq!(f.next(), Some(0.5));
        f.at = 1.5;
        assert_eq!(f.next(), Some(1.0));
        f.at = 2.5;
        assert_eq!((f.next(), &last(f.pictures, f.at, |x| x.0).unwrap().1), (Some(0.5), &pictures[0].1));
        f.at = 4.0;
        assert_eq!((f.next(), &last(f.pictures, f.at, |x| x.0).unwrap().1), (None, &pictures[1].1));
    }
}
