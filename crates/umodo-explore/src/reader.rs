//! A text with Markdown, line by line, whose parts can be clicked and light up: to read along with what is played, or to go from a
//! sentence to where it comes from.

use crate::pictures::Pictures;
use egui::text::{LayoutJob, LayoutSection};
use egui::{Color32, CursorIcon, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use metalcore::{Tips, md, th};
use std::ops::Range;
use std::path::Path;

/// A part of a line that can be clicked: bytes of what the line says without its marks. A picture is one as a whole.
pub struct Part<'a> {
    pub line: usize,
    pub of: Range<usize>,
    pub tip: &'a str,
}

/// Puts a color behind some of a text.
fn light(job: &mut LayoutJob, r: Range<usize>, c: Color32) {
    let mut out: Vec<LayoutSection> = vec![];
    for s in job.sections.drain(..) {
        let (a, z) = (usize::from(s.byte_range.start), usize::from(s.byte_range.end));
        for (from, to, lit) in [(a, z.min(r.start), false), (a.max(r.start), z.min(r.end), true), (a.max(r.end), z, false)] {
            if from < to {
                let mut x = s.clone();
                x.byte_range = from.into()..to.into();
                if from > a {
                    x.leading_space = 0.0;
                }
                if lit {
                    x.format.background = c;
                }
                out.push(x);
            }
        }
    }
    job.sections = out;
}

/// The file of a picture that is a line of its own.
pub fn picture(line: &str) -> Option<&str> {
    line.trim().strip_prefix("![")?.split_once("](")?.1.strip_suffix(')')
}

/// As wide as there is room, and as high as it is. `lit`: the part that stands out. Returns the one that was clicked. The pictures
/// in it are looked for in `folder`.
pub fn reader(ui: &mut Ui, pics: &mut Pictures, text: &str, folder: &Path, parts: &[Part], lit: Option<usize>) -> Option<usize> {
    let t = th(ui);
    let mut clicked = None;
    let on = lit.and_then(|n| parts.get(n));
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let w = ui.available_width() - 6.0;
        let mut code = false;
        for (n, l) in text.lines().enumerate() {
            let mine = || parts.iter().enumerate().filter(move |p| p.1.line == n);
            if let Some(f) = picture(l).filter(|_| !code) {
                let path = folder.join(f).to_string_lossy().into_owned();
                let Some(tex) = pics.get(ui.ctx(), &path, 800.0) else { continue };
                let size = tex.size_vec2();
                ui.add_space(4.0);
                let (r, resp) = ui.allocate_exact_size(size * (w.min(420.0) / size.x).min(220.0 / size.y), Sense::click());
                ui.painter().image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                let is = on.is_some_and(|p| p.line == n);
                ui.painter().rect_stroke(r, 2.0, Stroke::new(if is { 2.0 } else { 1.0 }, if is { t.c.accent } else { t.c.border }), StrokeKind::Inside);
                if let Some((k, p)) = mine().next() {
                    if resp.clicked() {
                        clicked = Some(k);
                    }
                    resp.on_hover_cursor(CursorIcon::PointingHand).tip(p.tip);
                }
                ui.add_space(4.0);
                continue;
            }
            if l.trim_start().starts_with("```") {
                code = !code;
                continue;
            }
            if l.trim().is_empty() {
                ui.add_space(6.0);
                continue;
            }
            let mut job = if code { md::job(&t, &format!("```\n{l}"), t.font(), t.c.text) } else { md::job(&t, l, t.font(), t.c.text) };
            if let Some(p) = on.filter(|p| p.line == n) {
                light(&mut job, p.of.clone(), t.c.accent.gamma_multiply(0.28));
            }
            job.wrap.max_width = w;
            if l.starts_with('#') && !code {
                ui.add_space(4.0);
            }
            let g = ui.fonts_mut(|f| f.layout_job(job));
            let (r, resp) = ui.allocate_exact_size(vec2(w, g.size().y), Sense::click());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Label, true, g.text()));
            if ui.clip_rect().intersects(r) {
                ui.painter().galley(r.min, g.clone(), t.c.text);
            }
            let at = |q: Pos2| {
                let c = g.cursor_from_pos(q - r.min).index;
                let b = g.text().char_indices().nth(usize::from(c)).map_or(g.text().len(), |x| x.0);
                mine().find(|p| p.1.of.contains(&b))
            };
            if let Some((k, p)) = resp.hover_pos().and_then(at) {
                if resp.clicked() {
                    clicked = Some(k);
                }
                resp.on_hover_cursor(CursorIcon::PointingHand).tip(p.tip);
            }
        }
    });
    clicked
}
