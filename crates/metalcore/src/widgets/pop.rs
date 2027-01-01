//! What pops up: menus below a button or at the mouse, and windows with a grabber.

use super::Btn;
use super::draw::line;
use super::tip::Tips;
use crate::theme::Theme;
use crate::{icons, th};
use egui::{Align2, Area, Context, CornerRadius, Frame, Id, Key, LayerId, Margin, Order, Popup, PopupCloseBehavior, Pos2, Rect, Response, Sense, SetOpenCommand, Shadow, Stroke, StrokeKind, Ui, pos2, vec2};

/// The surface of what pops up.
pub fn frame(t: &Theme) -> Frame {
    let dark = t.said("menu", "shadow").and_then(serde_json::Value::as_f64).map_or(t.shape.shadow, |v| v as f32);
    let shade = egui::Color32::from_black_alpha((dark.clamp(0.0, 1.0) * 220.0) as u8);
    Frame::new()
        .fill(t.said_color("menu", "fill").unwrap_or(t.c.raised))
        .stroke(Stroke::new(t.shape.border, t.said_color("menu", "border").unwrap_or(t.c.border_strong)))
        .corner_radius(CornerRadius::same((t.round_of("menu").nw as f32 * 1.2).round() as u8))
        .inner_margin(Margin::same(5))
        .shadow(Shadow { offset: [0, 5], blur: 16, spread: 0, color: shade })
}

pub fn surface<R>(ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R {
    let t = th(ui);
    frame(&t).show(ui, f).inner
}

/// Something that popped up from what had popped up itself, as the list of a dropdown in a panel. egui knows of one at a
/// time, and opening another would close the panel: so those inside keep for themselves whether they are open.
#[derive(Clone, Copy)]
struct Inner {
    open: bool,
    /// When it was there last. It is gone with the one around it.
    seen: u64,
    at: Option<Pos2>,
}

fn inner(ctx: &Context, id: Id) -> Option<Inner> {
    let now = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<Inner>(id)).filter(|i| i.open && i.seen + 1 >= now)
}

fn keep(ctx: &Context, id: Id, open: bool, at: Option<Pos2>) {
    let seen = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(id, Inner { open, seen, at }));
}

/// What popped up around something, if it is in such a thing.
fn around(ctx: &Context, layer: LayerId) -> Option<Id> {
    (layer.order == Order::Foreground && (Popup::is_id_open(ctx, layer.id) || inner(ctx, layer.id).is_some())).then_some(layer.id)
}

/// Shows what popped up inside of `outer`.
fn inside<R>(ctx: &Context, outer: Id, id: Id, at: Option<Pos2>, open: bool, p: Popup<'_>, f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let was = inner(ctx, id).is_some();
    if !open && !was {
        return None;
    }
    keep(ctx, id, open, at);
    let mut stays = open;
    let out = p.open_bool(&mut stays).show(f);
    // What is in it may have closed it.
    let open = stays && inner(ctx, id).is_some();
    keep(ctx, id, open, at);
    if let Some(o) = &out {
        // A click in here isn't one beside the one around it, which would close that too.
        let mine = open || !o.response.clicked_elsewhere();
        egui::containers::menu::MenuState::from_id(ctx, outer, |s| s.open_item = mine.then_some(id));
        one_by_one(ctx, open);
    }
    out.map(|r| r.inner)
}

/// Escape closes one after the other, beginning with the innermost.
fn one_by_one(ctx: &Context, open: bool) {
    if !open {
        ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
    }
}

