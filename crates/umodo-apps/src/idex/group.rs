//! One doo out of several nodes, with the wires between them.

use super::nodes::{End, Nodes, RUN, spec_of};
use super::wiring::{free, word_of};
use super::{Idex, Surface};
use egui::{Pos2, Rect, Ui, vec2};
use serde_json::Value;
use std::collections::HashMap;
use umodo_core::core;
use umodo_formats::address::Address;
use umodo_formats::doc::File;
use umodo_formats::types::common::Head;
use umodo_formats::types::doo::{Doos as Group, GoodFor, Node as One, Wire};
use umodo_formats::types::run::{Does, Input, Output, ValueSpec};
use umodo_formats::value::Kind as Of;
use umodo_host::*;

impl Idex {
    /// Saves the doos among the selected nodes as a group, and puts one node of it beside them. They stay as they are.
    pub(super) fn node_group(&mut self, ui: &Ui, cx: &mut Cx, area: Area) {
        let l: Vec<u64> = self.nodes_at(area).into_iter().filter(|k| self.nodes.all.get(k).is_some_and(|n| n.doo.is_some())).collect();
        if l.len() < 2 {
            return cx.toast("workflow", "Select the boxes of two or more nodes first");
        }
        let mut at: HashMap<u64, Pos2> = HashMap::new();
        let mut all = Rect::NOTHING;
        if let Some(Surface::Canvas(b)) = self.all.get(&area) {
            for (k, _, m) in self.nodes.pages.iter().flat_map(|s| &s.boxes) {
                let Some(i) = b.view.shown(*k).filter(|_| m.iter().any(|k| l.contains(k))) else { continue };
                all = all.union(i.r);
                at.extend(m.iter().map(|k| (*k, i.r.min)));
            }
        }
        let g = self.nodes.group(&l, &at, all.min);
        let title = g.head.title.clone().unwrap_or_default();
        let p = umodo_core::uses::free_name(&core().home.assets("doos"), &umodo_core::uses::clean(&title), ".udoos");
        let made = std::fs::create_dir_all(core().home.assets("doos")).map_err(|e| e.to_string()).and_then(|_| File::new(g).save(&p).map_err(|e| format!("{e:?}")));
        if let Err(e) = made {
            return cx.toast("circle-alert", e);
        }
        core().reload();
        let to = self.board(area).filter(|_| all.is_positive()).map(|b| b.view.free(Rect::from_min_size(all.right_top() + vec2(40.0, 0.0), vec2(380.0, 0.0))).min);
        self.add_file(ui, cx, area, &p, to);
        cx.toast("workflow", format!("\"{title}\" is a doo now, and a node of it is beside the others"));
    }
}

