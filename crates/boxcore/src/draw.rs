//! How blocks look: texts with their fonts and marks, at any scale. A text is laid out once at its real size, and what is
//! drawn on a canvas at another scale has the same line breaks.

use crate::flat::{Flat, Look, OBJECT, Thing};
use crate::page::{Block, Kind};
use egui::text::{CCursor, LayoutJob};
use egui::emath::TSTransform;
use egui::epaint::TextShape;
use egui::{Align, Color32, FontFamily, FontId, Galley, Painter, Pos2, Rect, Stroke, TextFormat, Ui, pos2, vec2};
use metalcore::fonts::{self, Faces};
use metalcore::theme::{Theme, mix};
use std::sync::Arc;
use umodo_formats::types::metal::Part;
use umodo_formats::types::text::Style;

/// The fonts of a page.
#[derive(Clone, Debug, PartialEq)]
pub struct Type {
    pub text: FontId,
    /// For words that stand out.
    pub strong: FontFamily,
    pub title: FontFamily,
    /// How much larger titles are than they would be beside this text.
    pub larger: f32,
    pub mono: FontId,
    pub small: f32,
}

/// How large the title of a box is that lies right on the page, beside its text.
pub const FIRST: f32 = 1.5;

impl Type {
    pub fn new(t: &Theme) -> Type {
        Type::with(t, &Faces::default())
    }

    /// With the fonts that a page has chosen.
    pub fn with(t: &Theme, own: &Faces) -> Type {
        let (f, m, k) = (t.font(), t.mono(), t.size.zoom);
        let text = FontId::new(own.sizes[0].map_or(f.size * 1.08, |s| s * k), own.text.clone().unwrap_or(f.family));
        Type {
            strong: own.strong.clone().unwrap_or_else(fonts::strong),
            title: own.title.clone().unwrap_or_else(fonts::title),
            larger: own.sizes[1].map_or(1.0, |s| s * k / (text.size * FIRST)),
            mono: FontId::new(own.sizes[2].map_or(m.size, |s| s * k), own.mono.clone().unwrap_or(m.family)),
            small: t.small().size,
            text,
        }
    }

    /// How much larger a title is.
    pub fn of(&self, kind: Kind, level: u32) -> FontId {
        let by = match kind {
            Kind::Box => [2.0, FIRST, 1.28, 1.14, 1.06][level.min(4) as usize] * self.larger,
            Kind::Title => [1.36, 1.36, 1.22, 1.12, 1.05][level.min(4) as usize] * self.larger,
            Kind::Code => return self.mono.clone(),
            _ => return self.text.clone(),
        };
        FontId::new((self.text.size * by).round(), self.title.clone())
    }
}

/// How much room something in the text that isn't text takes.
pub fn thing_width(t: &Theme, ty: &Type, x: &Thing) -> f32 {
    match x {
        Thing::Part(p) if is_tick(p) => ty.text.size * 1.15,
        Thing::Note(_) => ty.text.size * 0.62,
        Thing::Info(r) => 14.0 + r.plain().chars().count() as f32 * ty.text.size * 0.5,
        Thing::Part(p) => 16.0 + said(p).chars().count() as f32 * t.font().size * 0.54,
    }
}

pub fn is_tick(p: &Part) -> bool {
    p.what.as_ref().is_some_and(|w| w.1.is_boolean())
}

/// What a control in a text says.
pub fn said(p: &Part) -> String {
    p.more.title.clone().or(p.what.as_ref().and_then(|w| w.1.as_str().map(String::from).or(Some(w.1.to_string())))).unwrap_or_default()
}

fn format(t: &Theme, ty: &Type, base: &FontId, color: Color32, l: &Look) -> TextFormat {
    let mut size = base.size;
    if l.small || l.raised || l.lowered {
        size *= if l.small { 0.85 } else { 0.72 };
    }
    if l.large {
        size *= 1.25;
    }
    let family = if l.code || l.math {
        size *= 0.94;
        ty.mono.family.clone()
    } else if l.bold && base.family == ty.text.family {
        ty.strong.clone()
    } else {
        base.family.clone()
    };
    let mut c = l.colored.as_ref().and_then(|c| t.color(&c.0)).unwrap_or(if l.bold { t.c.text_strong } else { color });
    if l.code {
        c = t.c.accent_2_light;
    }
    let mut f = TextFormat { font_id: FontId::new(size, family), color: c, italics: l.italic || l.math, ..Default::default() };
    if l.link.is_some() {
        f.color = t.c.minor_strong;
        f.underline = Stroke::new(1.0, f.color.gamma_multiply(0.5));
    }
    if l.tag {
        f.color = t.c.accent_2_light;
        f.background = mix(t.c.inset, t.c.accent, 0.25);
    }
    if l.underlined {
        f.underline = Stroke::new(1.0, f.color);
    }
    if l.struck {
        f.strikethrough = Stroke::new(1.0, f.color);
    }
    if l.code {
        f.background = t.c.inset;
    }
    if let Some(m) = &l.marked {
        let ground = m.as_ref().and_then(|c| t.color(&c.0)).unwrap_or(t.hue(52.0));
        f.background = ground.gamma_multiply(if t.dark { 0.42 } else { 0.6 });
        f.color = t.c.text_strong;
    }
    if l.raised {
        f.valign = Align::TOP;
    }
    f
}