/// What pops up is as large as the theme says, also out of a box that is shown larger or smaller.
pub(super) fn full<R>(ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R {
    let t = th(ui);
    if t.size.zoom == 1.0 { f(ui) } else { t.sized(1.0 / t.size.zoom).within(ui, f) }
}

fn popup<R>(r: &Response, stays: bool, f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let t = Theme::of(&r.ctx);
    let f = |ui: &mut Ui| full(ui, f);
    let p = Popup::menu(r).frame(frame(&t)).gap(3.0).close_behavior(if stays { PopupCloseBehavior::CloseOnClickOutside } else { PopupCloseBehavior::CloseOnClick });
    let id = p.get_id();
    if let Some(outer) = around(&r.ctx, r.layer_id) {
        return inside(&r.ctx, outer, id, None, inner(&r.ctx, id).is_some() != r.clicked(), p, f);
    }
    p.show(f).map(|o| {
        one_by_one(&r.ctx, Popup::is_id_open(&r.ctx, id));
        o.inner
    })
}

/// A menu below a button. It goes away with a click on one of its rows.
pub fn menu<R>(button: &Response, f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    popup(button, false, f)
}

/// The same, but clicks inside leave it open: for controls.
pub fn panel<R>(button: &Response, f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    popup(button, true, f)
}

/// Whether the menu of a button is open.
pub fn is_open(button: &Response) -> bool {
    let id = Popup::default_response_id(button);
    Popup::is_id_open(&button.ctx, id) || inner(&button.ctx, id).is_some()
}

pub fn open(button: &Response) {
    let id = Popup::default_response_id(button);
    if around(&button.ctx, button.layer_id).is_some() { keep(&button.ctx, id, true, None) } else { Popup::open_id(&button.ctx, id) }
}

/// Closes the menu of a button.
pub fn shut(button: &Response) {
    let id = Popup::default_response_id(button);
    if inner(&button.ctx, id).is_some() { keep(&button.ctx, id, false, None) } else { Popup::close_id(&button.ctx, id) }
}

/// Closes what popped up around this: only the innermost.
pub fn close(ui: &Ui) {
    let id = ui.layer_id().id;
    if inner(ui.ctx(), id).is_some() { keep(ui.ctx(), id, false, None) } else { Popup::close_all(ui.ctx()) }
}

/// The menu of the right mouse button.
pub fn context_menu<R>(r: &Response, f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    context_menu_if(r, r.secondary_clicked(), f)
}

/// The same, where something else knows when it opens. It does so at the mouse.
pub fn context_menu_if<R>(r: &Response, open: bool, f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let t = Theme::of(&r.ctx);
    let f = |ui: &mut Ui| full(ui, f);
    let p = Popup::context_menu(r).frame(frame(&t)).close_behavior(PopupCloseBehavior::CloseOnClick);
    let id = p.get_id();
    if let Some(outer) = around(&r.ctx, r.layer_id) {
        let old = inner(&r.ctx, id);
        let at = if open { r.interact_pointer_pos().or(r.ctx.pointer_latest_pos()) } else { old.and_then(|i| i.at) }?;
        return inside(&r.ctx, outer, id, Some(at), old.is_some() || open, p.at_position(at), f);
    }
    let set = open.then_some(SetOpenCommand::Bool(true));
    p.open_memory(set).show(f).map(|o| {
        one_by_one(&r.ctx, Popup::is_id_open(&r.ctx, id));
        o.inner
    })
}

/// The menu of the right mouse button for something that has no response of its own. It opens where `open` says.
pub fn menu_at<R>(ui: &Ui, id: Id, open: Option<Pos2>, f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let t = th(ui);
    if let Some(p) = open {
        ui.data_mut(|d| d.insert_temp(id, p));
        Popup::open_id(ui.ctx(), id);
    }
    let at: Pos2 = ui.data(|d| d.get_temp(id))?;
    Popup::new(id, ui.ctx().clone(), at, ui.layer_id())
        .kind(egui::PopupKind::Menu)
        .layout(egui::Layout::top_down_justified(egui::Align::Min))
        .style(egui::containers::menu::menu_style)
        .open_memory(None)
        .frame(frame(&t))
        .gap(0.0)
        .close_behavior(PopupCloseBehavior::CloseOnClick)
        .show(f)
        .map(|r| r.inner)
}

/// A row of a menu: what it does, and the hotkey that does the same.
pub fn menu_item(ui: &mut Ui, icon: &str, text: &str, hot: &str) -> Response {
    item(ui, icon, text, hot, None, false)
}

/// One that is on or off.
pub fn menu_check(ui: &mut Ui, on: bool, text: &str, hot: &str) -> Response {
    item(ui, "", text, hot, Some(on), false)
}

/// One that deletes something.
pub fn menu_danger(ui: &mut Ui, icon: &str, text: &str, hot: &str) -> Response {
    item(ui, icon, text, hot, None, true)
}

const ICON: f32 = 24.0;

fn item(ui: &mut Ui, icon: &str, text: &str, hot: &str, on: Option<bool>, danger: bool) -> Response {
    let t = th(ui);
    let g = line(ui, text, t.font(), egui::Color32::PLACEHOLDER, 460.0);
    let h = line(ui, hot, t.small(), t.c.muted, 200.0);
    let need = ICON + g.size().x + if hot.is_empty() { 12.0 } else { h.size().x + 34.0 };
    let wide = need.max(ui.available_width().min(ui.min_rect().width().max(150.0)));
    let (r, resp) = ui.allocate_exact_size(vec2(wide, t.row()), Sense::click());
    let over = resp.hovered() || resp.has_focus();
    let mut c = if !resp.enabled() { t.c.faint } else if over { t.c.text_strong } else { t.c.text };
    if danger && resp.enabled() {
        c = if over { t.c.text_strong } else { t.c.danger_text };
    }
    let p = ui.painter();
    if over && resp.enabled() {
        p.rect_filled(r, t.round_small(), if danger { crate::theme::mix(t.c.raised_2, t.c.danger, 0.5) } else { crate::theme::mix(t.c.hover, t.c.accent, 0.12) });
    }
    let icon = if on == Some(true) { "check" } else { icon };
    let ink = if on == Some(true) { t.c.accent_light } else if danger { c } else if over { t.c.text_strong } else { t.c.text_2 };
    icons::paint(p, pos2(r.min.x + ICON / 2.0, r.center().y), icon, t.size.text * 1.15, if resp.enabled() { ink } else { t.c.faint });
    super::draw::put(p, Rect::from_min_max(pos2(r.min.x + ICON, r.min.y), r.max), g, c);
    if !hot.is_empty() {
        let w = h.size().x;
        super::draw::put(p, Rect::from_min_max(pos2(r.max.x - w - 8.0, r.min.y), r.max), h, t.c.muted);
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, resp.enabled(), text));
    resp
}

