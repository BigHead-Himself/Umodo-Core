//! How controls lie next to each other when the room changes.

use egui::{Align, Id, InnerResponse, Layout, Rect, ScrollArea, Ui, UiBuilder, Vec2, pos2, vec2};

/// Controls side by side, all with their middle at the same height.
pub fn row<R>(ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    ui.horizontal(f)
}

/// Whether there is less room than this.
pub fn tight(ui: &Ui, w: f32) -> bool {
    ui.available_width() < w
}

/// How wide something was the last time; what has to fit beside it needs to know before it is drawn.
fn measured(ui: &mut Ui, id: Id, f: impl FnOnce(&mut Ui, f32) -> f32) {
    let old = ui.data(|d| d.get_temp::<f32>(id));
    let new = f(ui, old.unwrap_or(0.0));
    if old.is_none_or(|o| (o - new).abs() > 0.5) {
        ui.data_mut(|d| d.insert_temp(id, new));
        ui.ctx().request_discard("its width changed");
    }
}

/// One row, with `left` at its left end and `right` at its right end. `left` gets the room that is left.
pub fn ends<L, R>(ui: &mut Ui, left: impl FnOnce(&mut Ui) -> L, right: impl FnOnce(&mut Ui) -> R) -> (L, R) {
    let id = ui.next_auto_id().with("ends");
    let mut out = (None, None);
    ui.horizontal(|ui| {
        let all = ui.available_rect_before_wrap();
        measured(ui, id, |ui, w| {
            let gap = if w > 0.0 { ui.spacing().item_spacing.x } else { 0.0 };
            let mid = (all.max.x - w - gap).max(all.min.x);
            let mut l = ui.new_child(UiBuilder::new().id_salt("left").max_rect(Rect::from_min_max(all.min, pos2(mid, all.max.y))).layout(Layout::left_to_right(Align::Center)));
            l.shrink_clip_rect(Rect::from_min_max(pos2(all.min.x - 6.0, f32::MIN), pos2(mid + 1.0, f32::MAX)));
            out.0 = Some(left(&mut l));
            let mut r = ui.new_child(UiBuilder::new().id_salt("right").max_rect(Rect::from_min_size(pos2((all.max.x - w).max(all.min.x), all.min.y), all.size())).layout(Layout::left_to_right(Align::Center)));
            out.1 = Some(right(&mut r));
            let wide = r.min_rect().width();
            let high = l.min_rect().height().max(r.min_rect().height());
            ui.allocate_rect(Rect::from_min_size(all.min, vec2(all.width(), high)), egui::Sense::hover());
            wide
        });
    });
    (out.0.unwrap(), out.1.unwrap())
}

/// One row, in which `middle` takes all the room that the rest leaves. It is told how wide it is.
pub fn fill_row<R>(ui: &mut Ui, before: impl FnOnce(&mut Ui), middle: impl FnOnce(&mut Ui, f32) -> R, after: impl FnOnce(&mut Ui)) -> R {
    let id = ui.next_auto_id().with("fill");
    let mut out = None;
    ui.horizontal(|ui| {
        before(ui);
        measured(ui, id, |ui, w| {
            let gap = if w > 0.0 { ui.spacing().item_spacing.x } else { 0.0 };
            let room = (ui.available_width() - w - gap).max(24.0);
            out = Some(middle(ui, room));
            let start = ui.cursor().min.x;
            after(ui);
            (ui.min_rect().max.x - start).max(0.0)
        });
    });
    out.unwrap()
}

/// Slots of the same size, as many side by side as fit. They stretch so that nothing is left over at the right.
pub struct Flow {
    pub least: f32,
    pub high: f32,
    pub gap: f32,
    /// Not wider than this.
    pub most: f32,
}

impl Flow {
    pub fn new(least: f32, high: f32) -> Flow {
        Flow { least, high, gap: 6.0, most: f32::INFINITY }
    }

    /// How many are side by side, and how wide each is.
    pub fn across(&self, room: f32) -> (usize, f32) {
        let n = ((room + self.gap) / (self.least + self.gap)).floor().max(1.0);
        (n as usize, (((room + self.gap) / n - self.gap).max(20.0)).min(self.most))
    }

    pub fn show(&self, ui: &mut Ui, count: usize, mut slot: impl FnMut(&mut Ui, usize)) {
        let (n, wide) = self.across(ui.available_width());
        let start = ui.available_rect_before_wrap().min;
        let step = vec2(wide + self.gap, self.high + self.gap);
        let seen = ui.clip_rect();
        for i in 0..count {
            let at = start + vec2((i % n) as f32 * step.x, (i / n) as f32 * step.y);
            let r = Rect::from_min_size(at, vec2(wide, self.high));
            if r.intersects(seen) {
                let mut one = ui.new_child(UiBuilder::new().id_salt(("slot", i)).max_rect(r).layout(Layout::top_down(Align::Min)));
                one.shrink_clip_rect(r.expand(2.0));
                slot(&mut one, i);
            }
        }
        let rows = count.div_ceil(n) as f32;
        ui.allocate_space(vec2(ui.available_width(), (rows * step.y - self.gap).max(0.0)));
    }
}

