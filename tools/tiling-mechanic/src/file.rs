//! The same tree in files, in plain words:
//!
//!   beside, stacked   panes, boxes or app areas next to each other, on top of each other
//!   row, column       the slots of one pane
//!   box, app          the heading of a box (with its level), the app of an app area
//!   anything else     a slot: what it holds
//!
//! Until 2026-12-26 a slot could hold panes again, and had one of the first two words itself. Such a file is read as panes
//! beside each other: the slots before that one are a pane, and those after it another.
//!
//! `widths` and `heights` are only there when the user set them, `sizes` when a row fits its content or a column is even.
//!
//! In a file that is one JSON value (a menu, an app's metal, a workspace) what a slot holds stands in the tree. In a
//! box or a page, where every block has a line of its own, the slots of the tree have names, and each line says its slot.
//! A page has its boxes in reading order, and its first line says how they lie if they aren't just stacked.

use crate::tmec::{At, Group, Groups, Holds, Id, Kind, Pane, Sizing, Slot, Surface};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use umodo_layout::tiling::{Child, Node, Tiling};
use umodo_layout::{Axis, Rect};

/// Shares are kept with five digits, in memory too (`Surface::round`), so that a file gives back the same pixels.
/// Otherwise a slot could come back one pixel narrower, and a text in it one line longer.
fn digits(x: f32) -> f64 {
    (x as f64 * 1e5).round() / 1e5
}

type Say<'a> = &'a mut dyn FnMut(&Surface, Id) -> Value;

pub fn write(s: &Surface) -> Value {
    let mut say = |s: &Surface, id: Id| {
        let slot = &s.slot[&id];
        let word = if s.kind.rules().groups == Groups::Apps { "area" } else { "holds" };
        let mut v = match &slot.holds {
            Holds::Content(c) => json!({ word: c }),
            Holds::Nothing => json!({}),
        };
        if slot.tall > 0.0 {
            v["height"] = json!(digits(slot.tall));
        }
        v
    };
    match s.kind.rules().groups {
        Groups::Apps => {
            let mut v = tree(s, At::Groups, &s.groups.root, &mut say);
            let full = s.kind == Kind::FullWindow;
            v["size"] = if full { json!(s.normal) } else { json!([s.w, s.h]) };
            if full {
                v["maximized"] = json!(true);
            }
            v
        }
        Groups::Boxes => tree(s, At::Groups, &s.groups.root, &mut say),
        Groups::One => {
            let (g, group) = s.group.iter().next().unwrap();
            let mut v = tree(s, At::Group(*g), &group.panes.root, &mut say);
            v["width"] = json!(s.w);
            v
        }
    }
}

fn tree(s: &Surface, at: At, node: &Node, say: Say) -> Value {
    match node {
        Node::Leaf(id) => match at {
            At::Groups => {
                let group = &s.group[id];
                let mut v = tree(s, At::Group(*id), &group.panes.root, say);
                if s.kind.rules().groups == Groups::Apps {
                    v["app"] = json!(group.title);
                } else {
                    v["box"] = json!(group.title);
                    v["level"] = json!(group.level);
                }
                v
            }
            At::Line(_) => say(s, *id),
            At::Group(_) => {
                let pane = &s.pane[id];
                let mut v = tree(s, At::Line(*id), &pane.line.root, say);
                match (&pane.line.root, pane.sizing) {
                    (Node::Split { axis: Axis::Vertical, .. }, Sizing::Fit) => v["sizes"] = json!("fit"),
                    (Node::Split { axis: Axis::Horizontal, .. }, Sizing::Even) => v["sizes"] = json!("even"),
                    _ => {}
                }
                v
            }
        },
        Node::Split { axis, children } => {
            let word = match (at, axis) {
                (At::Line(_), Axis::Vertical) => "row",
                (At::Line(_), Axis::Horizontal) => "column",
                (_, Axis::Vertical) => "beside",
                (_, Axis::Horizontal) => "stacked",
            };
            let list: Vec<Value> = children.iter().map(|c| tree(s, at, &c.node, say)).collect();
            let mut v = json!({ word: list });
            // Not written: equal shares, those that fit the content, and heights that follow from it.
            let by_content = *axis == Axis::Horizontal && s.kind.rules().tall_as_content;
            let by_fit = matches!(at, At::Line(p) if s.pane[&p].sizing == Sizing::Fit);
            if !by_content && !by_fit && children.iter().any(|c| c.frac != 1.0 / children.len() as f32) {
                let shares: Vec<f64> = children.iter().map(|c| digits(c.frac)).collect();
                v[if *axis == Axis::Vertical { "widths" } else { "heights" }] = json!(shares);
            }
            v
        }
    }
}

