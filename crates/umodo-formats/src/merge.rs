//! Changing a file without losing what this version doesn't know, and joining changes made on two devices.
//!
//! Both are the same thing, a three-way merge of JSON:
//!
//! * **Saving.** An app reads a file into its own types, which know only this version's keys, changes them, and saves.
//!   `ours` is the file as it is on disk (with keys of newer versions and of plugins), `base` is what the app read out
//!   of it, `theirs` is what the app has now. The result is the file with just the app's change in it, every unknown
//!   key kept, in the order it was in. That is [`patch`].
//! * **Syncing.** `base` is the last copy both devices had (`\local\sync`), `ours` and `theirs` are the two files.
//!   That is [`merge`].
//!
//! Things in lists are matched by what they are, not by their place: by `id` if they have one, otherwise by their first
//! key and its value (`{"hotkey": "Ctrl+G"}`), since the first key of a thing in Umodo's files says what it is.

use serde_json::{Map, Value};
use std::collections::HashMap;

/// Both sides changed the same place in different ways; what was kept is in the result.
#[derive(Clone, Debug, PartialEq)]
pub struct Conflict {
    /// Where, as `/hotkeys/3/keys`.
    pub at: String,
    pub kept: Option<Value>,
    pub dropped: Option<Value>,
}

/// Which side wins where both changed the same place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prefer {
    Ours,
    Theirs,
}

/// The file `raw`, with what changed between `before` and `after` done to it.
pub fn patch(raw: &Value, before: &Value, after: &Value) -> Value {
    let mut m = Merger { prefer: Prefer::Theirs, saving: true, conflicts: vec![] };
    m.value(Some(before), Some(raw), Some(after), "").unwrap_or(Value::Null)
}

/// The same for a JSONL file.
pub fn patch_lines(raw: &[Value], before: &[Value], after: &[Value]) -> Vec<Value> {
    // Lines that this version can't read at all are not in `before`; they stay where they are.
    merge_lines_by(raw, before, after, true)
}

pub fn merge(base: &Value, ours: &Value, theirs: &Value, prefer: Prefer) -> (Value, Vec<Conflict>) {
    let mut m = Merger { prefer, saving: false, conflicts: vec![] };
    let v = m.value(Some(base), Some(ours), Some(theirs), "");
    (v.unwrap_or(Value::Null), m.conflicts)
}

/// 1 and 1.0 are the same number.
pub fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x == y || x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, p)| y.get(k).is_some_and(|q| same(p, q))),
        _ => a == b,
    }
}

fn same_opt(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => same(a, b),
        (None, None) => true,
        _ => false,
    }
}

struct Merger {
    prefer: Prefer,
    /// Ours differs from the base only by what this version doesn't know, so what theirs removed is meant to go.
    saving: bool,
    conflicts: Vec<Conflict>,
}

impl Merger {
    fn value(&mut self, base: Option<&Value>, ours: Option<&Value>, theirs: Option<&Value>, at: &str) -> Option<Value> {
        if same_opt(ours, theirs) || same_opt(base, theirs) {
            return ours.cloned();
        }
        if same_opt(base, ours) {
            // The keys stay in the order in which the file has them.
            let v = match (base, ours, theirs) {
                (Some(Value::Object(b)), Some(Value::Object(o)), Some(Value::Object(t))) if self.saving => Some(Value::Object(self.object(b, o, t, at))),
                (Some(Value::Array(b)), Some(Value::Array(o)), Some(Value::Array(t))) if self.saving => self.array(b, o, t, at),
                _ => None,
            };
            return v.filter(|v| theirs.is_some_and(|t| same(v, t))).or_else(|| theirs.cloned());
        }
        match (base, ours, theirs) {
            (b, Some(Value::Object(o)), Some(Value::Object(t))) => {
                let none = Map::new();
                let b = b.and_then(Value::as_object).unwrap_or(&none);
                Some(Value::Object(self.object(b, o, t, at)))
            }
            (b, Some(Value::Array(o)), Some(Value::Array(t))) => {
                let b = b.and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
                self.array(b, o, t, at)
            }
            _ => {
                // One side removed what the other changed: what was changed stays, whichever side that was.
                let (kept, dropped) = match (ours, theirs) {
                    (Some(_), None) if self.saving => return None,
                    (None, t) => (t, None),
                    (o, None) => (o, None),
                    (o, t) => {
                        if self.prefer == Prefer::Ours {
                            (o, t)
                        } else {
                            (t, o)
                        }
                    }
                };
                self.conflicts.push(Conflict { at: at.into(), kept: kept.cloned(), dropped: dropped.cloned() });
                kept.cloned()
            }
        }
    }

