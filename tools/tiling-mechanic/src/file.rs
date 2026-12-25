//! The same tree in files, in plain words:
//!
//!   beside, stacked   panes (or app areas) next to each other, on top of each other
//!   row, column       the slots of one pane
//!   anything else     a slot: what it holds. A slot that holds panes again has one of the four words itself.
//!
//! `widths` and `heights` are only there when the user set them, `sizes` when a row fits its content or a column is even.
//!
//! In a file that is one JSON value (a menu, an app's metal, a workspace) what a slot holds stands in the tree. In a
//! box, where every block has a line of its own, the slots of the tree have names, and each line says its slot.

use crate::tmec::{At, Holds, Id, Kind, Pane, Sizing, Slot, Surface};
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
        let word = if s.kind.rules().apps { "area" } else { "holds" };
        let mut v = match &slot.holds {
            Holds::Content(c) => json!({ word: c }),
            _ => json!({}),
        };
        if slot.tall > 0.0 {
            v["height"] = json!(digits(slot.tall));
        }
        v
    };
    if s.kind.rules().apps {
        let mut v = tree(s, At::Apps, &s.apps.root, &mut say);
        v["size"] = json!([s.w, s.h]);
        v
    } else {
        tree(s, At::App(s.apps.leaves()[0]), &s.app.values().next().unwrap().root, &mut say)
    }
}