/// How the boxes of a page lie, by their names.
fn boxes(node: &Node) -> Value {
    match node {
        Node::Leaf(id) => json!(box_name(*id)),
        Node::Split { axis, children } => {
            let list: Vec<Value> = children.iter().map(|c| boxes(&c.node)).collect();
            if *axis == Axis::Horizontal {
                return json!({ "stacked": list });
            }
            let mut v = json!({ "beside": list });
            if children.iter().any(|c| c.frac != 1.0 / children.len() as f32) {
                v["widths"] = json!(children.iter().map(|c| digits(c.frac)).collect::<Vec<_>>());
            }
            v
        }
    }
}

fn box_name(id: Id) -> String {
    format!("b{id}")
}

/// A page or a box as lines.
pub fn write_lines(s: &Surface) -> Vec<Value> {
    let order = s.groups.leaves();
    if s.kind.rules().groups != Groups::Boxes {
        return box_lines(s, order[0]);
    }
    let mut first = json!({ "umodo": "stak/1" });
    // Boxes that are only stacked need no more than their order.
    if matches!(&s.groups.root, Node::Split { children, .. } if children.iter().any(|c| matches!(c.node, Node::Split { .. }))) || matches!(s.groups.root, Node::Split { axis: Axis::Vertical, .. }) {
        first["boxes"] = boxes(&s.groups.root);
    }
    let mut out = vec![first];
    for g in order {
        let group = &s.group[&g];
        out.push(json!({ "box": group.title, "id": box_name(g), "level": group.level }));
        out.extend(box_lines(s, g));
    }
    out
}

/// What is in one box. Single slots on top of each other need no line for the tree; anything else gets one, `panes`, and
/// the lines after it say which of its slots they are in. No name comes twice in a box: if a `panes` line is lost, its
/// lines would otherwise land in the panes before it.
fn box_lines(s: &Surface, group: Id) -> Vec<Value> {
    let root = &s.group[&group].panes.root;
    let groups: Vec<&Node> = match root {
        Node::Split { axis: Axis::Horizontal, children } => children.iter().map(|c| &c.node).collect(),
        one => vec![one],
    };
    let block = |slot: &Slot| match &slot.holds {
        Holds::Content(c) if c == "text" => json!({ "text": "..." }),
        Holds::Content(c) => json!({ "embed": c }),
        Holds::Nothing => json!({}),
    };
    let mut out = vec![];
    let mut names = 0;
    for g in groups {
        let single = match g {
            Node::Leaf(p) => match &s.pane[p].line.root {
                Node::Leaf(id) => Some(*id),
                _ => None,
            },
            _ => None,
        };
        if let Some(id) = single {
            let slot = &s.slot[&id];
            let mut v = block(slot);
            if slot.holds == Holds::Nothing {
                v["empty"] = json!(true);
            }
            if slot.tall > 0.0 {
                v["height"] = json!(digits(slot.tall));
            }
            out.push(v);
            continue;
        }
        let mut named: Vec<(String, Id)> = vec![];
        let mut say = |_: &Surface, id: Id| {
            let name = name(names);
            names += 1;
            named.push((name.clone(), id));
            json!(name)
        };
        let panes = tree(s, At::Group(group), g, &mut say);
        out.push(json!({ "panes": panes }));
        for (name, id) in named {
            let slot = &s.slot[&id];
            let mut v = block(slot);
            if slot.holds == Holds::Nothing && slot.tall == 0.0 {
                continue; // an empty slot is one that no line speaks of
            }
            v["slot"] = json!(name);
            if slot.tall > 0.0 {
                v["height"] = json!(digits(slot.tall));
            }
            out.push(v);
        }
    }
    out
}

/// One file per surface: the page as lines, a menu and a window in one piece.
const FILES: [&str; 3] = ["menu.json", "page.stak", "window.json"];

pub fn save(folder: &std::path::Path, all: &[&Surface]) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    for (s, name) in all.iter().zip(FILES) {
        let text = if name.ends_with(".stak") { write_lines(s).iter().map(|l| format!("{l}\n")).collect() } else { format!("{:#}\n", write(s)) };
        std::fs::write(folder.join(name), text).map_err(|e| format!("{name}: {e}"))?;
    }
    Ok(())
}