    fn object(&mut self, base: &Map<String, Value>, ours: &Map<String, Value>, theirs: &Map<String, Value>, at: &str) -> Map<String, Value> {
        // Ours gives the order; a key that only theirs has goes behind the key that it follows there.
        let mut keys: Vec<&String> = ours.keys().collect();
        let mut before: Option<&String> = None;
        for k in theirs.keys() {
            if !ours.contains_key(k) {
                let i = before.and_then(|b| keys.iter().position(|x| *x == b)).map_or(0, |i| i + 1);
                keys.insert(if before.is_none() { 0 } else { i }, k);
            }
            before = Some(k);
        }
        let mut out = Map::new();
        for k in keys {
            if let Some(v) = self.value(base.get(k), ours.get(k), theirs.get(k), &format!("{at}/{k}")) {
                out.insert(k.clone(), v);
            }
        }
        out
    }

    fn array(&mut self, base: &[Value], ours: &[Value], theirs: &[Value], at: &str) -> Option<Value> {
        let (kb, ko, kt) = (names(base), names(ours), names(theirs));
        // Lists of plain numbers (a point, a size) are one value, not a list of things.
        let atom = |v: &[Value]| !v.is_empty() && v.iter().all(Value::is_number);
        // So are the points of a line: some of one side's and some of the other's would be neither. What has an ID is a thing that
        // lies somewhere, such as a box on a canvas, and no point.
        let line = |v: &[Value]| !v.is_empty() && v.iter().all(|p| p.get("id").is_none() && p.get("at").unwrap_or(p).as_array().is_some_and(|p| atom(p)));
        let whole = |v: &[Value]| v.is_empty() || atom(v) || !self.saving && line(v);
        if whole(ours) && whole(theirs) {
            let (kept, dropped) = if self.prefer == Prefer::Ours { (ours, theirs) } else { (theirs, ours) };
            self.conflicts.push(Conflict { at: at.into(), kept: Some(kept.into()), dropped: Some(dropped.into()) });
            return Some(Value::Array(kept.to_vec()));
        }
        let find = |names: &[String]| -> HashMap<String, usize> { names.iter().cloned().enumerate().map(|(i, n)| (n, i)).collect() };
        let (ib, io, it) = (find(&kb), find(&ko), find(&kt));

        // Who moved things about? Whoever kept the old order follows the other.
        let old = |names: &[String]| -> Vec<String> { names.iter().filter(|n| ib.contains_key(*n)).cloned().collect() };
        let kept_order = |names: &[String]| old(names).windows(2).all(|w| ib[&w[0]] < ib[&w[1]]);
        let (lead, other) = if kept_order(&ko) && !kept_order(&kt) { (&kt, &ko) } else { (&ko, &kt) };
        let mut order: Vec<String> = lead.clone();
        let mut before: Option<&String> = None;
        for n in other {
            if !order.contains(n) {
                let i = before.and_then(|b| order.iter().position(|x| x == b)).map_or(0, |i| i + 1);
                order.insert(i, n.clone());
            }
            before = Some(n);
        }
        let mut out = vec![];
        for n in order {
            let (b, o, t) = (ib.get(&n).map(|&i| &base[i]), io.get(&n).map(|&i| &ours[i]), it.get(&n).map(|&i| &theirs[i]));
            if let Some(v) = self.value(b, o, t, &format!("{at}/{n}")) {
                out.push(v);
            }
        }
        Some(Value::Array(out))
    }
}

/// What each thing in a list is called, so that the same one is found in another version of the list.
fn names(list: &[Value]) -> Vec<String> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    list.iter()
        .map(|v| {
            let name = match v {
                Value::Object(m) => match m.get("id") {
                    Some(id) => format!("id={id}"),
                    None => match m.iter().next() {
                        Some((k, x @ (Value::String(_) | Value::Number(_) | Value::Bool(_)))) => format!("{k}={x}"),
                        Some((k, _)) => k.clone(),
                        None => "{}".into(),
                    },
                },
                other => other.to_string(),
            };
            let n = seen.entry(name.clone()).or_insert(0);
            *n += 1;
            if *n == 1 { name } else { format!("{name}#{n}") }
        })
        .collect()
}

