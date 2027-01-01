//! Times of the day, durations and days.

use super::draw::{encase, look, wheel};
use super::pop;
use super::tip::Tips;
use super::{Btn, Metal};
use crate::theme::mix;
use crate::{icons, th};
use egui::{Align2, Key, Rect, Response, Sense, Stroke, Ui, WidgetInfo, Role, pos2, vec2};
use jiff::civil::{Date, date};
pub use umodo_formats::words::day::*;

/// A box for a time, made of parts. Typing fills the part that was clicked and goes on to the next one, and the wheel changes
/// the part under the mouse.
pub struct TimeBox<'a> {
    /// In milliseconds: since midnight, or how long something takes.
    ms: &'a mut i64,
    long: bool,
    seconds: bool,
    millis: bool,
    tip: &'a str,
}

impl<'a> TimeBox<'a> {
    pub fn new(ms: &'a mut i64) -> TimeBox<'a> {
        TimeBox { ms, long: false, seconds: false, millis: false, tip: "" }
    }
    /// How long something takes, instead of when it is: the hours may go past 24.
    pub fn duration(mut self) -> Self {
        self.long = true;
        self
    }
    pub fn seconds(mut self) -> Self {
        self.seconds = true;
        self
    }
    pub fn millis(mut self) -> Self {
        self.seconds = true;
        self.millis = true;
        self
    }
    pub fn tip(mut self, s: &'a str) -> Self {
        self.tip = s;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        const DAY: i64 = 86_400_000;
        let t = th(ui);
        // How much one of each part is, how many of them there are, and how many digits it has.
        let mut parts = vec![(3_600_000, if self.long { 1000 } else { 24 }, 2), (60_000, 60, 2)];
        if self.seconds {
            parts.push((1000, 60, 2));
        }
        if self.millis {
            parts.push((1, 1000, 3));
        }
        let digit = ui.fonts_mut(|f| f.glyph_width(&t.mono(), '0'));
        let gap = digit * 0.7;
        let wide = 14.0 + parts.iter().map(|p| p.2 as f32 * digit).sum::<f32>() + gap * (parts.len() - 1) as f32;
        let (r, mut resp) = ui.allocate_exact_size(vec2(wide, t.row()), Sense::click());
        let mut l = look(&t, "number", &resp, false);
        if !resp.hovered() {
            l.fill = t.said_color("number", "fill").unwrap_or(t.c.inset);
        }
        encase(ui.painter(), &t, r, t.round_of("number"), &l);
        let key = resp.id.with("part");
        let mut at: usize = ui.data(|d| d.get_temp(key)).unwrap_or(0);
        let typed_key = resp.id.with("typed");
        let mut typed: usize = ui.data(|d| d.get_temp(typed_key)).unwrap_or(0);
        let was = *self.ms;
        let mut x = r.min.x + 7.0;
        let mouse = resp.hover_pos().or(resp.interact_pointer_pos());
        let steps = wheel(ui, &resp);
        let focus = resp.has_focus();
        for (i, (one, of, digits)) in parts.iter().enumerate() {
            let w = *digits as f32 * digit;
            let b = Rect::from_min_size(pos2(x, r.min.y), vec2(w, r.height()));
            let near = mouse.is_some_and(|m| b.expand2(vec2(gap / 2.0, 0.0)).x_range().contains(m.x));
            if near && steps != 0.0 {
                *self.ms += steps.signum() as i64 * one * if *digits == 3 { 10 } else { 1 };
            }
            if near && resp.clicked() {
                resp.request_focus();
                at = i;
                typed = 0;
            }
            let v = (*self.ms / one) % of;
            let on = focus && at == i;
            if on {
                ui.painter().rect_filled(b.expand2(vec2(1.0, -4.0)), 2.0, mix(t.c.inset, t.c.accent, 0.4));
            }
            let s = if *digits == 3 { format!("{v:03}") } else { format!("{v:02}") };
            ui.painter().text(b.center(), Align2::CENTER_CENTER, s, t.mono(), if on { t.c.text_strong } else { l.text });
            x += w;
            if i + 1 < parts.len() {
                ui.painter().text(pos2(x + gap / 2.0, r.center().y), Align2::CENTER_CENTER, if parts[i + 1].2 == 3 { "." } else { ":" }, t.mono(), t.c.muted);
                x += gap;
            }
        }
        if focus {
            let (one, of, digits) = parts[at.min(parts.len() - 1)];
            let (up, down, left, right, texts) = ui.input_mut(|i| {
                let mut n = |k| i.count_and_consume_key(egui::Modifiers::NONE, k) as i64;
                let a = (n(Key::ArrowUp), n(Key::ArrowDown), n(Key::ArrowLeft), n(Key::ArrowRight));
                let texts: String = i.events.iter().filter_map(|e| if let egui::Event::Text(s) = e { Some(s.as_str()) } else { None }).collect();
                (a.0, a.1, a.2, a.3, texts)
            });
            *self.ms += (up - down) * one;
            if left + right > 0 {
                at = (at as i64 + right - left).clamp(0, parts.len() as i64 - 1) as usize;
                typed = 0;
            }
            for c in texts.chars() {
                if let Some(d) = c.to_digit(10) {
                    let v = (*self.ms / one) % of;
                    let new = if typed == 0 { d as i64 } else { v * 10 + d as i64 };
                    let new = if new < of { new } else { d as i64 };
                    *self.ms += (new - v) * one;
                    typed += 1;
                    if typed >= digits || new * 10 >= of {
                        typed = 0;
                        if at + 1 < parts.len() {
                            at += 1;
                        }
                    }
                } else if ":., ".contains(c) && at + 1 < parts.len() {
                    at += 1;
                    typed = 0;
                }
            }
            ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() }));
        }
        *self.ms = if self.long { (*self.ms).max(0) } else { self.ms.rem_euclid(DAY) };
        ui.data_mut(|d| {
            d.insert_temp(key, at);
            d.insert_temp(typed_key, typed);
        });
        if *self.ms != was {
            resp.mark_changed();
        }
        resp.widget_info(|| WidgetInfo::labeled(Role::TextInput, resp.enabled(), clock(*self.ms, true)));
        if self.tip.is_empty() { resp } else { resp.tip(self.tip) }
    }
}

