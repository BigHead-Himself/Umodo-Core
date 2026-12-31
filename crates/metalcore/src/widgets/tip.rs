//! Tooltips. They show at once: they are how one learns what a thing does.

use super::md;
use crate::{icons, th};
use egui::{Color32, Frame, Label, Margin, Response, Stroke, StrokeKind, Tooltip, Ui};

pub trait Tips: Sized {
    /// Shows this text while the mouse is over it. It may have markdown. Nothing if it is empty.
    fn tip(self, text: impl AsRef<str>) -> Self;
    /// The same, with an icon and a title above.
    fn tip_head(self, icon: &str, title: &str, text: impl AsRef<str>) -> Self;
    /// Whatever is drawn by `f`.
    fn tip_ui(self, f: impl FnOnce(&mut Ui)) -> Self;
}

/// How much tooltips say.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Say {
    #[default]
    Full,
    /// Only the name of what it is about, and its hotkey.
    Short,
    Off,
}

pub fn say(ctx: &egui::Context, s: Say) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("umodo tips"), s));
}

pub fn says(ctx: &egui::Context) -> Say {
    ctx.data(|d| d.get_temp(egui::Id::unique("umodo tips"))).unwrap_or_default()
}

/// The first line of a text, and up to the first sentence that explains it.
fn short(text: &str) -> &str {
    text.lines().next().unwrap_or("")
}

/// The frame of a tooltip: the outer line is the theme's, the inner one the app's.
pub fn framed(ui: &mut Ui, f: impl FnOnce(&mut Ui)) {
    let t = th(ui);
    let round = t.round_of("tooltip");
    let r = Frame::new().fill(t.said_color("tooltip", "fill").unwrap_or(t.c.tooltip)).corner_radius(round).inner_margin(Margin::symmetric(9, 7)).show(ui, |ui| {
        ui.style_mut().interaction.selectable_labels = false;
        f(ui);
    });
    let r = r.response.rect;
    let p = ui.painter();
    p.rect_stroke(r, round, Stroke::new(1.0, t.said_color("tooltip", "border").unwrap_or(t.c.tooltip_border)), StrokeKind::Inside);
    let inner = t.c.accent_2.gamma_multiply(0.75);
    p.rect_stroke(r.shrink(2.0), t.round_small(), Stroke::new(1.0, inner), StrokeKind::Inside);
}

fn show(r: &Response, f: impl FnOnce(&mut Ui)) {
    if says(&r.ctx) == Say::Off || crate::pan::is_on(&r.ctx) {
        return;
    }
    for mut tip in [Tooltip::for_enabled(r), Tooltip::for_disabled(r)] {
        if tip.popup.is_open() {
            tip.popup = tip.popup.frame(Frame::NONE);
            tip.show(|ui| super::pop::full(ui, |ui| framed(ui, f)));
            return;
        }
    }
}

/// The text of a tooltip as it is drawn.
pub fn text(ui: &mut Ui, icon: &str, title: &str, text: &str) {
    let t = th(ui);
    if !(icon.is_empty() && title.is_empty()) {
        ui.horizontal(|ui| {
            if !icon.is_empty() {
                let (r, _) = ui.allocate_exact_size(egui::vec2(16.0, 18.0), egui::Sense::hover());
                icons::paint(ui.painter(), r.center(), icon, 15.0, t.c.accent_2_light);
            }
            ui.add(Label::new(egui::RichText::new(title).font(t.strong()).color(t.c.text_strong)).wrap_mode(egui::TextWrapMode::Extend));
        });
    }
    if !text.is_empty() {
        let job = md::job(&t, text, t.font(), t.c.text);
        ui.add(Label::new(job));
    }
}

impl Tips for Response {
    fn tip(self, what: impl AsRef<str>) -> Self {
        self.tip_head("", "", what)
    }

    fn tip_head(self, icon: &str, title: &str, what: impl AsRef<str>) -> Self {
        let what = what.as_ref();
        let what = if says(&self.ctx) == Say::Short { if title.is_empty() { short(what) } else { "" } } else { what };
        if !(what.is_empty() && title.is_empty()) {
            show(&self, |ui| text(ui, icon, title, what));
        }
        self
    }

    fn tip_ui(self, f: impl FnOnce(&mut Ui)) -> Self {
        show(&self, f);
        self
    }
}

/// A number or a word in a small round field, as on a button that has news.
pub fn badge(ui: &Ui, at: egui::Pos2, text: &str, fill: Color32, ink: Color32) -> egui::Rect {
    let t = th(ui);
    let g = ui.painter().layout_no_wrap(text.into(), egui::FontId::proportional(t.size.small - 1.5), ink);
    let size = egui::vec2((g.size().x + 8.0).max(g.size().y), g.size().y);
    let r = egui::Rect::from_center_size(at, size);
    ui.painter().rect_filled(r, size.y / 2.0, fill);
    ui.painter().galley(r.center() - g.size() / 2.0, g, ink);
    r
}
