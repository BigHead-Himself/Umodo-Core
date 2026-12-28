//! A standard menu in the editor: how its panes and slots lie is a surface of the tiling mechanic, and what is in the slots
//! is kept beside it.

use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use tmec::{Id, Kind, Measure, Op, Placed, Surface};
use umodo_formats::types::metal::{Layout, Part, Tiles, WAYS, is_pane};

/// How wide each content would like to be, and how high it is.
type Sizes = Arc<Mutex<BTreeMap<String, (f32, f32)>>>;

pub struct Tower {
    pub s: Surface,
    /// What the slots hold, by the word that the surface knows it by.
    pub parts: BTreeMap<String, Part>,
    /// What is said about panes, such as their titles, by their word and the first slot in them.
    said: BTreeMap<String, Map<String, Value>>,
    pub sizes: Sizes,
    next: usize,
}

/// What the surface itself says about a pane.
const OWN: [&str; 6] = ["row", "column", "beside", "stacked", "widths", "sizes"];

impl Tower {
    pub fn read(t: &Tiles<Part>, wide: f32, row: f32) -> Result<Tower, String> {
        let mut me = Tower { s: Surface::new(Kind::Menu, wide, 60.0), parts: BTreeMap::new(), said: BTreeMap::new(), sizes: Default::default(), next: 0 };
        let v = serde_json::to_value(t).map_err(|e| e.to_string())?;
        let (v, _) = me.take(v)?;
        let mut s = tmec::file::read(Kind::Menu, wide, &v)?;
        let sizes = me.sizes.clone();
        s.measure = Measure::new(move |_, with, _| sizes.lock().unwrap().get(with).copied().unwrap_or((if with.is_empty() { 60.0 } else { 90.0 }, row)));
        s.settle();
        me.s = s;
        Ok(me)
    }

    fn word(&mut self, p: Part) -> String {
        self.next += 1;
        let k = format!("s{}", self.next);
        self.parts.insert(k.clone(), p);
        k
    }

    /// Slots become words. The second value is the first slot in it.
    fn take(&mut self, v: Value) -> Result<(Value, String), String> {
        if !is_pane(&v) {
            let mut p: Part = serde_json::from_value(v).map_err(|e| e.to_string())?;
            let high = p.more.height.take();
            let k = self.word(p.clone());
            let mut o = if p == Part::default() { json!({}) } else { json!({"holds": k}) };
            if let Some(h) = high {
                o["height"] = json!(h);
            }
            return Ok((o, k));
        }
        let Value::Object(m) = v else { return Err("a pane is an object".into()) };
        let (mut out, mut said, mut first) = (Map::new(), Map::new(), String::new());
        let mut word = "";
        for (k, x) in m {
            if let Some(w) = WAYS.iter().find(|w| **w == k) {
                word = w;
                let mut l = vec![];
                for x in x.as_array().cloned().unwrap_or_default() {
                    let (v, f) = self.take(x)?;
                    if first.is_empty() {
                        first = f;
                    }
                    l.push(v);
                }
                if l.is_empty() {
                    l.push(json!({}));
                }
                // One alone is a slot of its own.
                if l.len() == 1 && said.is_empty() {
                    return Ok((l.remove(0), first));
                }
                out.insert(k, Value::Array(l));
            } else if OWN.contains(&k.as_str()) {
                out.insert(k, x);
            } else {
                said.insert(k, x);
            }
        }
        if !said.is_empty() {
            self.said.insert(format!("{word}:{first}"), said);
        }
        Ok((Value::Object(out), first))
    }

    /// The slots in reading order.
    pub fn slots(&self) -> Vec<Id> {
        self.s.groups.leaves().into_iter().flat_map(|g| self.s.group[&g].panes.leaves()).flat_map(|p| self.s.pane[&p].line.leaves()).collect()
    }

    pub fn key(&self, id: Id) -> Option<&str> {
        match &self.s.slot.get(&id)?.holds {
            tmec::Holds::Content(k) => Some(k),
            tmec::Holds::Nothing => None,
        }
    }

    pub fn part(&self, id: Id) -> Part {
        self.key(id).and_then(|k| self.parts.get(k)).cloned().unwrap_or_default()
    }

    /// As the file has it, and the path of each slot in there.
    pub fn write(&self) -> (Tiles<Part>, Vec<(Id, String)>) {
        let mut v = tmec::file::write(&self.s);
        if let Some(m) = v.as_object_mut() {
            m.remove("width");
        }
        let mut first = String::new();
        self.give(&mut v, &mut first);
        let t: Tiles<Part> = serde_json::from_value(v).unwrap_or_default();
        let l = self.slots().into_iter().zip(t.slots()).map(|(id, (p, _))| (id, format!("/layout{p}"))).collect();
        (t, l)
    }

