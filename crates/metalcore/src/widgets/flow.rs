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

/// The same, sideways, and only as high as its content. As soon as it is longer than its place, it gets a little higher: the
/// bar to scroll with has room of its own below the content.
pub fn scroll_x<R>(ui: &mut Ui, id: impl egui::AsIdSalt, f: impl FnOnce(&mut Ui) -> R) -> R {
    beside_bar(ui, |ui, usual| {
        ScrollArea::horizontal().id_salt(id).auto_shrink([false, true]).show(ui, |ui| {
            usual.back(ui);
            ui.horizontal(f).inner
        }).inner
    })
}

/// A row of buttons in a strip of its own. It is in the middle if there is room for all of it; if there isn't, it scrolls, also
/// with the wheel alone.
pub fn strip<R>(ui: &mut Ui, id: impl egui::AsIdSalt, f: impl FnOnce(&mut Ui) -> R) -> R {
    let id = ui.scope_id().with(id);
    let room = ui.available_width();
    let mut out = None;
    measured(ui, id, |ui, was| {
        let mut wide = 0.0;
        let mut f = Some(f);
        out = Some(beside_bar(ui, |ui, usual| {
            ui.style_mut().always_scroll_the_only_direction = true;
            ScrollArea::horizontal().id_salt(id).auto_shrink([false, true]).show(ui, |ui| {
                usual.back(ui);
                ui.style_mut().always_scroll_the_only_direction = false;
                // What is out of sight is as wide as it needs to be too.
                ui.set_max_width(100_000.0);
                ui.horizontal(|ui| {
                    ui.add_space(((room - was) / 2.0).max(0.0).floor());
                    let from = ui.cursor().min.x;
                    let r = (f.take().unwrap())(ui);
                    wide = (ui.min_rect().max.x - from).max(0.0);
                    r
                }).inner
            }).inner
        }));
        wide
    });
    out.unwrap()
}

/// How the content of [`beside_bar`] looks as usual again.
pub struct Usual(egui::style::ScrollStyle, egui::style::Widgets);

impl Usual {
    pub fn back(&self, ui: &mut Ui) {
        ui.spacing_mut().scroll = self.0;
        ui.visuals_mut().widgets = self.1.clone();
    }
}

/// Bars to scroll with that don't lie on the content, but beside it. In the content, `f` puts everything back as it was.
pub fn beside_bar<R>(ui: &mut Ui, f: impl FnOnce(&mut Ui, &Usual) -> R) -> R {
    let t = crate::th(ui);
    let usual = Usual(ui.spacing().scroll, ui.visuals().widgets.clone());
    ui.scope(|ui| {
        ui.spacing_mut().scroll = egui::style::ScrollStyle { floating: false, bar_width: 6.0, bar_inner_margin: 3.0, bar_outer_margin: 0.0, ..usual.0 };
        let w = &mut ui.visuals_mut().widgets;
        for (w, c) in [(&mut w.noninteractive, t.c.scroll_thumb), (&mut w.inactive, t.c.scroll_thumb), (&mut w.hovered, t.c.scroll_thumb_hover), (&mut w.active, t.c.scroll_thumb_hover)] {
            w.fg_stroke.color = c;
        }
        f(ui, &usual)
    }).inner
}