/// As wide as those that are there now, where the file doesn't say it.
pub fn open(folder: &std::path::Path, all: &[&Surface]) -> Result<Vec<Surface>, String> {
    all.iter().zip(FILES).map(|(s, name)| {
        let text = std::fs::read_to_string(folder.join(name)).map_err(|e| format!("{name}: {e}"))?;
        if name.ends_with(".stak") {
            let lines: Vec<Value> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
            return read_lines(s.kind, s.w, &lines);
        }
        let v = serde_json::from_str::<Value>(&text).map_err(|e| format!("{name}: {e}"))?;
        let kind = match s.kind {
            Kind::Window | Kind::FullWindow => if v["maximized"] == json!(true) { Kind::FullWindow } else { Kind::Window },
            kind => kind,
        };
        // A menu that has grown sideways is wider than the one that is there now.
        read(kind, v["width"].as_f64().map_or(s.w, |w| w as f32), &v)
    }).collect()
}

fn name(n: usize) -> String {
    let letter = (b'a' + (n % 26) as u8) as char;
    if n < 26 { letter.to_string() } else { format!("{letter}{}", n / 26) }
}

struct Reader {
    s: Surface,
    next: Id,
    /// The slots of a `panes` line, by their names.
    named: BTreeMap<String, Id>,
}

fn empty(kind: Kind, w: f32) -> Reader {
    let mut s = Surface::new(kind, w, 100.0);
    s.group = BTreeMap::new();
    s.pane = BTreeMap::new();
    s.slot = BTreeMap::new();
    Reader { s, next: 1, named: BTreeMap::new() }
}

pub fn read(kind: Kind, w: f32, v: &Value) -> Result<Surface, String> {
    let mut r = empty(kind, w);
    match kind.rules().groups {
        Groups::Apps => {
            let size = v["size"].as_array().ok_or("a window has a size")?;
            r.s.w = size[0].as_f64().unwrap_or(800.0) as f32;
            r.s.h = size[1].as_f64().unwrap_or(600.0) as f32;
            r.s.normal = [r.s.w, r.s.h];
            r.s.groups = Tiling { root: r.node(v, true)? };
        }
        Groups::Boxes => r.s.groups = Tiling { root: r.node(v, true)? },
        Groups::One => {
            let root = r.node(v, false)?;
            let g = r.group(root, "", 1);
            r.s.groups = Tiling::single(g);
        }
    }
    r.done()
}

pub fn read_lines(kind: Kind, w: f32, lines: &[Value]) -> Result<Surface, String> {
    let mut r = empty(kind, w);
    if kind.rules().groups != Groups::Boxes {
        let root = r.panes(lines)?;
        let g = r.group(root, "", 1);
        r.s.groups = Tiling::single(g);
        return r.done();
    }
    // Lines before the first box are a box too, so that nothing is lost with its line.
    let mut order: Vec<(String, Id)> = vec![];
    let mut from = 0;
    while from < lines.len() {
        let head = lines[from].get("box").map(|_| &lines[from]);
        let to = (from + 1..lines.len()).find(|n| lines[*n].get("box").is_some()).unwrap_or(lines.len());
        let inside: Vec<Value> = lines[from + head.is_some() as usize..to].iter().filter(|v| v.get("umodo").is_none()).cloned().collect();
        from = to;
        if head.is_none() && inside.is_empty() {
            continue;
        }
        let root = if inside.is_empty() { r.panes(&[json!({})])? } else { r.panes(&inside)? };
        let word = |w: &str| head.and_then(|h| h.get(w));
        let g = r.group(root, word("box").and_then(Value::as_str).unwrap_or(""), word("level").and_then(Value::as_u64).unwrap_or(1) as usize);
        order.push((word("id").and_then(Value::as_str).unwrap_or("").into(), g));
    }
    let mut tiling = lines.iter().find_map(|v| v.get("boxes")).and_then(|v| r.lie(v, &order)).map(|root| Tiling { root });
    // One that the first line doesn't name goes below the box before it.
    for (n, (_, g)) in order.iter().enumerate() {
        match &mut tiling {
            None => tiling = Some(Tiling::single(*g)),
            Some(t) if t.contains(*g) => {}
            Some(t) => {
                let (by, first) = if n > 0 { (order[n - 1].1, false) } else { (t.leaves()[0], true) };
                t.split(by, Axis::Horizontal, *g, first, 0.5).unwrap();
            }
        }
    }
    r.s.groups = tiling.ok_or("a page has at least one box")?;
    r.s.groups.normalize();
    r.done()
}

impl Reader {
    fn id(&mut self) -> Id {
        self.next += 1;
        self.next - 1
    }