    fn give(&self, v: &mut Value, first: &mut String) {
        for w in WAYS {
            let Some(l) = v.get_mut(w).and_then(Value::as_array_mut) else { continue };
            for (n, x) in l.iter_mut().enumerate() {
                let mut f = String::new();
                self.give(x, &mut f);
                if n == 0 {
                    *first = f;
                }
            }
            if let (Some(s), Some(m)) = (self.said.get(&format!("{w}:{first}")), v.as_object_mut()) {
                m.extend(s.clone());
            }
            return;
        }
        let k = v.get("holds").and_then(Value::as_str).unwrap_or("").to_string();
        let high = v.get("height").cloned();
        let mut o = self.parts.get(&k).and_then(|p| serde_json::to_value(p).ok()).unwrap_or(json!({}));
        if let Some(h) = high {
            o["height"] = h;
        }
        *first = k;
        *v = o;
    }

    /// A change, and the slot that is new by it.
    pub fn apply(&mut self, op: &Op) -> Result<Option<Id>, String> {
        let was = self.slots();
        self.s.apply(op).map_err(|e| match e {
            tmec::No::TooSmall => "There isn't enough room for that",
            tmec::No::TooMuchWouldGo => "More than one slot would have to go",
            tmec::No::Crossed => "What is left couldn't be divided any more",
            _ => "That isn't possible here",
        })?;
        // What was pasted is a copy, which can be changed by itself.
        let mut seen: Vec<String> = vec![];
        for id in self.slots() {
            let Some(k) = self.key(id).map(str::to_string) else { continue };
            if seen.contains(&k) {
                let p = self.parts.get(&k).cloned().unwrap_or_default();
                let size = self.sizes.lock().unwrap().get(&k).copied();
                let new = self.word(p);
                if let Some(s) = size {
                    self.sizes.lock().unwrap().insert(new.clone(), s);
                }
                self.s.slot.get_mut(&id).unwrap().holds = tmec::Holds::Content(new);
            } else {
                seen.push(k);
            }
        }
        Ok(self.slots().into_iter().find(|s| !was.contains(s)))
    }

    /// The surface knows the words of what is copied, and another one doesn't.
    pub fn lend(&mut self, from: &BTreeMap<String, Part>, clip: &tmec::Clip) -> tmec::Clip {
        let mut c = clip.clone();
        for s in c.from.slot.values_mut() {
            if let tmec::Holds::Content(k) = &s.holds {
                let p = from.get(k).cloned().unwrap_or_default();
                s.holds = tmec::Holds::Content(self.word(p));
            }
        }
        c
    }

    /// Tells the surface how large things are. True: something moved.
    pub fn measured(&mut self, l: &[(String, f32, f32)]) -> bool {
        let mut changed = false;
        {
            let mut s = self.sizes.lock().unwrap();
            for (k, w, h) in l {
                let now = (w.round(), h.ceil());
                if s.get(k).is_none_or(|x| (x.0 - now.0).abs() > 0.5 || (x.1 - now.1).abs() > 0.5) {
                    s.insert(k.clone(), now);
                    changed = true;
                }
            }
        }
        if changed {
            self.s.settle();
        }
        changed
    }

    pub fn place(&self) -> Placed {
        self.s.place()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use umodo_formats::types::menu::Menu;

    /// A menu that is read and written again is the same.
    #[test]
    fn menus_go_through_unchanged() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../umodo-core/assets/menus");
        let mut n = 0;
        for f in std::fs::read_dir(folder).unwrap() {
            let p = f.unwrap().path();
            let m: Menu = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
            let Some(l) = &m.layout else { continue };
            let t = Tower::read(l, 300.0, 24.0).unwrap();
            let (back, paths) = t.write();
            assert_eq!(serde_json::to_value(&back).unwrap(), serde_json::to_value(l).unwrap(), "{p:?}");
            let v = serde_json::to_value(&m).unwrap();
            for (id, path) in &paths {
                assert_eq!(v.pointer(path).cloned().unwrap(), serde_json::to_value(t.part(*id)).unwrap(), "{p:?} {path}");
            }
            n += 1;
        }
        assert!(n > 5);
    }

    #[test]
    fn what_is_said_about_panes_stays() {
        let v = json!({"stacked": [{"row": [{"button": "A"}, {}], "title": "Two", "look": ["raised"], "widths": [0.7, 0.3]}, {"button": "B", "height": 50.0}]});
        let t: Tiles<Part> = serde_json::from_value(v.clone()).unwrap();
        let mut w = Tower::read(&t, 200.0, 24.0).unwrap();
        assert_eq!(serde_json::to_value(w.write().0).unwrap(), v);
        // Another slot in the row, and the pane still has its title.
        let ids = w.slots();
        let new = w.apply(&Op::Add { by: tmec::Target::Slot(ids[0]), side: tmec::Edge::Right }).unwrap();
        assert!(new.is_some());
        let v = serde_json::to_value(w.write().0).unwrap();
        assert_eq!((v["stacked"][0]["title"].clone(), v["stacked"][0]["row"].as_array().unwrap().len()), (json!("Two"), 3), "{v}");
        assert_eq!(w.write().1.iter().map(|x| x.1.clone()).collect::<Vec<_>>(), ["/layout/stacked/0/row/0", "/layout/stacked/0/row/1", "/layout/stacked/0/row/2", "/layout/stacked/1"]);
    }
}
