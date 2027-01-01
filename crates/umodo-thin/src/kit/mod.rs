//! What is seen of things that have a time, a goal, an order or a line of text that says them.

mod goals;
mod period;
mod quick;
mod rows;
mod stack;

use crate::draw::{Draw, color};
use egui::{Color32, Response, Ui};
use metalcore::graph::{self, Form};
use metalcore::lanes::{self, LaneDid as Did0, LaneOver as Over0};
use metalcore::widgets::{Graph, Lanes, Series};
use serde_json::json;
use std::cell::RefCell;
use umodo_formats::time::Now;
use umodo_sdk::kit::{Period, Scale};
use umodo_sdk::node::{self, Did, LaneDid, LaneOver, Node, What};
use umodo_sdk::parts::kit::{GraphSaid, LanesSaid, RowDid};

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
            What::Lanes(x) => return Some(self.lanes(ui, n.id, x)),
            What::Graph(x) => return Some(self.graph(ui, n.id, x)),
            What::Heat(x) => {
                let say = |c: usize, r: usize, _: f64| x.says.get(c).and_then(|l| l.get(r)).cloned().unwrap_or_default();
                let value = |c: usize, r: usize| x.values.get(c).and_then(|l| l.get(r)).copied().flatten();
                let c = self.ink(&x.color, self.t.c.accent);
                if let Some(hit) = graph::heat(ui, &n.id.to_string(), &x.columns, &x.rows, &value, c, x.cell, &say) {
                    self.did.push((n.id, Did::Set { to: json!(hit) }));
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
                self.did.extend(did.into_iter().map(|d| (n.id, Did::Set { to: json!(d) })));
            }
            What::Period(x) => {
                let Some(mut p) = Period::read(&self.now(n.id, &x.now)) else { return None };
                let scales: Vec<Scale> = x.scales.iter().filter_map(|s| Scale::read(s)).collect();
                let now = self.cx.hello.now.as_deref().map_or_else(Now::here, Now::fixed);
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
                    Some(quick::Added::Again(i)) => self.did.push((n.id, Did::Set { to: json!(i) })),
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
                    self.did.push((n.id, Did::Set { to: json!(i) }));
                }
            }
            _ => (),
        }
        None
    }

    fn lanes(&mut self, ui: &mut Ui, id: u64, x: &node::Lanes) -> Response {
        let t = self.t.clone();
        let all: Vec<lanes::Lane> = x
            .lanes
            .iter()
            .map(|l| lanes::Lane {
                title: l.title.clone(),
                icon: l.icon.clone(),
                color: l.color.and_then(|c| color(&t, &c)),
                spans: l.spans.iter().map(|s| lanes::Span { id: s.id, from: s.from, to: s.to, text: s.text.clone(), icon: s.icon.clone(), color: self.ink(&s.color, t.c.accent), about: s.about.clone(), faint: s.faint, more: s.more.clone(), fixed: s.fixed }).collect(),
                curve: l.curve.clone(),
                high: l.high,
                start: l.start,
                back: l.back.iter().map(|b| (b.0, b.1, self.ink(&b.2, Color32::TRANSPARENT))).collect(),
                lit: l.lit,
                fixed: l.fixed,
            })
            .collect();
        let said: Option<LanesSaid> = self.k.set.get(&id).and_then(|v| serde_json::from_value(v.0.clone()).ok());
        let mut view = match said {
            Some(LanesSaid::View(a, b)) => (a, b),
            _ => (x.view[0], x.view[1]),
        };
        let was = view;
        let key = id.to_string();
        let mut b = Lanes::new(&key, &all, &mut view, (x.all[0], x.all[1])).chosen(x.chosen).range(x.range).down(x.down);
        macro_rules! if_so {
            ($($f:ident)*) => { $(if x.$f { b = b.$f(); })* };
        }
        if_so!(near share within hours played no_names);
        if let Some(at) = x.now {
            b = b.now(at);
        }
        if let Some(at) = x.head {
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
            self.did.push((id, Did::Set { to: json!(LanesSaid::Over(over)) }));
        }
        if let Some(d) = o.did {
            self.did.push((id, Did::Set { to: json!(LanesSaid::Did(did(d))) }));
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
            self.did.push((id, Did::Set { to: json!(GraphSaid::Point(a, b)) }));
        }
        if let Some((a, b)) = o.range {
            self.did.push((id, Did::Set { to: json!(GraphSaid::Range(a, b)) }));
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
            self.did.push((id, Did::Set { to: json!(d) }));
        }
        let button = ui.input(|i| {
            let p = &i.pointer;
            if p.button_double_clicked(egui::PointerButton::Primary) { "twice" } else if p.secondary_clicked() { "right" } else if p.button_clicked(egui::PointerButton::Middle) { "middle" } else if p.primary_clicked() { "left" } else { "" }
        });
        if !button.is_empty() && let Some(n) = rows::under(ui, key) {
            self.did.push((id, Did::Set { to: json!(RowDid::Row(n, button.into())) }));
        }
    }
}
