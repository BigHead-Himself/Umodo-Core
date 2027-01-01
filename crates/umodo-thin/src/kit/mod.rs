//! What is seen of things that have a time, a goal, an order or a line of text that says them.

mod board;
mod goals;
mod period;
mod play;
mod quick;
mod rows;
mod stack;

use crate::draw::{Draw, color, held};
pub(crate) use board::{Drawn, OnBoard};
pub(crate) use play::{Heard, Now};
use egui::{Color32, Response, Ui};
use metalcore::graph::{self, Form};
use metalcore::lanes::{self, LaneDid as Did0, LaneOver as Over0};
use metalcore::weeks::{self, WeekDid as Week0, WeekOver as WeekOver0};
use metalcore::widgets::{Graph, Lanes, Series, Weeks};
use serde_json::json;
use std::cell::RefCell;
use umodo_formats::time;
use umodo_sdk::kit::{Period, Scale};
use umodo_host::Carry;
use umodo_sdk::node::{self, Did, LaneDid, LaneOver, Node, WeekDid, WeekOver, What};
use umodo_sdk::parts::kit::{GraphSaid, LanesSaid, RowDid, WeeksSaid};

fn did(d: Did0) -> LaneDid {
    match d {
        Did0::Clicked { lane, id } => LaneDid::Clicked { lane, id },
        Did0::Double { lane, id } => LaneDid::Double { lane, id },
        Did0::Menu { lane, id } => LaneDid::Menu { lane, id },
        Did0::Empty { lane, at } => LaneDid::Empty { lane, at },
        Did0::EmptyDouble { lane, at } => LaneDid::EmptyDouble { lane, at },
        Did0::EmptyMenu { lane, at } => LaneDid::EmptyMenu { lane, at },
        Did0::New { lane, from, to } => LaneDid::New { lane, from, to },
        Did0::Range { lane, from, to } => LaneDid::Range { lane, from, to },
        Did0::Changed { lane, was, id, from, to } => LaneDid::Changed { lane, was, id, from, to },
        Did0::Ruler(at) => LaneDid::Ruler(at),
        Did0::Head(n) => LaneDid::Head(n),
        Did0::HeadMenu(n) => LaneDid::HeadMenu(n),
        Did0::Order { from, to } => LaneDid::Order { from, to },
        Did0::Top { id, by } => LaneDid::Top { id, by },
        Did0::Above { lane } => LaneDid::Above { lane },
        Did0::AboveDouble { lane } => LaneDid::AboveDouble { lane },
        Did0::AboveMenu { lane } => LaneDid::AboveMenu { lane },
    }
}

fn week(d: Week0) -> WeekDid {
    match d {
        Week0::Clicked(id) => WeekDid::Clicked(id),
        Week0::Double(id) => WeekDid::Double(id),
        Week0::Menu(id) => WeekDid::Menu(id),
        Week0::Day(d) => WeekDid::Day(d),
        Week0::DayDouble(d) => WeekDid::DayDouble(d),
        Week0::DayMenu(d) => WeekDid::DayMenu(d),
        Week0::Open(d) => WeekDid::Open(d),
        Week0::Moved { id, by } => WeekDid::Moved { id, by },
        Week0::New { from, to } => WeekDid::New { from, to },
    }
}

fn week_over(o: WeekOver0) -> WeekOver {
    match o {
        WeekOver0::Nothing => WeekOver::Nothing,
        WeekOver0::Day(d) => WeekOver::Day(d),
        WeekOver0::Number(d) => WeekOver::Number(d),
        WeekOver0::Stay(id) => WeekOver::Stay(id),
    }
}

fn over(o: Over0) -> LaneOver {
    match o {
        Over0::Nothing => LaneOver::Nothing,
        Over0::Ruler => LaneOver::Ruler,
        Over0::Head(n) => LaneOver::Head(n),
        Over0::Lane(n) => LaneOver::Lane(n),
        Over0::Moment(n, id) => LaneOver::Moment(n, id),
        Over0::Span(n, id) => LaneOver::Span(n, id),
        Over0::End(n, id) => LaneOver::End(n, id),
        Over0::Top(id) => LaneOver::Top(id),
        Over0::Above(n) => LaneOver::Above(n),
    }
}

