//! Default metal that is described in files: what menus, doos, plugins and the insides of boxes are made of.
//!
//! [`tiles`] draws it. What stands behind it (values, automenus, doos, pictures) is a [`Behind`].

use crate::widgets::draw::{line, put};
use crate::widgets::*;
use crate::{Theme, icons, th, theme};
use egui::{Color32, Id, Rect, Response, Sense, Ui, UiBuilder, Vec2, pos2, vec2};
use serde_json::{Map, Value, json};
use umodo_formats::types::menu::{Item, Thing};
use umodo_formats::types::metal::{Choice as Pick, Control, Fold, Look, Menulet, Narrow, Pane, Part, Sizes, Tiles};
use umodo_formats::types::run::Does;

/// What stands behind metal from a file.
pub trait Behind {
    /// The value of a part, by its name.
    fn value(&self, _name: &str) -> Option<Value> {
        None
    }
    fn set(&mut self, _name: &str, _v: Value) {}
    /// What an automenu or a list has found.
    fn things(&mut self, _name: &str) -> Vec<Thing> {
        vec![]
    }
    /// How each thing of an automenu looks, and what it does.
    fn auto_slot(&self, _name: &str) -> (Option<Part>, Option<Does>) {
        (None, None)
    }
    /// The slot that stands before the things of a category of an automenu.
    fn category(&self, _auto: &str, name: &str) -> Part {
        Part::new(Control::Category, name)
    }
    /// The slot that says what an automenu finds, where its things have no category.
    fn head(&self, auto: &str) -> Part {
        Part::new(Control::Category, theme::pretty(auto))
    }
    /// Whether buttons are rows of a menu, which begin at the left. Elsewhere their words are in the middle.
    fn has_rows(&self) -> bool {
        true
    }
    /// Where a control gets its value from, if a wire goes to it: the color of what flows there, and the name of the other
    /// end. It can't be set by hand then.
    fn joined(&self, _name: &str) -> Option<(Color32, String)> {
        None
    }
    /// The control for an input or an output that is declared elsewhere.
    fn holds(&mut self, _name: &str) -> Option<Part> {
        None
    }
    /// The controls of a doo; `shows` says which, all if it is empty.
    fn doo(&mut self, _name: &str, _shows: &[String]) -> Vec<Part> {
        vec![]
    }
    fn picture(&mut self, _ctx: &egui::Context, _path: &str, _size: f32) -> Option<egui::TextureHandle> {
        None
    }
    /// Whether a formula holds.
    fn is(&self, _formula: &str) -> bool {
        true
    }
    fn run(&mut self, _does: &Does, _with: Map<String, Value>, _at: Rect) {}
    fn menu(&mut self, _menu: &Menulet, _at: Rect) {}
    /// Each slot, as it is drawn: menus go through them with keys, and the editor tiles them. `with`: what the thing that it
    /// was made of says about itself.
    fn slot(&mut self, _path: &str, _part: &Part, _with: &Map<String, Value>, _r: &Response) {}
    /// The mouse is over this slot.
    fn over(&mut self, _path: &str) {}
    /// The slot that keys are on.
    fn marked(&self, _path: &str) -> bool {
        false
    }
}

/// How large a button is that has its icon above its text. None: it isn't one of those.
pub fn tile_size(p: &Part) -> Option<Vec2> {
    let is = p.more.r#as.as_deref() == Some("tile") && matches!(p.what.as_ref().map(|w| w.0), Some(Control::Button | Control::MenuButton | Control::Plus | Control::Delete | Control::AskAi));
    let high = p.more.height.map_or(82.0, |h| h.clamp(40.0, 400.0) as f32);
    is.then(|| vec2((high * 1.12).round(), high))
}

/// Between such buttons.
pub const TILES: Vec2 = vec2(4.0, 6.0);

/// How wide a part would like to be.
fn natural(ui: &Ui, t: &Theme, p: &Part) -> f32 {
    let m = &p.more;
    if let Some(s) = tile_size(p) {
        return s.x;
    }
    let text = p.what.as_ref().and_then(|w| w.1.as_str()).or(m.title.as_deref()).unwrap_or("");
    let w = line(ui, text, t.font(), t.c.text, 2000.0).size().x;
    let icon = if m.icon.is_some() { t.size.text * 1.3 + 5.0 } else { 0.0 };
    match p.what.as_ref().map(|w| w.0) {
        None => t.row() * 1.6,
        Some(Control::Gap) => p.what.as_ref().unwrap().1.as_f64().unwrap_or(1.0) as f32 * 7.0,
        Some(Control::Divider) => 9.0,
        Some(Control::Slider) => 150.0,
        Some(Control::Number) => 96.0,
        Some(Control::Field) => 170.0,
        Some(Control::Checkbox | Control::Switch) => w + 34.0,
        Some(Control::Picture | Control::Graph | Control::Progress) => 120.0,
        Some(Control::Buttons | Control::Radio) => m.choices.iter().map(|c| line(ui, &pick(c).1, t.font(), t.c.text, 400.0).size().x + 26.0).sum(),
        Some(Control::Dropdown) => m.choices.iter().map(|c| line(ui, &pick(c).1, t.font(), t.c.text, 400.0).size().x + 44.0).fold(80.0, f32::max),
        Some(_) => w + icon + 16.0,
    }
}

/// The value, title, icon and tooltip of a choice.
pub fn pick(c: &Pick) -> (Value, String, String, String) {
    match c {
        Pick::Text(s) => (json!(s), theme::pretty(s), String::new(), String::new()),
        Pick::Number(n) => (json!(n), number::write(*n, 0.0), String::new(), String::new()),
        Pick::More { choice, title, icon, tip } => (choice.clone(), title.clone().unwrap_or_else(|| choice.as_str().map_or_else(|| choice.to_string(), theme::pretty)), icon.clone().unwrap_or_default(), tip.clone().unwrap_or_default()),
    }
}