/// A text, ready to be laid out.
pub fn job(t: &Theme, ty: &Type, kind: Kind, level: u32, f: &Flat, wrap: f32) -> LayoutJob {
    let base = ty.of(kind, level);
    let color = match kind {
        Kind::Box | Kind::Title => t.c.text_strong,
        Kind::Quote => t.c.text_2,
        Kind::Foreign => t.c.muted,
        _ => t.c.text,
    };
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap.max(20.0);
    let mut things = f.things().iter();
    let mut chars = f.text().chars();
    for (n, l) in f.runs() {
        let fmt = format(t, ty, &base, color, l);
        let mut plain = String::new();
        for c in chars.by_ref().take(*n) {
            if c != OBJECT {
                plain.push(c);
                continue;
            }
            if !plain.is_empty() {
                job.append(&std::mem::take(&mut plain), 0.0, fmt.clone());
            }
            let wide = things.next().map_or(0.0, |x| thing_width(t, ty, x));
            // It is painted into the room before a space that no line ends with.
            job.append("\u{A0}", wide, TextFormat { font_id: FontId::new(base.size * 0.4, ty.text.family.clone()), color: Color32::TRANSPARENT, ..Default::default() });
        }
        if !plain.is_empty() {
            job.append(&plain, 0.0, fmt);
        }
    }
    if f.is_empty() {
        job.append("", 0.0, format(t, ty, &base, color, &Look::default()));
    }
    let lines = if matches!(kind, Kind::Box | Kind::Title) { 1.22 } else { 1.42 };
    if kind != Kind::Code {
        job.sections.iter_mut().for_each(|s| s.format.line_height = Some((base.size * lines).round()));
    }
    job
}

pub fn lay(ui: &Ui, job: LayoutJob) -> Arc<Galley> {
    ui.fonts_mut(|f| f.layout_job(job))
}

/// Paints a text that was laid out at its real size. At another scale, every line is laid out by itself, so that the lines
/// break where they broke.
pub fn paint(ui: &Ui, p: &Painter, at: Pos2, z: f32, g: &Arc<Galley>) {
    rows(ui, p, at, z, z, g);
}

/// The same while the scale changes with every picture. Letters are made in a few sizes then, and stretched to the one that is
/// needed: to make them anew each time takes longer than a picture may.
pub fn paint_soon(ui: &Ui, p: &Painter, at: Pos2, z: f32, g: &Arc<Galley>) {
    const STEP: f32 = 1.19;
    rows(ui, p, at, z, STEP.powf((z.max(0.01).ln() / STEP.ln()).round()), g);
}

/// Letters are made at the scale `q`, and shown at the scale `z`.
fn rows(ui: &Ui, p: &Painter, at: Pos2, z: f32, q: f32, g: &Arc<Galley>) {
    let put = |at: Pos2, g: Arc<Galley>| {
        if (z / q - 1.0).abs() < 0.001 {
            p.galley(at, g, Color32::PLACEHOLDER);
            return;
        }
        let mut s = TextShape::new(Pos2::ZERO, g, Color32::PLACEHOLDER);
        s.transform(TSTransform::from_scaling(z / q));
        s.pos = at;
        p.add(s);
    };
    if (q - 1.0).abs() < 0.001 {
        return put(at, g.clone());
    }
    let clip = p.clip_rect();
    let text = &g.job.text;
    let mut from = 0;
    for r in &g.rows {
        let s = r.row.text();
        let to = from + s.len();
        let y = at.y + r.pos.y * z;
        if y > clip.max.y {
            break;
        }
        if y + r.row.size.y * z >= clip.min.y && !s.is_empty() {
            let mut j = LayoutJob::default();
            j.wrap.max_width = f32::INFINITY;
            for sec in &g.job.sections {
                let (a, b) = (sec.byte_range.start.0.max(from), sec.byte_range.end.0.min(to));
                if a >= b {
                    continue;
                }
                let mut f = sec.format.clone();
                f.font_id.size *= q;
                f.line_height = f.line_height.map(|h| h * q);
                f.underline.width *= q.max(0.7);
                j.append(&text[a..b], if a == sec.byte_range.start.0 { sec.leading_space * q } else { 0.0 }, f);
            }
            put(pos2(at.x + r.pos.x * z, y), lay(ui, j));
        }
        from = to + usize::from(r.ends_with_newline);
    }
}