/// Lines of a JSONL file, merged block by block. Lines without a name of their own (a paragraph) are matched by where
/// they are between lines that both sides still have.
pub fn merge_lines(base: &[Value], ours: &[Value], theirs: &[Value], prefer: Prefer) -> (Vec<Value>, Vec<Conflict>) {
    let mut m = Merger { prefer, saving: false, conflicts: vec![] };
    let (a, b) = (matches(base, ours), matches(base, theirs));
    let mut out = vec![];
    let (mut ib, mut io, mut it) = (0, 0, 0);
    loop {
        // The next line of the base that both sides still have.
        let stop = (ib..base.len()).find(|&i| a[i].is_some_and(|x| x >= io) && b[i].is_some_and(|x| x >= it));
        let (eb, eo, et) = match stop {
            Some(i) => (i, a[i].unwrap(), b[i].unwrap()),
            None => (base.len(), ours.len(), theirs.len()),
        };
        m.stretch(&base[ib..eb], &ours[io..eo], &theirs[it..et], &mut out);
        let Some(i) = stop else { break };
        let at = format!("line {}", eo + 1);
        if let Some(v) = m.value(Some(&base[i]), Some(&ours[eo]), Some(&theirs[et]), &at) {
            out.push(v);
        }
        (ib, io, it) = (eb + 1, eo + 1, et + 1);
    }
    (out, m.conflicts)
}

/// `after` with what `raw` has beyond `before`: each line of `before` came from one line of `raw`, in order.
fn merge_lines_by(raw: &[Value], before: &[Value], after: &[Value], saving: bool) -> Vec<Value> {
    let mut m = Merger { prefer: Prefer::Theirs, saving, conflicts: vec![] };
    // Which line of raw each line of before was read from: the next one that has everything it says.
    let mut from = vec![None; before.len()];
    let mut r = 0;
    for (i, b) in before.iter().enumerate() {
        if let Some(p) = (r..raw.len()).find(|&p| covers(&raw[p], b)) {
            from[i] = Some(p);
            r = p + 1;
        }
    }
    let to = matches(before, after);
    let mut back = vec![None; after.len()];
    for (i, t) in to.iter().enumerate() {
        if let Some(t) = t {
            back[*t] = Some(i);
        }
    }
    // A line that was changed so much that it isn't found again: pair what is left between two pairs, one to one.
    let mut last = 0;
    for a in 0..after.len() {
        match back[a] {
            Some(i) => last = i + 1,
            None if last < before.len() && !back.contains(&Some(last)) && first_key(&before[last]) == first_key(&after[a]) => {
                back[a] = Some(last);
                last += 1;
            }
            None => {}
        }
    }
    let mut out = vec![];
    let mut done = vec![false; raw.len()];
    let known: Vec<usize> = from.iter().flatten().copied().collect();
    for (a, line) in after.iter().enumerate() {
        match back[a].and_then(|i| from[i].map(|p| (i, p))) {
            Some((i, p)) => {
                // Strange lines before this one keep their place in front of it.
                for q in 0..p {
                    if !done[q] && !known.contains(&q) {
                        out.push(raw[q].clone());
                        done[q] = true;
                    }
                }
                done[p] = true;
                out.push(m.value(Some(&before[i]), Some(&raw[p]), Some(line), "").unwrap_or_else(|| line.clone()));
            }
            None => out.push(line.clone()),
        }
    }
    for (q, line) in raw.iter().enumerate() {
        if !done[q] && !known.contains(&q) {
            out.push(line.clone());
        }
    }
    out
}

fn first_key(v: &Value) -> Option<&String> {
    v.as_object().and_then(|m| m.keys().next())
}

/// Does `raw` say everything that `b` says?
fn covers(raw: &Value, b: &Value) -> bool {
    match (raw, b) {
        (Value::Object(r), Value::Object(b)) => b.iter().all(|(k, v)| r.get(k).is_some_and(|x| covers(x, v))),
        (Value::Array(r), Value::Array(b)) => r.len() == b.len() && r.iter().zip(b).all(|(x, y)| covers(x, y)),
        _ => same(raw, b),
    }
}