/// `{title}` and the like, out of a map.
pub fn fill(text: &str, with: &Map<String, Value>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(a) = rest.find('{') {
        out += &rest[..a];
        match rest[a..].find('}') {
            Some(b) => {
                let k = &rest[a + 1..a + b];
                match with.get(k) {
                    Some(Value::String(s)) => out += s,
                    Some(Value::Null) => {}
                    Some(v) => out += &v.to_string(),
                    None => out += &rest[a..=a + b],
                }
                rest = &rest[a + b + 1..];
            }
            None => {
                out += &rest[a..];
                rest = "";
            }
        }
    }
    out + rest
}

/// All that a thing of an automenu says about itself.
pub fn thing_map(i: &Thing) -> Map<String, Value> {
    let mut m = i.with.clone();
    for (k, v) in [("title", &i.title), ("file", &i.file), ("icon", &i.icon), ("tip", &i.tip), ("category", &i.category)] {
        if let Some(v) = v {
            m.insert(k.into(), json!(v));
        }
    }
    if i.title.is_none() && let Some(f) = &i.file {
        m.insert("title".into(), json!(f.rsplit(['/', '\\']).next().unwrap_or(f)));
    }
    if let Ok(Value::Object(o)) = serde_json::to_value(&i.infos) {
        for (k, v) in o {
            m.entry(k).or_insert(v);
        }
    }
    m
}

pub fn thing_of(i: &Item) -> Thing {
    match i {
        Item::File(f) => Thing { file: Some(f.clone()), ..Default::default() },
        Item::More(t) => (**t).clone(),
    }
}

/// It only stands for its category, which nothing belongs to.
pub fn is_empty(i: &Thing) -> bool {
    i.category.is_some() && i.title.is_none() && i.file.is_none() && i.icon.is_none()
}

/// Only the things of these categories, in this order. All if none is named.
pub fn of_categories(l: &mut Vec<Thing>, shows: &[String]) {
    if !shows.is_empty() {
        let at = |x: &Thing| shows.iter().position(|s| Some(s) == x.category.as_ref());
        l.retain(|x| at(x).is_some());
        l.sort_by_key(at);
    }
}

/// A part with the words of a thing put in.
pub fn part_of(slot: Option<&Part>, does: Option<&Does>, i: &Thing) -> (Part, Map<String, Value>) {
    let m = thing_map(i);
    let mut p = slot.cloned().unwrap_or_else(|| Part { what: Some((Control::Button, json!("{title}"))), more: umodo_formats::types::metal::More { icon: Some("{icon}".into()), tip: Some("{tip}".into()), ..Default::default() } });
    if let Some((_, Value::String(s))) = &mut p.what {
        *s = fill(s, &m);
    }
    for s in [&mut p.more.icon, &mut p.more.tip, &mut p.more.title, &mut p.more.badge].into_iter().flatten() {
        *s = fill(s, &m);
    }
    for s in [&mut p.more.icon, &mut p.more.tip, &mut p.more.badge] {
        if s.as_deref().is_some_and(|s| s.is_empty() || s.starts_with('{')) {
            *s = None;
        }
    }
    p.more.does = i.does.clone().or(p.more.does).or(does.cloned());
    p.more.keys.extend(i.keys.iter().cloned());
    (p, m)
}

/// Between panes and between slots, as the tiling mechanic has it in menus.
const PANES: f32 = 3.0;
const SLOTS: f32 = 1.0;

/// Draws panes and slots, as wide as there is room.
pub fn tiles(ui: &mut Ui, t: &Tiles<Part>, path: &str, b: &mut dyn Behind) {
    let look = t.pane().cloned().unwrap_or_default();
    pane(ui, &look, path, |ui| match t {
        Tiles::Slot(p) => slot(ui, p, path, b, &Map::new()),
        Tiles::Row(r) => {
            let p: Vec<(String, &Part)> = r.row.iter().enumerate().map(|(i, p)| (format!("{path}/row/{i}"), p)).collect();
            row(ui, &p, &r.widths, r.sizes == Some(Sizes::Fit), r.narrow.unwrap_or(Narrow::Wrap), b)
        }
        Tiles::Column(c) => {
            ui.spacing_mut().item_spacing.y = SLOTS;
            for (i, p) in c.column.iter().enumerate() {
                slot(ui, p, &format!("{path}/column/{i}"), b, &Map::new());
            }
        }
        Tiles::Stacked(s) => {
            ui.spacing_mut().item_spacing.y = PANES;
            for (i, t) in s.stacked.iter().enumerate() {
                tiles(ui, t, &format!("{path}/stacked/{i}"), b);
            }
        }
        Tiles::Beside(s) => {
            let n = s.beside.len().max(1);
            let gap = PANES;
            let all = ui.available_width() - gap * (n - 1) as f32;
            let sum: f64 = s.widths.iter().sum();
            let share = |i: usize| if s.widths.len() == n && sum > 0.0 { (s.widths[i] / sum) as f32 } else { 1.0 / n as f32 };
            let top = ui.cursor().min;
            let (mut x, mut low) = (top.x, top.y);
            for (i, t) in s.beside.iter().enumerate() {
                let w = (all * share(i)).max(20.0);
                let r = Rect::from_min_size(pos2(x, top.y), vec2(w, ui.available_height()));
                let inner = ui.scope_builder(UiBuilder::new().id_salt(("beside", i)).max_rect(r).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
                    ui.set_width(w);
                    tiles(ui, t, &format!("{path}/beside/{i}"), b);
                });
                low = low.max(inner.response.rect.max.y);
                x += w + gap;
            }
            ui.advance_cursor_after_rect(Rect::from_min_max(top, pos2(top.x + all + gap * (n - 1) as f32, low)));
        }
    });
}

fn pane(ui: &mut Ui, p: &Pane, path: &str, f: impl FnOnce(&mut Ui)) {
    let title = p.title.as_deref().unwrap_or("");
    if !title.is_empty() || p.icon.is_some() {
        let mut n = nest(p.icon.as_deref().unwrap_or(""), title).id(path).mini();
        if p.fold.is_none() {
            n = n.fixed();
        }
        if p.fold == Some(Fold::Closed) {
            n = n.closed();
        }
        if let Some(h) = p.tint {
            n = n.tint(h as f32);
        }
        n.show(ui, f);
        return;
    }
    if p.look.is_empty() && p.tint.is_none() || p.look.contains(&Look::None) {
        return f(ui);
    }
    let mut s = seg();
    for l in &p.look {
        s = match l { Look::Raised => s.raised(), Look::Sunken => s.sunken(), Look::Hole => s.hole(), Look::Moat => s.moat(), _ => s };
    }
    if let Some(h) = p.tint {
        s = s.tint(h as f32);
    }
    s.show(ui, f);
}

