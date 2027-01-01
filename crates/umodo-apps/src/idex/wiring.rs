//! How nodes look and what the mouse does with them: their controls, what came out, the inputs and outputs at the edges of
//! their boxes, and the wires between those.

use super::nodes::{End, FIRST, Node, Nodes, Port, RUN, Wire, Written, fits, kind, number_of, parts_mut};
use super::{Idex, Surface};
use crate::kit;
use boxcore::page::{Block, Kind, Sel};
use boxcore::space::Space;
use egui::epaint::CubicBezierShape;
use egui::{Align, Color32, CursorIcon, Id, Key, Layout, PointerButton, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2};
use metalcore::draw::{line, put};
use metalcore::files::{self, Behind};
use metalcore::*;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::time::Instant;
use umodo_core::core;
use umodo_formats::address::Address;
use umodo_formats::types::canvas::{Line, LineType};
use umodo_formats::types::common::Thing;
use umodo_formats::types::metal::{Control, Layout as _, Part, Tiles};
use umodo_formats::types::run::Does;
use umodo_formats::value::Kind as Of;
use umodo_host::*;

/// What is done to nodes while they are drawn. It happens afterwards, when nobody holds the pages.
#[derive(Clone, Debug)]
pub enum Act {
    Set(u64, String, Value),
    Run(u64),
    UpTo(u64),
    Stop(u64),
    Keep(u64, bool),
    Does(Does, Map<String, Value>),
    /// A button was pressed that may be wired to nodes.
    Press(u64, String),
    /// A new wire, and the one that it comes from.
    Join(End, End, Option<Wire>),
    Cut(Vec<Wire>),
    Copy(String),
    Open(String),
}

/// A wire that is being drawn.
#[derive(Clone)]
struct Pull {
    area: Area,
    from: End,
    /// It begins at an output.
    out: bool,
    was: Option<Wire>,
}

#[derive(Default)]
pub struct Hand {
    pub looked: Option<Instant>,
    /// The nodes of the view that is drawn now: where they are, and how large.
    pub drawn: Vec<Drawn>,
    /// What wires are drawn into, under the boxes.
    pub under: Option<egui::layers::ShapeIdx>,
    pub acts: Vec<Act>,
    pull: Option<Pull>,
    pub picked: Option<Wire>,
}

#[derive(Clone, Copy)]
pub struct Drawn {
    pub key: u64,
    pub r: Rect,
    pub z: f32,
    /// How far below its top what is in it begins.
    top: f32,
}

/// Each kind of value has a color.
pub fn hue(k: Of) -> f32 {
    match k {
        Of::Text => 45.0,
        Of::Number => 190.0,
        Of::YesNo => 320.0,
        Of::Time | Of::Duration => 28.0,
        Of::Size => 95.0,
        Of::Color => 285.0,
        Of::Choice => 150.0,
        Of::File => 215.0,
        Of::Item => 262.0,
        Of::Json => -1.0,
    }
}

fn color(t: &Theme, p: &Port) -> Color32 {
    let h = hue(kind(&p.of));
    if h < 0.0 { t.c.text_2 } else { t.hue(h) }
}

fn word(p: &Port) -> String {
    let one = match kind(&p.of) {
        Of::Text => "text",
        Of::Number => "a number",
        Of::YesNo => "yes or no",
        Of::Time => "a date or time",
        Of::Duration => "a duration",
        Of::Size => "a size",
        Of::Color => "a color",
        Of::Choice => "a choice",
        Of::File => "a file",
        Of::Item => "an item",
        Of::Json => "data of any kind",
    };
    if p.of.many { format!("several of {one}") } else { one.into() }
}

/// All of a value, for a text with several lines.
fn all_of(v: &Value) -> String {
    match v {
        Value::Array(l) if l.iter().all(|v| !v.is_array() && !v.is_object()) => l.iter().map(files::say_value).collect::<Vec<_>>().join("\n"),
        Value::Array(_) | Value::Object(_) => serde_json::to_string_pretty(v).unwrap_or_default(),
        Value::String(s) => s.trim_end().into(),
        v => files::say_value(v),
    }
}

/// What stands behind the controls of a node.
struct Front<'a> {
    values: &'a Map<String, Value>,
    joined: &'a HashMap<String, (Color32, String)>,
    parts: &'a [(String, Part)],
    set: Vec<(String, Value)>,
    runs: Vec<(Does, Map<String, Value>)>,
    pressed: Vec<String>,
    rects: Vec<(String, Rect)>,
    over: bool,
}

impl Behind for Front<'_> {
    fn has_rows(&self) -> bool {
        false
    }

    fn value(&self, n: &str) -> Option<Value> {
        self.values.get(n).cloned()
    }
    fn set(&mut self, n: &str, v: Value) {
        self.set.push((n.into(), v));
    }
    fn joined(&self, n: &str) -> Option<(Color32, String)> {
        self.joined.get(n).cloned()
    }
    fn holds(&mut self, n: &str) -> Option<Part> {
        self.parts.iter().find(|p| p.0 == n).map(|p| p.1.clone())
    }
    fn doo(&mut self, n: &str, shows: &[String]) -> Vec<Part> {
        umodo_core::menus::front::doo_parts(core(), n, shows)
    }
    fn picture(&mut self, ctx: &egui::Context, path: &str, size: f32) -> Option<egui::TextureHandle> {
        kit::texture_in(ctx, path, size)
    }
    fn run(&mut self, d: &Does, with: Map<String, Value>, _: Rect) {
        self.runs.push((d.clone(), with));
    }
    fn slot(&mut self, path: &str, p: &Part, _: &Map<String, Value>, r: &Response) {
        let n = p.more.name.as_deref().unwrap_or(path);
        self.rects.push((n.into(), r.rect));
        let button = p.is(Control::Button).is_some();
        if button && r.clicked() {
            self.pressed.push(n.into());
        }
        if (button || p.what.as_ref().is_some_and(|w| files::is_set(w.0))) && r.contains_pointer() {
            self.over = true;
        }
    }
}

impl Nodes {
    /// How high a node is at that width, at its real size. None: it is none.
    pub fn height(&mut self, ui: &mut Ui, b: &Block, folder: &Path, wide: f32, canvas: bool) -> Option<f32> {
        let n = self.of(b, folder)?;
        let pad = n.pad(canvas);
        let wide = wide - 2.0 * pad;
        let key = (wide.round().to_bits(), th(ui).size.text.to_bits(), n.version);
        if let Some((k, h)) = n.high && k == key {
            return Some(h + 2.0 * pad);
        }
        let r = Rect::from_min_size(pos2(-90000.0, -90000.0), vec2(wide, 4000.0));
        let mut one = ui.new_child(UiBuilder::new().id_salt(("measured", b.key)).max_rect(r).layout(Layout::top_down(Align::Min)).invisible());
        one.set_clip_rect(Rect::NOTHING);
        let was = std::mem::take(&mut self.hand.acts);
        let h = self.show(&mut one, b.key, 1.0).0.ceil();
        self.hand.acts = was;
        self.all.get_mut(&b.key)?.high = Some((key, h));
        Some(h + 2.0 * pad)
    }

