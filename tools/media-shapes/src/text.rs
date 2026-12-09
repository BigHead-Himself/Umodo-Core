//! Markdown into a Parley layout (headings, emphasis, strong, lists, code), and glyphs drawn into the figures'
//! images with ab_glyph from the same font files Parley chose.

use ab_glyph::{Font, FontRef, GlyphId, PxScale};
use core_drawing::raster::Image;
use parley::{FontContext, FontFamily, FontStyle, FontWeight, Layout, LayoutContext, PositionedLayoutItem, StyleProperty};
use pulldown_cmark::{Event, HeadingLevel, Parser, Tag, TagEnd};
use std::collections::HashMap;
use std::ops::Range;

/// Plain text and its style spans, from Markdown.
pub struct Styled {
    pub text: String,
    pub spans: Vec<(Range<usize>, Span)>,
}

#[derive(Clone, Copy, Debug)]
pub enum Span {
    Size(f32),
    Bold,
    Italic,
    Code,
    Color([u8; 4]),
}

pub fn markdown(md: &str, base: f32) -> Styled {
    let mut text = String::new();
    let mut spans = Vec::new();
    let mut open: Vec<(usize, Span)> = Vec::new();
    let mut list_depth = 0usize;
    for ev in Parser::new(md) {
        match ev {
            Event::Start(Tag::Heading { level, .. }) => {
                let k = match level {
                    HeadingLevel::H1 => 1.6,
                    HeadingLevel::H2 => 1.35,
                    _ => 1.15,
                };
                open.push((text.len(), Span::Size(base * k)));
                open.push((text.len(), Span::Bold));
            }
            Event::End(TagEnd::Heading(_)) => {
                for _ in 0..2 {
                    if let Some((s, sp)) = open.pop() {
                        spans.push((s..text.len(), sp));
                    }
                }
                text.push('\n');
            }
            Event::Start(Tag::Emphasis) => open.push((text.len(), Span::Italic)),
            Event::Start(Tag::Strong) => open.push((text.len(), Span::Bold)),
            Event::End(TagEnd::Emphasis) | Event::End(TagEnd::Strong) => {
                if let Some((s, sp)) = open.pop() {
                    spans.push((s..text.len(), sp));
                }
            }
            Event::Start(Tag::List(_)) => list_depth += 1,
            Event::End(TagEnd::List(_)) => list_depth = list_depth.saturating_sub(1),
            Event::Start(Tag::Item) => {
                let s = text.len();
                text.push_str("• ");
                spans.push((s..text.len(), Span::Color([200, 80, 40, 255])));
            }
            Event::End(TagEnd::Item) => {
                if !text.ends_with('\n') {
                    text.push('\n');
                }
            }
            Event::End(TagEnd::Paragraph) => {
                if !text.ends_with('\n') {
                    text.push('\n');
                }
            }
            Event::Code(c) => {
                let s = text.len();
                text.push_str(&c);
                spans.push((s..text.len(), Span::Code));
            }
            Event::Text(t) => text.push_str(&t),
            Event::SoftBreak => text.push(' '),
            Event::HardBreak => text.push('\n'),
            _ => {}
        }
    }
    while text.ends_with('\n') {
        text.pop();
    }
    let n = text.len();
    for (r, _) in &mut spans {
        r.end = r.end.min(n);
    }
    Styled { text, spans }
}

/// Builds the layout (shaping happens here; line breaking is separate and can be redone).
pub fn build(fcx: &mut FontContext, lcx: &mut LayoutContext<[u8; 4]>, st: &Styled, base: f32, family: &str, color: [u8; 4]) -> Layout<[u8; 4]> {
    let mut b = lcx.ranged_builder(fcx, &st.text, 1.0, false);
    b.push_default(StyleProperty::FontSize(base));
    b.push_default(StyleProperty::FontFamily(FontFamily::named(family)));
    b.push_default(StyleProperty::Brush(color));
    b.push_default(StyleProperty::LineHeight(parley::LineHeight::FontSizeRelative(1.25)));
    for (r, sp) in &st.spans {
        if r.is_empty() {
            continue;
        }
        match *sp {
            Span::Size(s) => b.push(StyleProperty::FontSize(s), r.clone()),
            Span::Bold => b.push(StyleProperty::FontWeight(FontWeight::BOLD), r.clone()),
            Span::Italic => b.push(StyleProperty::FontStyle(FontStyle::Italic), r.clone()),
            Span::Code => b.push(StyleProperty::FontFamily(FontFamily::named("Consolas")), r.clone()),
            Span::Color(c) => b.push(StyleProperty::Brush(c), r.clone()),
        }
    }
    b.build(&st.text)
}

/// Draws the layout's glyphs into `im` (shape units times `k`, moved by `dx`, `dy`).
pub fn draw_layout(im: &mut Image, layout: &Layout<[u8; 4]>, dx: f32, dy: f32, k: f32) {
    let mut fonts: HashMap<(u64, u32), FontRef<'_>> = HashMap::new();
    for line in layout.lines() {
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(gr) = item else { continue };
            let run = gr.run();
            let fd = run.font();
            let key = (fd.data.id(), fd.index);
            let bytes: &[u8] = fd.data.data();
            let font = fonts.entry(key).or_insert_with(|| FontRef::try_from_slice_and_index(unsafe { std::mem::transmute::<&[u8], &'static [u8]>(bytes) }, fd.index).expect("font"));
            let upem = font.units_per_em().unwrap_or(2048.0);
            let size = run.font_size() * k;
            let scale = PxScale::from(size * font.height_unscaled() / upem);
            let c = gr.style().brush;
            let col = [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, c[3] as f32 / 255.0];
            for g in gr.positioned_glyphs() {
                let glyph = GlyphId(g.id as u16).with_scale_and_position(scale, ab_glyph::point(dx + g.x * k, dy + g.y * k));
                if let Some(o) = font.outline_glyph(glyph) {
                    let bb = o.px_bounds();
                    o.draw(|x, y, cov| {
                        let px = bb.min.x as i64 + x as i64;
                        let py = bb.min.y as i64 + y as i64;
                        if px >= 0 && py >= 0 && (px as usize) < im.w && (py as usize) < im.h {
                            let a = cov.clamp(0.0, 1.0) * col[3];
                            let p = &mut im.px[py as usize * im.w + px as usize];
                            for ch in 0..3 {
                                p[ch] = col[ch] * a + p[ch] * (1.0 - a);
                            }
                            p[3] = a + p[3] * (1.0 - a);
                        }
                    });
                }
            }
        }
    }
}