/// A day, chosen from a calendar that opens below it.
pub struct Day<'a> {
    day: &'a mut Option<Date>,
    today: Date,
    faint: &'a str,
    text: Option<String>,
    tip: &'a str,
    wide: Option<f32>,
    marked: &'a dyn Fn(Date) -> bool,
}

impl<'a> Day<'a> {
    pub fn new(day: &'a mut Option<Date>, today: Date) -> Day<'a> {
        Day { day, today, faint: "Choose a day", text: None, tip: "", wide: None, marked: &|_| false }
    }
    pub fn faint(mut self, s: &'a str) -> Self {
        self.faint = s;
        self
    }
    /// What its button says instead of the day.
    pub fn text(mut self, s: String) -> Self {
        self.text = Some(s);
        self
    }
    pub fn tip(mut self, s: &'a str) -> Self {
        self.tip = s;
        self
    }
    pub fn wide(mut self, w: f32) -> Self {
        self.wide = Some(w);
        self
    }
    /// Days that have something.
    pub fn marked(mut self, f: &'a dyn Fn(Date) -> bool) -> Self {
        self.marked = f;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let text = self.text.unwrap_or_else(|| self.day.map_or(self.faint.to_string(), |d| say(d, self.today)));
        let mut b = Btn::new(text).icon("calendar").tip(self.tip).arrow();
        if let Some(w) = self.wide {
            b = b.wide(w);
        }
        let mut r = ui.add(b);
        let key = r.id.with("month");
        if !pop::is_open(&r) || r.clicked() {
            ui.data_mut(|d| d.insert_temp(key, self.day.unwrap_or(self.today)));
        }
        let mut changed = false;
        pop::panel(&r, |ui| {
            let mut month: Date = ui.data(|d| d.get_temp(key)).unwrap_or(self.today);
            if let Some(d) = calendar(ui, &mut month, *self.day, self.today, self.marked) {
                *self.day = Some(d);
                changed = true;
                pop::close(ui);
            }
            ui.data_mut(|d| d.insert_temp(key, month));
        });
        if changed {
            r.mark_changed();
        }
        r
    }
}

/// A month with its days, as wide as there is room.
pub struct Month<'a> {
    month: &'a mut Date,
    today: Date,
    chosen: Option<(Date, Date)>,
    full: &'a dyn Fn(Date) -> f32,
    marked: &'a dyn Fn(Date) -> bool,
    drags: bool,
    tip: &'a str,
}

