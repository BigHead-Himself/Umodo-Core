//! Weeks below each other, on and on, with what goes on in their days.

use super::draw::{line, put};
use super::graph::WEEKDAYS;
use super::time::{MONTHS, add_days, days_between, monday, say};
use super::{Metal, Tips, flow, pop};
use crate::theme::mix;
use crate::{Theme, icons, th};
use egui::{Align2, Color32, CursorIcon, Id, Painter, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use jiff::civil::Date;

/// What takes a day or several, or has a time in one.
#[derive(Clone, Debug, Default)]
pub struct Stay {
    pub id: u64,
    pub from: Date,
    pub to: Date,
    /// The time it begins at, as it is said. Empty: it takes whole days.
    pub at: String,
    pub text: String,
    pub icon: String,
    pub color: Color32,
    /// What its tooltip says besides its name.
    pub about: String,
    /// Not sure, or only planned.
    pub faint: bool,
    /// It can't be moved.
    pub fixed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WeekDid {
    Clicked(u64),
    Double(u64),
    Menu(u64),
    /// A day was clicked beside everything that is on it.
    Day(Date),
    DayDouble(Date),
    DayMenu(Date),
    /// The number of a day was clicked.
    Open(Date),
    /// It was carried to a day that is so many days later.
    Moved { id: u64, by: i64 },
    /// Dragged out over empty days.
    New { from: Date, to: Date },
}

/// What is under the mouse.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum WeekOver {
    #[default]
    Nothing,
    Day(Date),
    Number(Date),
    Stay(u64),
}

pub struct WeeksShown {
    pub did: Option<WeekDid>,
    pub over: WeekOver,
    /// Where each thing was drawn.
    pub spots: Vec<(u64, Rect)>,
    pub response: Response,
}

#[derive(Clone, Copy, Debug)]
enum Held {
    Stay(u64, Date),
    New(Date),
}

/// Rows for what takes several places side by side, so that nothing lies over another: the row, the first and the last place, and
/// which one it is. What begins earlier and is longer comes first. `of`: how many places there are.
pub fn stacked(l: &[(i64, i64)], of: usize) -> Vec<(usize, usize, usize, usize)> {
    let mut order: Vec<usize> = (0..l.len()).collect();
    order.sort_by_key(|i| (l[*i].0, l[*i].0 - l[*i].1));
    let mut taken: Vec<Vec<bool>> = vec![];
    let mut out = vec![];
    for i in order {
        let (a, b) = l[i];
        if b < a || b < 0 || a >= of as i64 {
            continue;
        }
        let (a, b) = (a.max(0) as usize, b.min(of as i64 - 1) as usize);
        let row = taken.iter().position(|r| !r[a..=b].iter().any(|x| *x)).unwrap_or_else(|| {
            taken.push(vec![false; of]);
            taken.len() - 1
        });
        taken[row][a..=b].fill(true);
        out.push((row, a, b, i));
    }
    out
}

/// Something that takes whole days, as a bar.
#[expect(clippy::too_many_arguments)]
pub(super) fn bar(ui: &Ui, p: &Painter, t: &Theme, r: Rect, text: &str, icon: &str, color: Color32, faint: bool, lit: bool, over: bool) {
    let back = if faint { mix(t.c.bg, color, if over { 0.4 } else { 0.3 }) } else if over { mix(color, t.c.text_strong, 0.12) } else { color };
    p.rect_filled(r, t.round_small(), back);
    if lit {
        p.rect_stroke(r, t.round_small(), Stroke::new(1.5, t.c.text_strong), StrokeKind::Inside);
    }
    let ink = if faint { t.c.text } else { super::lanes::on(back) };
    let mut x = r.min.x + 5.0;
    if !icon.is_empty() {
        icons::paint(p, pos2(x + 6.0, r.center().y), icon, 12.0, ink);
        x += 16.0;
    }
    let q = Rect::from_min_max(pos2(x, r.min.y), pos2(r.max.x - 3.0, r.max.y));
    put(p, q, line(ui, text, t.small(), ink, q.width()), ink);
}

pub struct Weeks<'a> {
    id: &'a str,
    month: &'a mut Date,
    today: Date,
    stays: &'a [Stay],
    chosen: Option<u64>,
    day: Option<Date>,
    numbers: bool,
}