impl Nodes {
    fn group(&self, l: &[u64], at: &HashMap<u64, Pos2>, zero: Pos2) -> Group {
        // First those that nothing comes into from the others.
        let (mut order, mut left) = (vec![], l.to_vec());
        while !left.is_empty() {
            let i = left.iter().position(|k| !self.before(*k).iter().any(|b| left.contains(b))).unwrap_or(0);
            order.push(left.remove(i));
        }
        let titles: Vec<&str> = order.iter().map(|k| self.all[k].title.as_str()).collect();
        let title = format!("{} {} {}", titles[0], if titles.len() == 2 { "and" } else { "to" }, titles[titles.len() - 1]);
        let mut g = Group { head: Head { title: Some(title), icon: Some("workflow".into()), about: Some(titles.join(" → ")), ..Head::new("doos", 1) }, good_for: vec![GoodFor::Node], ..Default::default() };
        let mut names: HashMap<u64, String> = HashMap::new();
        for k in &order {
            let n = free(&word_of(&self.all[k].title), |s| s == "in" || s == "out" || names.values().any(|x| x == s));
            names.insert(*k, n);
        }
        let (mut nodes, mut wires) = (vec![], vec![]);
        // What comes in from outside, and how the group calls it.
        let mut from: Vec<(End, String)> = vec![];
        for k in &order {
            let n = &self.all[k];
            let mut with = n.with.clone();
            for p in n.inputs().into_iter().filter(|p| p.name != RUN || n.parts.iter().any(|x| x.0 == RUN)) {
                let to = format!("{}.{}", names[k], p.name);
                let input = |name: &str, of: ValueSpec, g: &mut Group| {
                    let name = free(&word_of(name), |s| g.inputs.iter().any(|i| i.input == s));
                    g.inputs.push(Input { input: name.clone(), value: ValueSpec { title: of.title.clone().or(Some(p.title.clone())), ..of } });
                    name
                };
                let into: Vec<End> = self.wires_to(&(*k, p.name.clone())).map(|w| self.source(&w.from)).collect();
                if into.is_empty() {
                    if !with.contains_key(&p.name) && p.of.default.is_none() {
                        wires.push(Wire { from: format!("in.{}", input(&p.name, p.of.clone(), &mut g)), to });
                    }
                    continue;
                }
                with.shift_remove(&p.name);
                for e in into {
                    if let Some(n) = names.get(&e.0) {
                        wires.push(Wire { from: format!("{n}.{}", e.1), to: to.clone() });
                        continue;
                    }
                    let known = from.iter().find(|f| f.0 == e).map(|f| f.1.clone());
                    let name = known.unwrap_or_else(|| {
                        // A control says between what one can choose, and where it stands is the usual value.
                        let control = self.all.get(&e.0).filter(|n| n.doo.is_none()).and_then(|n| n.parts.iter().find(|x| x.0 == e.1)).and_then(|x| spec_of(&x.1));
                        let name = match control {
                            Some((s, _, _)) => {
                                let title = self.port(&e, true).map(|p| p.title);
                                input(title.as_deref().unwrap_or(&e.1), ValueSpec { default: self.value(&e, 0), title: title.clone(), ..s }, &mut g)
                            }
                            None => input(&p.name, p.of.clone(), &mut g),
                        };
                        from.push((e, name.clone()));
                        name
                    });
                    wires.push(Wire { from: format!("in.{name}"), to: to.clone() });
                }
            }
            // The group lies in another folder.
            for i in n.doo.iter().flat_map(|d| &d.inputs).filter(|i| i.value.r#type == Some(Of::File)) {
                let whole = |v: &mut Value| if let Value::String(s) = v && !s.is_empty() && let Some(p) = Address::read(s).path(&n.folder, &super::lend::places) { *s = p.to_string_lossy().replace('\\', "/") };
                match with.get_mut(&i.input) { Some(Value::Array(l)) => l.iter_mut().for_each(whole), Some(v) => whole(v), None => {} }
            }
            let d = n.doo.as_ref().unwrap();
            let short = core().doos.get(&d.name).is_some_and(|x| x.path == d.path);
            let does = if short { d.name.clone() } else { d.path.to_string_lossy().replace('\\', "/") };
            let spot = at.get(k).map(|p| [(p.x - zero.x).round() as f64, (p.y - zero.y).round() as f64]);
            nodes.push(One { node: names[k].clone(), does: Some(Does::Doo(does)), with, at: spot, title: Some(n.title.clone()), ..Default::default() });
        }
        for k in &order {
            // What goes on within the group, and what goes out of it.
            let (mut inside, mut outside) = (vec![], vec![]);
            for w in &self.wires {
                let e = self.source(&w.from);
                if e.0 == *k {
                    if names.contains_key(&w.to.0) { inside.push(e.1) } else if self.all.get(&w.to.0).is_some_and(|n| n.doo.is_some()) { outside.push(e.1) }
                }
            }
            for p in self.all[k].outputs().into_iter().filter(|p| inside.is_empty() || outside.contains(&p.name)) {
                let taken = |g: &Group, s: &str| g.outputs.iter().any(|o| o.output == s);
                let word = word_of(&p.name);
                let name = if taken(&g, &word) { free(&format!("{}-{word}", names[k]), |s| taken(&g, s)) } else { word };
                wires.push(Wire { from: format!("{}.{}", names[k], p.name), to: format!("out.{name}") });
                g.outputs.push(Output { output: name, value: ValueSpec { title: Some(p.title), ..p.of } });
            }
        }
        (g.nodes, g.wires) = (nodes.into(), wires.into());
        g
    }
}