impl<'a> Month<'a> {
    /// `month`: a day of the one in sight.
    pub fn new(month: &'a mut Date, today: Date) -> Month<'a> {
        Month { month, today, chosen: None, full: &|_| 0.0, marked: &|_| false, drags: false, tip: "" }
    }
    /// The first and the last of the selected days.
    pub fn chosen(mut self, d: Option<(Date, Date)>) -> Self {
        self.chosen = d;
        self
    }
    /// How full a day is, from 0 to 1.
    pub fn full(mut self, f: &'a dyn Fn(Date) -> f32) -> Self {
        self.full = f;
        self
    }
    /// Days that have something.
    pub fn marked(mut self, f: &'a dyn Fn(Date) -> bool) -> Self {
        self.marked = f;
        self
    }
    /// Dragging over several days chooses all of them.
    pub fn drags(mut self) -> Self {
        self.drags = true;
        self
    }
    pub fn tip(mut self, s: &'a str) -> Self {
        self.tip = s;
        self
    }

    /// The day that was clicked, or the first and the last one that somebody dragged over.
    pub fn show(self, ui: &mut Ui) -> Option<(Date, Date)> {
        let t = th(ui);
        super::row(ui, |ui| {
            if ui.add(Btn::new("").icon("chevron-left").tip("The month before")).clicked() {
                *self.month = add_months(*self.month, -1);
            }
            ui.strong_text(&format!("{} {}", MONTHS[self.month.month() as usize - 1], self.month.year()));
            if ui.add(Btn::new("").icon("chevron-right").tip("The month after")).clicked() {
                *self.month = add_months(*self.month, 1);
            }
        });
        let wide = ui.available_width().min(420.0);
        let cell = vec2(wide / 7.0, (wide / 7.0 * 0.86).clamp(18.0, 30.0));
        let top = (t.row() * 0.8).round();
        let (r, resp) = ui.allocate_exact_size(vec2(wide, cell.y * 6.0 + top), if self.drags { Sense::click_and_drag() } else { Sense::click() });
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::GraphicsDocument, true, "month"));
        let grid = r.with_min_y(r.min.y + top);
        let p = ui.painter();
        for (n, d) in DAYS.iter().enumerate() {
            p.text(pos2(grid.min.x + (n as f32 + 0.5) * cell.x, r.min.y + top / 2.0), Align2::CENTER_CENTER, d.chars().next().unwrap_or(' '), t.small(), t.c.muted);
        }
        let first = monday(self.month.first_of_month());
        let at = |q: egui::Pos2| ((q.y - grid.min.y) / cell.y).floor().clamp(0.0, 5.0) as i64 * 7 + ((q.x - grid.min.x) / cell.x).floor().clamp(0.0, 6.0) as i64;
        let from = super::draw::began(ui, &resp).filter(|o| grid.contains(*o)).map(at);
        let to = resp.interact_pointer_pos().map(at);
        let drawn = from.zip(to).filter(|_| resp.dragged()).map(|(a, b)| (a.min(b), a.max(b)));
        let on = drawn.or(self.chosen.map(|(a, b)| (days_between(first, a), days_between(first, b))));
        let mouse = resp.hover_pos().filter(|m| grid.contains(*m)).map(at);
        for n in 0..42 {
            let d = add_days(first, n);
            let q = Rect::from_min_size(grid.min + vec2((n % 7) as f32 * cell.x, (n / 7) as f32 * cell.y), cell).shrink(1.0);
            let part = (self.full)(d).clamp(0.0, 1.0);
            if part > 0.0 {
                p.rect_filled(q, t.round_small(), mix(t.c.panel, t.c.accent, 0.08 + 0.34 * part));
            }
            if mouse == Some(n) {
                p.rect_filled(q, t.round_small(), t.c.row_hover);
            }
            if on.is_some_and(|(a, b)| (a..=b).contains(&n)) {
                p.rect_stroke(q, t.round_small(), Stroke::new(1.0, t.c.accent), egui::StrokeKind::Inside);
            }
            let ink = if d == self.today { t.c.accent } else if d.month() == self.month.month() { t.c.text } else { t.c.muted };
            p.text(q.center(), Align2::CENTER_CENTER, d.day().to_string(), if d == self.today { t.strong_small() } else { t.small() }, ink);
            if (self.marked)(d) {
                p.circle_filled(pos2(q.center().x, q.max.y - 3.0), 1.6, t.c.accent_2);
            }
        }
        let out = if resp.drag_stopped() { from.zip(to).map(|(a, b)| (a.min(b), a.max(b))) } else if resp.clicked() { mouse.or(to).map(|n| (n, n)) } else { None };
        let _ = resp.on_hover_cursor(egui::CursorIcon::PointingHand).tip(self.tip);
        out.map(|(a, b)| (add_days(first, a), add_days(first, b)))
    }
}