/// One row, in the middle of the room.
pub fn middle<R>(ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R {
    let id = ui.next_auto_id().with("middle");
    let mut out = None;
    let all = ui.available_rect_before_wrap();
    measured(ui, id, |ui, was| {
        let r = ui.horizontal(|ui| {
            // Until its width is known, it begins at the left, where it takes no more room than it needs.
            ui.add_space(if was > 0.0 { ((all.width() - was) / 2.0).max(0.0).floor() } else { 0.0 });
            let from = ui.cursor().min.x;
            out = Some(f(ui));
            (ui.min_rect().max.x - from).max(0.0)
        });
        r.inner
    });
    out.unwrap()
}

/// Things of one size in rows. Each row is in the middle, and all are about as long. `f` draws one of them in the room that it
/// gets.
pub fn grid(ui: &mut Ui, n: usize, size: Vec2, gap: Vec2, mut f: impl FnMut(&mut Ui, usize)) {
    if n == 0 {
        return;
    }
    let (top, wide, one) = (ui.cursor().min, ui.available_width(), size + gap);
    let rows = grid_rows(n, size.x, gap.x, wide);
    let mut i = 0;
    for r in 0..rows {
        let k = (n - i).div_ceil(rows - r);
        let x = top.x + ((wide - k as f32 * one.x + gap.x) / 2.0).max(0.0).floor();
        for c in 0..k {
            let q = Rect::from_min_size(pos2(x + c as f32 * one.x, top.y + r as f32 * one.y), size);
            f(&mut ui.new_child(UiBuilder::new().id_salt(("grid", i)).max_rect(q)), i);
            i += 1;
        }
    }
    ui.advance_cursor_after_rect(Rect::from_min_size(top, vec2(wide, rows as f32 * one.y - gap.y)));
}

/// How many rows [`grid`] makes of them.
pub fn grid_rows(n: usize, size: f32, gap: f32, room: f32) -> usize {
    n.div_ceil((((room + gap) / (size + gap)) as usize).max(1))
}

/// `n` columns beside each other, each on a ground of its own and as high as there is room. They share the width; where each would
/// get narrower than `least`, the row scrolls sideways, and begins with the first one that is `lit`. The answer: where they are.
pub fn side_by_side(ui: &mut Ui, id: impl egui::AsIdSalt, n: usize, least: f32, lit: &[usize], mut f: impl FnMut(&mut Ui, usize)) -> Vec<Rect> {
    let t = crate::th(ui);
    let (gap, all) = (6.0, ui.available_rect_before_wrap());
    let id = ui.scope_id().with(id);
    let wide = ((all.width() + gap) / n.max(1) as f32 - gap).max(least).floor();
    let scrolls = n as f32 * (wide + gap) - gap > all.width() + 0.5;
    let mut out = vec![];
    let mut put = |ui: &mut Ui, from: egui::Pos2, high: f32| {
        for i in 0..n {
            let r = Rect::from_min_size(pos2(from.x + i as f32 * (wide + gap), from.y), vec2(wide, high));
            out.push(r);
            // Not what egui takes for visible: that is nothing in a picture that is drawn once more, and then each column would only
            // find out in a picture of its own how large it is.
            if !ui.clip_rect().intersects(r) {
                continue;
            }
            ui.painter().rect_filled(r, t.round(), t.c.panel);
            if lit.contains(&i) {
                ui.painter().rect_stroke(r, t.round(), egui::Stroke::new(1.0, t.c.accent), egui::StrokeKind::Inside);
            }
            within(ui, r.shrink(6.0), (id, i), |ui| f(ui, i));
        }
        ui.allocate_rect(Rect::from_min_size(from, vec2(n as f32 * (wide + gap) - gap, high)), egui::Sense::hover());
    };
    if !scrolls {
        put(ui, all.min, all.height());
        return out;
    }
    beside_bar(ui, |ui, usual| {
        let mut area = ScrollArea::horizontal().id_salt(id).auto_shrink([false, false]);
        if !ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false) {
            ui.data_mut(|d| d.insert_temp(id, true));
            let first = lit.first().copied().unwrap_or(0) as f32 * (wide + gap);
            area = area.horizontal_scroll_offset((first + wide - all.width()).max(0.0).ceil());
        }
        area.show(ui, |ui| {
            usual.back(ui);
            let high = ui.available_height();
            let from = ui.cursor().min;
            put(ui, from, high);
        });
    });
    let sight = ui.clip_rect().intersect(all);
    out.into_iter().map(|r| r.intersect(sight)).collect()
}

/// How much of their names buttons in a row can show: all of it, only the beginning, or nothing but the icons.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Names {
    Whole,
    /// None is wider than this.
    Cut(f32),
    Icons,
}