fn row(ui: &mut Ui, parts: &[(String, &Part)], widths: &[f64], fit: bool, narrow: Narrow, b: &mut dyn Behind) {
    let t = th(ui);
    let gap = SLOTS;
    let n = parts.len().max(1);
    let all = ui.available_width() - gap * (n - 1) as f32;
    let least: Vec<f32> = parts.iter().map(|p| natural(ui, &t, p.1)).collect();
    let sum: f64 = widths.iter().sum();
    let stretch = parts.iter().filter(|p| p.1.is(Control::Gap).is_some_and(|v| v == "stretch")).count();
    let mut w: Vec<f32> = if widths.len() == n && sum > 0.0 { widths.iter().map(|w| all * (w / sum) as f32).collect() } else if fit || stretch > 0 { least.clone() } else { vec![all / n as f32; n] };
    if stretch > 0 {
        let left = (all - parts.iter().zip(&w).filter(|(p, _)| p.1.is(Control::Gap).is_none_or(|v| v != "stretch")).map(|x| x.1).sum::<f32>()).max(0.0) / stretch as f32;
        for (p, w) in parts.iter().zip(&mut w) {
            if p.1.is(Control::Gap).is_some_and(|v| v == "stretch") {
                *w = left;
            }
        }
    }
    // Too narrow: over several rows, or smaller.
    let wrap = narrow == Narrow::Wrap && !fit && widths.is_empty() && least.iter().zip(&w).any(|(l, w)| l * 0.75 > *w) || fit && least.iter().sum::<f32>() > all;
    if wrap {
        let c = ((0..n).rev().find(|c| { let c = c + 1; least.iter().all(|l| l * 0.75 <= (ui.available_width() - gap * (c - 1) as f32) / c as f32) }).unwrap_or(0)) + 1;
        if fit {
            w.iter_mut().for_each(|w| *w = w.min(ui.available_width()));
        } else {
            let one = (ui.available_width() - gap * (c - 1) as f32) / c as f32;
            w = vec![one; n];
        }
    }
    let top = ui.cursor().min;
    let (mut x, mut y, mut low) = (top.x, top.y, top.y);
    let right = top.x + ui.available_width() + 0.5;
    for (i, (path, p)) in parts.iter().enumerate() {
        if x + w[i] > right && x > top.x + 0.1 {
            x = top.x;
            y = low + 2.0;
        }
        let r = Rect::from_min_size(pos2(x, y), vec2(w[i].max(8.0), ui.available_height().max(t.row())));
        let one = ui.scope_builder(UiBuilder::new().id_salt(("row", i)).max_rect(r).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
            ui.set_width(w[i].max(8.0));
            slot(ui, p, path, b, &Map::new());
        });
        low = low.max(one.response.rect.max.y);
        x += w[i] + gap;
    }
    ui.advance_cursor_after_rect(Rect::from_min_max(top, pos2(top.x + ui.available_width(), low)));
}

fn named<'a>(p: &'a Part, path: &'a str) -> &'a str {
    p.more.name.as_deref().unwrap_or(path)
}

/// Whether somebody sets a value with it. All others show something, or do something.
pub fn is_set(c: Control) -> bool {
    use Control::*;
    matches!(c, Checkbox | Switch | Toggle | Padlock | Eye | Dropdown | Radio | Buttons | Cycle | Slider | Number | Dial | Field | HotkeyPicker | ColorPicker | ColorBox | Calendar)
}

/// A value in a few words.
pub fn say_value(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Bool(b) => if *b { "Yes" } else { "No" }.into(),
        Value::Number(n) => n.as_f64().map_or_else(|| n.to_string(), |n| number::write(n, 0.0)),
        Value::String(s) => { let mut l = s.trim().lines(); let first = l.next().unwrap_or(""); if l.next().is_some() { format!("{first} …") } else { first.into() } }
        Value::Array(l) if l.len() == 1 => say_value(&l[0]),
        Value::Array(l) => format!("{} values", l.len()),
        v => v.to_string(),
    }
}

/// The title of a control that stands at its left, in a slot as wide as that.
fn beside(ui: &Ui, t: &Theme, title: &str, wide: f32) -> f32 {
    let own = natural(ui, t, &Part::new(Control::Label, title)) + 4.0;
    own.max(ui.data(|d| d.get_temp(Id::unique("titles beside controls"))).unwrap_or(0.0)).min(wide * 0.38)
}

/// Draws controls whose titles are all as wide as the widest of them, so that what can be set begins at one line.
pub fn even<'a>(ui: &mut Ui, l: impl Iterator<Item = &'a Part>, add: impl FnOnce(&mut Ui)) {
    use Control::*;
    let t = th(ui);
    let id = Id::unique("titles beside controls");
    let has = |p: &Part| p.what.as_ref().is_some_and(|w| is_set(w.0) && !matches!(w.0, Checkbox | Switch | Toggle | Padlock | Eye));
    let most = l.filter(|p| has(p)).filter_map(|p| p.more.title.as_deref().filter(|s| !s.is_empty())).map(|s| natural(ui, &t, &Part::new(Label, s)) + 4.0).fold(0.0, f32::max);
    let was: f32 = ui.data_mut(|d| { let was = d.get_temp(id).unwrap_or(0.0); d.insert_temp(id, most); was });
    add(ui);
    ui.data_mut(|d| d.insert_temp(id, was));
}