/// A month with its days: the top row changes the year, the next one the month. Returns the day that was clicked.
pub fn calendar(ui: &mut Ui, month: &mut Date, chosen: Option<Date>, today: Date, marked: &dyn Fn(Date) -> bool) -> Option<Date> {
    let t = th(ui);
    let cell = vec2(30.0, 25.0);
    ui.set_width(cell.x * 7.0);
    let turn = |ui: &mut Ui, text: &str, d: i64, what: &str, month: &mut Date| {
        super::ends(
            ui,
            |ui| {
                if ui.add(Btn::new("").icon("chevron-left").flat().tip(format!("Previous {what}"))).clicked() {
                    *month = add_months(*month, -d);
                }
                ui.add_space(4.0);
                ui.strong_text(text);
            },
            |ui| {
                if ui.add(Btn::new("").icon("chevron-right").flat().tip(format!("Next {what}"))).clicked() {
                    return true;
                }
                false
            },
        )
        .1
    };
    if turn(ui, &month.year().to_string(), 12, "year", month) {
        *month = add_months(*month, 12);
    }
    if turn(ui, MONTHS[month.month() as usize - 1], 1, "month", month) {
        *month = add_months(*month, 1);
    }
    let start = monday(date(month.year(), month.month(), 1));
    let (r, resp) = ui.allocate_exact_size(vec2(cell.x * 7.0, cell.y * 7.0 - 6.0), Sense::click());
    let p = ui.painter();
    for (i, d) in DAYS.iter().enumerate() {
        p.text(r.min + vec2((i as f32 + 0.5) * cell.x, 8.0), Align2::CENTER_CENTER, d, t.small(), t.c.muted);
    }
    let mut out = None;
    let top = r.min + vec2(0.0, 19.0);
    for i in 0..42 {
        let d = add_days(start, i);
        let c = Rect::from_min_size(top + vec2((i % 7) as f32 * cell.x, (i / 7) as f32 * cell.y), cell);
        let over = resp.hover_pos().is_some_and(|m| c.contains(m));
        let b = c.shrink2(vec2(2.0, 1.0));
        let on = chosen == Some(d);
        if on {
            p.rect_filled(b, t.round_small(), t.c.accent);
        } else if over {
            p.rect_filled(b, t.round_small(), t.c.hover);
        }
        if d == today {
            p.rect_stroke(b, t.round_small(), Stroke::new(1.0, t.c.accent), egui::StrokeKind::Inside);
        }
        let ink = if on { t.c.on_accent } else if d.month() != month.month() { t.c.faint } else { t.c.text };
        p.text(c.center(), Align2::CENTER_CENTER, d.day().to_string(), t.font(), ink);
        if marked(d) {
            p.circle_filled(pos2(c.center().x, c.max.y - 4.0), 1.6, if on { t.c.on_accent } else { t.c.accent_2 });
        }
        if over && resp.clicked() {
            out = Some(d);
        }
    }
    icons::paint(p, r.min - vec2(100.0, 100.0), "", 1.0, t.c.text);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times() {
        assert_eq!(clock(50_700_000, true), "14:05");
        assert_eq!(clock(3_723_000, false), "1:02:03");
        assert_eq!(clock(62_000, false), "1:02");
        let today = date(2026, 11, 18);
        assert_eq!(say(today, today), "Today");
        assert_eq!(say(date(2026, 11, 20), today), "Friday");
        assert_eq!(say(date(2025, 1, 5), today), "January 5, 2025");
        assert_eq!(monday(today), date(2026, 11, 16));
        assert_eq!(days_between(date(2026, 12, 30), date(2027, 1, 2)), 3);
    }
}
