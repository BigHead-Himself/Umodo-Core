//! Icons, by their Lucide names (<https://lucide.dev>). They come as a font, so that they can stand in any text and take any
//! size and color.

use egui::{Align2, Color32, FontFamily, FontId, Painter, Pos2, Rect};
use std::collections::HashMap;
use std::sync::OnceLock;

/// The family of fonts that the icons are in.
pub const FAMILY: &str = "icons";

/// Names that Umodo's files may use besides Lucide's own.
const ALSO: &[(&str, &str)] = &[
    ("robot", "bot"),
    ("sync", "refresh-cw"),
    ("gear", "settings"),
    ("close", "x"),
    ("delete", "x"),
    ("more", "ellipsis"),
    ("back", "arrow-left"),
    ("forward", "arrow-right"),
    ("help", "circle-question-mark"),
    ("warning", "triangle-alert"),
    ("picture", "image"),
    ("photo", "image"),
    ("sound", "volume-2"),
    ("speaker", "volume-2"),
    ("mic", "mic"),
    ("magnifier", "search"),
    ("page", "book-open"),
    ("canvas", "waypoints"),
    ("space", "orbit"),
    ("bridge", "cable"),
    ("doo", "play"),
    ("hotkey", "keyboard"),
    ("trigger", "zap"),
    ("theme", "palette"),
    ("tag", "tag"),
    ("context", "crosshair"),
];

fn all() -> &'static HashMap<&'static str, char> {
    static ALL: OnceLock<HashMap<&'static str, char>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut m: HashMap<_, _> = include_str!("../assets/lucide.txt")
            .lines()
            .filter_map(|l| {
                let (name, code) = l.split_once(' ')?;
                Some((name, char::from_u32(u32::from_str_radix(code, 16).ok()?)?))
            })
            .collect();
        for (also, name) in ALSO {
            if let Some(c) = m.get(name).copied() {
                m.entry(also).or_insert(c);
            }
        }
        m
    })
}

/// The character of an icon in the font of icons.
pub fn find(name: &str) -> Option<char> {
    all().get(name).copied()
}

/// Every name, sorted.
pub fn names() -> Vec<&'static str> {
    let mut v: Vec<_> = all().keys().copied().collect();
    v.sort_unstable();
    v
}

/// What to write for an icon, and in which font. What isn't an icon's name but an emoji or a letter or two is written as it is.
pub fn text(name: &str, size: f32) -> (String, FontId) {
    if let Some(c) = find(name) {
        return (c.into(), FontId::new(size, FontFamily::Name(FAMILY.into())));
    }
    let short = name.chars().count() <= 2 || !name.is_ascii();
    if short && !name.is_empty() {
        return (name.into(), FontId::proportional(size * if name.is_ascii() { 0.72 } else { 0.86 }));
    }
    (find("circle-question-mark").unwrap_or('?').into(), FontId::new(size, FontFamily::Name(FAMILY.into())))
}

/// Draws an icon with its middle at `at`, on whole pixels. "(R)" is the letter in a circle.
pub fn paint(p: &Painter, at: Pos2, name: &str, size: f32, color: Color32) {
    if name.is_empty() {
        return;
    }
    if let Some(s) = name.strip_prefix('(').and_then(|s| s.strip_suffix(')')).filter(|s| !s.is_empty()) {
        p.circle_stroke(at, size * 0.5, egui::Stroke::new((size / 13.0).max(1.0), color));
        return paint(p, at, s, size * 0.86, color);
    }
    let (text, font) = text(name, size);
    let g = p.layout_no_wrap(text, font, color);
    let k = p.pixels_per_point();
    let min = at - g.size() / 2.0;
    p.galley(Pos2::new((min.x * k).round() / k, (min.y * k).round() / k), g, color);
}

/// The same, as large as fits in `r`.
pub fn paint_in(p: &Painter, r: Rect, name: &str, color: Color32) {
    paint(p, r.center(), name, r.width().min(r.height()), color);
}

/// The icon at the left of some text, in one galley.
pub fn beside(p: &Painter, at: Pos2, a: Align2, icon: &str, text: &str, size: f32, color: Color32) -> Rect {
    let g = p.layout_no_wrap(text.into(), FontId::proportional(size), color);
    let wide = if icon.is_empty() { 0.0 } else { size * 1.15 + if text.is_empty() { 0.0 } else { size * 0.4 } };
    let r = a.anchor_size(at, egui::vec2(g.size().x + wide, g.size().y));
    paint(p, Pos2::new(r.min.x + size * 0.575, r.center().y), icon, size * 1.15, color);
    p.galley(Pos2::new(r.min.x + wide, r.min.y), g, color);
    r
}

#[cfg(test)]
mod tests {
    #[test]
    fn known() {
        assert!(super::names().len() > 2000);
        for n in ["play", "robot", "chevron-down", "folder", "settings", "grip-vertical"] {
            assert!(super::find(n).is_some(), "{n}");
        }
        assert_eq!(super::text("🎵", 10.0).0, "🎵");
    }
}
