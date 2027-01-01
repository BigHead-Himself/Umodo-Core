//! Draws what an app has described, with default metal, and notes down what somebody does with it.

use egui::{Align2, Color32, Context, CursorIcon, FontId, Id, Label, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, vec2};
use metalcore::widgets::{self, Metal, Tips, draw, flow, pop, show, toggle};
use metalcore::{Theme, icons, th};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use umodo_host::{Carry, View};
use umodo_sdk::color::{Color, Font, Style};
use umodo_sdk::node::{self, Did, Group, LaneOver, Node, Shape, What, asks};
use umodo_sdk::{Cx, Held};

/// What the core remembers of one part, from one picture to the next.
#[derive(Default)]
pub(crate) struct Kept {
    /// What somebody has set that the app may not know of yet, with the number of the message that says so.
    pub set: HashMap<u64, (Value, u64)>,
    pub open: HashSet<u64>,
    /// Menus that are open, but haven't been drawn with something in them.
    fresh: HashSet<u64>,
    pub focus: Option<u64>,
    over: Option<u64>,
    /// The last two sizes that were told of a place.
    rooms: HashMap<u64, [[f32; 2]; 2]>,
    /// What the mouse is over in lanes.
    pub lanes: HashMap<u64, LaneOver>,
    /// The last time that the caret was sent to a cell.
    pub went: HashMap<u64, u64>,
}

pub(crate) struct Draw<'a> {
    pub t: Arc<Theme>,
    pub k: &'a mut Kept,
    pub cx: &'a mut Cx,
    pub did: Vec<(u64, Did)>,
    pub v: &'a View<'a>,
    /// What the app took for the width of the group that is drawn now, and how wide it is.
    pub room: Option<(f32, f32)>,
    /// The areas with results, and whether something of them was drawn.
    pub finds: &'a mut umodo_explore::Explores,
    pub found: bool,
}

pub(crate) fn color(t: &Theme, c: &Color) -> Option<Color32> {
    let [r, g, b, a] = c.resolve(|n| t.c.get(n).map(|c| c.to_srgba_unmultiplied()), |h| t.hue(h).to_srgba_unmultiplied())?.map(|x| x.round() as u8);
    Some(Color32::from_rgba_unmultiplied(r, g, b, a))
}

fn or(t: &Theme, c: &Color, usual: Color32) -> Color32 {
    color(t, c).unwrap_or(usual)
}

pub(crate) fn font(t: &Theme, f: &Font) -> FontId {
    let mut id = match f.style {
        Style::Text | Style::Other => t.font(),
        Style::Small => t.small(),
        Style::StrongSmall => t.strong_small(),
        Style::Strong => t.strong(),
        Style::Title => t.title(),
        Style::Mono => t.mono(),
    };
    if let Some(s) = f.size {
        id.size = s;
    }
    id
}

fn held(ctx: &Context) -> Held {
    let m = ctx.input(|i| i.modifiers);
    Held { ctrl: m.command, shift: m.shift, alt: m.alt }
}

fn cursor(name: &str) -> CursorIcon {
    match name {
        "pointer" => CursorIcon::PointingHand,
        "grab" => CursorIcon::Grab,
        "grabbing" => CursorIcon::Grabbing,
        "ew-resize" => CursorIcon::ResizeHorizontal,
        "ns-resize" => CursorIcon::ResizeVertical,
        "crosshair" => CursorIcon::Crosshair,
        "move" => CursorIcon::Move,
        "text" => CursorIcon::Text,
        "not-allowed" => CursorIcon::NotAllowed,
        "none" => CursorIcon::None,
        _ => CursorIcon::Default,
    }
}

fn corner(s: &str) -> Align2 {
    match s {
        "left top" | "" => Align2::LEFT_TOP,
        "top" => Align2::CENTER_TOP,
        "right top" => Align2::RIGHT_TOP,
        "left" => Align2::LEFT_CENTER,
        "right" => Align2::RIGHT_CENTER,
        "left bottom" => Align2::LEFT_BOTTOM,
        "bottom" => Align2::CENTER_BOTTOM,
        "right bottom" => Align2::RIGHT_BOTTOM,
        _ => Align2::CENTER_CENTER,
    }
}

fn day(s: &str) -> Option<jiff::civil::Date> {
    s.parse().ok()
}

fn choices(all: &[node::Choice]) -> Vec<widgets::Choice<'_>> {
    all.iter().map(|c| widgets::Choice { icon: (&*c.icon).into(), text: (&*c.text).into(), tip: (&*c.tip).into(), line: c.line, stays: c.stays }).collect()
}

