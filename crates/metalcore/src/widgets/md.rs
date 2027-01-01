//! Shows the little markdown that tooltips, hints and descriptions use (`umodo_formats::md`).

use crate::fonts;
use crate::theme::Theme;
use egui::{Color32, FontId, Stroke, TextFormat, text::LayoutJob};
pub use umodo_formats::md::plain;
use umodo_formats::md::{Mark, lines};

fn format(t: &Theme, m: Mark, font: &FontId, c: Color32) -> TextFormat {
    let size = font.size * [1.0, 1.35, 1.2, 1.1][m.head.min(3) as usize];
    let family = if m.code {
        egui::FontFamily::Monospace
    } else if m.strong || m.head > 0 {
        fonts::strong()
    } else {
        font.family.clone()
    };
    let color = if m.link {
        t.c.minor_strong
    } else if m.code {
        t.c.accent_2_light
    } else if m.strong || m.head > 0 {
        t.c.text_strong
    } else {
        c
    };
    TextFormat {
        font_id: FontId::new(if m.code { size * 0.95 } else { size }, family),
        color,
        italics: m.italic,
        background: if m.code { t.c.inset.gamma_multiply(0.6) } else { Color32::TRANSPARENT },
        strikethrough: if m.struck { Stroke::new(1.0, color) } else { Stroke::NONE },
        ..Default::default()
    }
}

/// Lays a text with markdown out.
pub fn job(t: &Theme, text: &str, font: FontId, c: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    for l in lines(text) {
        if !job.text.is_empty() {
            job.append("\n", 0.0, format(t, Mark::default(), &font, c));
        }
        for (s, m) in l {
            job.append(&s, 0.0, format(t, m, &font, c));
        }
    }
    job
}