/// A control that gets its value from elsewhere: in the color of what flows to it, without what it is set with.
fn fed(ui: &mut Ui, c: Control, p: &Part, now: &Value, color: Color32) -> Response {
    let t = th(ui);
    let k = t.size.zoom;
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), t.row()), Sense::click());
    let title = p.more.title.as_deref().unwrap_or("");
    let said = say_value(now);
    let said = if p.more.unit.is_some() && !said.is_empty() { format!("{said} {}", p.more.unit.as_deref().unwrap_or("")) } else { said };
    let paint = ui.painter();
    let pill = |r: Rect| paint.rect(r, t.round_small(), theme::mix(t.c.inset, color, 0.16), egui::Stroke::new(1.0, color.gamma_multiply(0.8)), egui::StrokeKind::Inside);
    // What it is, and what comes in.
    let both = |r: Rect, text: &str| {
        let g = line(ui, "↔", t.font(), color, 40.0);
        let x = r.min.x + 6.0 * k + g.size().x + 5.0 * k;
        put(paint, Rect::from_min_max(pos2(r.min.x + 6.0 * k, r.min.y), r.max), g, color);
        let (text, ink) = if text.is_empty() { ("Nothing yet", t.c.faint) } else { (text, t.c.text) };
        put(paint, Rect::from_min_max(pos2(x, r.min.y), r.max), line(ui, text, t.font(), ink, r.max.x - x - 5.0 * k), ink);
    };
    if matches!(c, Control::Checkbox | Control::Switch) {
        let wide = if c == Control::Switch { 30.0 } else { 16.0 } * k;
        let q = Rect::from_center_size(pos2(r.min.x + wide / 2.0, r.center().y), vec2(wide, 16.0 * k));
        if c == Control::Switch {
            paint.rect_filled(q, 8.0 * k, color.gamma_multiply(0.75));
            paint.circle_filled(q.center(), 5.8 * k, t.c.switch_knob);
        } else {
            paint.rect_filled(q, t.round_small(), color.gamma_multiply(0.75));
        }
        let x = q.max.x + 7.0 * k;
        let g = line(ui, title, t.font(), color, r.max.x - x);
        let w = g.size().x;
        put(paint, Rect::from_min_max(pos2(x, r.min.y), r.max), g, color);
        let g = line(ui, &said, t.font(), t.c.muted, r.max.x - x - w - 8.0 * k);
        put(paint, Rect::from_min_max(pos2(x + w + 8.0 * k, r.min.y), r.max), g, t.c.muted);
        return resp;
    }
    let mut q = r;
    if !title.is_empty() {
        let g = line(ui, title, t.font(), color, r.width() * 0.38);
        // As wide as the title has it that isn't joined, so that nothing jumps.
        q.min.x += beside(ui, &t, title, r.width()) + 4.0;
        put(paint, r, g, color);
    }
    match c {
        Control::Slider => {
            let g = line(ui, &said, t.font(), t.c.text, 62.0 * k);
            let bar = Rect::from_min_max(pos2(q.min.x, q.center().y - 3.0 * k), pos2((q.max.x - 66.0 * k).max(q.min.x + 10.0), q.center().y + 3.0 * k));
            paint.rect_filled(bar, 3.0 * k, color.gamma_multiply(0.85));
            put(paint, Rect::from_min_max(pos2(bar.max.x + 8.0 * k, q.min.y), q.max), g, t.c.text);
        }
        Control::Dial => {
            let d = t.row() - 4.0 * k;
            let at = pos2(q.min.x + d / 2.0 + 2.0 * k, q.center().y);
            paint.circle(at, d / 2.0, theme::mix(t.c.inset, color, 0.3), egui::Stroke::new(2.0 * k, color));
            put(paint, q.with_min_x(at.x + d / 2.0 + 7.0 * k), line(ui, &said, t.font(), t.c.text, 90.0 * k), t.c.text);
        }
        Control::ColorPicker | Control::ColorBox if theme::parse(&said).is_some() => {
            pill(q);
            let s = Rect::from_min_size(q.min, vec2(34.0 * k, q.height())).shrink(3.0 * k);
            paint.rect_filled(s, t.round_small(), theme::parse(&said).unwrap());
            both(q.with_min_x(s.max.x), &said);
        }
        _ => {
            pill(q);
            // A choice is called as in its list.
            let of = p.more.choices.iter().map(pick).find(|c| c.0 == *now).map(|c| c.1);
            both(q, of.as_deref().unwrap_or(&said));
        }
    }
    resp
}