impl<'a> Weeks<'a> {
    /// `month`: a day of the month in sight. It changes as somebody scrolls. `stays`: in the order of their time.
    pub fn new(id: &'a str, month: &'a mut Date, today: Date, stays: &'a [Stay]) -> Weeks<'a> {
        Weeks { id, month, today, stays, chosen: None, day: None, numbers: false }
    }
    pub fn chosen(mut self, id: Option<u64>) -> Self {
        self.chosen = id;
        self
    }
    /// The selected day. Where there is little room, what is on it is listed below.
    pub fn day(mut self, d: Option<Date>) -> Self {
        self.day = d;
        self
    }
    /// The numbers of the weeks.
    pub fn numbers(mut self, yes: bool) -> Self {
        self.numbers = yes;
        self
    }

    /// Everything from the first to the last of these days can come in sight before the month is another one.
    pub fn span(month: Date) -> (Date, Date) {
        let first = monday(month.first_of_month());
        (add_days(first, -28), add_days(first, 70))
    }

    pub fn show(self, ui: &mut Ui) -> WeeksShown {
        let t = th(ui);
        let (all, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        crate::fingers::held_first(&resp);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::GraphicsDocument, true, format!("weeks {}", self.id)));
        let tight = all.width() < 480.0;
        // On a small screen, what is on the selected day is listed below.
        let list = if tight { (all.height() * 0.38).max(150.0) } else { 0.0 };
        let below = Rect::from_min_max(pos2(all.min.x, all.max.y - list + 4.0), all.max);
        let all = Rect::from_min_max(all.min, pos2(all.max.x, all.max.y - list));
        let nums = if self.numbers && !tight { 26.0 } else { 0.0 };
        let row = t.row();
        let grid = Rect::from_min_max(pos2(all.min.x + nums, all.min.y + row), all.max);
        let col = grid.width() / 7.0;
        let high = (grid.height() / 6.0).max(if tight { 34.0 } else { 74.0 });
        let key = Id::unique(("weeks", self.id));

        let mut first = self.month.first_of_month();
        let (was, mut scroll) = ui.data(|d| d.get_temp::<(Date, f32)>(key)).unwrap_or((first, 0.0));
        if was != first {
            // It was chosen somewhere else.
            scroll = 0.0;
        }
        if ui.rect_contains_pointer(grid) {
            scroll -= ui.input(|i| i.smooth_scroll_delta.y);
        }
        // The month in the middle is the one in sight.
        let mid = add_days(monday(first), 7 * ((scroll + grid.height() * 0.42) / high).floor() as i64 + 3).first_of_month();
        if mid != first && scroll != 0.0 {
            scroll -= days_between(monday(first), monday(mid)) as f32 / 7.0 * high;
            *self.month = mid;
            first = mid;
        }
        ui.data_mut(|d| d.insert_temp(key, (first, scroll)));

        let p = ui.painter().with_clip_rect(all.intersect(ui.clip_rect()));
        for (n, name) in WEEKDAYS.iter().enumerate() {
            let x = grid.min.x + (n as f32 + 0.5) * col;
            p.text(pos2(x, all.min.y + row / 2.0), Align2::CENTER_CENTER, if col < 60.0 { &name[..1] } else { name }, t.small(), t.c.text_2);
        }
        let clip = ui.painter().with_clip_rect(grid.expand2(vec2(nums, 0.0)).intersect(ui.clip_rect()));
        let inner = clip.with_clip_rect(grid.intersect(clip.clip_rect()));
        let line_h = (t.size.small * 1.55).round();
        let mouse = resp.hover_pos().filter(|m| grid.contains(*m));
        let begin = monday(first);
        let day_at = |q: Pos2| add_days(begin, 7 * ((q.y - grid.min.y + scroll) / high).floor() as i64 + (((q.x - grid.min.x) / col).floor() as i64).clamp(0, 6));
        let cell_of = |d: Date| {
            let n = days_between(begin, d);
            Rect::from_min_size(pos2(grid.min.x + n.rem_euclid(7) as f32 * col, grid.min.y + n.div_euclid(7) as f32 * high - scroll), vec2(col, high))
        };
        let held_key = key.with("held");
        let mut held: Option<Held> = ui.data(|d| d.get_temp(held_key)).flatten();
        let mut over = mouse.map_or(WeekOver::Nothing, |m| WeekOver::Day(day_at(m)));
        let mut spots: Vec<(u64, Rect)> = vec![];
        let mut did = None;

        let start = (scroll / high).floor() as i64;
        for w in start..=start + (grid.height() / high).ceil() as i64 {
            let monday = add_days(begin, w * 7);
            let y = grid.min.y + w as f32 * high - scroll;
            clip.hline(all.x_range(), y, Stroke::new(1.0, t.c.border));
            if nums > 0.0 {
                clip.text(pos2(all.min.x + nums / 2.0, y + line_h * 0.7), Align2::CENTER_CENTER, monday.iso_week_date().week().to_string(), t.small(), t.c.muted);
            }
            let here: Vec<&Stay> = self.stays.iter().filter(|s| s.to >= monday && s.from < add_days(monday, 7)).collect();
            // What takes whole days has a row of its own through the week, and the rest fills up what is free below.
            let days: Vec<&Stay> = here.iter().copied().filter(|s| s.at.is_empty()).collect();
            let whole = stacked(&days.iter().map(|s| (days_between(monday, s.from), days_between(monday, s.to))).collect::<Vec<_>>(), 7);
            let fit = if tight { 0 } else { ((high - line_h * 1.25) / (line_h + 1.0)).floor().max(1.0) as usize };
            for n in 0..7usize {
                let d = add_days(monday, n as i64);
                let cell = Rect::from_min_size(pos2(grid.min.x + n as f32 * col, y), vec2(col, high));
                if cell.intersect(grid).height() < 1.0 {
                    continue;
                }
                let mut rows: Vec<Option<(&Stay, bool, bool, usize)>> = vec![];
                for (k, a, b, i) in &whole {
                    if (*a..=*b).contains(&n) {
                        if rows.len() <= *k {
                            rows.resize(*k + 1, None);
                        }
                        rows[*k] = Some((days[*i], *a == n, *b == n, *b));
                    }
                }
                for s in here.iter().filter(|s| !s.at.is_empty() && s.from <= d && s.to >= d) {
                    let e = Some((*s, s.from == d, s.to == d, n));
                    match rows.iter_mut().find(|r| r.is_none()) {
                        Some(r) => *r = e,
                        None => rows.push(e),
                    }
                }
                let many = rows.iter().flatten().count();
                let own = (d.year(), d.month()) == (first.year(), first.month());
                if !own {
                    inner.rect_filled(cell, 0.0, t.c.panel.gamma_multiply(0.6));
                }
                if n > 0 {
                    inner.vline(cell.min.x, cell.y_range(), Stroke::new(1.0, t.c.border));
                }
                let name = if d.day() == 1 { format!("{} {}", &MONTHS[d.month() as usize - 1][..3], d.day()) } else { d.day().to_string() };
                let at = pos2(cell.min.x + 14.0, cell.min.y + line_h * 0.7);
                if d == self.today {
                    inner.circle_filled(at, line_h * 0.62, t.c.accent);
                }
                if tight && self.day == Some(d) {
                    inner.rect_stroke(cell.shrink(1.0), t.round_small(), Stroke::new(1.0, t.c.accent), StrokeKind::Inside);
                }
                let nr = Rect::from_min_size(cell.min + vec2(2.0, 1.0), vec2(if d.day() == 1 { 40.0 } else { 26.0 }, line_h * 1.25));
                let on_number = !tight && mouse.is_some_and(|m| nr.contains(m));
                if on_number {
                    over = WeekOver::Number(d);
                }
                let ink = if d == self.today { t.c.on_accent } else if on_number { t.c.text_strong } else if own { t.c.text } else { t.c.muted };
                inner.text(if d.day() == 1 { pos2(at.x + 6.0, at.y) } else { at }, Align2::CENTER_CENTER, name, if d == self.today { t.strong_small() } else { t.small() }, ink);
                if tight {
                    let k = many.min(4);
                    for (j, (s, ..)) in rows.iter().flatten().take(k).enumerate() {
                        inner.circle_filled(pos2(cell.center().x + (j as f32 - (k as f32 - 1.0) / 2.0) * 7.0, cell.max.y - 8.0), 2.4, s.color);
                    }
                    continue;
                }
                let room = if rows.len() > fit { fit - 1 } else { rows.len() };
                for (k, r) in rows.iter().enumerate().take(room) {
                    let Some((s, begins, ends, last)) = r else { continue };
                    let y = cell.min.y + line_h * 1.3 + k as f32 * (line_h + 1.0);
                    let q = Rect::from_min_max(pos2(cell.min.x + if *begins { 2.0 } else { 0.0 }, y), pos2(cell.max.x - if *ends { 3.0 } else { 0.0 }, y + line_h));
                    if !grid.intersects(q) {
                        continue;
                    }
                    let lit = self.chosen == Some(s.id);
                    if s.at.is_empty() {
                        // One bar for all of its days in this week.
                        if !*begins && n > 0 {
                            continue;
                        }
                        let q = Rect::from_min_max(q.min, pos2(grid.min.x + (last + 1) as f32 * col - 3.0, q.max.y));
                        let here = mouse.is_some_and(|m| q.contains(m));
                        if here {
                            over = WeekOver::Stay(s.id);
                        }
                        spots.push((s.id, q));
                        bar(ui, &inner, &t, q, &s.text, &s.icon, s.color, s.faint, lit, here);
                        continue;
                    }
                    let here = mouse.is_some_and(|m| q.contains(m));
                    if here {
                        over = WeekOver::Stay(s.id);
                    }
                    spots.push((s.id, q));
                    if lit || here {
                        inner.rect_filled(q, t.round_small(), if lit { t.c.raised_2 } else { t.c.row_hover });
                    }
                    let dot = pos2(q.min.x + 6.0, q.center().y);
                    if s.faint { inner.circle_stroke(dot, 3.0, Stroke::new(1.3, s.color)) } else { inner.circle_filled(dot, 3.2, s.color) };
                    let ink = if s.faint || !own { t.c.muted } else { t.c.text };
                    let text = if *begins && col > 90.0 { format!("{} {}", s.at, s.text) } else { s.text.clone() };
                    put(&inner, Rect::from_min_max(pos2(q.min.x + 13.0, q.min.y), q.max), line(ui, &text, t.small(), ink, q.width() - 14.0), ink);
                }
                if rows.len() > room {
                    let y = cell.min.y + line_h * 1.3 + room as f32 * (line_h + 1.0);
                    let q = Rect::from_min_max(pos2(cell.min.x + 2.0, y), pos2(cell.max.x - 3.0, y + line_h));
                    if !grid.contains_rect(q) {
                        continue;
                    }
                    let r = ui.interact(q, key.with(("more", d.to_string())), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                    let rest = rows.iter().skip(room).flatten().count();
                    inner.text(pos2(q.min.x + 13.0, q.center().y), Align2::LEFT_CENTER, format!("{rest} more"), t.small(), if r.hovered() { t.c.text_strong } else { t.c.text_2 });
                    for (s, ..) in rows.iter().skip(room).flatten() {
                        spots.push((s.id, q));
                    }
                    pop::menu(&r, |ui| {
                        pop::menu_title(ui, &say(d, self.today));
                        for (s, ..) in rows.iter().flatten() {
                            if of_a_day(ui, s, self.chosen == Some(s.id)).clicked() {
                                did = Some(WeekDid::Double(s.id));
                            }
                        }
                    });
                }
            }
        }

        // What is dragged, and where it would be.
        if resp.drag_started()
            && let Some(from) = ui.input(|i| i.pointer.press_origin()).filter(|m| grid.contains(*m))
            && !ui.input(|i| i.pointer.button_down(egui::PointerButton::Middle))
        {
            held = match over {
                WeekOver::Stay(id) if self.stays.iter().any(|s| s.id == id && !s.fixed) => Some(Held::Stay(id, day_at(from))),
                WeekOver::Day(_) => Some(Held::New(day_at(from))),
                _ => None,
            };
        }
        if let (Some(h), Some(m)) = (held, resp.interact_pointer_pos()) {
            let to = day_at(pos2(m.x, m.y.clamp(grid.min.y, grid.max.y - 1.0)));
            let (a, b, text) = match h {
                Held::Stay(id, from) => match self.stays.iter().find(|s| s.id == id) {
                    Some(s) => {
                        let by = days_between(from, to);
                        if resp.drag_stopped() && by != 0 {
                            did = Some(WeekDid::Moved { id, by });
                        }
                        (add_days(s.from, by), add_days(s.to, by), s.text.as_str())
                    }
                    None => (to, to, ""),
                },
                Held::New(from) => {
                    let (a, b) = (from.min(to), from.max(to));
                    if resp.drag_stopped() && a != b {
                        did = Some(WeekDid::New { from: a, to: b });
                    }
                    (a, b, "")
                }
            };
            let mut d = a;
            while d <= b && days_between(a, d) < 70 {
                let q = cell_of(d).shrink(1.0);
                inner.rect(q, t.round_small(), t.c.accent.gamma_multiply(0.12), Stroke::new(1.5, t.c.accent), StrokeKind::Inside);
                d = add_days(d, 1);
            }
            ui.set_cursor_icon(CursorIcon::Grabbing);
            if !text.is_empty() {
                ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, key)).text(m + vec2(14.0, 0.0), Align2::LEFT_CENTER, text, t.small(), t.c.text_strong);
            }
        }
        if resp.drag_stopped() || !resp.dragged() && !resp.drag_started() {
            held = None;
        }
        ui.data_mut(|d| d.insert_temp(held_key, held));