/// `needs`: how wide each button is with its whole name. `icon`: how wide one is that is only an icon.
pub fn names(needs: &[f32], icon: f32, gap: f32, room: f32) -> Names {
    let gaps = gap * needs.len().saturating_sub(1) as f32;
    let sum = |most: f32| needs.iter().map(|n| n.min(most)).sum::<f32>() + gaps;
    if sum(f32::INFINITY) <= room {
        return Names::Whole;
    }
    // Three letters and the dots are the least that says something.
    let least = icon * 2.55;
    if sum(least) > room {
        return Names::Icons;
    }
    let (mut a, mut b) = (least, needs.iter().copied().fold(least, f32::max));
    for _ in 0..12 {
        let m = (a + b) / 2.0;
        if sum(m) <= room { a = m } else { b = m }
    }
    Names::Cut(a.floor())
}

/// Shares a row among those that are in it: each gets what it needs, and those that can grow get equal parts of the rest.
pub fn shares(needs: &[(f32, bool)], gap: f32, room: f32) -> Vec<f32> {
    let rest = (room - needs.iter().map(|n| n.0).sum::<f32>() - gap * needs.len().saturating_sub(1) as f32).max(0.0);
    let more = (rest / needs.iter().filter(|n| n.1).count().max(1) as f32).floor();
    needs.iter().map(|n| if n.1 { n.0 + more } else { n.0 }).collect()
}

/// Things that are as wide as they need to be, in as many rows as it takes. What a row has left over is shared among those in it
/// that can be wider, so that it is full; one that would have to stretch them too much is in the middle instead. `needs`: how
/// wide each is at least, and whether it can be wider; `f` is told how wide it gets. `most`: so many rows are shown at once, and
/// the wheel brings the others, one at a time.
pub fn bricks(ui: &mut Ui, id: impl egui::AsIdSalt, needs: &[(f32, bool)], most: usize, mut f: impl FnMut(&mut Ui, usize, f32)) {
    let gap = ui.spacing().item_spacing.x;
    let id = ui.scope_id().with(id);
    let mut room = ui.available_width();
    let lay = |room: f32| {
        let mut rows: Vec<(usize, usize, f32)> = vec![];
        for (n, (w, _)) in needs.iter().enumerate() {
            let w = w.min(room);
            match rows.last_mut() {
                Some(r) if r.2 + gap + w <= room + 0.5 => (r.1, r.2) = (n + 1, r.2 + gap + w),
                _ => rows.push((n, n + 1, w)),
            }
        }
        rows
    };
    let mut rows = lay(room);
    let start = ui.available_rect_before_wrap();
    let mut first = 0;
    let scrolls = rows.len() > most;
    if scrolls {
        const BAR: f32 = 9.0;
        room -= BAR;
        rows = lay(room);
        let all = Rect::from_min_size(start.min, vec2(start.width(), most as f32 * (crate::th(ui).row() + ui.spacing().item_spacing.y)));
        let over = ui.interact(all, id.with("over"), egui::Sense::hover());
        first = ui.data(|d| d.get_temp::<usize>(id)).unwrap_or(0);
        let steps = super::draw::wheel(ui, &over);
        let end = rows.len().saturating_sub(most);
        first = (first as i64 - steps.signum() as i64).clamp(0, end as i64) as usize;
        if let Some(k) = ui.data_mut(|d| d.remove_temp::<usize>(id.with("bring"))).and_then(|n| rows.iter().position(|r| (r.0..r.1).contains(&n))) {
            first = first.clamp((k + 1).saturating_sub(most), k).min(end);
        }
        ui.data_mut(|d| d.insert_temp(id, first));
        let t = crate::th(ui);
        let (x, high) = (all.max.x - 3.0, all.height() - 6.0);
        let part = most as f32 / rows.len() as f32;
        let y = all.min.y + 1.0 + high * (1.0 - part) * first as f32 / end.max(1) as f32;
        ui.painter().vline(x, all.min.y + 1.0..=all.min.y + 1.0 + high, egui::Stroke::new(3.0, t.c.border));
        ui.painter().vline(x, y..=y + high * part, egui::Stroke::new(3.0, t.c.muted));
    }
    let last = rows.len().saturating_sub(1);
    for (k, (from, to, sum)) in rows.iter().enumerate().skip(first).take(most) {
        let grow = needs[*from..*to].iter().filter(|n| n.1).count() as f32;
        let usual = needs[*from..*to].iter().filter(|n| n.1).map(|n| n.0).sum::<f32>() / grow.max(1.0);
        let more = if grow > 0.0 { ((room - sum) / grow).floor().max(0.0) } else { 0.0 };
        // A row that others follow is full. The last one only if that hardly changes it.
        let more = if k < last || more <= usual * 0.35 { more } else { 0.0 };
        ui.horizontal(|ui| {
            ui.add_space(((room - sum - more * grow) / 2.0).max(0.0).floor());
            for n in *from..*to {
                f(ui, n, needs[n].0.min(room) + if needs[n].1 { more } else { 0.0 });
            }
        });
    }
}