    fn group(&mut self, root: Node, title: &str, level: usize) -> Id {
        let g = self.id();
        self.s.group.insert(g, Group { panes: Tiling { root }, title: title.into(), level });
        g
    }

    /// How the boxes lie. Names that no box has are left out.
    fn lie(&self, v: &Value, order: &[(String, Id)]) -> Option<Node> {
        if let Some(name) = v.as_str() {
            return order.iter().find(|(n, _)| n == name).map(|(_, g)| Node::Leaf(*g));
        }
        let (list, axis) = v.get("beside").map(|l| (l, Axis::Vertical)).or(v.get("stacked").map(|l| (l, Axis::Horizontal)))?;
        let list = list.as_array()?;
        let widths = v.get("widths").and_then(Value::as_array).filter(|w| w.len() == list.len());
        let mut children: Vec<Child> = list.iter().enumerate().filter_map(|(n, v)| {
            let frac = widths.and_then(|w| w[n].as_f64()).unwrap_or(1.0 / list.len() as f64) as f32;
            Some(Child { frac, node: self.lie(v, order)? })
        }).collect();
        match children.len() {
            0 | 1 => children.pop().map(|c| c.node),
            n => {
                if n < list.len() {
                    let sum: f32 = children.iter().map(|c| c.frac).sum();
                    children.iter_mut().for_each(|c| c.frac /= sum);
                }
                Some(Node::Split { axis, children })
            }
        }
    }

    /// The lines of one box.
    fn panes(&mut self, lines: &[Value]) -> Result<Node, String> {
        self.named.clear();
        let mut groups: Vec<Node> = vec![];
        for v in lines {
            if let Some(panes) = v.get("panes") {
                groups.push(self.node(panes, false)?);
                continue;
            }
            let holds = if v.get("text").is_some() {
                Holds::Content("text".into())
            } else {
                v.get("embed").and_then(Value::as_str).map_or(Holds::Nothing, |c| Holds::Content(c.into()))
            };
            let mut slot = Slot { holds, tall: v["height"].as_f64().unwrap_or(0.0) as f32, look: 0 };
            let named = v.get("slot").and_then(Value::as_str).and_then(|n| self.named.get(n)).copied();
            match named.filter(|id| self.s.slot[id].holds == Holds::Nothing) {
                Some(id) => {
                    slot.look = id;
                    self.s.slot.insert(id, slot);
                }
                // Past the panes, or their line is lost: a pane of its own.
                None => {
                    let (id, p) = (self.id(), self.id());
                    slot.look = id;
                    self.s.slot.insert(id, slot);
                    self.s.pane.insert(p, Pane { line: Tiling::single(id), sizing: Sizing::Even });
                    groups.push(Node::Leaf(p));
                }
            }
        }
        let n = groups.len() as f32;
        Ok(match groups.len() {
            0 => return Err("a box has at least one line".into()),
            1 => groups.pop().unwrap(),
            _ => Node::Split { axis: Axis::Horizontal, children: groups.into_iter().map(|node| Child { frac: 1.0 / n, node }).collect() },
        })
    }

    fn done(self) -> Result<Surface, String> {
        let mut s = self.s;
        s.set_next(self.next);
        s.group.values_mut().for_each(|g| g.panes.normalize());
        s.freshen();
        if s.kind.rules().groups == Groups::Boxes && s.covers().is_err() {
            // A file that lost a line can have a box where it is too narrow for what it holds. All of them on top of each
            // other always have room.
            let all = s.groups.leaves();
            let frac = 1.0 / all.len() as f32;
            s.groups.root = Node::Split { axis: Axis::Horizontal, children: all.into_iter().map(|g| Child { frac, node: Node::Leaf(g) }).collect() };
            s.groups.normalize();
            s.freshen();
        }
        s.check()?;
        Ok(s)
    }

    fn list(&mut self, o: &Map<String, Value>, word: &str, mut each: impl FnMut(&mut Reader, &Value) -> Result<Node, String>) -> Result<Vec<Child>, String> {
        let list = o[word].as_array().filter(|l| !l.is_empty()).ok_or(format!("{word} needs a list"))?;
        let shares = o.get("widths").or(o.get("heights")).and_then(Value::as_array).filter(|s| s.len() == list.len());
        let mut out = vec![];
        for (n, v) in list.iter().enumerate() {
            let frac = shares.and_then(|s| s[n].as_f64()).unwrap_or(1.0 / list.len() as f64) as f32;
            out.push(Child { frac, node: each(self, v)? });
        }
        let sum: f32 = out.iter().map(|c| c.frac).sum();
        if (sum - 1.0).abs() > 1e-4 {
            out.iter_mut().for_each(|c| c.frac /= sum); // written by hand
        }
        Ok(out)
    }