    /// Another number when it may have another height.
    pub fn mark(&mut self, b: &Block, folder: &Path) -> u64 {
        self.of(b, folder).map_or(0, |n| n.version.wrapping_mul(0x9E37) ^ n.high.map_or(0, |h| (h.1.to_bits() as u64) << 24))
    }

    /// Draws a node. On a canvas, its box is its frame if nothing else is in it. Whether the mouse is on something that takes
    /// clicks.
    pub fn draw(&mut self, ui: &mut Ui, b: &Block, folder: &Path, r: Rect, z: f32, canvas: bool) -> Option<bool> {
        let n = self.of(b, folder)?;
        let pad = n.pad(canvas);
        let fills = canvas && (n.alone || n.lone);
        let t = th(ui);
        if !fills {
            ui.painter().rect(r, t.round(), t.c.inset.gamma_multiply(0.6), Stroke::new(1.0, t.c.border), StrokeKind::Inside);
        }
        let mut one = ui.new_child(UiBuilder::new().id_salt(("node", b.key)).max_rect(r.shrink(pad * z)).layout(Layout::top_down(Align::Min)));
        one.set_clip_rect(ui.clip_rect().intersect(r.expand(4.0)));
        let (h, over) = self.show(&mut one, b.key, z);
        self.hand.drawn.push(Drawn { key: b.key, r, z, top: pad });
        // Letters aren't exactly as wide at every size, and what is folded away isn't there.
        let h = (h / z).ceil();
        let n = self.all.get_mut(&b.key)?;
        if let Some((k, was)) = &mut n.high && k.2 == n.version && (*was - h).abs() > 3.0 {
            *was = h;
            ui.ctx().request_repaint();
        }
        Some(over)
    }

    /// From where the controls of a node get their values, by their names.
    fn joined(&self, key: u64, t: &Theme) -> HashMap<String, (Color32, String)> {
        self.wires.iter().filter(|w| w.to.0 == key).filter_map(|w| {
            let p = self.port(&w.from, true)?;
            Some((w.to.1.clone(), (color(t, &p), self.said(&w.from, true))))
        }).collect()
    }

    /// An input or an output in words: "Upper, Text".
    fn said(&self, e: &End, out: bool) -> String {
        let title = self.all.get(&e.0).map_or("", |n| n.title.as_str());
        let port = self.port(e, out).map_or(theme::pretty(&e.1), |p| p.title);
        if self.all.get(&e.0).is_some_and(|n| n.doo.is_none()) { port } else { format!("{title}, {port}") }
    }

    /// What is in a node, `z` times as large as usual. How high that is, and whether the mouse is on something in it.
    fn show(&mut self, ui: &mut Ui, key: u64, z: f32) -> (f32, bool) {
        let t = th(ui).sized(z);
        t.clone().within(ui, |ui| self.inner(ui, &t, key, z))
    }

    fn inner(&mut self, ui: &mut Ui, t: &Theme, key: u64, z: f32) -> (f32, bool) {
        let top = ui.cursor().min.y;
        ui.spacing_mut().item_spacing = vec2(4.0, 3.0) * z;
        let (given, _) = self.given(key);
        let joined = self.joined(key, t);
        let Some(n) = self.all.get(&key) else { return (0.0, false) };
        let mut acts = vec![];
        let mut rows: Vec<(String, bool, f32)> = vec![];
        let mut f = Front { values: &given, joined: &joined, parts: &n.parts, set: vec![], runs: vec![], pressed: vec![], rects: vec![], over: false };
        let mut over = false;
        let (ins, outs) = (n.inputs(), n.outputs());
        if let Some(d) = &n.doo {
            rows.push((RUN.into(), false, ui.cursor().min.y + t.row() / 2.0));
            over |= head(ui, t, key, n, d, n.ran.as_ref() == Some(&given), z, &mut acts);
            let held: Vec<&str> = n.metal.as_ref().map(|m| m.slots().iter().filter_map(|s| s.1.text(Control::Holds)).collect()).unwrap_or_default();
            for p in outs.iter().filter(|p| !held.contains(&p.name.as_str())) {
                let (y, o) = came(ui, t, p, n.out.get(&p.name), n.trouble.is_some() || n.is_running(), z, &mut acts);
                rows.push((p.name.clone(), true, y));
                over |= o;
            }
            if let Some(s) = &n.trouble {
                // The first line says what it is, the rest is for whoever wrote it.
                let mut job = egui::text::LayoutJob::simple(s.lines().next().unwrap_or("").into(), t.small(), t.c.danger_text, ui.available_width());
                (job.wrap.max_rows, job.wrap.break_anywhere) = (3, false);
                let g = ui.painter().layout_job(job);
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y), Sense::hover());
                ui.painter().galley(r.min, g, t.c.danger_text);
                resp.tip(s);
            }
            match &n.metal {
                Some(m) => files::tiles(ui, m, FIRST, &mut f),
                None => {
                    // What it only needs now and then stands above what goes in.
                    let usual = |p: &(String, Part)| d.inputs.iter().any(|i| i.input == p.0 && !i.value.needed && i.value.default.is_some());
                    let (mut l, b): (Vec<_>, Vec<_>) = n.parts.iter().partition(|p| usual(p));
                    l.extend(b);
                    files::even(ui, l.iter().map(|p| &p.1), |ui| for p in &l {
                        files::slot(ui, &p.1, &p.0, &mut f, &Map::new());
                    });
                }
            }
        } else if let Some(m) = &n.metal {
            files::tiles(ui, m, FIRST, &mut f);
        }
        for (name, r) in &f.rects {
            if ins.iter().any(|p| p.name == *name) {
                rows.push((name.clone(), false, r.center().y));
            }
            if outs.iter().any(|p| p.name == *name) && !rows.iter().any(|r| r.1 && r.0 == *name) {
                rows.push((name.clone(), true, r.center().y));
            }
        }
        over |= f.over;
        acts.extend(f.set.into_iter().map(|(n, v)| Act::Set(key, n, v)));
        acts.extend(f.runs.into_iter().map(|(d, w)| Act::Does(d, w)));
        acts.extend(f.pressed.into_iter().map(|n| Act::Press(key, n)));
        // Those that are at one height stand below each other.
        let said: Vec<(bool, f32)> = rows.iter().map(|r| (r.1, r.2)).collect();
        for (i, r) in rows.iter_mut().enumerate() {
            let same: Vec<usize> = (0..said.len()).filter(|j| said[*j].0 == said[i].0 && (said[*j].1 - said[i].1).abs() < 6.0 * z).collect();
            let at = same.iter().position(|j| *j == i).unwrap_or(0) as f32 - (same.len() - 1) as f32 / 2.0;
            r.2 = (r.2 + at * 10.0 * z - top) / z;
        }
        let high = ui.min_rect().max.y - top;
        self.hand.acts.extend(acts);
        if let Some(n) = self.all.get_mut(&key) {
            n.rows = rows;
        }
        (high, over)
    }
}