impl Merger {
    /// Lines between two that everyone has.
    fn stretch(&mut self, base: &[Value], ours: &[Value], theirs: &[Value], out: &mut Vec<Value>) {
        let eq = |x: &[Value], y: &[Value]| x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q));
        if eq(base, theirs) || eq(ours, theirs) {
            out.extend_from_slice(ours);
        } else if eq(base, ours) {
            out.extend_from_slice(theirs);
        } else if base.is_empty() {
            // Both added something at the same place: both stay.
            out.extend_from_slice(ours);
            out.extend(theirs.iter().filter(|t| !ours.iter().any(|o| same(o, t))).cloned());
        } else {
            // Both changed the same lines. Nothing written is thrown away: ours, then what theirs says differently.
            out.extend_from_slice(ours);
            for t in theirs {
                if !ours.iter().any(|o| same(o, t)) && !base.iter().any(|b| same(b, t)) {
                    out.push(t.clone());
                }
            }
            self.conflicts.push(Conflict {
                at: format!("after line {}", out.len().saturating_sub(ours.len())),
                kept: Some(ours.into()),
                dropped: Some(theirs.into()),
            });
        }
    }
}

/// For each line of `base`, the line of `other` it became: the same line, or one of the same name (`id`), in order.
fn matches(base: &[Value], other: &[Value]) -> Vec<Option<usize>> {
    let key = |v: &Value| match v.get("id") {
        Some(id) => format!("id={id}"),
        None => v.to_string(),
    };
    let (x, y): (Vec<String>, Vec<String>) = (base.iter().map(key).collect(), other.iter().map(key).collect());
    // Longest common subsequence; files of boxes are a few hundred lines, so the plain table does.
    let (n, k) = (x.len(), y.len());
    let mut t = vec![0u32; (n + 1) * (k + 1)];
    for i in (0..n).rev() {
        for j in (0..k).rev() {
            t[i * (k + 1) + j] = if x[i] == y[j] { t[(i + 1) * (k + 1) + j + 1] + 1 } else { t[(i + 1) * (k + 1) + j].max(t[i * (k + 1) + j + 1]) };
        }
    }
    let mut out = vec![None; n];
    let (mut i, mut j) = (0, 0);
    while i < n && j < k {
        if x[i] == y[j] {
            out[i] = Some(j);
            i += 1;
            j += 1;
        } else if t[(i + 1) * (k + 1) + j] >= t[i * (k + 1) + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_stay_in_their_order() {
        let v = |s: &str| serde_json::from_str::<Value>(s).unwrap();
        let raw = v(r#"{"b": 1, "a": {"y": 1, "x": [1, 2]}, "l": [{"id": "q", "z": 1, "c": 1}, {"id": "p"}]}"#);
        let before = v(r#"{"a": {"x": [1, 2], "y": 1}, "b": 1, "l": [{"c": 1, "id": "q", "z": 1}, {"id": "p"}]}"#);
        let after = v(r#"{"a": {"x": [1, 3], "y": 1}, "b": 1, "l": [{"id": "n"}, {"c": 2, "id": "q", "k": 5, "z": 1}, {"id": "p"}]}"#);
        assert_eq!(patch(&raw, &before, &after).to_string(), r#"{"b":1,"a":{"y":1,"x":[1,3]},"l":[{"id":"n"},{"id":"q","k":5,"z":1,"c":2},{"id":"p"}]}"#);
    }
    use serde_json::json;

    #[test]
    fn saving_keeps_what_this_version_does_not_know() {
        // A newer Umodo wrote "glow", a plugin "mindoo:from"; this one knows keys, does and title.
        let raw = json!({"umodo":"keys/1","mood":"new","hotkeys":[
            {"hotkey":"Ctrl+G","does":"a.py","glow":3,"title":"A"},
            {"hotkey":"Ctrl+H","mindoo:from":"recodoo-12","does":"b.py"}]});
        let before = json!({"umodo":"keys/1","hotkeys":[{"hotkey":"Ctrl+G","does":"a.py","title":"A"},{"hotkey":"Ctrl+H","does":"b.py"}]});
        let after = json!({"umodo":"keys/1","hotkeys":[{"hotkey":"Ctrl+G","does":"c.py"},{"hotkey":"Ctrl+J","does":"n.py"},{"hotkey":"Ctrl+H","does":"b.py","title":"B"}]});
        let out = patch(&raw, &before, &after);
        assert_eq!(
            out.to_string(),
            json!({"umodo":"keys/1","mood":"new","hotkeys":[
                {"hotkey":"Ctrl+G","does":"c.py","glow":3},
                {"hotkey":"Ctrl+J","does":"n.py"},
                {"hotkey":"Ctrl+H","mindoo:from":"recodoo-12","does":"b.py","title":"B"}]})
            .to_string()
        );
    }

    #[test]
    fn nothing_changed_changes_nothing() {
        let raw = json!({"b":1.0,"x":{"unknown":[1,2]},"a":[{"id":"q","v":2}]});
        let typed = json!({"a":[{"id":"q","v":2}],"b":1});
        assert_eq!(patch(&raw, &typed, &typed).to_string(), raw.to_string());
    }

    #[test]
    fn two_devices_change_different_things() {
        let base = json!({"title":"T","list":[{"id":"a","n":1},{"id":"b","n":2},{"id":"c","n":3}]});
        let ours = json!({"title":"T2","list":[{"id":"c","n":3},{"id":"a","n":1},{"id":"b","n":2}]});
        let theirs = json!({"title":"T","list":[{"id":"a","n":1},{"id":"x","n":9},{"id":"b","n":5}]});
        let (v, c) = merge(&base, &ours, &theirs, Prefer::Ours);
        assert_eq!(v, json!({"title":"T2","list":[{"id":"a","n":1},{"id":"x","n":9},{"id":"b","n":5}]}));
        assert!(c.is_empty());
    }

    /// Both have a place, but boxes on a canvas are things of their own, and the points of a line aren't.
    #[test]
    fn what_lies_somewhere_is_no_line() {
        let at = |id: &str, x: i32| json!({"id":id,"at":[x,0]});
        let (v, c) = merge(&json!({"things":[at("a", 0)]}), &json!({"things":[at("a", 50)]}), &json!({"things":[at("a", 0),at("b", 300)]}), Prefer::Ours);
        assert_eq!((v, c.len()), (json!({"things":[at("a", 50),at("b", 300)]}), 0));
        let p = |x: i32| json!({"at":[x,0]});
        let (v, c) = merge(&json!({"points":[p(1),p(2)]}), &json!({"points":[p(1),p(5)]}), &json!({"points":[p(1),p(2),p(3)]}), Prefer::Ours);
        assert_eq!((v, c.len()), (json!({"points":[p(1),p(5)]}), 1));
    }

    #[test]
    fn the_same_place_changed_twice_is_a_conflict() {
        let (v, c) = merge(&json!({"n":1,"p":[1,2]}), &json!({"n":2,"p":[3,2]}), &json!({"n":3,"p":[4,2]}), Prefer::Theirs);
        assert_eq!(v, json!({"n":3,"p":[4,2]}));
        assert_eq!(c.iter().map(|c| c.at.as_str()).collect::<Vec<_>>(), ["/n", "/p"]);
        // Removed on one side, changed on the other: the change stays.
        let (v, c) = merge(&json!({"n":1}), &json!({}), &json!({"n":3}), Prefer::Ours);
        assert_eq!((v, c.len()), (json!({"n":3}), 1));
    }

    #[test]
    fn lines_merge_block_by_block() {
        let base = [json!({"box":"A","id":"a"}), json!({"text":"one"}), json!({"text":"two"}), json!({"box":"B","id":"b"}), json!({"text":"three"})];
        let mut ours = base.to_vec();
        ours[1] = json!({"text":"one, changed"});
        ours[3] = json!({"box":"B, renamed","id":"b"});
        let mut theirs = base.to_vec();
        theirs.insert(3, json!({"bullet":"new"}));
        theirs[4] = json!({"box":"B","id":"b","level":2});
        let (v, c) = merge_lines(&base, &ours, &theirs, Prefer::Ours);
        assert_eq!(
            v,
            [
                json!({"box":"A","id":"a"}),
                json!({"text":"one, changed"}),
                json!({"text":"two"}),
                json!({"bullet":"new"}),
                json!({"box":"B, renamed","id":"b","level":2}),
                json!({"text":"three"})
            ]
        );
        assert!(c.is_empty(), "{c:?}");
    }

    #[test]
    fn saving_lines_keeps_strange_lines_and_keys() {
        let raw = [
            json!({"umodo":"stak/1","new":1}),
            json!({"text":"one"}),
            json!({"hologram":7}),
            json!({"box":"B","id":"b","glow":2}),
            json!({"text":"two"}),
            json!({"text":"three","p:x":1}),
        ];
        let before = [json!({"umodo":"stak/1"}), json!({"text":"one"}), json!({"box":"B","id":"b"}), json!({"text":"two"}), json!({"text":"three"})];
        let after = [json!({"umodo":"stak/1"}), json!({"text":"zero"}), json!({"text":"one"}), json!({"box":"Bee","id":"b"}), json!({"text":"three!"})];
        let out = patch_lines(&raw, &before, &after);
        assert_eq!(
            out,
            [
                json!({"umodo":"stak/1","new":1}),
                json!({"text":"zero"}),
                json!({"text":"one"}),
                json!({"hologram":7}),
                json!({"box":"Bee","id":"b","glow":2}),
                json!({"text":"three!"})
            ]
        );
        assert_eq!(patch_lines(&raw, &before, &before), raw);
    }

    #[test]
    fn a_random_change_is_always_done_and_the_unknown_always_kept() {
        let mut rng = fastrand::Rng::with_seed(3);
        for _ in 0..3000 {
            let known = thing(&mut rng, 0);
            let changed = change(&known, &mut rng);
            let raw = strange(&known, &mut rng);
            let out = patch(&raw, &known, &changed);
            assert!(same(&plain(&out), &changed), "known {known}\nchanged {changed}\nraw {raw}\nout {out}");
        }
    }

    fn thing(rng: &mut fastrand::Rng, depth: usize) -> Value {
        let mut m = Map::new();
        m.insert("id".into(), json!(format!("i{}", rng.u32(..))));
        for k in ["a", "b", "c"] {
            if rng.bool() {
                m.insert(
                    k.into(),
                    if depth < 2 && rng.bool() { Value::Array((0..rng.usize(0..4)).map(|_| thing(rng, depth + 1)).collect()) } else { json!(rng.u8(0..5)) },
                );
            }
        }
        Value::Object(m)
    }
    fn change(v: &Value, rng: &mut fastrand::Rng) -> Value {
        match v {
            Value::Object(m) => {
                let mut out = Map::new();
                for (k, x) in m {
                    if k == "id" || rng.u8(0..6) > 0 {
                        out.insert(k.clone(), if k == "id" { x.clone() } else { change(x, rng) });
                    }
                }
                if rng.u8(0..4) == 0 {
                    out.insert("d".into(), json!(rng.u8(..)));
                }
                Value::Object(out)
            }
            Value::Array(a) => {
                let mut out: Vec<Value> = a.iter().filter(|_| true).map(|x| change(x, rng)).collect();
                if !out.is_empty() && rng.u8(0..4) == 0 {
                    out.remove(rng.usize(0..out.len()));
                }
                if rng.u8(0..4) == 0 {
                    out.insert(rng.usize(0..=out.len()), thing(rng, 2));
                }
                if rng.u8(0..4) == 0 {
                    rng.shuffle(&mut out);
                }
                Value::Array(out)
            }
            Value::Number(_) if rng.u8(0..4) == 0 => json!(rng.u8(0..5)),
            other => other.clone(),
        }
    }
    /// The same thing with keys that this version doesn't know.
    fn strange(v: &Value, rng: &mut fastrand::Rng) -> Value {
        match v {
            Value::Object(m) => {
                let mut out = Map::new();
                for (k, x) in m {
                    if rng.u8(0..3) == 0 {
                        out.insert(format!("new:{}", rng.u8(..)), json!({"any": [1, 2]}));
                    }
                    out.insert(k.clone(), strange(x, rng));
                }
                Value::Object(out)
            }
            Value::Array(a) => Value::Array(a.iter().map(|x| strange(x, rng)).collect()),
            other => other.clone(),
        }
    }
    fn plain(v: &Value) -> Value {
        match v {
            Value::Object(m) => Value::Object(m.iter().filter(|(k, _)| !k.starts_with("new:")).map(|(k, x)| (k.clone(), plain(x))).collect()),
            Value::Array(a) => Value::Array(a.iter().map(plain).collect()),
            other => other.clone(),
        }
    }
}