impl Draw<'_> {
    fn ink(&self, c: &umodo_sdk::color::Color, usual: Color32) -> Color32 {
        color(&self.t, c).unwrap_or(usual)
    }

    /// None: it isn't one of these, or it has nothing that can be clicked as a whole.
    pub(crate) fn service(&mut self, ui: &mut Ui, n: &Node) -> Option<Response> {
        match &n.what {
            What::Explore(_) => {
                self.found = true;
                self.finds.view(ui, self.cx, self.v);
            }
            What::Lanes(x) => return Some(self.lanes(ui, n, x)),
            What::Strip(x) => self.strip(ui, n, x),
            What::Film(x) => return Some(self.film(ui, x)),
            What::Sound(x) => self.sound(ui, n.id, x),
            What::Reader(x) => self.reader(ui, n.id, x),
            What::Weeks(x) => return Some(self.weeks(ui, n.id, x)),
            What::Graph(x) => return Some(self.graph(ui, n.id, x)),
            What::Heat(x) => {
                let say = |c: usize, r: usize, _: f64| x.says.get(c).and_then(|l| l.get(r)).cloned().unwrap_or_default();
                let value = |c: usize, r: usize| x.values.get(c).and_then(|l| l.get(r)).copied().flatten();
                let c = self.ink(&x.color, self.t.c.accent);
                if let Some(hit) = graph::heat(ui, &n.id.to_string(), &x.columns, &x.rows, &value, c, x.cell, &say) {
                    self.did.push((n.id, Did::set(json!(hit))));
                }
            }
            What::Cells(x) => self.cells(ui, n.id, x),
            What::Stack(x) => {
                let open = |i: usize| matches!(n.inside.get(i).map(|b| &b.what), Some(What::Group(g)) if g.how == "open");
                let did = stack::stack(ui, n.id, &x.what, &x.all, x.paste, open, |ui, i| {
                    if let Some(b) = n.inside.get(i) {
                        self.inside(ui, &b.inside);
                    }
                });
                self.did.extend(did.into_iter().map(|d| (n.id, Did::set(json!(d)))));
            }
            What::Period(x) => {
                let Some(mut p) = Period::read(&self.now(n.id, &x.now)) else { return None };
                let scales: Vec<Scale> = x.scales.iter().filter_map(|s| Scale::read(s)).collect();
                let now = self.cx.hello.now.as_deref().map_or_else(time::Now::here, time::Now::fixed);
                if period::strip(ui, &mut p, &scales, &now, &|d| x.marked.contains(&d.to_string()), |ui| self.inside(ui, &n.inside)) {
                    self.set(n.id, p.json());
                }
            }
            What::Quick(x) => {
                let mut q = quick::Quick { text: self.now(n.id, &x.text), focus: x.focus && self.k.focus != Some(n.id) };
                let was = q.text.clone();
                let o = q.show(ui, &n.id.to_string(), &x.example, &x.words, &x.before);
                match o {
                    Some(quick::Added::Text(t)) => {
                        self.set(n.id, json!(t));
                        self.did.push((n.id, Did::Entered));
                    }
                    Some(quick::Added::Again(i)) => self.did.push((n.id, Did::set(json!(i)))),
                    None if q.text != was => self.set(n.id, json!(q.text)),
                    None => (),
                }
                let has = ui.memory(|m| m.has_focus(quick::id(&n.id.to_string())));
                if has != (self.k.focus == Some(n.id)) {
                    self.k.focus = has.then_some(n.id);
                    self.did.push((n.id, Did::Focus { on: has }));
                }
            }
            What::Goals(x) => {
                if let Some(i) = goals::goal_bars(ui, &x.all) {
                    self.did.push((n.id, Did::set(json!(i))));
                }
            }
            _ => (),
        }
        None
    }

    fn span(&self, s: &node::Span) -> lanes::Span {
        lanes::Span { id: s.id, from: s.from, to: s.to, text: s.text.clone(), icon: s.icon.clone(), color: self.ink(&s.color, self.t.c.accent), about: s.about.clone(), faint: s.faint, more: s.more.clone(), fixed: s.fixed }
    }

    fn weeks(&mut self, ui: &mut Ui, id: u64, x: &node::Weeks) -> Response {
        let stays: Vec<weeks::Stay> = x.stays.iter().map(|s| weeks::Stay { id: s.id, from: s.from, to: s.to, at: s.at.clone(), text: s.text.clone(), icon: s.icon.clone(), color: self.ink(&s.color, self.t.c.accent), about: s.about.clone(), faint: s.faint, fixed: s.fixed }).collect();
        let said: Option<WeeksSaid> = self.k.set.get(&id).and_then(|v| serde_json::from_value(v.0.clone()).ok());
        let was = if let Some(WeeksSaid::Month(m)) = said { m } else { x.month };
        let mut month = was;
        let o = Weeks::new(&id.to_string(), &mut month, x.today, &stays).chosen(x.chosen).day(x.day).numbers(x.numbers).show(ui);
        if month != was {
            self.set(id, json!(WeeksSaid::Month(month)));
        }
        let over = week_over(o.over);
        if self.k.weeks.insert(id, over).unwrap_or_default() != over {
            self.did.push((id, Did::set(json!(WeeksSaid::Over(over)))));
        }
        self.k.spots.insert(id, o.spots);
        if let Some(d) = o.did {
            self.did.push((id, Did::set(json!(WeeksSaid::Did(week(d))))));
        }
        o.response
    }

    fn lanes(&mut self, ui: &mut Ui, n: &Node, x: &node::Lanes) -> Response {
        let id = n.id;
        let t = self.t.clone();
        // As high as there is room for, within reason.
        let high = if x.fills { ((ui.clip_rect().height() - 40.0) / x.lanes.len().max(1) as f32).clamp(t.row() * 1.3, t.row() * 1.75) } else { 0.0 };
        // As long as the app says nothing new, they are the same.
        let made = self.k.made.remove(&id).filter(|m| m.0 == self.n && m.1 == t.dark && !x.fills);
        let all: Vec<lanes::Lane> = if let Some(m) = made { m.2 } else { x
            .lanes
            .iter()
            .map(|l| lanes::Lane {
                title: l.title.clone(),
                icon: l.icon.clone(),
                color: l.color.and_then(|c| color(&t, &c)),
                spans: l.spans.iter().map(|s| self.span(s)).collect(),
                side: l.side.iter().map(|s| self.span(s)).collect(),
                curve: l.curve.clone(),
                high: if l.high > 0.0 { l.high } else if l.curve.is_empty() { high } else { high * 1.4 },
                start: l.start,
                back: l.back.iter().map(|b| (b.0, b.1, self.ink(&b.2, Color32::TRANSPARENT))).collect(),
                lit: l.lit,
                fixed: l.fixed,
            })
            .collect() };
        let said: Option<LanesSaid> = self.k.set.get(&id).and_then(|v| serde_json::from_value(v.0.clone()).ok());
        let mut view = match said {
            Some(LanesSaid::View(a, b)) => (a, b),
            _ => (x.view[0], x.view[1]),
        };
        let was = view;
        let head = if x.plays { self.head(ui, id, &mut view, x.all) } else { x.head };
        // What is said at this moment stands out, unless the app has chosen something.
        let chosen = x.chosen.or_else(|| head.filter(|_| x.plays).and_then(|at| all.first()?.spans.iter().find(|s| s.from <= at && at < s.to).map(|s| s.id)));
        let key = id.to_string();
        let tops: Option<Vec<lanes::Top>> = x.tops.as_ref().map(|l| l.iter().map(|s| lanes::Top { id: s.id, from: s.from, to: s.to, text: s.text.clone(), icon: s.icon.clone(), color: self.ink(&s.color, t.c.accent), about: s.about.clone(), faint: s.faint, fixed: s.fixed }).collect());
        let mut b = Lanes::new(&key, &all, &mut view, (x.all[0], x.all[1])).chosen(chosen).range(x.range).down(x.down).name_tip(&x.name_tip);
        if let Some(l) = &tops {
            b = b.tops(l);
        }
        macro_rules! if_so {
            ($($f:ident)*) => { $(if x.$f { b = b.$f(); })* };
        }
        if_so!(near share within hours played no_names);
        if let Some(at) = x.now {
            b = b.now(at);
        }
        if let Some(at) = head {
            b = b.head(at);
        }
        if let Some(w) = x.left {
            b = b.left(w);
        }
        if let Some(s) = x.edit {
            b = b.edit(s);
        }
        if x.long > 0.0 {
            b = b.long(x.long);
        }
        if x.least > 0.0 {
            b = b.least(x.least);
        }
        let o = b.show(ui);
        if view != was {
            self.set(id, json!(LanesSaid::View(view.0, view.1)));
        }
        let over = over(o.over);
        let before = self.k.lanes.insert(id, over).unwrap_or_default();
        if before != over {
            self.did.push((id, Did::set(json!(LanesSaid::Over(over)))));
        }
        if let Some(d) = o.did {
            self.did.push((id, Did::set(json!(LanesSaid::Did(did(d), held(ui.ctx()))))));
        }
        self.k.spots.insert(id, o.spots);
        self.k.made.insert(id, (self.n, t.dark, all));
        // What is carried here goes to the moment under the mouse, which is marked as long as it is carried.
        let kinds: Vec<&str> = n.takes.iter().map(String::as_str).collect();
        if !kinds.is_empty()
            && self.cx.over(&o.response, &kinds).is_some()
            && let Some((lane, at)) = ui.ctx().input(|i| i.pointer.latest_pos()).and_then(|p| o.geo.at(p))
        {
            let step = x.edit.filter(|s| *s > 0.0).unwrap_or(1.0);
            let at = (at / step).floor() * step;
            ui.painter().rect_stroke(o.geo.span(lane, at, at + x.carried).shrink(1.0), t.round_small(), egui::Stroke::new(1.5, t.c.accent), egui::StrokeKind::Inside);
            if let Some(load) = self.cx.dropped(&o.response, &kinds) {
                self.did.push((id, Did::set(json!(LanesSaid::Dropped { lane, at, load }))));
            }
        }
        o.response
    }

    fn graph(&mut self, ui: &mut Ui, id: u64, x: &node::Graph) -> Response {
        let all: Vec<Series> = x.series.iter().map(|s| Series { name: s.name.clone(), color: self.ink(&s.color, self.t.c.accent), points: s.points.clone(), dots: s.dots }).collect();
        let form = match x.form.as_str() {
            "steps" => Form::Steps,
            "area" => Form::Area,
            "stack" => Form::Stack,
            "bars" => Form::Bars,
            "pile" => Form::Pile,
            _ => Form::Line,
        };
        let key = id.to_string();
        let mut g = Graph::new(&key, &all).form(form).names(&x.names).unit(&x.unit).titles(&x.titles[0], &x.titles[1]).log(x.log).flip(x.flip).smooth(x.smooth).values(x.values).shares(x.shares).chosen(&x.chosen);
        macro_rules! if_so {
            ($($f:ident)*) => { $(if x.$f { g = g.$f(); })* };
        }
        if_so!(time no_legend floating picks);
        if x.high > 0.0 {
            g = g.high(x.high);
        }
        for (v, text) in &x.goals {
            g = g.goal(*v, text);
        }
        let o = g.show(ui);
        if let Some((a, b)) = o.clicked {
            self.did.push((id, Did::set(json!(GraphSaid::Point(a, b)))));
        }
        if let Some((a, b)) = o.range {
            self.did.push((id, Did::set(json!(GraphSaid::Range(a, b)))));
        }
        o.response
    }

    fn cells(&mut self, ui: &mut Ui, id: u64, x: &node::Cells) {
        let key = egui::Id::unique(("cells", id));
        if let Some((n, row, cell)) = x.go
            && self.k.went.insert(id, n) != Some(n)
        {
            rows::Rows::go_to(ui, key, row, cell);
        }
        let asks = RefCell::new(None);
        // What fits comes from the app: what it has said last stands there until it has answered.
        let fits = |c: usize, text: &str| {
            let has = x.fits.as_ref().filter(|f| f.0 == c);
            if has.is_none_or(|f| f.1 != text) {
                *asks.borrow_mut() = Some(RowDid::Types(c, text.to_string()));
            }
            has.map(|f| f.2.clone()).unwrap_or_default()
        };
        let o = rows::Rows { id: key, cells: &x.heads, total: x.total.clone(), fits: &fits }.show(ui, &x.rows);
        let asks = asks.into_inner();
        for d in o.into_iter().chain(asks) {
            self.did.push((id, Did::set(json!(d))));
        }
        let button = ui.input(|i| {
            let p = &i.pointer;
            if p.button_double_clicked(egui::PointerButton::Primary) { "twice" } else if p.primary_clicked() && i.modifiers.command { "ctrl" } else if p.secondary_clicked() { "right" } else if p.button_clicked(egui::PointerButton::Middle) { "middle" } else if p.primary_clicked() { "left" } else { "" }
        });
        let under = rows::under(ui, key);
        if !button.is_empty() && let Some(n) = under {
            self.did.push((id, Did::set(json!(RowDid::Row(n, button.into())))));
        }
        let was = match under { Some(n) => self.k.row.insert(id, n), None => self.k.row.remove(&id) };
        if was != under {
            self.did.push((id, Did::set(json!(RowDid::Over(under)))));
        }
    }
}