impl Draw<'_> {
    /// What a control is at now: as somebody has left it, as long as the app hasn't answered to that.
    pub fn now<T: DeserializeOwned + Clone>(&self, id: u64, said: &T) -> T {
        self.k.set.get(&id).and_then(|v| T::deserialize(&v.0).ok()).unwrap_or_else(|| said.clone())
    }
    pub fn set(&mut self, id: u64, to: Value) {
        self.k.set.insert(id, (to.clone(), u64::MAX));
        self.did.push((id, Did::Set { to }));
    }
    /// The room that the app took for the width here is the one that there is.
    fn wide(&self, w: f32) -> f32 {
        self.room.filter(|r| (r.0 - w).abs() < 0.01).map_or(w, |r| r.1)
    }

    pub fn inside(&mut self, ui: &mut Ui, all: &[Node]) {
        let was = self.room;
        for n in all {
            self.node(ui, n);
        }
        self.room = was;
    }

    /// Its controls go on being the same ones, whatever comes before them.
    fn own<R>(&mut self, ui: &mut Ui, n: &Node, f: impl FnOnce(&mut Self, &mut Ui) -> R) -> R {
        if ui.layout().main_wrap() { f(self, ui) } else { ui.push_id(n.id, |ui| f(self, ui)).inner }
    }

    fn node(&mut self, ui: &mut Ui, n: &Node) {
        let r = match &n.what {
            What::Group(g) => {
                self.group(ui, n, g);
                None
            }
            What::Room(r) => {
                self.measure(ui, n.id, r);
                None
            }
            What::Gap(g) => {
                ui.add_space(g.size);
                None
            }
            What::Scroll(s) => {
                let id = n.id;
                if let Some(to) = s.to {
                    flow::bring(ui, id, to);
                }
                match (s.both, s.across) {
                    (true, _) => drop(egui::ScrollArea::both().id_salt(id).auto_shrink([false, false]).show(ui, |ui| self.inside(ui, &n.inside))),
                    (_, true) => flow::scroll_x(ui, id, |ui| self.inside(ui, &n.inside)),
                    _ => flow::scroll_y(ui, id, |ui| self.inside(ui, &n.inside)),
                }
                None
            }
            What::Nest(x) => Some(self.nest(ui, n, x)),
            What::Seg(s) => {
                let mut b = widgets::seg().badge(&s.icon, &s.title);
                (b, _) = (if s.raised { b.raised() } else { b }, ());
                (b, _) = (if s.sunken { b.sunken() } else { b }, ());
                (b, _) = (if s.hole { b.hole() } else { b }, ());
                (b, _) = (if s.moat { b.moat() } else { b }, ());
                (b, _) = (if s.beside { b.beside() } else { b }, ());
                (b, _) = (if let Some(h) = s.tint { b.tint(h) } else { b }, ());
                (b, _) = (if let Some(p) = s.pad { b.pad(p) } else { b }, ());
                b.show(ui, |ui| self.inside(ui, &n.inside));
                None
            }
            What::Region(x) => Some(widgets::nest::region(ui, n.id, x.on, |ui| self.things(ui, &n.inside)).1),
            What::Pop(p) => {
                self.pop(ui, n, p);
                None
            }
            What::Ask(a) => {
                if let Some(yes) = pop::confirm(ui.ctx(), &format!("ask-{}", n.id), &a.title, &a.text, &a.action) {
                    self.did.push((n.id, Did::Ended { how: if yes { "done" } else { "left" }.into() }));
                }
                None
            }
            // One inside of another menu. Those of other things are drawn with them.
            What::Menu(m) if m.how == "sub" => {
                let o = pop::submenu(ui, &m.icon, &m.text, |ui| self.menu(ui, n)).is_some();
                self.opened(ui.ctx(), n, o);
                None
            }
            What::Menu(_) | What::Nothing => None,
            w => self.own(ui, n, |d, ui| d.control(ui, n, w)),
        };
        if let Some(r) = r {
            self.hear(ui, n, r);
        }
    }

    /// Everything that isn't a menu of the thing that it is inside of.
    fn things(&mut self, ui: &mut Ui, all: &[Node]) {
        let was = self.room;
        for n in all.iter().filter(|n| !matches!(&n.what, What::Menu(m) if m.how != "sub")) {
            self.node(ui, n);
        }
        self.room = was;
    }

    fn group(&mut self, ui: &mut Ui, n: &Node, g: &Group) {
        let pair = |d: &mut Self, ui: &mut Ui| {
            let (l, r) = (n.inside.first(), n.inside.get(1));
            // Both are drawn by this one, one after the other.
            let d = std::cell::RefCell::new(d);
            widgets::ends(ui, |ui| l.map(|l| d.borrow_mut().inside(ui, &l.inside)), |ui| r.map(|r| d.borrow_mut().inside(ui, &r.inside)));
        };
        let all = |d: &mut Self, ui: &mut Ui| {
            if let Some([x, y]) = g.gap {
                ui.spacing_mut().item_spacing = vec2(x, y);
            }
            if g.wide > 0.0 {
                ui.set_width(d.wide(g.wide));
            }
            if g.high > 0.0 {
                ui.set_height(g.high);
            }
            if g.fade > 0.0 {
                ui.multiply_opacity(1.0 - g.fade);
            }
            d.inside(ui, &n.inside);
        };
        let v = self.v;
        let mut put = |ui: &mut Ui| match g.how.as_str() {
            "row" => drop(ui.horizontal(|ui| all(self, ui))),
            "wrap" => drop(ui.horizontal_wrapped(|ui| all(self, ui))),
            "col" => drop(ui.vertical(|ui| all(self, ui))),
            "center" => drop(ui.vertical_centered(|ui| all(self, ui))),
            "line" => drop(widgets::row(ui, |ui| all(self, ui))),
            "first" => v.first_row(ui, |ui| all(self, ui)),
            "ends" => pair(self, ui),
            _ if g.indent > 0.0 => drop(ui.indent(n.id, |ui| all(self, ui))),
            _ if ui.layout().main_wrap() && !g.off && g.gap.is_none() && g.wide == 0.0 && g.high == 0.0 && g.fade == 0.0 => self.inside(ui, &n.inside),
            _ => drop(ui.scope(|ui| all(self, ui))),
        };
        if g.off { drop(ui.add_enabled_ui(false, put)) } else { put(ui) }
    }

    fn measure(&mut self, ui: &Ui, id: u64, r: &node::Room) {
        let now = <[f32; 2]>::from(ui.available_size()).map(node::finite);
        self.room = Some((r.wide, now[0]));
        let far = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs() > 0.5 || (a[1] - b[1]).abs() > 0.5;
        if far(now, [r.wide, r.high]) {
            // What depends on itself goes back and forth. Then it stays as it is.
            let old = self.k.rooms.entry(id).or_default();
            if far(now, old[0]) && far(now, old[1]) {
                *old = [now, old[0]];
                self.did.push((id, Did::Room { wide: now[0], high: now[1] }));
            }
        }
    }

    fn nest(&mut self, ui: &mut Ui, n: &Node, x: &node::Nest) -> Response {
        let body = n.inside.get(1).filter(|b| matches!(b.what, What::Group(_)));
        let mut b = widgets::nest(&x.icon, &x.title).id(n.id).info(&x.info).says(&x.says).tip(&x.about).dim(x.dim);
        if x.fixed {
            b = b.fixed();
        } else if x.closed {
            b = b.closed();
        }
        if x.mini {
            b = b.mini();
        }
        if x.drag {
            b = b.drag();
        }
        if let Some(h) = x.tint {
            b = b.tint(h);
        }
        // Whether it is open is up to whoever has changed that last.
        let waits = self.k.set.contains_key(&n.id);
        if !x.fixed && !waits {
            widgets::nest::set_open(ui, n.id, body.is_some());
        }
        let d = std::cell::RefCell::new(&mut *self);
        let out = b.show_with(
            ui,
            |ui| {
                if let Some(r) = n.inside.first() {
                    d.borrow_mut().inside(ui, &r.inside);
                }
            },
            |ui| {
                if let Some(b) = body {
                    d.borrow_mut().inside(ui, &b.inside);
                }
            },
        );
        if !x.fixed && !waits && out.open != body.is_some() {
            self.k.set.insert(n.id, (Value::Null, u64::MAX));
            self.did.push((n.id, Did::Opened { on: out.open }));
        }
        out.head
    }

    fn pop(&mut self, ui: &mut Ui, n: &Node, p: &node::Pop) {
        let mut b = if p.quick { widgets::Pop::quick(n.id) } else { widgets::Pop::long(n.id, &p.icon, &p.title) };
        b = b.wide(p.wide).confirm(p.confirm.as_deref());
        if let Some([x, y]) = p.at {
            b = b.at(ui.max_rect().min + vec2(x, y));
        }
        if p.top {
            b = b.top();
        }
        if p.danger {
            b = b.danger();
        }
        if let Some(c) = p.can {
            b = b.can(c);
        }
        let was = self.room.take();
        let o = b.show(ui.ctx(), |ui| self.inside(ui, &n.inside));
        self.room = was;
        if let Some(e) = o.ended {
            self.did.push((n.id, Did::Ended { how: if e == pop::Ended::Done { "done" } else { "left" }.into() }));
        }
    }

    /// What is in a menu, once the app has said it.
    fn menu(&mut self, ui: &mut Ui, n: &Node) {
        let was = self.room.take();
        self.inside(ui, &n.inside);
        self.room = was;
        // It was placed by the size that it had without anything in it.
        if !n.inside.is_empty() && self.k.fresh.remove(&n.id) {
            ui.ctx().request_discard("a menu that has something in it now");
        }
    }

    fn opened(&mut self, ctx: &Context, n: &Node, on: bool) {
        if on != self.k.open.contains(&n.id) {
            if on {
                self.k.open.insert(n.id);
                self.k.fresh.insert(n.id);
            } else {
                self.k.open.remove(&n.id);
            }
            self.did.push((n.id, Did::Opened { on }));
            ctx.request_repaint();
        }
    }

    /// Notes down what somebody does with it, and draws its menus.
    fn hear(&mut self, ui: &Ui, n: &Node, r: Response) {
        self.heard(n.id, n.asks, &r, r.rect.min);
        let mut r = r;
        if !n.cursor.is_empty() {
            r = r.on_hover_cursor(cursor(&n.cursor));
        }
        if let Some(l) = &n.load {
            self.cx.drag(&r, || l.clone());
        }
        if !n.takes.is_empty() {
            let kinds: Vec<&str> = n.takes.iter().map(String::as_str).collect();
            if self.cx.over(&r, &kinds).is_some() {
                pop::outline(ui, r.rect, self.t.c.accent);
            }
            if let Some(load) = self.cx.dropped(&r, &kinds) {
                let at = r.ctx.input(|i| i.pointer.latest_pos()).unwrap_or(r.rect.min) - r.rect.min;
                self.did.push((n.id, Did::Dropped { load, at: at.into() }));
            }
        }
        for m in &n.inside {
            let What::Menu(k) = &m.what else { continue };
            let o = match k.how.as_str() {
                "sub" => continue,
                "panel" => pop::panel(&r, |ui| self.menu(ui, m)),
                "context" => pop::context_menu(&r, |ui| self.menu(ui, m)),
                _ => pop::menu(&r, |ui| self.menu(ui, m)),
            };
            self.opened(&r.ctx, m, o.is_some());
        }
        if !n.tip.is_empty() {
            r.tip(&n.tip);
        }
    }

    fn heard(&mut self, id: u64, asked: u8, r: &Response, from: Pos2) {
        let place = || <[f32; 2]>::from(r.interact_pointer_pos().or(r.ctx.input(|i| i.pointer.latest_pos())).unwrap_or(from) - from);
        for (button, yes) in [("left", r.clicked()), ("right", r.secondary_clicked()), ("middle", r.middle_clicked())] {
            if yes {
                self.did.push((id, Did::Clicked { button: button.into(), twice: r.double_clicked(), held: held(&r.ctx), at: place() }));
            }
        }
        if r.sense.senses_drag() {
            let by = r.drag_delta();
            let phase = if r.drag_started() { "start" } else if r.drag_stopped() { "end" } else if r.dragged() && by != Vec2::ZERO { "move" } else { "" };
            if !phase.is_empty() {
                self.did.push((id, Did::Pulled { phase: phase.into(), at: place(), by: by.into(), held: held(&r.ctx) }));
            }
        }
        if asked & asks::HOVER != 0 {
            let (is, was) = (r.hovered(), self.k.over == Some(id));
            if is != was || is && asked & asks::MOVES != 0 && r.ctx.input(|i| i.pointer.delta()) != Vec2::ZERO {
                self.k.over = is.then_some(id);
                let at = is.then(|| r.hover_pos().unwrap_or(from) - from).map(Into::into);
                self.did.push((id, Did::Over { at }));
            }
        }
        if asked & asks::FOCUS != 0 {
            let is = r.has_focus();
            if is != (self.k.focus == Some(id)) {
                self.k.focus = is.then_some(id);
                self.did.push((id, Did::Focus { on: is }));
            }
        }
    }

    fn control(&mut self, ui: &mut Ui, n: &Node, w: &What) -> Option<Response> {
        let t = self.t.clone();
        let id = n.id;
        Some(match w {
            What::Divider(_) => ui.div(),
            What::Text(x) => match x.how.as_str() {
                "entry" => show::entry(ui, &x.icon, &x.text, font(&t, &x.font), or(&t, &x.color, t.c.text)),
                "md" => ui.md(&x.text),
                _ => ui.add(Label::new(RichText::new(&x.text).font(font(&t, &x.font)).color(or(&t, &x.color, t.c.text)))),
            },
            What::Nothing_(x) => {
                show::nothing(ui, &x.icon, &x.title, &x.text);
                return None;
            }
            What::Chip(x) => show::chip(ui, &x.icon, &x.text, x.hue),
            What::Keys(x) => widgets::key_caps(ui, &x.keys),
            What::Progress(x) => show::progress(ui, x.part, self.wide(x.wide), &x.text, x.mark),
            What::Ring(x) => show::ring(ui, x.part, x.size, &x.icon),
            What::Waits(x) => show::waits(ui, x.size),
            What::Spark(x) => {
                let size = vec2(self.wide(x.size[0]), x.size[1]);
                let c = or(&t, &x.color, t.c.accent);
                if x.bars { show::bars(ui, &x.values, size, c) } else { show::spark(ui, &x.values, size, c) }
            }
            What::Pie(x) => show::pie(ui, &x.values.iter().map(|v| (v.0, or(&t, &v.1, t.c.accent))).collect::<Vec<_>>(), x.size),
            What::Btn(x) => self.button(ui, x),
            What::Row(x) => match x.how.as_str() {
                "line" => {
                    pop::menu_line(ui);
                    return None;
                }
                "title" => {
                    pop::menu_title(ui, &x.text);
                    return None;
                }
                "check" => pop::menu_check(ui, x.on, &x.text, &x.hot),
                "danger" => pop::menu_danger(ui, &x.icon, &x.text, &x.hot),
                _ => pop::menu_item(ui, &x.icon, &x.text, &x.hot),
            },
            What::Field(x) => self.field(ui, n, x),
            What::Tags(x) => {
                let mut all = self.now(id, &x.all);
                if (widgets::Tags { faint: &x.faint, known: &x.known, hue: x.hue }).show(ui, &mut all) {
                    self.set(id, json!(all));
                }
                return None;
            }
            What::Drop(x) => {
                let mut now = self.now(id, &x.now);
                let mut b = widgets::Drop::new(choices(&x.all)).faint(&x.faint).tip(&x.tip).icon(&x.icon);
                if x.wide > 0.0 {
                    b = b.wide(self.wide(x.wide));
                }
                if x.bare {
                    b = b.bare();
                }
                let r = b.show(ui, &mut now);
                if r.changed() {
                    self.set(id, json!(now));
                }
                r
            }
            What::Num(x) => {
                let (mut v, whole) = (self.now(id, &x.value), x.whole);
                let mut b = widgets::Num::with(|to| {
                    if let Some(to) = to {
                        v = if whole { to.round() } else { to };
                    }
                    v
                });
                if x.step > 0.0 {
                    b = b.step(x.step);
                }
                if x.min.is_some() || x.max.is_some() {
                    b = b.range(x.min.unwrap_or(f64::MIN), x.max.unwrap_or(f64::MAX));
                }
                b = b.unit(&x.unit).tip(&x.tip).name(&x.name).mixed(x.mixed).typing(x.typing);
                if x.wide > 0.0 {
                    b = b.wide(self.wide(x.wide));
                }
                if x.arrows {
                    b = b.arrows();
                }
                if x.endless {
                    b = b.endless();
                }
                if x.bare {
                    b = b.bare();
                }
                let r = ui.add(b);
                if r.changed() {
                    self.set(id, json!(v));
                }
                r
            }
            What::Slide(x) => {
                let round = |v: f64| if x.whole { v.round() } else { v };
                let (mut a, mut b) = if x.high.is_some() { self.now(id, &(x.value, x.high.unwrap())) } else { (self.now(id, &x.value), 0.0) };
                let mut s = if x.high.is_some() { widgets::Slide::range(&mut a, &mut b, x.from, x.to) } else { widgets::Slide::new(&mut a, x.from, x.to) };
                if x.step > 0.0 {
                    s = s.step(x.step);
                }
                if x.log {
                    s = s.log();
                }
                if x.upright {
                    s = s.upright();
                }
                if x.long > 0.0 {
                    s = s.long(self.wide(x.long));
                }
                if !x.colors.is_empty() {
                    s = s.colors(x.colors.iter().map(|c| or(&t, c, t.c.accent)).collect());
                }
                let r = ui.add(s.marks(x.marks.iter().copied()).tip(&x.tip).name(&x.name));
                if r.changed() {
                    self.set(id, if x.high.is_some() { json!([round(a), round(b)]) } else { json!(round(a)) });
                }
                r
            }
            What::Dial(x) => {
                let mut v = self.now(id, &x.value);
                let r = widgets::number::dial(ui, &mut v, x.from, x.to, x.step, x.size, &x.tip);
                if r.changed() {
                    self.set(id, json!(if x.whole { v.round() } else { v }));
                }
                r
            }
            What::Setv(x) => {
                self.setter(ui, n, x);
                return None;
            }
            What::Toggle(x) => {
                let mut on = self.now(id, &x.on);
                let r = match x.how.as_str() {
                    "switch" => toggle::switch(ui, on.get_or_insert(false), &x.text),
                    "radio" => return Some(toggle::radio(ui, x.on == Some(true), &x.text)),
                    _ => toggle::check_all(ui, &mut on, &x.text),
                };
                if r.changed() {
                    self.set(id, json!(on));
                }
                r
            }
            What::One(x) => {
                let now = self.now(id, &x.now);
                let (mut v, mut changed, mut out) = (now.unwrap_or(usize::MAX), false, None);
                match x.how.as_str() {
                    "radios" => changed = toggle::radios(ui, &mut v, &x.all.iter().enumerate().map(|(i, c)| (i, &*c.text)).collect::<Vec<_>>()),
                    "tabs" => {
                        let all: Vec<(&str, &str)> = x.all.iter().map(|c| (&*c.icon, &*c.text)).collect();
                        let b = widgets::Tabs::new(&all);
                        changed = if x.counts.is_empty() { b } else { b.counts(&x.counts) }.show(ui, &mut v);
                    }
                    "cycle" => {
                        let r = toggle::cycle(ui, &mut v, &x.all.iter().map(|c| (&*c.icon, &*c.text, &*c.tip)).collect::<Vec<_>>());
                        changed = r.changed();
                        out = Some(r);
                    }
                    _ => {
                        let all: Vec<_> = x.all.iter().enumerate().map(|(i, c)| (i, &*c.icon, &*c.text, &*c.tip)).collect();
                        changed |= if x.wide > 0.0 { toggle::segments_wide(ui, &mut v, &all, self.wide(x.wide)) } else { toggle::segments(ui, &mut v, &all) };
                    }
                }
                if changed {
                    self.set(id, json!(v));
                }
                return out;
            }
            What::Rate(x) => {
                let mut v = self.now(id, &x.stars) as u32;
                let r = toggle::rate(ui, &mut v, x.of as u32);
                if r.changed() {
                    self.set(id, json!(v));
                }
                r
            }
            What::Time(x) => {
                let mut ms = self.now(id, &x.ms);
                let mut b = widgets::TimeBox::new(&mut ms).tip(&x.tip);
                if x.duration {
                    b = b.duration();
                }
                if x.seconds {
                    b = b.seconds();
                }
                if x.millis {
                    b = b.millis();
                }
                let r = b.show(ui);
                if r.changed() {
                    self.set(id, json!(ms));
                }
                r
            }
            What::Day(x) => {
                let mut d = day(&self.now(id, &x.day));
                let today = day(&x.today).unwrap_or_default();
                let marked = |d: jiff::civil::Date| x.marked.contains(&d.to_string());
                let mut b = widgets::Day::new(&mut d, today).faint(&x.faint).tip(&x.tip).marked(&marked);
                if !x.text.is_empty() {
                    b = b.text(x.text.clone());
                }
                if x.wide > 0.0 {
                    b = b.wide(self.wide(x.wide));
                }
                let r = b.show(ui);
                if r.changed() {
                    self.set(id, json!(d.map_or(String::new(), |d| d.to_string())));
                }
                r
            }
            What::Month(x) => {
                let [mut month, chosen] = self.now(id, &[x.month.clone(), x.day.clone()]).map(|s| day(&s));
                let today = day(&x.today).unwrap_or_default();
                let (before, m) = (month, month.get_or_insert(today));
                let new = widgets::time::calendar(ui, m, chosen, today, &|d| x.marked.contains(&d.to_string()));
                if new.is_some() || before != Some(*m) {
                    let to = json!([m.to_string(), new.or(chosen).map_or(String::new(), |d| d.to_string())]);
                    self.set(id, to);
                }
                return None;
            }
            What::Hue(x) => {
                let mut c = or(&t, &self.now(id, &x.color), t.c.accent);
                let r = widgets::color_button(ui, &mut c, x.full, &x.tip);
                if r.changed() {
                    self.set(id, json!(metalcore::theme::write(c)));
                }
                r
            }
            What::Icon(x) => {
                if let Some(i) = widgets::pick::icon_button(ui, id, &self.now(id, &x.now), &x.title, &x.first) {
                    self.set(id, json!(i));
                }
                return None;
            }
            What::Hotkey(x) => {
                let mut keys = self.now(id, &x.keys);
                if widgets::hotkey_button(ui, &mut keys, &x.faint) {
                    self.set(id, json!(keys));
                }
                return None;
            }
            What::Canvas(x) => self.canvas(ui, n, x),
            _ => return self.service(ui, n),
        })
    }

    fn button(&self, ui: &mut Ui, x: &node::Btn) -> Response {
        let mut b = widgets::Btn::new(&*x.text).icon(&*x.icon).tip(&*x.tip).hot(&*x.hot).badge(&*x.badge).letters(&*x.letters).on(x.on).small_if(x.small);
        macro_rules! if_so {
            ($($f:ident)*) => { $(if x.$f { b = b.$f(); })* };
        }
        if_so!(flat main danger big left arrow fill drag);
        if x.wide > 0.0 {
            b = b.wide(self.wide(x.wide));
        }
        if x.high > 0.0 {
            b = b.high(x.high);
        }
        if x.most > 0.0 {
            b = b.most(self.wide(x.most));
        }
        if let Some(c) = x.tint.and_then(|c| color(&self.t, &c)) {
            b = b.tint(c);
        }
        if let Some(c) = x.ink.and_then(|c| color(&self.t, &c)) {
            b = b.ink(c);
        }
        ui.add(b)
    }

    fn field(&mut self, ui: &mut Ui, n: &Node, x: &node::Field) -> Response {
        let mut text = self.now(n.id, &x.text);
        let mut b = widgets::Field::new(&mut text).id(Id::unique(n.id)).faint(&x.faint).icon(&x.icon).tip(&x.tip).right(x.right).wrong(x.wrong);
        // The app says it as long as it waits for the field to have the keyboard, and it is only given once.
        b = b.focus(x.focus && self.k.focus != Some(n.id));
        if x.lines > 0 {
            b = b.lines(x.lines);
        }
        if x.high > 0.0 {
            b = b.high(x.high);
        }
        if x.wide > 0.0 {
            b = b.wide(self.wide(x.wide));
        }
        if let Some(f) = &x.font {
            b = b.font(font(&self.t, f));
        }
        if let Some(c) = x.ink.and_then(|c| color(&self.t, &c)) {
            b = b.ink(c);
        }
        macro_rules! if_so {
            ($($f:ident)*) => { $(if x.$f { b = b.$f(); })* };
        }
        if_so!(clear bare secret enter_ends tab_types);
        let o = b.show(ui);
        if o.response.changed() {
            self.set(n.id, json!(text));
        }
        if o.entered {
            self.did.push((n.id, Did::Entered));
        }
        o.response
    }

    fn setter(&mut self, ui: &mut Ui, n: &Node, x: &node::Setv) {
        let mut lock = x.lock.unwrap_or(false);
        let mut back = false;
        let mut f = || back = true;
        let mut b = widgets::Setv::new(&x.icon, &x.title).tip(&x.tip).mixed(x.mixed).copy(x.copy);
        if x.lock.is_some() {
            b = b.lock(&mut lock);
        }
        if let Some(r) = x.resets {
            b = b.resets(r);
        }
        if !x.back.is_empty() {
            b = b.back(&x.back);
        }
        if let Some(s) = x.share {
            b = b.share(s);
        }
        let reset: Option<&mut dyn FnMut()> = if x.resets == Some(true) { Some(&mut f) } else { None };
        let did = b.show(ui, reset, |ui, _| {
            self.inside(ui, &n.inside);
            false
        });
        for (yes, what) in [(did.copied, "copy"), (back, "reset"), (lock != x.lock.unwrap_or(false), "lock")] {
            if yes {
                self.did.push((n.id, Did::Set { to: json!(what) }));
            }
        }
    }

    fn canvas(&mut self, ui: &mut Ui, n: &Node, x: &node::Canvas) -> Response {
        let all = ui.available_size();
        let size = vec2(if x.size[0] <= 0.0 { all.x } else { self.wide(x.size[0]) }, if x.size[1] <= 0.0 { all.y } else { x.size[1] });
        let sense = match (x.clicks, x.drags) {
            (true, true) => Sense::click_and_drag(),
            (true, false) => Sense::click(),
            (false, true) => Sense::drag(),
            _ => Sense::hover(),
        };
        let (r, resp) = ui.allocate_exact_size(size, sense);
        if ui.is_rect_visible(r) {
            let p = ui.painter().clone();
            self.shapes(ui, &p, r.min, &x.shapes);
        } else {
            let _ = n;
        }
        resp
    }

    fn shapes(&mut self, ui: &Ui, p: &egui::Painter, o: Pos2, all: &[Shape]) {
        let t = self.t.clone();
        let none = Color32::TRANSPARENT;
        let rect = |a: &[f32; 4]| Rect::from_min_max(o + vec2(a[0], a[1]), o + vec2(a[2], a[3]));
        for s in all {
            match s {
                Shape::Rect { at, round, fill, line, thick } => {
                    let l = Stroke::new(*thick, or(&t, line, none));
                    p.rect(rect(at), egui::CornerRadius::same(round.clamp(0.0, 255.0) as u8), or(&t, fill, none), l, StrokeKind::Inside);
                }
                Shape::Line { points, color, thick, closed, fill } => {
                    let l = Stroke::new(*thick, or(&t, color, t.c.text));
                    let points: Vec<Pos2> = points.iter().map(|x| o + vec2(x[0], x[1])).collect();
                    match (points.as_slice(), closed) {
                        ([a, b], false) => p.line_segment([*a, *b], l),
                        (_, false) => p.add(egui::Shape::line(points, l)),
                        _ => p.add(egui::Shape::Path(egui::epaint::PathShape { points, closed: true, fill: or(&t, fill, none), stroke: l.into() })),
                    };
                }
                Shape::Circle { at, r, fill, line, thick } => {
                    p.circle(o + vec2(at[0], at[1]), *r, or(&t, fill, none), Stroke::new(*thick, or(&t, line, none)));
                }
                Shape::Text { at, text, to, font: f, color, room } => {
                    let c = or(&t, color, t.c.text);
                    let g = draw::line(ui, text, font(&t, f), c, if *room > 0.0 { *room } else { f32::INFINITY });
                    let r = corner(to).anchor_size(o + vec2(at[0], at[1]), g.size());
                    p.galley(r.min, g, c);
                }
                Shape::Icon { at, icon, size, color } => icons::paint(p, o + vec2(at[0], at[1]), icon, *size, or(&t, color, t.c.text)),
                Shape::Slice { at, inner, outer, from, to, color } => show::slice(ui, o + vec2(at[0], at[1]), *inner, *outer, *from, *to, or(&t, color, t.c.accent)),
                Shape::Cut { at, shapes } => self.shapes(ui, &p.with_clip_rect(rect(at).intersect(p.clip_rect())), o, shapes),
                Shape::Zone { id, at, tip, cursor: c, drags, hover, asks } => {
                    let mut r = ui.interact(rect(at), Id::unique(id), if *drags { Sense::click_and_drag() } else { Sense::click() });
                    self.heard(*id, *asks, &r, o);
                    if r.hovered() {
                        self.shapes(ui, p, o, hover);
                    }
                    if !c.is_empty() {
                        r = r.on_hover_cursor(cursor(c));
                    }
                    if !tip.is_empty() {
                        r.tip(tip);
                    }
                }
                Shape::Mesh { points, colors, three } => {
                    let mut m = egui::Mesh::default();
                    for (x, c) in points.iter().zip(colors) {
                        m.colored_vertex(o + vec2(x[0], x[1]), or(&t, c, none));
                    }
                    let most = m.vertices.len() as u32;
                    m.indices = three.as_chunks::<3>().0.iter().filter(|x| x.iter().all(|i| *i < most)).flatten().copied().collect();
                    p.add(m);
                }
                Shape::Unknown => (),
            }
        }
    }
}

/// The theme that is in force where something is drawn.
pub(crate) fn theme_of(ui: &Ui) -> Arc<Theme> {
    th(ui)
}