/// A thin line between the parts of a menu.
pub fn menu_line(ui: &mut Ui) {
    let t = th(ui);
    let w = ui.available_width().min(ui.min_rect().width().max(60.0));
    let (r, _) = ui.allocate_exact_size(vec2(w, 7.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y.round() + 0.5, Stroke::new(1.0, t.c.border));
}

/// What the rows below it have in common.
pub fn menu_title(ui: &mut Ui, text: &str) {
    let t = th(ui);
    let g = line(ui, text, t.small(), t.c.muted, 300.0);
    let (r, _) = ui.allocate_exact_size(vec2(g.size().x + 16.0, t.size.small * 1.6), Sense::hover());
    super::draw::put(ui.painter(), r.translate(vec2(8.0, 0.0)), g, t.c.muted);
}

/// A row that opens another menu beside it.
pub fn submenu<R>(ui: &mut Ui, icon: &str, text: &str, f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let t = th(ui);
    let r = item(ui, icon, text, " ", None, false);
    icons::paint(ui.painter(), pos2(r.rect.max.x - 10.0, r.rect.center().y), "chevron-right", 13.0, t.c.muted);
    let f = |ui: &mut Ui| {
        // Only as wide as its rows need, within limits.
        ui.set_max_width(ui.available_width().min(480.0));
        f(ui)
    };
    ui.scope(|ui| {
        // The menu inside has the look of this one.
        ui.style_mut().visuals.window_fill = t.c.raised;
        egui::containers::menu::SubMenu::new().show(ui, &r, f).map(|r| r.inner)
    })
    .inner
}

/// A window that pops up. A quick one goes away as soon as something else is clicked; a long one has a grabber, and goes
/// away with its checkmark or its X.
pub struct Pop<'a> {
    id: Id,
    icon: &'a str,
    title: &'a str,
    quick: bool,
    at: Option<Pos2>,
    middle: bool,
    top: bool,
    wide: f32,
    confirm: Option<&'a str>,
    danger: bool,
    can: bool,
}