        if tight {
            let day = self.day.unwrap_or(self.today);
            flow::within(ui, below, ("day", self.id), |ui| {
                flow::scroll_y(ui, "day", |ui| {
                    ui.head("", &say(day, self.today));
                    let mut none = true;
                    for s in self.stays.iter().filter(|s| s.from <= day && s.to >= day) {
                        none = false;
                        let r = of_a_day(ui, s, self.chosen == Some(s.id));
                        spots.push((s.id, r.rect));
                        if r.clicked() {
                            did = Some(WeekDid::Double(s.id));
                        }
                    }
                    if none {
                        ui.faint("Nothing on this day");
                    }
                });
            });
        }
        if held.is_none() && did.is_none() {
            let (twice, once, menu) = (resp.double_clicked(), resp.clicked(), resp.secondary_clicked());
            did = match over {
                WeekOver::Stay(id) if twice => Some(WeekDid::Double(id)),
                WeekOver::Stay(id) if once => Some(WeekDid::Clicked(id)),
                WeekOver::Stay(id) if menu => Some(WeekDid::Menu(id)),
                WeekOver::Number(d) if once => Some(WeekDid::Open(d)),
                WeekOver::Day(d) | WeekOver::Number(d) if twice => Some(WeekDid::DayDouble(d)),
                WeekOver::Day(d) if once => Some(WeekDid::Day(d)),
                WeekOver::Day(d) | WeekOver::Number(d) if menu => Some(WeekDid::DayMenu(d)),
                _ => None,
            };
            match over {
                WeekOver::Stay(id) => {
                    ui.set_cursor_icon(CursorIcon::PointingHand);
                    if let Some(s) = self.stays.iter().find(|s| s.id == id) {
                        let rows = s.about.lines().map(|l| (Color32::TRANSPARENT, l.to_string(), String::new())).collect();
                        super::graph::tooltip(ui, &resp, &s.text, rows);
                    }
                }
                WeekOver::Number(_) => {
                    ui.set_cursor_icon(CursorIcon::PointingHand);
                    resp.clone().tip("Show this day");
                }
                _ => (),
            }
        }
        WeeksShown { did, over, spots, response: resp }
    }
}

/// One thing in the list of a day.
fn of_a_day(ui: &mut Ui, s: &Stay, lit: bool) -> Response {
    super::show::Line { dot: Some(s.color), lead: if s.at.is_empty() { "All day" } else { &s.at }, icon: &s.icon, text: &s.text, on: lit, wide: ui.available_width().max(220.0), ..Default::default() }.show(ui)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_days_have_rows() {
        // From the 14th to the 17th and so on, in the week that begins at the 16th.
        let l: Vec<(i64, i64)> = [(14, 17), (16, 16), (18, 25), (22, 22)].iter().map(|(a, b)| (a - 16, b - 16)).collect();
        assert_eq!(stacked(&l, 7), [(0, 0, 1, 0), (1, 0, 0, 1), (0, 2, 6, 2), (1, 6, 6, 3)]);
        assert!(stacked(&[(-3, -1), (7, 9)], 7).is_empty());
    }
}