/// Says that something would go on down to here if there was room for it. A part of a panel that is as high as what is in it gets
/// higher then.
pub fn wants(ui: &Ui, y: f32) {
    ui.data_mut(|d| {
        let v = d.get_temp_mut_or(Id::unique("more room"), f32::NEG_INFINITY);
        *v = v.max(y);
    });
}

/// What was said with [`wants`] since the last time.
pub fn wanted(ctx: &egui::Context) -> Option<f32> {
    ctx.data_mut(|d| d.remove_temp(Id::unique("more room")))
}

/// Scrolls [`bricks`] so that this one is in sight when they are drawn next.
pub fn bring(ui: &Ui, id: impl egui::AsIdSalt, n: usize) {
    let id = ui.scope_id().with(id).with("bring");
    ui.data_mut(|d| d.insert_temp(id, n));
}

/// How large each group of [`groups`] is: as it was the last time, or measured now, without being seen.
pub fn group_sizes(ui: &mut Ui, id: impl egui::AsIdSalt, count: usize, mut f: impl FnMut(&mut Ui, usize)) -> Vec<Vec2> {
    let id = ui.scope_id().with(id);
    if let Some(l) = ui.data(|d| d.get_temp::<Vec<Vec2>>(id)).filter(|l| l.len() == count) {
        return l;
    }
    let at = Rect::from_min_size(ui.cursor().min, vec2(10_000.0, crate::th(ui).row()));
    let l: Vec<Vec2> = (0..count).map(|n| {
        let mut one = ui.new_child(UiBuilder::new().id_salt((id, "measured", n)).max_rect(at).layout(Layout::left_to_right(Align::Center)).sizing_pass().invisible());
        f(&mut one, n);
        let used = one.min_rect();
        if used.width() < 1.0 { Vec2::ZERO } else { used.size() }
    }).collect();
    ui.data_mut(|d| d.insert_temp(id, l.clone()));
    l
}

/// How wide a row with all groups in it is.
pub fn groups_wide(sizes: &[Vec2]) -> f32 {
    let there = sizes.iter().filter(|s| s.x > 0.0).count();
    sizes.iter().map(|s| s.x).sum::<f32>() + LINE * there.saturating_sub(1) as f32
}

/// The room of the line between two groups.
const LINE: f32 = 15.0;