/// How a pop-up ended, if it did.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ended {
    /// With the checkmark, or with Ctrl+Enter.
    Done,
    /// With the X, with Esc, or by a click elsewhere if it is a quick one.
    Left,
}

pub struct Popped<R> {
    pub inner: R,
    pub ended: Option<Ended>,
    pub rect: Rect,
}

impl<'a> Pop<'a> {
    /// One with a grabber.
    pub fn long(id: impl egui::AsIdSalt, icon: &'a str, title: &'a str) -> Pop<'a> {
        Pop { id: Id::unique(id), icon, title, quick: false, at: None, middle: true, top: false, wide: 380.0, confirm: Some("Done"), danger: false, can: true }
    }
    pub fn quick(id: impl egui::AsIdSalt) -> Pop<'a> {
        Pop { quick: true, confirm: None, ..Pop::long(id, "", "") }
    }
    /// Its upper left corner, at first.
    pub fn at(mut self, p: Pos2) -> Self {
        self.at = Some(p);
        self.middle = false;
        self
    }
    /// Near the top of the window rather than in its middle.
    pub fn top(mut self) -> Self {
        self.top = true;
        self
    }
    pub fn wide(mut self, w: f32) -> Self {
        self.wide = w;
        self
    }
    /// What its checkmark does, or None if it has none.
    pub fn confirm(mut self, s: Option<&'a str>) -> Self {
        self.confirm = s;
        self
    }
    /// The checkmark destroys something.
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
    /// Whether the checkmark works.
    pub fn can(mut self, can: bool) -> Self {
        self.can = can;
        self
    }

    pub fn show<R>(self, ctx: &Context, f: impl FnOnce(&mut Ui) -> R) -> Popped<R> {
        let t = Theme::of(ctx);
        let all = ctx.content_rect();
        let now = ctx.cumulative_pass_nr();
        let first = ctx.data_mut(|d| {
            let last: Option<u64> = d.get_temp(self.id.with("frame"));
            d.insert_temp(self.id.with("frame"), now);
            last.is_none_or(|l| l + 2 < now)
        });
        let mut area = Area::new(self.id).order(Order::Foreground).constrain_to(all.shrink(4.0)).movable(!self.quick);
        area = match self.at {
            Some(p) if self.quick => area.fixed_pos(p),
            // It comes up at the place of what it is for, wherever it was dragged to the last time.
            Some(p) if first => area.current_pos(p),
            Some(p) => area.default_pos(p),
            None if self.quick => area.anchor(if self.top { Align2::CENTER_TOP } else { Align2::CENTER_CENTER }, vec2(0.0, if self.top { all.height() * 0.12 } else { 0.0 })),
            None => area.pivot(if self.top { Align2::CENTER_TOP } else { Align2::CENTER_CENTER }).default_pos(if self.top { pos2(all.center().x, all.min.y + all.height() * 0.12) } else { all.center() }),
        };
        let mut ended = None;
        let wide = self.wide.min(all.width() - 16.0);
        let out = area.show(ctx, |ui| {
            frame(&t).inner_margin(Margin::ZERO).show(ui, |ui| {
                ui.set_width(wide);
                if !self.quick {
                    ended = self.grabber(ui, &t);
                }
                Frame::new().inner_margin(Margin::same(if self.quick { 6 } else { 10 })).show(ui, f).inner
            })
        });
        let rect = out.response.rect;
        ctx.input(|i| {
            if i.key_pressed(Key::Escape) {
                ended = Some(Ended::Left);
            }
            if self.confirm.is_some() && self.can && i.modifiers.command && i.key_pressed(Key::Enter) {
                ended = Some(Ended::Done);
            }
        });
        if self.quick && !first && ctx.input(|i| i.pointer.any_pressed()) && out.response.clicked_elsewhere() && !Popup::is_any_open(ctx) {
            ended = Some(Ended::Left);
        }
        if self.quick && !first && ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !rect.contains(p))) && !Popup::is_any_open(ctx) {
            ended = Some(Ended::Left);
        }
        Popped { inner: out.inner.inner, ended, rect }
    }

    fn grabber(&self, ui: &mut Ui, t: &Theme) -> Option<Ended> {
        let mut ended = None;
        let k = (t.shape.round * 1.2).round() as u8;
        Frame::new().fill(t.c.inner_bar).corner_radius(CornerRadius { nw: k, ne: k, sw: 0, se: 0 }).inner_margin(Margin::symmetric(6, 3)).show(ui, |ui| {
            super::ends(
                ui,
                |ui| {
                    icons::paint(ui.painter(), ui.cursor().left_center() + vec2(8.0, 0.0), self.icon, 15.0, t.c.accent_2_light);
                    ui.add_space(if self.icon.is_empty() { 4.0 } else { 20.0 });
                    super::show::entry(ui, "", self.title, t.strong(), t.c.text_strong);
                },
                |ui| {
                    if let Some(c) = self.confirm {
                        let b = Btn::new("").icon("check").tip(format!("{c} (Ctrl+Enter)")).ink(if self.danger { t.c.danger_text } else { t.c.accent_light }).flat();
                        if ui.add_enabled(self.can, b).clicked() {
                            ended = Some(Ended::Done);
                        }
                    }
                    if ui.add(Btn::new("").icon("x").tip(if self.confirm.is_some() { "Cancel (Esc)" } else { "Close (Esc)" }).flat()).clicked() {
                        ended = Some(Ended::Left);
                    }
                },
            );
        });
        ended
    }
}