/// Content that can be longer than its place.
pub fn scroll_y<R>(ui: &mut Ui, id: impl egui::AsIdSalt, f: impl FnOnce(&mut Ui) -> R) -> R {
    ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(ui, f).inner
}

/// The same, sideways, and only as high as its content.
pub fn scroll_x<R>(ui: &mut Ui, id: impl egui::AsIdSalt, f: impl FnOnce(&mut Ui) -> R) -> R {
    ScrollArea::horizontal().id_salt(id).auto_shrink([false, true]).show(ui, |ui| ui.horizontal(f).inner).inner
}

/// A row that goes on below when it is full, or beyond the edge if there is only place for `one`.
pub fn wrap_or_scroll<R>(ui: &mut Ui, id: impl egui::AsIdSalt, one: bool, f: impl FnOnce(&mut Ui) -> R) -> R {
    if one { scroll_x(ui, id, f) } else { ui.horizontal_wrapped(f).inner }
}

/// Runs `f` in a part of the place that a `Ui` has.
pub fn within<R>(ui: &mut Ui, r: Rect, salt: impl egui::AsIdSalt, f: impl FnOnce(&mut Ui) -> R) -> R {
    let mut one = ui.new_child(UiBuilder::new().id_salt(salt).max_rect(r).layout(Layout::top_down(Align::Min)));
    one.shrink_clip_rect(r);
    f(&mut one)
}

/// Divides the room into columns by their shares, with an edge between them that can be dragged. The shares are changed.
/// They take all the height there is; [`columns`] only takes what is in them.
pub fn split(ui: &mut Ui, id: &str, shares: &mut Vec<f32>, least: f32, f: impl FnMut(&mut Ui, usize)) {
    let all = ui.available_rect_before_wrap();
    divide(ui, id, shares, least, all, f);
}

/// Columns as high as the highest one.
pub fn columns(ui: &mut Ui, id: &str, shares: &mut Vec<f32>, least: f32, f: impl FnMut(&mut Ui, usize)) {
    let key = ui.scope_id().with((id, "high"));
    let old: Option<f32> = ui.data(|d| d.get_temp(key));
    let mut all = ui.available_rect_before_wrap();
    all.set_height(old.unwrap_or(0.0));
    let new = divide(ui, id, shares, least, all, f);
    if old.is_none_or(|o| (o - new).abs() > 0.5) {
        ui.data_mut(|d| d.insert_temp(key, new));
        ui.ctx().request_discard("its height changed");
    }
}

/// Returns how high the highest content is.
fn divide(ui: &mut Ui, id: &str, shares: &mut Vec<f32>, least: f32, all: Rect, mut f: impl FnMut(&mut Ui, usize)) -> f32 {
    let mut high = 0.0f32;
    let n = shares.len().max(1);
    let gap = 7.0;
    let room = all.width() - gap * (n - 1) as f32;
    let sum: f32 = shares.iter().sum();
    shares.iter_mut().for_each(|s| *s /= sum.max(0.001));
    let mut x = all.min.x;
    for i in 0..n {
        let w = room * shares[i];
        let r = Rect::from_min_size(pos2(x, all.min.y), vec2(w, all.height()));
        let mut one = ui.new_child(UiBuilder::new().id_salt((id, i)).max_rect(r).layout(Layout::top_down(Align::Min)));
        one.shrink_clip_rect(Rect::from_x_y_ranges(r.x_range(), f32::MIN..=f32::MAX));
        f(&mut one, i);
        high = high.max(one.min_rect().height());
        x += w;
        if i + 1 < n {
            let edge = Rect::from_min_size(pos2(x, all.min.y), vec2(gap, all.height()));
            let e = ui.interact(edge, ui.scope_id().with((id, "edge", i)), egui::Sense::drag());
            let t = crate::th(ui);
            let hot = e.hovered() || e.dragged();
            let c = if hot { t.c.accent } else { t.c.border };
            ui.painter().vline(edge.center().x.round(), edge.y_range(), egui::Stroke::new(if hot { 2.0 } else { 1.0 }, c));
            if hot {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            if e.dragged() {
                let d = e.drag_delta().x / room.max(1.0);
                let least = (least / room.max(1.0)).min(0.5 / n as f32);
                let d = d.clamp(least - shares[i], shares[i + 1] - least);
                shares[i] += d;
                shares[i + 1] -= d;
            }
            x += gap;
        }
    }
    ui.allocate_rect(all, egui::Sense::hover());
    high
}

/// Empty room of a fixed width.
pub fn gap(ui: &mut Ui, w: f32) {
    ui.add_space(w);
}

/// How large a `Ui` is that nothing has been put in yet.
pub fn size(ui: &Ui) -> Vec2 {
    ui.available_size()
}