fn tree(s: &Surface, at: At, node: &Node, say: Say) -> Value {
    match node {
        Node::Leaf(id) => match at {
            At::Apps => {
                let mut v = tree(s, At::App(*id), &s.app[id].root, say);
                v["app"] = json!(app_name(*id));
                v
            }
            At::Line(_) => match &s.slot[id].holds {
                Holds::Panes(t) => tree(s, At::Inside(*id), &t.root, say),
                _ => say(s, *id),
            },
            _ => {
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

pub fn app_name(id: Id) -> &'static str {
    ["Explorer", "Stax", "Idex", "Curator"][id as usize % 4]
}

/// A box as lines. Single slots on top of each other need no line for the tree; anything else gets one, `panes`, and
/// the lines after it say which of its slots they are in. No name comes twice in a box: if a `panes` line is lost, its
/// lines would otherwise land in the panes before it.
pub fn write_lines(s: &Surface) -> Vec<Value> {
    let app = s.apps.leaves()[0];
    let root = &s.app[&app].root;
    let groups: Vec<&Node> = match root {
        Node::Split { axis: Axis::Horizontal, children } => children.iter().map(|c| &c.node).collect(),
        one => vec![one],
    };
    let block = |slot: &Slot| match &slot.holds {
        Holds::Content(c) if c == "text" => json!({ "text": "..." }),
        Holds::Content(c) => json!({ "embed": c }),
        _ => json!({}),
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
        let panes = tree(s, At::App(app), g, &mut say);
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
    s.app = BTreeMap::new();
    s.pane = BTreeMap::new();
    s.slot = BTreeMap::new();
    Reader { s, next: 1, named: BTreeMap::new() }
}

pub fn read(kind: Kind, w: f32, v: &Value) -> Result<Surface, String> {
    let mut r = empty(kind, w);
    if kind.rules().apps {
        let size = v["size"].as_array().ok_or("a window has a size")?;
        r.s.w = size[0].as_f64().unwrap_or(800.0) as f32;
        r.s.h = size[1].as_f64().unwrap_or(600.0) as f32;
        r.s.apps = Tiling { root: r.node(v, true)? };
    } else {
        let root = r.node(v, false)?;
        r.only_app(root);
    }
    r.done()
}

pub fn read_lines(kind: Kind, w: f32, lines: &[Value]) -> Result<Surface, String> {
    let mut r = empty(kind, w);
    let mut groups: Vec<Node> = vec![];
    for v in lines {
        if let Some(panes) = v.get("panes") {
            groups.push(r.node(panes, false)?);
            continue;
        }
        let holds = if v.get("text").is_some() {
            Holds::Content("text".into())
        } else {
            v.get("embed").and_then(Value::as_str).map_or(Holds::Nothing, |c| Holds::Content(c.into()))
        };
        let slot = Slot { holds, tall: v["height"].as_f64().unwrap_or(0.0) as f32 };
        let named = v.get("slot").and_then(Value::as_str).and_then(|n| r.named.get(n)).copied();
        match named.filter(|id| r.s.slot[id].holds == Holds::Nothing) {
            Some(id) => {
                r.s.slot.insert(id, slot);
            }
            // Past the panes, or their line is lost: a pane of its own.
            None => {
                let (id, p) = (r.id(), r.id());
                r.s.slot.insert(id, slot);
                r.s.pane.insert(p, Pane { line: Tiling::single(id), sizing: Sizing::Even });
                groups.push(Node::Leaf(p));
            }
        }
    }
    let n = groups.len() as f32;
    let root = match groups.len() {
        0 => return Err("a box has at least one line".into()),
        1 => groups.pop().unwrap(),
        _ => Node::Split { axis: Axis::Horizontal, children: groups.into_iter().map(|node| Child { frac: 1.0 / n, node }).collect() },
    };
    r.only_app(root);
    r.done()
}

impl Reader {
    fn id(&mut self) -> Id {
        self.next += 1;
        self.next - 1
    }

    fn only_app(&mut self, root: Node) {
        let a = self.id();
        self.s.app.insert(a, Tiling { root });
        self.s.apps = Tiling::single(a);
    }

    fn done(self) -> Result<Surface, String> {
        let mut s = self.s;
        s.set_next(self.next);
        s.freshen();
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

    /// App areas or panes.
    fn node(&mut self, v: &Value, apps: bool) -> Result<Node, String> {
        let none = Map::new();
        let o = v.as_object().unwrap_or(&none);
        if apps && o.contains_key("app") {
            let root = self.node(v, false)?;
            let a = self.id();
            self.s.app.insert(a, Tiling { root });
            return Ok(Node::Leaf(a));
        }
        for (word, axis) in [("beside", Axis::Vertical), ("stacked", Axis::Horizontal)] {
            if o.contains_key(word) {
                return Ok(Node::Split { axis, children: self.list(o, word, |r, v| r.node(v, apps))? });
            }
        }
        let (root, sizing) = if o.contains_key("row") {
            let sizing = if o.contains_key("widths") { Sizing::Hand } else if o.get("sizes") == Some(&json!("fit")) { Sizing::Fit } else { Sizing::Even };
            (Node::Split { axis: Axis::Vertical, children: self.list(o, "row", |r, v| r.slot(v))? }, sizing)
        } else if o.contains_key("column") {
            let sizing = if o.get("sizes") == Some(&json!("even")) { Sizing::Even } else { Sizing::Fit };
            (Node::Split { axis: Axis::Horizontal, children: self.list(o, "column", |r, v| r.slot(v))? }, sizing)
        } else {
            (self.slot(v)?, Sizing::Even)
        };
        let p = self.id();
        self.s.pane.insert(p, Pane { line: Tiling { root }, sizing });
        Ok(Node::Leaf(p))
    }

    fn slot(&mut self, v: &Value) -> Result<Node, String> {
        let inner = ["beside", "stacked", "row", "column"].iter().any(|w| v.get(*w).is_some());
        let holds = if inner {
            Holds::Panes(Tiling { root: self.node(v, false)? })
        } else {
            v.get("holds").or(v.get("area")).and_then(Value::as_str).map_or(Holds::Nothing, |c| Holds::Content(c.into()))
        };
        let id = self.id();
        if let Some(name) = v.as_str() {
            self.named.insert(name.into(), id);
        }
        self.s.slot.insert(id, Slot { holds, tall: v.get("height").and_then(Value::as_f64).unwrap_or(0.0) as f32 });
        Ok(Node::Leaf(id))
    }
}

/// Where everything is and what it holds, whatever the ids are: to compare two surfaces.
pub fn seen(s: &Surface) -> Vec<(Rect, String)> {
    s.place().slots.iter().map(|(id, r)| (*r, match &s.slot[id].holds {
        Holds::Nothing => String::new(),
        Holds::Content(c) => c.clone(),
        Holds::Panes(_) => "panes".into(),
    })).collect()
}