/// The first row of a node: what it is, how long it took, and the button that runs it.
#[allow(clippy::too_many_arguments)]
fn head(ui: &mut Ui, t: &Theme, key: u64, n: &Node, d: &umodo_core::doos::Doo, fresh: bool, z: f32, acts: &mut Vec<Act>) -> bool {
    let (row, name) = ui.allocate_exact_size(vec2(ui.available_width(), t.row()), Sense::hover());
    let mut right = ui.new_child(UiBuilder::new().id_salt("head").max_rect(row).layout(Layout::right_to_left(Align::Center)));
    right.spacing_mut().item_spacing.x = 4.0 * z;
    if n.is_running() || n.waits {
        if right.add(Btn::new("").icon("square").tip("Stop (Ctrl+Enter)")).clicked() {
            acts.push(Act::Stop(key));
        }
    } else {
        let b = Btn::new("").icon("play").tip(if fresh { "Run again (Ctrl+Enter)" } else if n.has_run() { "Something else goes in now. Run (Ctrl+Enter)" } else { "Run (Ctrl+Enter)" });
        if right.add(if fresh { b } else { b.main() }).clicked() {
            acts.push(Act::Run(key));
        }
    }
    if n.keeps && right.add(Btn::new("").icon("snowflake").on(true).tip("The result is kept: it doesn't run by itself, even if something else goes in. Click to let it go")).clicked() {
        acts.push(Act::Keep(key, false));
    }
    let over = right.rect_contains_pointer(right.min_rect());
    let said = if n.is_running() { crate::doos::took(n.since()) } else if n.waits { "Waits".into() } else if n.has_run() && n.trouble.is_none() { crate::doos::took(n.took) } else { String::new() };
    let ink = if n.is_running() || n.waits { t.c.accent_2_light } else { t.c.muted };
    let mut end = right.min_rect().min.x - 6.0 * z;
    if !said.is_empty() {
        let g = line(ui, &said, t.small(), ink, 90.0 * z);
        end -= g.size().x;
        put(ui.painter(), row.with_min_x(end), g, ink);
        end -= 6.0 * z;
    }
    let s = 15.0 * z;
    icons::paint_in(ui.painter(), Rect::from_center_size(pos2(row.min.x + s / 2.0, row.center().y), vec2(s, s)), &d.icon, t.c.accent_2_light);
    put(ui.painter(), Rect::from_min_max(pos2(row.min.x + s + 6.0 * z, row.min.y), pos2(end, row.max.y)), line(ui, &n.title, t.strong(), t.c.text_strong, end - row.min.x - s - 6.0 * z), t.c.text_strong);
    if !d.about.is_empty() {
        name.tip(&d.about);
    }
    over
}

/// What came out at one output, and at the right its name, where its wires begin. How far down that is, and whether the mouse
/// is on something in it.
fn came(ui: &mut Ui, t: &Theme, p: &Port, v: Option<&Value>, dim: bool, z: f32, acts: &mut Vec<Act>) -> (f32, bool) {
    let w = ui.available_width();
    let fade = |c: Color32| if dim { c.gamma_multiply(0.5) } else { c };
    let text = v.map(all_of).unwrap_or_default();
    let file = Path::new(&text);
    let is_file = !text.contains('\n') && text.len() < 400 && file.is_absolute() && file.exists();
    if is_file && umodo_core::pictures::is_picture(file) && let Some(x) = kit::texture(ui, &text, 700.0) {
        let s = x.size_vec2();
        let s = s * (w / s.x).min(190.0 * z / s.y).min(1.6 * z);
        let (r, resp) = ui.allocate_exact_size(vec2(w, s.y), Sense::click());
        ui.painter().image(x.id(), Rect::from_center_size(r.center(), s), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), fade(Color32::WHITE));
        if resp.double_clicked() {
            acts.push(Act::Open(text.clone()));
        }
    }
    let (r, resp) = ui.allocate_exact_size(vec2(w, t.row()), Sense::click());
    let name = line(ui, &p.title, t.small(), fade(t.c.muted), w * 0.45);
    let room = r.with_max_x(r.max.x - name.size().x - 8.0 * z);
    put(ui.painter(), r.with_min_x(r.max.x - name.size().x), name, fade(t.c.muted));
    let mut x = room.min.x;
    let mut long = false;
    if v.is_none() {
        put(ui.painter(), room, line(ui, "Nothing yet", t.small(), t.c.faint, room.width()), t.c.faint);
    } else {
        if let Some(c) = theme::parse(&text).filter(|_| text.starts_with('#')) {
            let q = Rect::from_min_size(r.min, vec2(t.row(), t.row())).shrink(4.0 * z);
            ui.painter().rect_filled(q, t.round_small(), fade(c));
            x = q.max.x + 6.0 * z;
        }
        let shown = if is_file { file.file_name().unwrap_or_default().to_string_lossy().into_owned() } else { text.clone() };
        let one = line(ui, &shown.replace('\n', " "), t.font(), fade(t.c.text), 4000.0);
        long = !is_file && (text.contains('\n') || one.size().x > room.max.x - x);
        if long {
            let n = text.lines().count();
            let said = if n > 1 { format!("{n} lines") } else { format!("{} letters", text.chars().count()) };
            put(ui.painter(), room, line(ui, &said, t.small(), t.c.muted, room.width()), t.c.muted);
        } else {
            put(ui.painter(), room.with_min_x(x), line(ui, &shown, t.font(), fade(t.c.text), room.max.x - x), fade(t.c.text));
        }
    }
    let mut over = resp.contains_pointer() && v.is_some();
    let mut whole = r;
    if long {
        let mut job = egui::text::LayoutJob::simple(text.chars().take(4000).collect(), t.font(), fade(t.c.text), w - 12.0 * z);
        job.wrap.max_rows = 9;
        let g = ui.painter().layout_job(job);
        let (q, more) = ui.allocate_exact_size(vec2(w, g.size().y + 8.0 * z), Sense::hover());
        ui.painter().rect_filled(q, t.round_small(), t.c.inset);
        ui.painter().galley(q.min + vec2(6.0, 4.0) * z, g, fade(t.c.text));
        over |= more.contains_pointer();
        whole = r.union(q);
    }
    if over && ui.rect_contains_pointer(whole) && !text.is_empty() {
        let q = Rect::from_min_size(pos2(whole.max.x - t.row(), if long { whole.max.y - t.row() } else { whole.min.y }), vec2(t.row(), t.row()));
        let mut one = ui.new_child(UiBuilder::new().id_salt(("copy", &p.name)).max_rect(q));
        if one.add(Btn::new("").icon("copy").wide(t.row()).tip("Copy")).clicked() {
            acts.push(Act::Copy(text.clone()));
        }
    }
    if is_file {
        if resp.double_clicked() {
            acts.push(Act::Open(text.clone()));
        }
        resp.tip(format!("{text}\nDouble click: open"));
    }
    (r.center().y, over)
}

/// Where a node is in the view, by its box.
struct Spot {
    r: Rect,
    /// It is in sight as a whole, not only as an icon or in a branch that is folded away.
    whole: bool,
    /// What the canvas calls the box.
    name: String,
    of: u64,
}