    /// Boxes, app areas or panes.
    fn node(&mut self, v: &Value, outer: bool) -> Result<Node, String> {
        let none = Map::new();
        let o = v.as_object().unwrap_or(&none);
        if let Some(title) = o.get("app").or(o.get("box")).filter(|_| outer) {
            let root = self.node(v, false)?;
            let level = o.get("level").and_then(Value::as_u64).unwrap_or(1) as usize;
            return Ok(Node::Leaf(self.group(root, title.as_str().unwrap_or(""), level)));
        }
        for (word, axis) in [("beside", Axis::Vertical), ("stacked", Axis::Horizontal)] {
            if o.contains_key(word) {
                return Ok(Node::Split { axis, children: self.list(o, word, |r, v| r.node(v, outer))? });
            }
        }
        if o.contains_key("row") {
            let sizing = if o.contains_key("widths") { Sizing::Hand } else if o.get("sizes") == Some(&json!("fit")) { Sizing::Fit } else { Sizing::Even };
            return self.line(o, "row", Axis::Vertical, sizing);
        }
        if o.contains_key("column") {
            let sizing = if o.get("sizes") == Some(&json!("even")) { Sizing::Even } else { Sizing::Fit };
            return self.line(o, "column", Axis::Horizontal, sizing);
        }
        let root = self.slot(v);
        Ok(self.pane(root, Sizing::Even))
    }

    fn pane(&mut self, root: Node, sizing: Sizing) -> Node {
        let p = self.id();
        self.s.pane.insert(p, Pane { line: Tiling { root }, sizing });
        Node::Leaf(p)
    }

    /// A pane with a row or column of slots. If one of them holds panes, as in older files, it is several panes.
    fn line(&mut self, o: &Map<String, Value>, word: &str, axis: Axis, sizing: Sizing) -> Result<Node, String> {
        let holds_panes = |v: &Value| ["beside", "stacked", "row", "column"].iter().any(|w| v.get(*w).is_some());
        let panes: Vec<bool> = o[word].as_array().map_or(vec![], |l| l.iter().map(holds_panes).collect());
        let all = self.list(o, word, |r, v| if holds_panes(v) { r.node(v, false) } else { Ok(r.slot(v)) })?;
        if !panes.contains(&true) {
            return Ok(self.pane(Node::Split { axis, children: all }, sizing));
        }
        let mut out: Vec<Child> = vec![];
        let mut slots: Vec<Child> = vec![];
        for (c, inner) in all.into_iter().map(Some).chain([None]).zip(panes.into_iter().chain([true])) {
            if inner && !slots.is_empty() {
                let frac: f32 = slots.iter().map(|c| c.frac).sum();
                slots.iter_mut().for_each(|c| c.frac /= frac);
                let node = if slots.len() == 1 { self.pane(slots.pop().unwrap().node, Sizing::Even) } else { self.pane(Node::Split { axis, children: std::mem::take(&mut slots) }, sizing) };
                out.push(Child { frac, node });
            }
            if let Some(c) = c {
                if inner { out.push(c) } else { slots.push(c) }
            }
        }
        Ok(if out.len() == 1 { out.pop().unwrap().node } else { Node::Split { axis, children: out } })
    }

    fn slot(&mut self, v: &Value) -> Node {
        let holds = v.get("holds").or(v.get("area")).and_then(Value::as_str).map_or(Holds::Nothing, |c| Holds::Content(c.into()));
        let id = self.id();
        if let Some(name) = v.as_str() {
            self.named.insert(name.into(), id);
        }
        self.s.slot.insert(id, Slot { holds, tall: v.get("height").and_then(Value::as_f64).unwrap_or(0.0) as f32, look: id });
        Node::Leaf(id)
    }
}

/// The headings and levels of the boxes, in reading order.
pub fn outline(s: &Surface) -> Vec<(String, usize)> {
    s.groups.leaves().iter().map(|g| (s.group[g].title.clone(), s.group[g].level)).collect()
}

/// Where everything is and what it holds, whatever the ids are: to compare two surfaces.
pub fn seen(s: &Surface) -> Vec<(Rect, String)> {
    s.place().slots.iter().map(|(id, r)| (*r, match &s.slot[id].holds {
        Holds::Nothing => String::new(),
        Holds::Content(c) => c.clone(),
    })).collect()
}