/// One slot. `with`: what the thing it was made of says about itself.
pub fn slot(ui: &mut Ui, p: &Part, path: &str, b: &mut dyn Behind, with: &Map<String, Value>) {
    let m = &p.more;
    if m.only_if.as_deref().is_some_and(|f| !b.is(f)) {
        return;
    }
    let t = th(ui);
    let w = ui.available_width();
    let hue = m.tint.as_ref().and_then(|c| theme::parse(&c.0));
    let icon = m.icon.as_deref().unwrap_or("");
    let tip = m.tip.as_deref().unwrap_or("");
    let Some((c, v)) = &p.what else {
        // An empty slot: only as high as a row.
        let (r, resp) = ui.allocate_exact_size(vec2(w, m.height.map_or(t.row(), |h| h as f32)), Sense::click());
        if let Some(s) = &m.title {
            put(ui.painter(), r, line(ui, s, t.font(), t.c.text, w), t.c.text);
        } else if !icon.is_empty() {
            icons::paint(ui.painter(), r.center(), icon, t.size.text * 1.3, t.c.text_2);
        } else {
            ui.painter().rect_filled(r, t.round_small(), t.c.inset.gamma_multiply(0.5));
        }
        mark(ui, b, path, p, with, resp);
        return;
    };
    let name = named(p, path).to_string();
    let now = b.value(&name).unwrap_or_else(|| v.clone());
    if is_set(*c)
        && let Some((color, from)) = b.joined(&name)
    {
        let r = fed(ui, *c, p, &now, color).tip(if tip.is_empty() { format!("Comes from {from}") } else { format!("{tip}\nComes from {from}") });
        return mark(ui, b, path, p, with, r);
    }
    let text = v.as_str().unwrap_or("").to_string();
    // Where the title of a control goes: at its left, in the same slot.
    let title = m.title.clone();
    let labelled = |ui: &mut Ui, f: &mut dyn FnMut(&mut Ui, f32) -> Response| -> Response {
        match &title {
            Some(s) if !s.is_empty() => {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let a = beside(ui, &t, s, w);
                    let (r, l) = ui.allocate_exact_size(vec2(a, t.row()), Sense::hover());
                    put(ui.painter(), r, line(ui, s, t.font(), t.c.text_2, a), t.c.text_2);
                    if !tip.is_empty() {
                        l.tip(tip);
                    }
                    f(ui, w - a - 4.0)
                })
                .inner
            }
            _ => f(ui, w),
        }
    };
    let mut new: Option<Value> = None;
    let mut run = false;
    let resp = match c {
        Control::Button | Control::Plus | Control::MenuButton | Control::Delete | Control::AskAi => {
            let icon = match c { Control::Plus if icon.is_empty() => "plus", Control::Delete if icon.is_empty() => "x", Control::AskAi if icon.is_empty() => "sparkles", _ => icon };
            if let Some(size) = tile_size(p) {
                let color = hue.or_else(|| Some(t.hue(with.get("hue")?.as_f64()? as f32))).unwrap_or(t.c.accent_2);
                let r = button::tile(ui, &text, color, with.get("running") == Some(&Value::Bool(true)), vec2(w, size.y), |ui, r, c| {
                    if icon == "umodo" {
                        show::logo(ui, r.center(), r.height() * 1.25);
                    } else if icon.contains(['/', '\\', '.']) {
                        match b.picture(ui.ctx(), icon, r.height()) {
                            Some(tx) => { let s = tx.size_vec2(); ui.painter().image(tx.id(), Rect::from_center_size(r.center(), s * (r.height() / s.x.max(s.y))), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE); }
                            None => icons::paint(ui.painter(), r.center(), "file", r.height(), c),
                        }
                    } else {
                        icons::paint(ui.painter(), r.center(), icon, r.height(), c);
                    }
                });
                if let Some(s) = &m.badge {
                    tip::badge(ui, r.rect.right_top() + vec2(-8.0, 4.0), s, t.c.accent, t.c.on_accent);
                }
                if tip.is_empty() { r } else { r.tip(tip) }
            } else if m.lines.is_some_and(|n| n > 1) {
                let r = card(ui, &t, p, &text, icon, b, with);
                if tip.is_empty() { r } else { r.tip(tip) }
            } else {
            // Pictures of files stand where an icon would.
            let is_path = icon.contains(['/', '\\', '.']);
            let pic = is_path.then(|| b.picture(ui.ctx(), icon, 20.0)).flatten();
            let mut btn = Btn::new(text.as_str()).icon(if pic.is_some() { "square" } else if is_path { "file" } else { icon }).tip(tip).wide(w).most(w).drag();
            if !text.is_empty() && b.has_rows() {
                btn = btn.left();
            }
            if m.big {
                btn = btn.big();
            }
            if matches!(c, Control::MenuButton) || m.menu.is_some() {
                btn = btn.arrow();
            }
            if let Some(c) = hue {
                btn = btn.tint(c);
            }
            if pic.is_some() {
                btn = btn.ink(Color32::TRANSPARENT);
            }
            let r = ui.add(btn);
            if let Some(tx) = pic {
                let s = (r.rect.height() - 6.0).min(22.0);
                let at = Rect::from_center_size(pos2(r.rect.min.x + 5.0 + s / 2.0, r.rect.center().y), Vec2::splat(s));
                let ts = tx.size_vec2();
                let k = (s / ts.x).min(s / ts.y);
                ui.painter().image(tx.id(), Rect::from_center_size(at.center(), ts * k), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            if let Some(s) = &m.badge {
                tip::badge(ui, r.rect.right_top() + vec2(-8.0, 4.0), s, t.c.accent, t.c.on_accent);
            }
            r
            }
        }
        Control::Checkbox | Control::Switch | Control::Toggle | Control::Padlock | Control::Eye => {
            let mut on = now.as_bool().unwrap_or(false);
            let s = m.title.as_deref().unwrap_or("");
            let r = match c {
                Control::Checkbox => toggle::check(ui, &mut on, s),
                Control::Switch => toggle::switch(ui, &mut on, s),
                Control::Toggle => {
                    let said = m.choices.get(on as usize).map(|c| pick(c).1);
                    let r = ui.add(Btn::new(said.as_deref().unwrap_or(s)).icon(icon).on(on).wide(w).left());
                    if r.clicked() {
                        on = !on;
                    }
                    r
                }
                Control::Padlock => button::padlock(ui, &mut on, tip),
                _ => button::eye(ui, &mut on, tip),
            };
            if Some(on) != now.as_bool() && r.clicked() {
                new = Some(json!(on));
            }
            if tip.is_empty() || matches!(c, Control::Padlock | Control::Eye) { r } else { r.tip(tip) }
        }
        Control::Dropdown | Control::Radio | Control::Buttons | Control::Cycle => {
            let all: Vec<(Value, String, String, String)> = m.choices.iter().map(pick).chain(m.from.iter().flat_map(|f| b.things(f)).map(|i| { let m = thing_map(&i); let s = m.get("title").and_then(Value::as_str).unwrap_or("").to_string(); (m.get("value").cloned().unwrap_or(json!(s)), s, i.icon.unwrap_or_default(), i.tip.unwrap_or_default()) })).collect();
            let at = all.iter().position(|c| c.0 == now);
            labelled(ui, &mut |ui, w| match c {
                Control::Dropdown => {
                    let mut n = at;
                    let r = Drop::new(all.iter().map(|c| Choice::new(c.2.as_str(), c.1.as_str()).tip(c.3.as_str()))).faint(m.faint.as_deref().unwrap_or("Choose")).tip(tip).wide(w).show(ui, &mut n);
                    if n != at {
                        new = n.map(|n| all[n].0.clone());
                    }
                    r
                }
                Control::Cycle => {
                    let l: Vec<(&str, &str, &str)> = all.iter().map(|c| (c.2.as_str(), c.1.as_str(), c.3.as_str())).collect();
                    let mut n = at.unwrap_or(0);
                    let r = toggle::cycle(ui, &mut n, &l);
                    if Some(n) != at && r.clicked() {
                        new = all.get(n).map(|c| c.0.clone());
                    }
                    r
                }
                _ => {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        for (i, c1) in all.iter().enumerate() {
                            let r = if *c == Control::Radio { toggle::radio(ui, at == Some(i), &c1.1) } else { ui.add(Btn::new(c1.1.as_str()).icon(c1.2.as_str()).on(at == Some(i)).tip(c1.3.as_str())) };
                            if r.clicked() {
                                new = Some(c1.0.clone());
                            }
                        }
                    })
                    .response
                }
            })
        }
        Control::Slider | Control::Number | Control::Dial => {
            let (lo, hi) = (m.min.unwrap_or(if *c == Control::Number { f64::MIN } else { 0.0 }), m.max.unwrap_or(if *c == Control::Number { f64::MAX } else { 1.0 }));
            let mut n = now.as_f64().unwrap_or(lo.max(0.0));
            // About a hundred steps, by round numbers.
            let step = m.step.unwrap_or(if *c == Control::Number || hi <= lo { 0.0 } else { 10f64.powf(((hi - lo) / 100.0).log10().floor()) });
            let r = labelled(ui, &mut |ui, w| match c {
                Control::Slider => {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let k = t.size.zoom;
                        // Room for the longest number that there can be, with its unit.
                        let unit = m.unit.as_deref().unwrap_or("");
                        let most = [lo, hi].map(|n| line(ui, &format!("{} {unit}", say_value(&json!(n))), t.font(), t.c.text, f32::INFINITY).size().x);
                        let own = (most[0].max(most[1]) + 14.0 * k).max(62.0 * k).min(w * 0.6);
                        let r = ui.add(Slide::new(&mut n, lo, hi).step(step).long((w - own - 4.0).max(30.0 * k)).tip(tip));
                        let q = ui.add(Num::new(&mut n).step(step).range(lo, hi).unit(unit).wide(own).bare());
                        r.union(q)
                    })
                    .inner
                }
                Control::Dial => number::dial(ui, &mut n, lo, hi, step, 34.0 * t.size.zoom, tip),
                _ => ui.add(Num::new(&mut n).step(step).range(lo, hi).unit(m.unit.as_deref().unwrap_or("")).tip(tip).wide(w)),
            });
            if now.as_f64() != Some(n) && (r.changed() || r.dragged() || now.as_f64().is_some()) {
                new = Some(json!(n));
            }
            r
        }
        Control::Field => {
            let mut s = now.as_str().unwrap_or("").to_string();
            let mut entered = false;
            let r = labelled(ui, &mut |ui, w| {
                let mut f = Field::new(&mut s).faint(m.faint.as_deref().unwrap_or("")).tip(tip).icon(icon).wide(w);
                if let Some(n) = m.lines {
                    f = f.lines(n as usize);
                }
                let at = ui.available_rect_before_wrap().min;
                let f = f.show(ui);
                entered = f.entered;
                // The whole field, not only the letters in it.
                let mut r = f.response;
                if m.lines.is_none_or(|n| n < 2) {
                    r.rect = Rect::from_min_size(at, vec2(w, t.row()));
                }
                r
            });
            if now.as_str() != Some(&s) && !(s.is_empty() && now.is_null()) {
                new = Some(json!(s));
            }
            run = entered;
            r
        }
        Control::HotkeyPicker => {
            let mut s = now.as_str().unwrap_or("").to_string();
            labelled(ui, &mut |ui, _| {
                if hotkey_button(ui, &mut s, "Press keys") {
                    new = Some(json!(s));
                }
                ui.response()
            })
        }
        Control::ColorPicker | Control::ColorBox => {
            let mut col = now.as_str().and_then(theme::parse).unwrap_or(t.c.accent);
            let was = col;
            let r = labelled(ui, &mut |ui, _| color_button(ui, &mut col, true, tip));
            if col != was {
                new = Some(json!(theme::write(col)));
            }
            r
        }
        Control::Calendar => {
            let today = umodo_formats::time::Now::here().local().date();
            let mut d = now.as_str().and_then(|s| s.get(..10)).and_then(|s| s.parse().ok());
            let was = d;
            let r = labelled(ui, &mut |ui, _| time::Day::new(&mut d, today).show(ui));
            if d != was {
                new = Some(d.map_or(Value::Null, |d| json!(d.to_string())));
            }
            r
        }
        Control::Label => {
            let s = now.as_str().unwrap_or(&text);
            let r = if s.contains(['*', '`', '\n']) { ui.md(s) } else { show::entry(ui, icon, s, if m.big { t.title() } else { t.font() }, hue.unwrap_or(t.c.text)) };
            if tip.is_empty() { r } else { r.tip(tip) }
        }
        Control::Category => {
            let (r, resp) = ui.allocate_exact_size(vec2(w, t.row()), Sense::click_and_drag());
            crate::fingers::held_first(&resp);
            let c = hue.unwrap_or(t.c.accent_2_light);
            ui.painter().rect_filled(r, t.round_small(), theme::mix(t.c.panel, c, 0.13));
            let mut x = r.min.x + 7.0;
            let pic = if icon.is_empty() { 0.0 } else { 20.0 };
            let g = line(ui, &text, t.strong(), c, r.max.x - x - pic - 4.0);
            if m.r#as.as_deref() == Some("middle") {
                x = (r.center().x - (g.size().x + pic) / 2.0).max(x);
            }
            if !icon.is_empty() {
                icons::paint(ui.painter(), pos2(x + 7.0, r.center().y), icon, t.size.text * 1.15, c);
            }
            put(ui.painter(), r.with_min_x(x + pic), g, c);
            resp
        }
        Control::Picture | Control::Video => {
            let high = m.height.map_or(w * 0.6, |h| h as f32);
            let (r, resp) = ui.allocate_exact_size(vec2(w, high), Sense::click_and_drag());
            crate::fingers::held_first(&resp);
            match now.as_str().and_then(|p| b.picture(ui.ctx(), p, w)) {
                Some(tx) => {
                    let s = tx.size_vec2();
                    let k = (r.width() / s.x).min(r.height() / s.y);
                    ui.painter().image(tx.id(), Rect::from_center_size(r.center(), s * k), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                }
                None => icons::paint(ui.painter(), r.center(), if *c == Control::Video { "film" } else { "image" }, 28.0, t.c.faint),
            }
            run = resp.clicked();
            resp
        }
        Control::Progress => {
            let p = now.as_f64().unwrap_or(0.0) as f32;
            if m.round { show::ring(ui, p, m.height.map_or(36.0, |h| h as f32), icon) } else { show::progress(ui, p, w, m.title.as_deref().unwrap_or(""), None) }
        }
        Control::Graph => {
            let l: Vec<f64> = now.as_array().into_iter().flatten().filter_map(Value::as_f64).collect();
            let s = vec2(w, m.height.map_or(34.0, |h| h as f32));
            let c = hue.unwrap_or(t.c.accent);
            match m.r#as.as_deref() { Some("bars") => show::bars(ui, &l, s, c), Some("pie") => show::pie(ui, &l.iter().enumerate().map(|(i, v)| (*v, t.hue(i as f32 * 47.0))).collect::<Vec<_>>(), s.y), _ => show::spark(ui, &l, s, c) }
        }
        Control::Sound => show::sound(ui, &[now.as_f64().unwrap_or(0.0) as f32], t.row(), t.c.accent),
        Control::Tabs => {
            let tabs: Vec<(String, Tiles<Part>)> = v.as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), serde_json::from_value(v.clone()).ok()?))).collect();
            let id = ui.scope_id().with(("tabs", path));
            let mut n = ui.data(|d| d.get_temp::<usize>(id)).unwrap_or(0).min(tabs.len().saturating_sub(1));
            let l: Vec<(&str, &str)> = tabs.iter().map(|t| ("", t.0.as_str())).collect();
            if Tabs::new(&l).show(ui, &mut n) {
                ui.data_mut(|d| d.insert_temp(id, n));
            }
            if let Some((k, inner)) = tabs.get(n) {
                tiles(ui, inner, &format!("{path}/tabs/{k}"), b);
            }
            ui.response()
        }
        Control::Divider => {
            let (r, resp) = ui.allocate_exact_size(vec2(w, 7.0), Sense::hover());
            ui.painter().hline(r.x_range(), r.center().y, egui::Stroke::new(1.0, t.c.border));
            resp
        }
        Control::Gap => ui.allocate_exact_size(vec2(w, t.row() * 0.5), Sense::hover()).1,
        Control::Holds => {
            if let Some(mut q) = b.holds(&text) {
                q.more.name.get_or_insert(text.clone());
                if m.title.is_some() {
                    q.more.title = m.title.clone();
                }
                slot(ui, &q, path, b, with);
            }
            return;
        }
        Control::Doo => {
            let parts = b.doo(&text, &m.shows);
            for (i, p) in parts.iter().enumerate() {
                slot(ui, p, &format!("{path}/doo/{i}"), b, with);
            }
            return;
        }
        Control::Auto | Control::List => {
            let from = if *c == Control::Auto { text.clone() } else { m.from.clone().unwrap_or(text.clone()) };
            let mut l = b.things(&from);
            of_categories(&mut l, &m.shows);
            if let Value::Array(a) = v {
                l = a.iter().map(|v| match v { Value::String(s) => Thing { title: Some(s.clone()), ..Default::default() }, v => serde_json::from_value(v.clone()).unwrap_or_default() }).collect();
            }
            if let Some(n) = m.max {
                l.truncate(n as usize);
            }
            let (form, does) = b.auto_slot(&from);
            if l.is_empty() {
                ui.faint(m.faint.as_deref().unwrap_or("Nothing here"));
                return;
            }
            ui.spacing_mut().item_spacing.y = 2.0;
            let mut category: Option<String> = None;
            let most = m.lines.map_or(f32::INFINITY, |n| n as f32 * (t.row() + 2.0));
            let across = matches!(m.grows, Some(umodo_formats::types::metal::Side::Left | umodo_formats::types::metal::Side::Right));
            if m.category_first && !across && l.iter().all(|x| x.category.is_none()) {
                slot(ui, &b.head(&from), &format!("{path}/category/0"), b, &Map::new());
            }
            let mut body = |ui: &mut Ui| {
                let draw = |ui: &mut Ui, b: &mut dyn Behind| {
                    for (i, x) in l.iter().enumerate() {
                        if x.category.is_some() && x.category != category && !across {
                            category = x.category.clone();
                            slot(ui, &b.category(&from, category.as_deref().unwrap_or("")), &format!("{path}/category/{i}"), b, &Map::new());
                        }
                        if is_empty(x) {
                            continue;
                        }
                        let (q, with) = part_of(form.as_ref(), does.as_ref(), x);
                        ui.add_enabled_ui(!x.off, |ui| slot(ui, &q, &format!("{path}/auto/{i}"), b, &with));
                    }
                };
                if across {
                    let size = form.as_ref().and_then(tile_size);
                    let one = |ui: &mut Ui, b: &mut dyn Behind, i: usize| {
                        let (q, with) = part_of(form.as_ref(), does.as_ref(), &l[i]);
                        let w = if size.is_some() { ui.available_width() } else { natural(ui, &t, &q).min(ui.max_rect().width()) };
                        ui.add_enabled_ui(!l[i].off, |ui| {
                            ui.set_max_width(w);
                            slot(ui, &q, &format!("{path}/auto/{i}"), b, &with);
                        });
                    };
                    // Categories that say what they are have rows of their own.
                    let mut from_ = 0;
                    while from_ < l.len() {
                        let name = l[from_].category.clone().filter(|_| m.category_first);
                        let to = if m.category_first { from_ + l[from_..].iter().take_while(|x| x.category == l[from_].category).count() } else { l.len() };
                        if let Some(n) = &name {
                            let mut q = b.category(&from, n);
                            if size.is_some() {
                                q.more.r#as.get_or_insert("middle".into());
                                ui.add_space(if from_ > 0 { 8.0 } else { 0.0 });
                            }
                            slot(ui, &q, &format!("{path}/category/{from_}"), b, &Map::new());
                        }
                        let of: Vec<usize> = (from_..to).filter(|i| !is_empty(&l[*i])).collect();
                        if of.is_empty() {
                            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), t.row() * 1.6), Sense::hover());
                            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, m.faint.as_deref().unwrap_or("Nothing here"), t.small(), t.c.muted);
                            let with = name.iter().map(|n| ("category".to_string(), json!(n))).collect();
                            mark(ui, b, &format!("{path}/auto/{from_}"), &Part::default(), &with, resp);
                        } else if let Some(size) = size {
                            flow::grid(ui, of.len(), size, TILES, |ui, n| one(ui, b, of[n]));
                        } else {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                of.iter().for_each(|i| one(ui, b, *i));
                            });
                        }
                        from_ = to;
                    }
                } else {
                    let mut draw = draw;
                    draw(ui, b);
                }
            };
            if most.is_finite() {
                egui::ScrollArea::vertical().id_salt(path).max_height(most).auto_shrink([false, true]).show(ui, |ui| body(ui));
            } else {
                body(ui);
            }
            return;
        }
    };
    if matches!(c, Control::Button | Control::Plus | Control::MenuButton | Control::Delete | Control::AskAi) {
        run = resp.clicked();
    }
    mark(ui, b, path, p, with, resp.clone());
    if let Some(v) = new {
        b.set(&name, v.clone());
        if let Some(d) = &m.does {
            let mut with = with.clone();
            with.insert("value".into(), v);
            b.run(d, with, resp.rect);
        }
    } else if run {
        if let Some(menu) = &m.menu {
            b.menu(menu, resp.rect);
        } else if let Some(d) = &m.does {
            let mut all = with.clone();
            all.extend(m.with.clone());
            if !now.is_null() && *c == Control::Field {
                all.insert("value".into(), now);
            }
            b.run(d, all, resp.rect);
        }
    }
    if let Some(i) = &m.inside {
        tiles(ui, i, &format!("{path}/inside"), b);
    }
}