/// Asks before something that can't be undone. None: no answer yet.
pub fn confirm(ctx: &Context, id: &str, title: &str, text: &str, action: &str) -> Option<bool> {
    let mut out = None;
    let p = Pop::long(id, "triangle-alert", title).confirm(None).wide(400.0).show(ctx, |ui| {
        super::Metal::md(ui, text);
        ui.add_space(10.0);
        super::ends(ui, |_| (), |ui| {
            let c = ui.add(Btn::new("Cancel"));
            if !ui.memory(|m| m.focused().is_some()) {
                c.request_focus();
            }
            if c.clicked() {
                out = Some(false);
            }
            if ui.add(Btn::new(action).danger()).clicked() {
                out = Some(true);
            }
        });
    });
    if p.ended == Some(Ended::Left) { Some(false) } else { out }
}

/// What just happened, with a way back: at the bottom of the place it happened in.
pub fn undo_strip(ui: &mut Ui, text: &str) -> Option<bool> {
    let t = th(ui);
    let mut out = None;
    frame(&t).show(ui, |ui| {
        ui.horizontal(|ui| {
            super::Metal::ent(ui, "", text);
            if ui.add(Btn::new("Undo").tip("Undo (Ctrl+Z)")).clicked() {
                out = Some(true);
            }
            if ui.add(Btn::new("").icon("x").flat().tip("Close")).clicked() {
                out = Some(false);
            }
        });
    });
    out
}

/// An outline around something, as for what has the focus.
pub fn outline(ui: &Ui, r: Rect, c: egui::Color32) {
    let t = th(ui);
    ui.painter().rect_stroke(r, t.round(), Stroke::new(1.5, c), StrokeKind::Inside);
}

/// Shows a tooltip for a part of what was drawn by hand.
pub fn tip_at(ui: &Ui, r: Rect, salt: impl egui::AsIdSalt, text: &str) -> Response {
    ui.interact(r, ui.scope_id().with(salt), Sense::hover()).tip(text)
}