/// Groups of controls: side by side with a thin line between them, and in further rows if there isn't room for all of them.
/// Each group stays together, and each row is in the middle.
pub fn groups(ui: &mut Ui, id: impl egui::AsIdSalt, count: usize, mut f: impl FnMut(&mut Ui, usize)) {
    let id = ui.scope_id().with(id);
    let old: Vec<Vec2> = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let size = |n: usize| old.get(n).copied().unwrap_or(vec2(60.0, 20.0));
    let all = ui.available_rect_before_wrap();
    let mut rows: Vec<Vec<usize>> = vec![];
    let mut x = 0.0;
    for n in 0..count {
        // One with nothing in it takes no room.
        let w = size(n).x;
        if w > 0.0 && x > 0.0 && x + LINE + w > all.width() + 0.5 || rows.is_empty() {
            rows.push(vec![]);
            x = 0.0;
        }
        x += if w > 0.0 && x > 0.0 { LINE + w } else { w };
        rows.last_mut().unwrap().push(n);
    }
    let gap = ui.spacing().item_spacing.y;
    let line = egui::Stroke::new(1.0, crate::th(ui).c.border_strong);
    let mut new = vec![Vec2::ZERO; count];
    let mut y = all.min.y;
    for row in &rows {
        let there = row.iter().filter(|n| size(**n).x > 0.0).count();
        let wide = row.iter().map(|n| size(*n).x).sum::<f32>() + LINE * there.saturating_sub(1) as f32;
        let high = row.iter().map(|n| size(*n).y).fold(0.0, f32::max);
        let mut x = all.min.x + ((all.width() - wide) / 2.0).max(0.0).floor();
        let mut first = true;
        for n in row {
            let s = size(*n);
            if s.x > 0.0 && !first {
                ui.painter().vline((x + LINE / 2.0).round() + 0.5, y + 3.0..=y + high - 3.0, line);
                x += LINE;
            }
            first &= s.x <= 0.0;
            // What is in a group keeps its IDs also when all are measured anew: something that popped up there stays open.
            let mut one = ui.new_child(UiBuilder::new().scope_id(ui.scope_id().with(("group", *n))).max_rect(Rect::from_min_size(pos2(x, y), vec2((all.max.x - x).max(s.x), high.max(crate::th(ui).row())))).layout(Layout::left_to_right(Align::Center)));
            f(&mut one, *n);
            let used = one.min_rect();
            // Nothing in it: it is as small as what is empty.
            new[*n] = if used.width() < 1.0 { Vec2::ZERO } else { used.size() };
            x += s.x;
        }
        y += high + gap;
    }
    if old.len() != count || old.iter().zip(&new).any(|(a, b)| (*a - *b).abs().max_elem() > 0.5) {
        ui.data_mut(|d| d.insert_temp(id, new));
        ui.ctx().request_discard("groups of controls have other sizes");
    }
    ui.allocate_rect(Rect::from_min_max(all.min, pos2(all.max.x, (y - gap).max(all.min.y))), egui::Sense::hover());
}

/// The lower edge of something can be dragged. How far it was, in this frame.
pub fn lower_edge(ui: &mut Ui, id: Id, r: Rect) -> egui::Response {
    let e = ui.interact(Rect::from_min_max(pos2(r.min.x, r.max.y - 4.0), pos2(r.max.x, r.max.y + 4.0)), id, egui::Sense::drag());
    let t = crate::th(ui);
    if e.hovered() || e.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        ui.painter().hline(r.x_range().shrink(t.shape.round), r.max.y - 0.5, egui::Stroke::new(2.0, t.c.accent));
    } else {
        // The edge is a little thicker in its middle: there is something to take hold of.
        ui.painter().hline(r.center().x - 14.0..=r.center().x + 14.0, r.max.y - 0.5, egui::Stroke::new(3.0, t.c.border_strong));
    }
    e
}

/// A row that goes on below when it is full, or beyond the edge if there is only place for `one`.
pub fn wrap_or_scroll<R>(ui: &mut Ui, id: impl egui::AsIdSalt, one: bool, f: impl FnOnce(&mut Ui) -> R) -> R {
    if one { scroll_x(ui, id, f) } else { ui.horizontal_wrapped(f).inner }
}

/// Runs `f` with all the width that is left, and takes as much height as it needs.
pub fn grown<R>(ui: &mut Ui, salt: impl egui::AsIdSalt, f: impl FnOnce(&mut Ui) -> R) -> R {
    let r = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), f32::INFINITY));
    let mut one = ui.new_child(UiBuilder::new().id_salt(salt).max_rect(r).layout(Layout::top_down(Align::Min)));
    let out = f(&mut one);
    let used = Rect::from_min_size(r.min, vec2(r.width(), one.min_rect().height()));
    ui.allocate_rect(used, egui::Sense::hover());
    out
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