/// A button that is a small pane: a picture or some lines of text, and a note below.
fn card(ui: &mut Ui, t: &Theme, p: &Part, text: &str, icon: &str, b: &mut dyn Behind, with: &Map<String, Value>) -> Response {
    let w = ui.available_width();
    let get = |k: &str| with.get(k).and_then(Value::as_str).unwrap_or("");
    let pic = Some(get("picture")).filter(|p| !p.is_empty()).map(|p| b.picture(ui.ctx(), p, w));
    let inner = w - 16.0;
    let mut job = egui::text::LayoutJob::simple(text.to_string(), t.font(), t.c.text, inner);
    job.wrap.max_rows = p.more.lines.unwrap_or(3) as usize;
    let g = ui.ctx().fonts_mut(|f| f.layout_job(job));
    let note = get("note");
    let color = theme::parse(text.trim()).filter(|_| get("kind") == "color");
    let shown = if pic.is_some() { pic.as_ref().and_then(|p| p.as_ref()).map_or(60.0, |tx| { let s = tx.size_vec2(); (inner * s.y / s.x).min(96.0) }) } else { g.size().y };
    let high = shown + 12.0 + if note.is_empty() { 0.0 } else { t.size.small + 5.0 };
    let (r, resp) = ui.allocate_exact_size(vec2(w, high), Sense::click_and_drag());
    crate::fingers::held_first(&resp);
    let round = t.round_small();
    let over = resp.hovered();
    ui.painter().rect_filled(r, round, if resp.is_pointer_button_down_on() { t.c.inset } else if over { t.c.hover } else { t.c.raised });
    ui.painter().rect_stroke(r, round, egui::Stroke::new(1.0, if over { t.c.border_strong } else { t.c.border }), egui::StrokeKind::Inside);
    let q = r.shrink2(vec2(8.0, 6.0));
    match pic {
        Some(Some(tx)) => {
            let s = tx.size_vec2();
            let k = (q.width() / s.x).min(shown / s.y);
            ui.painter().image(tx.id(), Rect::from_min_size(q.min, s * k), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        Some(None) => {}
        None => {
            if let Some(c) = color {
                ui.painter().rect_filled(Rect::from_min_size(pos2(q.max.x - 44.0, q.min.y), vec2(44.0, shown)), round, c);
            }
            ui.painter().galley(q.min, g, t.c.text);
        }
    }
    if !note.is_empty() {
        let y = r.max.y - 6.0 - t.size.small / 2.0;
        let mut x = q.min.x;
        if !icon.is_empty() {
            icons::paint(ui.painter(), pos2(x + 5.0, y), icon, t.size.small * 1.05, t.c.muted);
            x += 15.0;
        }
        ui.painter().text(pos2(x, y), egui::Align2::LEFT_CENTER, note, t.small(), t.c.muted);
    }
    resp
}

fn mark(ui: &Ui, b: &mut dyn Behind, path: &str, p: &Part, with: &Map<String, Value>, r: Response) {
    if b.marked(path) {
        let t = th(ui);
        ui.painter().rect_stroke(r.rect, t.round_small(), egui::Stroke::new(1.5, t.c.accent), egui::StrokeKind::Inside);
    }
    if r.contains_pointer() {
        b.over(path);
    }
    b.slot(path, p, with, &r);
}

/// Draws default metal of an input as a part: the control that fits its type.
pub fn part_for(i: &umodo_formats::types::run::Input) -> Part {
    use umodo_formats::value::Kind;
    let s = &i.value;
    let choices = !s.choices.is_empty();
    let c = s.control.as_deref().and_then(Control::read).unwrap_or(match s.r#type {
        _ if choices => if s.choices.len() < 4 { Control::Buttons } else { Control::Dropdown },
        Some(Kind::Number | Kind::Size) => if s.min.is_some() && s.max.is_some() { Control::Slider } else { Control::Number },
        Some(Kind::YesNo) => Control::Switch,
        Some(Kind::Color) => Control::ColorPicker,
        Some(Kind::Time) => Control::Calendar,
        _ => Control::Field,
    });
    let mut p = Part::new(c, s.default.clone().unwrap_or(Value::Null));
    p.more.name = Some(i.input.clone());
    p.more.title = Some(s.title.clone().unwrap_or_else(|| theme::pretty(&i.input)));
    p.more.tip = s.about.clone();
    (p.more.min, p.more.max, p.more.step, p.more.unit, p.more.lines) = (s.min, s.max, s.step, s.unit.clone(), s.lines);
    p.more.choices = s.choices.clone();
    p
}