/// How a wire goes: in a curve from box to box, or along the edges at right angles.
enum Way {
    Curve([Pos2; 4]),
    Edges(Vec<Pos2>),
}

impl Way {
    fn points(&self) -> Vec<Pos2> {
        match self {
            Way::Curve(c) => CubicBezierShape::from_points_stroke(*c, false, Color32::TRANSPARENT, Stroke::NONE).flatten(Some(0.4)),
            Way::Edges(l) => l.clone(),
        }
    }
}

/// A name that wires can say: "Count words" is "count-words".
pub fn word_of(s: &str) -> String {
    let t: String = s.to_lowercase().chars().map(|c| if c.is_alphanumeric() || c == '_' { c } else { ' ' }).collect();
    let l: Vec<&str> = t.split_whitespace().collect();
    if l.is_empty() { "value".into() } else { l.join("-") }
}

/// The name, or the first with a number after it that isn't taken.
pub fn free(word: &str, taken: impl Fn(&str) -> bool) -> String {
    std::iter::once(word.to_string()).chain((2..).map(|n| format!("{word}-{n}"))).find(|n| !taken(n)).unwrap()
}

fn near(p: Pos2, l: &[Pos2]) -> f32 {
    l.windows(2).map(|s| {
        let d = s[1] - s[0];
        let k = if d.length_sq() > 0.0 { ((p - s[0]).dot(d) / d.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
        p.distance(s[0] + d * k)
    }).fold(f32::INFINITY, f32::min)
}

fn cross(a: &[Pos2], b: &[Pos2]) -> bool {
    let side = |p: Pos2, q: Pos2, r: Pos2| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    a.windows(2).any(|s| b.windows(2).any(|u| side(s[0], s[1], u[0]) * side(s[0], s[1], u[1]) < 0.0 && side(u[0], u[1], s[0]) * side(u[0], u[1], s[1]) < 0.0))
}

impl Idex {
    /// After a page or a canvas was drawn: the inputs and outputs at the edges of its boxes, the wires, and what was done.
    pub(super) fn nodes_after(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area, room: Rect) {
        let mut n = std::mem::take(&mut self.nodes);
        if !n.all.is_empty() {
            self.wiring(ui, cx, area, room, &mut n);
            for a in std::mem::take(&mut n.hand.acts) {
                self.node_act(cx, area, &mut n, a);
            }
            if n.is_busy() {
                ui.ctx().request_repaint_after_secs(0.1);
            }
        }
        self.nodes = n;
    }

    fn wiring(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area, room: Rect, n: &mut Nodes) {
        let t = th(ui);
        let mut spots: HashMap<u64, Spot> = HashMap::new();
        let (canvas, flows, busy, look, cut) = match self.all.get_mut(&area) {
            Some(Surface::Canvas(b)) => {
                for (k, _, l) in n.pages.iter().flat_map(|s| &s.boxes).filter(|b| !b.2.is_empty()) {
                    let Some(i) = b.view.shown(*k) else { continue };
                    let r = b.view.on_screen(i.r);
                    for x in l {
                        spots.insert(*x, Spot { r, whole: i.key == *k && !i.folded && b.view.zoom >= b.view.far, name: i.name.clone(), of: *k });
                    }
                }
                (true, b.view.flows, b.view.is_busy(), b.view.only_read, std::mem::take(&mut b.view.cut))
            }
            Some(Surface::Page(p)) => {
                let Some(s) = n.pages.iter().find(|s| s.is(&p.page)) else { return };
                for (k, _, l) in s.boxes.iter().filter(|b| !b.2.is_empty()) {
                    let Some((_, r)) = p.view.at.iter().find(|a| a.0 == *k) else { continue };
                    for x in l {
                        // At the edges of the box, beside the node.
                        let r = n.hand.drawn.iter().find(|d| d.key == *x).map_or(*r, |d| Rect::from_x_y_ranges(r.x_range().min.min(d.r.min.x)..=r.x_range().max.max(d.r.max.x), d.r.y_range()));
                        spots.insert(*x, Spot { r, whole: true, name: String::new(), of: *k });
                    }
                }
                (false, true, false, p.view.edit.only_read, vec![])
            }
            None => return,
        };
        // A press in a node of a page makes its box the active one. A canvas does so itself.
        if let Some(Surface::Page(p)) = self.all.get_mut(&area)
            && let Some(m) = ui.input(|i| i.pointer.press_origin().filter(|_| i.pointer.any_pressed()))
            && let Some(k) = n.hand.node_at(m).filter(|_| ui.rect_contains_pointer(room))
        {
            p.view.active = spots.get(&k).map(|s| s.of).or(p.view.active);
        }
        let z = n.hand.drawn.first().map_or(1.0, |d| d.z).clamp(0.6, 1.4);
        let painter = ui.painter().with_clip_rect(room.intersect(ui.clip_rect()));
        let mouse = ui.input(|i| i.pointer.latest_pos()).filter(|m| ui.rect_contains_pointer(room) && room.contains(*m));
        let topmost = |s: &Self, p: Pos2| match s.all.get(&area) { Some(Surface::Canvas(b)) => b.view.item_at(p), _ => None };
        let at = |n: &Nodes, e: &End, out: bool| -> Option<Pos2> {
            let s = spots.get(&e.0)?;
            let row = n.all.get(&e.0)?.rows.iter().find(|r| r.0 == e.1 && r.1 == out).map(|r| r.2);
            let d = n.hand.drawn.iter().find(|d| d.key == e.0).filter(|_| s.whole);
            let y = match (d, row) { (Some(d), Some(y)) => (d.r.min.y + (d.top + y) * d.z).clamp(s.r.min.y + 3.0, (s.r.max.y - 3.0).max(s.r.min.y + 3.0)), (Some(d), None) => d.r.min.y + 14.0 * d.z, _ => s.r.center().y };
            Some(pos2(if out { s.r.max.x } else { s.r.min.x }, y))
        };
        // The inputs and outputs.
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            n.hand.pull = None;
        }
        let pull = n.hand.pull.clone().filter(|p| p.area == area);
        let pulled = pull.as_ref().and_then(|p| n.port(&p.from, p.out));
        let mut target: Option<End> = None;
        let mut lit: Option<End> = None;
        for k in n.hand.drawn.iter().map(|d| d.key).collect::<Vec<_>>() {
            let Some(s) = spots.get(&k).filter(|s| s.whole) else { continue };
            let hot = mouse.is_some_and(|m| s.r.expand(12.0).contains(m));
            let Some(node) = n.all.get(&k) else { continue };
            let doo = node.doo.is_some();
            let (ins, outs) = (node.inputs(), node.outputs());
            for (name, out, _) in node.rows.clone() {
                let e: End = (k, name);
                let Some(port) = if out { &outs } else { &ins }.iter().find(|p| p.name == e.1) else { continue };
                let Some(p) = at(n, &e, out) else { continue };
                let wires: Vec<&Wire> = n.wires.iter().filter(|w| if out { w.from == e } else { w.to == e }).collect();
                let good = pull.as_ref().zip(pulled.as_ref()).map(|(x, y)| x.out != out && x.from.0 != k && if out { fits(&port.of, &y.of) } else { fits(&y.of, &port.of) });
                if !(!wires.is_empty() || hot || good == Some(true) || doo && e.1 != RUN) || !room.contains(p) {
                    continue;
                }
                if canvas && topmost(self, p + vec2(if out { -5.0 } else { 5.0 }, 0.0)).is_some_and(|o| o != s.name) {
                    continue;
                }
                let c = color(&t, port);
                let c = if good == Some(false) { c.gamma_multiply(0.35) } else { c };
                let size = 4.4 * z;
                let q = Rect::from_center_size(p, Vec2::splat((size * 3.2).max(12.0)));
                let resp = ui.interact(q, Id::unique(("end of a wire", area, k, &e.1, out)), if look { Sense::hover() } else { Sense::drag() });
                let grows = resp.hovered() || good == Some(true) && mouse.is_some_and(|m| m.distance(p) < 18.0);
                let size = if grows { size * 1.35 } else { size };
                painter.circle(p, size, if wires.is_empty() { theme::mix(t.c.panel, c, 0.12) } else { c }, Stroke::new(1.6 * z, c));
                if good == Some(true) {
                    painter.circle_stroke(p, size + 3.0 * z, Stroke::new(1.0, c.gamma_multiply(0.6)));
                    if mouse.is_some_and(|m| m.distance(p) < 18.0) {
                        target = Some(e.clone());
                    }
                }
                if resp.hovered() && pull.is_none() {
                    ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
                    lit = Some(e.clone());
                }
                if resp.drag_started_by(PointerButton::Primary) {
                    // A wire is taken off the input that it goes to.
                    let was = wires.first().filter(|_| !out).map(|w| (*w).clone());
                    n.hand.pull = Some(match was { Some(w) => Pull { area, from: w.from.clone(), out: true, was: Some(w) }, None => Pull { area, from: e.clone(), out, was: None } });
                }
                let from = wires.first().map(|w| if out { format!("\nGoes to {}", n.said(&w.to, false)) } else { format!("\nComes from {}. Pull it off to cut it", n.said(&w.from, true)) }).unwrap_or_default();
                let does = if e.1 == RUN && !out { "Wire a button to it, and the button runs this".to_string() } else { format!("{}: {}{}", port.title, word(port), if port.of.needed { ", needed" } else { "" }) };
                resp.tip(format!("{does}{}", if from.is_empty() && e.1 != RUN { if out { ". Drag it to an input" } else { ". Drag it to an output" } } else { &from }));
            }
        }
        // The wires.
        let mut hit: Option<Wire> = None;
        let mut lines = vec![];
        if flows {
            for w in &n.wires {
                let (Some(a), Some(b)) = (at(n, &w.from, true), at(n, &w.to, false)) else { continue };
                let same = spots[&w.from.0].of == spots[&w.to.0].of;
                let way = if canvas && !same {
                    let d = ((b.x - a.x).abs() * 0.5).clamp(26.0, 130.0) * z.max(0.7);
                    Way::Curve([a, a + vec2(d, 0.0), b - vec2(d, 0.0), b])
                } else {
                    let m = 8.0 + 3.0 * (lines.len() % 4) as f32;
                    let (xa, xb) = (spots[&w.from.0].r.max.x + m, spots[&w.to.0].r.min.x - m);
                    // Across the page where nothing stands: in the gap below what it comes from.
                    let gap = n.hand.drawn.iter().find(|d| d.key == w.from.0).map_or(a.y + 20.0, |d| d.r.max.y + 4.0);
                    Way::Edges(vec![a, pos2(xa, a.y), pos2(xa, gap), pos2(xb, gap), pos2(xb, b.y), b])
                };
                let l = way.points();
                if mouse.is_some_and(|m| pull.is_none() && !busy && near(m, &l) < 5.0 && (!canvas || topmost(self, m).is_none())) {
                    hit = Some(w.clone());
                }
                lines.push((w.clone(), way, l, same));
            }
        }
        if cut.len() > 1 {
            let l: Vec<Wire> = lines.iter().filter(|x| cross(&cut, &x.2)).map(|x| x.0.clone()).collect();
            if !l.is_empty() {
                n.hand.acts.push(Act::Cut(l));
            }
        }
        if let Some(w) = &hit {
            let r = ui.interact(Rect::from_center_size(mouse.unwrap(), vec2(4.0, 4.0)), Id::unique(("wire between nodes", area)), Sense::click());
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            if r.clicked() {
                n.hand.picked = Some(w.clone());
                if let Some(Surface::Canvas(b)) = self.all.get_mut(&area) {
                    (b.view.selected, b.view.active, b.view.wire) = (vec![], None, None);
                }
            }
            let v = n.value(&w.from, 0).map_or("Nothing yet".into(), |v| files::say_value(&v));
            r.tip(format!("{} → {}\n{}\nClick it, and Delete cuts it", n.said(&w.from, true), n.said(&w.to, false), v.chars().take(200).collect::<String>()));
        } else if ui.input(|i| i.pointer.any_pressed()) && ui.rect_contains_pointer(room) {
            n.hand.picked = None;
        }
        let still = ui.style().animation_time <= 0.0;
        let (mut under, mut above) = (vec![], vec![]);
        for (w, way, l, same) in lines {
            if pull.as_ref().is_some_and(|p| p.was.as_ref() == Some(&w)) {
                continue;
            }
            let c = n.port(&w.from, true).map_or(t.c.text_2, |p| color(&t, &p));
            let on = n.hand.picked.as_ref() == Some(&w);
            let hot = hit.as_ref() == Some(&w) || lit.as_ref().is_some_and(|e| *e == w.from || *e == w.to);
            let wide = if on || hot { 2.8 } else { 2.0 } * z;
            let to = if canvas && !same { &mut under } else { &mut above };
            if on {
                to.push(Shape::line(l.clone(), Stroke::new(wide + 4.0, t.c.accent.gamma_multiply(0.35))));
            }
            let clear = if canvas && !same || on || hot { 1.0 } else { 0.45 };
            if hot && !matches!(way, Way::Curve(_)) {
                // Straight across while the mouse is on one of its ends, so that the other one is found.
                dashes(&mut above, &[l[0], l[l.len() - 1]], c, wide, still, ui);
                continue;
            }
            to.push(Shape::line(l.clone(), Stroke::new(wide, c.gamma_multiply(if hot { 0.45 } else { clear * 0.9 }))));
            if hot {
                dashes(to, &l, c, wide, still, ui);
            }
        }
        // The one that is drawn now.
        if let Some(p) = &pull {
            let c = pulled.as_ref().map_or(t.c.accent, |p| color(&t, p));
            let end = target.as_ref().and_then(|e| at(n, e, !p.out)).or(mouse);
            // A box as a whole takes it at its first input that fits.
            if target.is_none() && let Some(m) = mouse && let Some(y) = &pulled {
                let over = spots.iter().find(|(k, s)| **k != p.from.0 && s.whole && n.hand.drawn.iter().any(|d| d.key == **k && d.r.contains(m))).map(|x| *x.0);
                target = over.and_then(|k| {
                    let l = if p.out { n.all[&k].inputs() } else { n.all[&k].outputs() };
                    let good = |x: &&Port| if p.out { fits(&y.of, &x.of) } else { fits(&x.of, &y.of) };
                    let free = |x: &&Port| !p.out || n.wires_to(&(k, x.name.clone())).next().is_none();
                    l.iter().filter(good).filter(|x| x.name != RUN).find(free).or(l.iter().find(good)).map(|x| (k, x.name.clone()))
                });
            }
            if let (Some(a), Some(b)) = (at(n, &p.from, p.out), end) {
                let d = ((b.x - a.x).abs() * 0.5).clamp(20.0, 130.0) * if p.out { 1.0 } else { -1.0 };
                above.push(CubicBezierShape::from_points_stroke([a, a + vec2(d, 0.0), b - vec2(d, 0.0), b], false, Color32::TRANSPARENT, Stroke::new(2.4 * z, c)).into());
                above.push(Shape::circle_filled(b, 4.0 * z, c));
            }
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            ui.ctx().request_repaint();
            if !ui.input(|i| i.pointer.any_down()) {
                n.hand.pull = None;
                match target {
                    Some(e) => {
                        let (from, to) = if p.out { (p.from.clone(), e) } else { (e, p.from.clone()) };
                        n.hand.acts.push(Act::Join(from, to, p.was.clone()));
                    }
                    None => if let Some(w) = &p.was {
                        n.hand.acts.push(Act::Cut(vec![w.clone()]));
                    },
                }
            }
        }
        match n.hand.under {
            Some(i) => ui.painter().set(i, Shape::Vec(under)),
            None => { painter.extend(under); }
        }
        painter.extend(above);
        let _ = cx;
    }

    fn node_act(&mut self, cx: &mut Cx, area: Area, n: &mut Nodes, a: Act) {
        match a {
            Act::Set(k, name, v) => {
                let Some(p) = self.page_with(k) else { return };
                let title = n.port(&(k, name.clone()), false).map_or(theme::pretty(&name), |p| p.title);
                let usual = n.all.get(&k).and_then(|n| n.doo.as_ref()).and_then(|d| d.inputs.iter().find(|i| i.input == name)).and_then(|i| i.value.default.clone());
                p.borrow_mut().doc.page.slide(k, &format!("Set {title}"), number_of(&name), Sel::default(), |b| match &mut b.line.metal {
                    Some(m) => parts_mut(m, FIRST, &mut |at, p| if at == name && let Some(w) = &mut p.what { w.1 = v.clone() }),
                    // What is as usual isn't written down.
                    None if v.is_null() || Some(&v) == usual.as_ref() || v == json!("") && usual.is_none() => { b.line.with.shift_remove(&name); }
                    None => { b.line.with.insert(name.clone(), v.clone()); }
                });
                cx.changed(area);
            }
            Act::Run(k) | Act::UpTo(k) => {
                for k in n.want(k, matches!(a, Act::UpTo(_))) {
                    // What came out is kept by the ID of the line.
                    if n.all.get(&k).is_some_and(|x| x.doo.is_some() && !x.alone) {
                        self.node_id(n, k);
                    }
                }
                n.work(&cx.waker);
            }
            Act::Stop(k) => n.stop(k),
            Act::Keep(k, on) => if let Some(p) = self.page_with(k) {
                p.borrow_mut().doc.page.set(k, "Keep the result", Sel::default(), |b| b.line.keeps = on);
                cx.changed(area);
            },
            Act::Does(d, with) => { core().run(&d, with); }
            Act::Press(k, name) => {
                let l: Vec<u64> = n.wires.iter().filter(|w| w.from == (k, name.clone()) && w.to.1 == RUN).map(|w| w.to.0).collect();
                for k in l {
                    self.node_act(cx, area, n, Act::Run(k));
                }
            }
            Act::Join(from, to, was) => if let Err(e) = self.node_join(n, from, to, was) {
                cx.toast("circle-alert", e);
            } else {
                cx.changed(area);
            },
            Act::Cut(l) => {
                self.node_cut(n, &l);
                cx.changed(area);
            }
            Act::Copy(s) => {
                cx.copy(s);
                cx.toast("copy", "Copied");
            }
            Act::Open(p) => cx.open_file(&p, How::Best, Some(area)),
        }
    }

    /// Takes wires away, where they are written down.
    pub(super) fn node_cut(&mut self, n: &mut Nodes, l: &[Wire]) {
        for w in l {
            match &w.at {
                Written::Page(k) => if let Some(p) = self.page_with(*k) {
                    p.borrow_mut().doc.page.change("Cut a wire", Sel::default(), |p| p.blocks.retain(|b| b.key != *k));
                },
                Written::Canvas(root, a, z) => if let Ok(s) = self.space(root) {
                    s.borrow_mut().change("Cut a wire", |c| c.wires.0.retain(|x| if let Thing::Good(x) = x { !(x.r#type == Some(LineType::Flow) && x.from == *a && x.to == *z) } else { true }));
                    if !n.spaces.iter().any(|x| Rc::ptr_eq(x, &s)) { n.spaces.push(s) }
                },
            }
        }
        if n.hand.picked.as_ref().is_some_and(|w| l.contains(w)) {
            n.hand.picked = None;
        }
    }

    /// Wires an output to an input, instead of what went there. Err: why it can't be.
    pub(super) fn node_join(&mut self, n: &mut Nodes, mut from: End, mut to: End, was: Option<Wire>) -> Result<(), String> {
        if n.wires.iter().any(|w| w.from == from && w.to == to) {
            return Ok(());
        }
        let (Some(a), Some(b)) = (n.port(&from, true), n.port(&to, false)) else { return Err("It isn't there any more".into()) };
        if !fits(&a.of, &b.of) {
            return Err(format!("\"{}\" gives {}, but \"{}\" takes {}", a.title, word(&a), b.title, word(&b)));
        }
        if let Some(l) = n.circle(&from, &to, was.as_ref()) {
            return Err(format!("That would go in a circle: {}", l.join(" → ")));
        }
        let mut old: Vec<Wire> = was.into_iter().collect();
        for w in n.wires_to(&to).filter(|_| !b.of.many) {
            if !old.contains(w) {
                old.push(w.clone());
            }
        }
        for e in [&mut from, &mut to] {
            if e.1.contains('/') || e.1 == FIRST {
                e.1 = self.name_part(e).ok_or("This control can't be wired")?;
            }
            if e.1.contains('.') {
                return Err(format!("\"{}\" has a dot in its name, so that no wire finds it", e.1));
            }
        }
        let (Some(pa), Some(pb)) = (self.page_with(from.0), self.page_with(to.0)) else { return Err("It isn't there any more".into()) };
        if Rc::ptr_eq(&pa, &pb) && n.file_name(from.0).is_none() && pa.borrow().doc.form == boxcore::file::Form::Own {
            let (Some(x), Some(y)) = (self.node_id(n, from.0), self.node_id(n, to.0)) else { return Err("This page can't be changed".into()) };
            let gone: Vec<u64> = old.iter().filter_map(|w| if let Written::Page(k) = w.at { Some(k) } else { None }).collect();
            let mut l = pa.borrow_mut();
            l.doc.page.change("Wire", Sel::default(), |p| {
                p.blocks.retain(|b| !gone.contains(&b.key));
                let mut w = Block::new(Kind::Wire, "");
                (w.line.wire, w.line.to) = (Some(format!("{x}.{}", from.1)), Some(format!("{y}.{}", to.1)));
                let i = p.box_of(to.0).and_then(|k| p.boxes().into_iter().find(|b| b.key == k)).map_or(usize::MAX, |b| b.own.end);
                p.put(i, w);
            });
            drop(l);
            old.retain(|w| !matches!(w.at, Written::Page(_)));
            self.node_cut(n, &old);
            return Ok(());
        }
        let root = |p: &boxcore::space::Shared| { let l = p.borrow(); Space::of(l.doc.path.as_deref().unwrap_or(&l.doc.home)) };
        let Some(root) = root(&pa).filter(|r| root(&pb).as_ref() == Some(r)) else { return Err("Both have to be in one space, so that the wire has a place".into()) };
        let mut said = |k: u64| n.file_name(k).or_else(|| self.node_id(n, k)).ok_or("This page can't be changed");
        let (x, y) = (said(from.0)?, said(to.0)?);
        let s = self.space(&root)?;
        {
            let mut s = s.borrow_mut();
            let l = Line { from: format!("{x}.{}", from.1), to: format!("{y}.{}", to.1), id: Some(s.new_id()), r#type: Some(LineType::Flow), ..Default::default() };
            s.change("Wire", |c| {
                c.wires.0.retain(|w| !matches!(w, Thing::Good(w) if old.iter().any(|o| matches!(&o.at, Written::Canvas(_, a, z) if w.from == *a && w.to == *z))));
                c.wires.0.push(Thing::Good(l));
            });
        }
        if !n.spaces.iter().any(|x| Rc::ptr_eq(x, &s)) {
            n.spaces.push(s);
        }
        old.retain(|w| matches!(w.at, Written::Page(_)));
        self.node_cut(n, &old);
        Ok(())
    }

    /// A control gets a name that its wires can say.
    fn name_part(&mut self, e: &End) -> Option<String> {
        let p = self.page_with(e.0)?;
        let mut l = p.borrow_mut();
        let mut m = l.doc.page.get(e.0)?.line.metal.clone()?;
        let mut there = vec![];
        parts_mut(&mut m, FIRST, &mut |n, _| there.push(n.to_string()));
        let mut new = None;
        parts_mut(&mut m, FIRST, &mut |at, p| if at == e.1 {
            let text = p.more.title.clone().or_else(|| p.is(Control::Button).and_then(Value::as_str).map(Into::into)).unwrap_or_default();
            let word = Some(text).filter(|t| t.chars().any(char::is_alphanumeric)).unwrap_or_else(|| p.what.as_ref().map_or("value", |w| w.0.word()).into());
            let name = free(&word_of(&word), |n| n == FIRST || there.iter().any(|t| t == n));
            p.more.name = Some(name.clone());
            new = Some(name);
        });
        l.doc.page.set(e.0, "Name of a control", Sel::default(), |b| b.line.metal = Some(m));
        new
    }

    /// Where a file that is let go here goes into a node: its first input for files that takes it.
    pub(super) fn node_drop(&mut self, cx: &mut Cx, area: Area, at: Pos2, p: &Path) -> bool {
        let Some((k, n)) = self.nodes.hand.node_at(at).and_then(|k| Some((k, self.nodes.all.get(&k)?))) else { return false };
        let end = boxcore::file::ending(p);
        let takes = |i: &Port| kind(&i.of) == Of::File && (i.of.files.is_empty() || i.of.files.iter().any(|f| f.eq_ignore_ascii_case(&end) || f == "folder" && p.is_dir()));
        let Some(i) = n.inputs().into_iter().find(takes) else { return false };
        let v = json!(Address::from_to(&n.folder, p).to_string());
        let v = if i.of.many { let mut l = n.with.get(&i.name).and_then(Value::as_array).cloned().unwrap_or_default(); l.push(v); Value::Array(l) } else { v };
        let mut n = std::mem::take(&mut self.nodes);
        self.node_act(cx, area, &mut n, Act::Set(k, i.name, v));
        self.nodes = n;
        true
    }

    /// Does something with nodes from outside of what draws them.
    pub(super) fn node_does(&mut self, cx: &mut Cx, area: Area, a: Act) {
        let mut n = std::mem::take(&mut self.nodes);
        self.node_act(cx, area, &mut n, a);
        self.nodes = n;
    }

    /// The nodes in the boxes that a command is about.
    pub(super) fn nodes_at(&self, area: Area) -> Vec<u64> {
        if self.nodes.all.is_empty() {
            return vec![];
        }
        let boxes: Vec<u64> = match self.all.get(&area) {
            // Only the one that is selected as a whole.
            Some(Surface::Page(p)) if p.view.edit.focus && self.nodes.all.contains_key(&p.view.edit.sel.to.block) => return vec![p.view.edit.sel.to.block],
            Some(Surface::Canvas(b)) => b.view.chosen().iter().filter_map(|n| b.view.item(n)).map(|i| i.key).collect(),
            Some(Surface::Page(p)) => p.view.active.into_iter().collect(),
            None => vec![],
        };
        boxes.iter().flat_map(|k| self.nodes.pages.iter().flat_map(|s| &s.boxes).filter(|b| b.0 == *k).flat_map(|b| b.2.iter().copied()).collect::<Vec<_>>()).collect()
    }
}

/// A line with one control, to begin with.
pub fn new_control(c: Control) -> Block {
    use Control::*;
    let v = match c {
        Button => json!("Run"),
        Slider => json!(50),
        Number => json!(0),
        Switch | Checkbox => json!(false),
        Dropdown | Buttons => json!("One"),
        ColorPicker => json!("#4488cc"),
        Progress => json!(0.5),
        Graph => json!([]),
        _ => Value::Null,
    };
    let mut p = Part::new(c, v);
    p.more.name = Some(c.word().into());
    if !matches!(c, Button | Label | Picture | Graph) {
        p.more.title = Some(CONTROLS.iter().find(|x| x.0 == c).map_or(theme::pretty(c.word()), |x| x.1.into()));
    }
    if c == Slider {
        (p.more.min, p.more.max, p.more.step) = (Some(0.0), Some(100.0), Some(1.0));
    }
    if matches!(c, Dropdown | Buttons) {
        p.more.choices = ["One", "Two", "Three"].map(|s| umodo_formats::types::metal::Choice::Text(s.into())).into();
    }
    if c == Label {
        p.more.icon = Some("type".into());
    }
    let mut b = Block::new(Kind::Metal, "");
    b.line.metal = Some(Tiles::Slot(p));
    b
}

/// The controls that a box can hold, for the section "Add".
pub const CONTROLS: &[(Control, &str, &str, &str)] = &[
    (Control::Button, "Button", "mouse-pointer-click", "Runs a doo, or the nodes that it is wired to"),
    (Control::Slider, "Slider", "sliders-horizontal", "A number between two others"),
    (Control::Number, "Number", "hash", ""),
    (Control::Switch, "Switch", "toggle-left", "Yes or no"),
    (Control::Checkbox, "Checkbox", "square-check", "Yes or no"),
    (Control::Dropdown, "List", "chevrons-up-down", "One of several, in a list that opens"),
    (Control::Buttons, "Choice", "list", "One of several, all in sight"),
    (Control::Field, "Text", "text-cursor-input", "A field to type in"),
    (Control::ColorPicker, "Color", "palette", ""),
    (Control::Calendar, "Date", "calendar", ""),
    (Control::Label, "Shown text", "type", "Shows what is wired to it"),
    (Control::Picture, "Shown picture", "image", "Shows the picture that is wired to it"),
    (Control::Progress, "Progress", "loader", "A bar from 0 to 1"),
    (Control::Graph, "Small graph", "chart-line", "Shows the numbers that are wired to it"),
];

impl Idex {
    /// What nodes and controls in the active box are set with, beside what they show themselves.
    pub(super) fn node_box(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let mut acts = vec![];
        let mut metal = None;
        for k in self.nodes_at(area) {
            let Some(n) = self.nodes.all.get(&k) else { continue };
            if n.doo.is_some() {
                nest("workflow", &n.title).id(("node", k)).show(ui, |ui| {
                    acts.extend(run_row(ui, &[k], &self.nodes));
                    if ui.add(Btn::new("Open in Doos").icon("external-link").wide(ui.available_width()).tip("Its inputs, its code, and what it did")).clicked() {
                        cx.open_in("doos", "code", How::Best, Some(area), json!({ "doo": n.of_path() }));
                    }
                });
                continue;
            }
            let Some(m) = &n.metal else { continue };
            let mut new = m.clone();
            parts_mut(&mut new, FIRST, &mut |name, p| control_box(ui, (k, name), p));
            if new != *m {
                metal = Some((k, new));
            }
        }
        if let Some((k, m)) = metal && let Some(p) = self.page_with(k) {
            p.borrow_mut().doc.page.slide(k, "Controls", number_of("controls"), Sel::default(), |b| b.line.metal = Some(m));
            cx.changed(area);
        }
        for a in acts {
            self.node_does(cx, area, a);
        }
    }
}

/// The buttons that run nodes.
pub fn run_row(ui: &mut Ui, l: &[u64], nodes: &Nodes) -> Vec<Act> {
    let mut out = vec![];
    flow::row(ui, |ui| out = run_buttons(ui, l, nodes));
    out
}

/// The same, in a row that is there already.
pub fn run_buttons(ui: &mut Ui, l: &[u64], nodes: &Nodes) -> Vec<Act> {
    let mut out = vec![];
    let all: Vec<(u64, &Node)> = l.iter().filter_map(|k| Some((*k, nodes.all.get(k)?))).filter(|n| n.1.doo.is_some()).collect();
    {
        if all.iter().any(|n| n.1.is_running() || n.1.waits) {
            if ui.btn("square", "Stop", "Ends it at once (Ctrl+Enter)").clicked() {
                out.extend(all.iter().map(|n| Act::Stop(n.0)));
            }
        } else if ui.btn("play", "Run", "Runs it, after what it needs and doesn't have yet (Ctrl+Enter)").clicked() {
            out.extend(all.iter().map(|n| Act::Run(n.0)));
        }
        if ui.btn("list-start", "Run all up to here", "Runs all that something flows from to here, and then this one (Ctrl+Shift+Enter)").clicked() {
            out.extend(all.iter().map(|n| Act::UpTo(n.0)));
        }
        let mut on = all.iter().all(|n| n.1.keeps);
        if ui.lit(&mut on, "snowflake", "Keep the result", "Runs it no more by itself, even if its inputs change").clicked() {
            out.extend(all.iter().map(|n| Act::Keep(n.0, on)));
        }
    }
    out
}

/// What one control is, as far as it can be set by hand.
fn control_box(ui: &mut Ui, id: (u64, &str), p: &mut Part) {
    let Some((c, v)) = &mut p.what else { return };
    let c = *c;
    let (icon, name) = CONTROLS.iter().find(|x| x.0 == c).map_or(("sliders-horizontal", theme::pretty(c.word())), |x| (x.2, x.1.to_string()));
    nest(icon, &name).id(id).show(ui, |ui| {
        ui.push_id(id, |ui| {
            let w = ui.available_width();
            if c == Control::Button {
                let mut s = v.as_str().unwrap_or("").to_string();
                if kit::typed(ui, "title", &mut s, "Its text", 1, w) {
                    *v = json!(s);
                }
                let now = match &p.more.does { Some(Does::Doo(d)) => d.clone(), _ => String::new() };
                if let Some(d) = kit::picker(ui, "does", &now, "What it runs", w, || kit::all_doos(true)) {
                    p.more.does = Some(Does::Doo(d));
                }
                return;
            }
            let mut s = p.more.title.clone().unwrap_or_default();
            if kit::typed(ui, "title", &mut s, "Title", 1, w) {
                p.more.title = Some(s).filter(|s| !s.is_empty());
            }
            if matches!(c, Control::Slider | Control::Number | Control::Dial) {
                let three = (w - 8.0) / 3.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (at, tip, usual) in [(&mut p.more.min, "From", 0.0), (&mut p.more.max, "To", 100.0), (&mut p.more.step, "In steps of", 1.0)] {
                        let mut n = at.unwrap_or(usual);
                        ui.add(Num::new(&mut n).wide(three).tip(tip));
                        if n != at.unwrap_or(usual) {
                            *at = Some(n);
                        }
                    }
                });
            }
            if matches!(c, Control::Dropdown | Control::Buttons | Control::Radio | Control::Cycle) {
                let mut s = p.more.choices.iter().map(|c| files::pick(c).1).collect::<Vec<_>>().join("\n");
                if kit::typed(ui, "choices", &mut s, "What there is to choose, one per line", 4, w) {
                    p.more.choices = s.lines().map(str::trim).filter(|l| !l.is_empty()).map(|l| umodo_formats::types::metal::Choice::Text(l.into())).collect();
                }
            }
        });
    });
}

impl Hand {
    /// Another view is drawn now.
    pub fn begin(&mut self) {
        self.drawn.clear();
        self.under = None;
    }

    /// The node that is at a place of the view that was drawn last.
    fn node_at(&self, at: Pos2) -> Option<u64> {
        self.drawn.iter().rev().find(|d| d.r.contains(at)).map(|d| d.key)
    }
}

/// Dashes that move from the output to the input.
fn dashes(to: &mut Vec<Shape>, l: &[Pos2], c: Color32, wide: f32, still: bool, ui: &Ui) {
    let time = if still { 0.0 } else { ui.ctx().request_repaint(); ui.input(|i| i.time) };
    to.extend(Shape::dashed_line_with_offset(l, Stroke::new(wide, c), &[7.0], &[6.0], -((time * 30.0) % 13.0) as f32));
}