/// Where the caret is, on the screen.
pub fn caret(g: &Galley, at: Pos2, z: f32, i: usize) -> Rect {
    let r = g.pos_from_cursor(CCursor::new(i));
    Rect::from_min_max(at + r.min.to_vec2() * z, at + r.max.to_vec2() * z)
}

/// Lights up some letters.
pub fn light(p: &Painter, g: &Galley, at: Pos2, z: f32, r: std::ops::Range<usize>, color: Color32) {
    let mut from = 0;
    for row in &g.rows {
        let n = row.row.char_count_excluding_newline().0;
        let (a, b) = (r.start.max(from), r.end.min(from + n));
        let goes_on = r.end > from + n && r.start <= from + n;
        if a < b || goes_on && a <= b {
            let x = |i: usize| row.pos.x + row.row.x_offset(egui::text::CharIndex(i - from));
            let end = if goes_on { x(b) + 5.0 } else { x(b) };
            let q = Rect::from_min_max(pos2(x(a), row.pos.y), pos2(end, row.pos.y + row.row.height()));
            p.rect_filled(Rect::from_min_max(at + q.min.to_vec2() * z, at + q.max.to_vec2() * z), 2.0 * z, color);
        }
        from += n + usize::from(row.ends_with_newline);
    }
}

/// Which letter is there.
pub fn letter(g: &Galley, at: Pos2, z: f32, p: Pos2) -> usize {
    g.cursor_from_pos((p - at) / z).index.0
}

/// The room before the words of a block, and what is painted there.
pub fn inset(b: &Block) -> f32 {
    match b.kind {
        Kind::Bullet | Kind::Numbered => 20.0 * b.level().max(1) as f32,
        Kind::Quote => 14.0,
        Kind::Code => 10.0,
        _ => 0.0,
    }
}

/// Where the things in a text are that aren't text: which one, and its place.
pub fn places(t: &Theme, ty: &Type, f: &Flat, g: &Galley, at: Pos2, z: f32) -> Vec<(usize, Rect)> {
    f.text()
        .chars()
        .enumerate()
        .filter(|c| c.1 == OBJECT)
        .zip(f.things())
        .enumerate()
        .map(|(n, ((i, _), x))| {
            let r = caret(g, at, z, i);
            let w = thing_width(t, ty, x) * z;
            (n, Rect::from_min_size(pos2(r.min.x - w, r.min.y), vec2(w, r.height())))
        })
        .collect()
}

/// Paints what isn't text. What is ticked can be clicked: that is done where the clicks are.
pub fn thing(ui: &Ui, p: &Painter, t: &Theme, ty: &Type, x: &Thing, n: usize, r: Rect, z: f32, over: bool) {
    match x {
        Thing::Part(c) if is_tick(c) => {
            let on = c.what.as_ref().is_some_and(|w| w.1 == true);
            let s = (ty.text.size * 0.98 * z).min(r.width());
            let q = Rect::from_center_size(pos2(r.min.x + s / 2.0, r.center().y), vec2(s, s));
            p.rect(q, 3.5 * z, if on { t.c.accent } else { t.c.inset }, Stroke::new(1.0, if over || on { t.c.accent_2_light } else { t.c.border_strong }), egui::StrokeKind::Inside);
            if on {
                metalcore::icons::paint_in(p, q.shrink(1.5 * z), "check", t.c.text_strong);
            }
        }
        Thing::Note(_) => {
            let g = lay(ui, LayoutJob::simple_singleline((n + 1).to_string(), FontId::new(ty.text.size * 0.72 * z, ty.text.family.clone()), t.c.minor_strong));
            p.galley(pos2(r.min.x + 1.0, r.min.y), g, Color32::PLACEHOLDER);
        }
        _ => {
            let s = match x { Thing::Info(r) => r.plain(), Thing::Part(c) => said(c), Thing::Note(_) => String::new() };
            let q = Rect::from_center_size(r.center(), vec2(r.width() - 2.0 * z, (ty.text.size * 1.35 * z).min(r.height())));
            p.rect(q, 4.0 * z, if over { t.c.raised_2 } else { t.c.raised }, Stroke::new(1.0, t.c.border_strong), egui::StrokeKind::Inside);
            let g = lay(ui, LayoutJob::simple_singleline(s, FontId::new(t.font().size * 0.94 * z, ty.text.family.clone()), t.c.text));
            p.with_clip_rect(q.intersect(p.clip_rect())).galley(q.center() - g.size() / 2.0, g, Color32::PLACEHOLDER);
        }
    }
}

/// The styles that the caret or a selection has, for the buttons that light up.
pub fn styles(l: &Look) -> Vec<Style> {
    Style::ALL.iter().copied().filter(|s| l.has(*s)).collect()
}
