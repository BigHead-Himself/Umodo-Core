//! The steps of a drawdoo's history while a program works with it. One step is one change: what was done, when (Unix ms),
//! and every object it touched as it was before and after (None: not there), plus the layer order when it changed and, for
//! drags and free-hand lines, the path of the pointer. Undo and redo are steps too ("undo" of step 41), so the history
//! also tells what was taken back. Drawdoo keeps the undo and redo stacks; an app that changes a drawdoo notes its change
//! with `record`. In the file (`file`), a step holds only what is different.

use crate::model::{Doc, Id, Object};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub id: Id,
    pub before: Option<Object>,
    pub after: Option<Object>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Op {
    pub seq: u64,
    /// When it was done.
    pub t: i64,
    /// Who did it, if it wasn't the user: "agent:claude", "app:mindoo".
    pub by: Option<String>,
    /// Drawdoo's: drew, extended, inserted, moved, deleted-points, deleted-segments, curvature, thickness,
    /// rotated, scaled, colour, layer, renamed, arrow, closed, joined, pasted, aligned, copied-curvature,
    /// copied-thickness, copied-colour; undo, redo; targets (what an object points at, found after it was
    /// drawn); file (renamed). Another app's change: a word of its own (e.g. "added").
    pub action: String,
    /// In words, for a reader: "drew circle-4".
    pub note: String,
    pub changes: Vec<Change>,
    /// The layer order (bottom first) before and after, if it isn't what follows from the changes: new objects are on top,
    /// and all others stay where they are.
    pub order: Option<[Vec<Id>; 2]>,
    /// The pointer during the gesture: x, y, ms since its start.
    pub path: Vec<[f64; 3]>,
    /// For undo and redo: the step taken back or done again.
    pub of: Option<u64>,
    /// What else there is to say about it, for steps that change no object.
    pub data: Option<serde_json::Value>,
}

impl Op {
    /// Whether it changed the drawing by itself (not an undo, a redo, a lookup or a file event).
    pub fn is_edit(&self) -> bool {
        !matches!(self.action.as_str(), "undo" | "redo" | "targets" | "file") && (!self.changes.is_empty() || self.order.is_some())
    }

    /// The same step backwards.
    pub fn back(&self) -> (Vec<Change>, Option<[Vec<Id>; 2]>) {
        let changes = self.changes.iter().map(|c| Change { id: c.id, before: c.after.clone(), after: c.before.clone() }).collect();
        (changes, self.order.clone().map(|[b, a]| [a, b]))
    }
}

/// The diff between the objects before and after a change.
pub fn diff(before: &[Object], after: &[Object]) -> (Vec<Change>, Option<[Vec<Id>; 2]>) {
    let was: HashMap<Id, &Object> = before.iter().map(|o| (o.id, o)).collect();
    let is: HashMap<Id, &Object> = after.iter().map(|o| (o.id, o)).collect();
    let mut changes = Vec::new();
    for b in before {
        match is.get(&b.id) {
            Some(a) if *a == b => {}
            a => changes.push(Change { id: b.id, before: Some(b.clone()), after: a.map(|a| (*a).clone()) }),
        }
    }
    for a in after.iter().filter(|a| !was.contains_key(&a.id)) {
        changes.push(Change { id: a.id, before: None, after: Some(a.clone()) });
    }
    let ids = |l: &[Object]| l.iter().map(|o| o.id).collect::<Vec<Id>>();
    (changes, order(ids(before), ids(after)))
}

/// The order before and after, if it has to be told: whoever only knows the changes puts new objects on top.
pub fn order(before: Vec<Id>, after: Vec<Id>) -> Option<[Vec<Id>; 2]> {
    let follows = |a: &[Id], b: &[Id]| {
        // Those that stay, and then the new ones.
        let have: std::collections::HashSet<&Id> = b.iter().collect();
        let stay = a.iter().filter(|x| have.contains(x));
        let n = stay.clone().count();
        stay.eq(b.iter().take(n)) && {
            let was: std::collections::HashSet<&Id> = a.iter().collect();
            b[n..].iter().all(|x| !was.contains(x))
        }
    };
    // Forwards and backwards. New ones in the order of the changes, which is that of the list they are in.
    (!follows(&before, &after) || !follows(&after, &before)).then_some([before, after])
}

/// A change an app made to `doc` (its objects were `before`), as a step for the history: numbered after the doc's
/// last one, at time `t` (Unix ms); the doc's `last_seq` and `modified` follow. None: nothing changed. `file::Open::save`
/// writes it down.
pub fn record(doc: &mut Doc, before: &[Object], by: &str, action: &str, note: &str, t: i64) -> Option<Op> {
    let (changes, order) = diff(before, &doc.objects);
    if changes.is_empty() && order.is_none() {
        return None;
    }
    doc.last_seq += 1;
    doc.modified = t;
    let by = Some(by).filter(|b| *b != "user").map(Into::into);
    Some(Op { seq: doc.last_seq, t, by, action: action.into(), note: note.into(), changes, order, ..Op::default() })
}

/// The steps that can be taken back, and those that can be done again, by their places in `ops`, each with the next one
/// last.
pub fn stacks(ops: &[Op]) -> (Vec<usize>, Vec<usize>) {
    let (mut undo, mut redo) = (vec![], vec![]);
    for (i, op) in ops.iter().enumerate() {
        let is_last = |stack: &[usize]| stack.last().is_some_and(|j| op.of == Some(ops[*j].seq));
        match op.action.as_str() {
            "undo" if is_last(&undo) => redo.extend(undo.pop()),
            "redo" if is_last(&redo) => undo.extend(redo.pop()),
            // Somebody took back a step from between the others. For whoever goes back one by one, that is a change like
            // any other.
            "undo" | "redo" if !op.changes.is_empty() || op.order.is_some() => {
                undo.push(i);
                redo.clear();
            }
            _ if op.is_edit() => {
                undo.push(i);
                redo.clear();
            }
            _ => {}
        }
    }
    (undo, redo)
}

/// The drawdoo as it was at time `until` (Unix ms): the steps after it taken back, newest first. Returns how many
/// were taken back.
pub fn rewind(doc: &mut Doc, ops: &[Op], until: i64) -> usize {
    let mut n = 0;
    for op in ops.iter().rev() {
        if op.t <= until {
            break;
        }
        if !op.changes.is_empty() || op.order.is_some() {
            let back: Vec<(Id, Option<Object>)> = op.changes.iter().map(|c| (c.id, c.before.clone())).collect();
            doc.apply(&back, op.order.as_ref().map(|o| o[0].as_slice()));
            n += 1;
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Kind, Object, Point, Space};

    #[test]
    fn a_recorded_change_can_be_taken_back() {
        let mut doc = Doc::new("drawdoo-00001".into(), 0, Space::default());
        let before = doc.objects.clone();
        let mut o = Object::new(doc.ids.object(), Kind::Line, 10);
        o.points = vec![Point::new(doc.ids.point(), 0.0, 0.0, 2.0, 0.0, 10), Point::new(doc.ids.point(), 50.0, 0.0, 2.0, 0.0, 10)];
        doc.objects.push(o);
        let op = record(&mut doc, &before, "app:test", "added", "added line-1", 10).unwrap();
        assert_eq!((op.seq, op.by.as_deref(), doc.last_seq, doc.modified, op.changes.len()), (1, Some("app:test"), 1, 10, 1));
        let same = doc.objects.clone();
        assert!(record(&mut doc, &same, "user", "added", "nothing", 11).is_none());
        let mut then = doc.clone();
        assert_eq!(rewind(&mut then, &[op], 5), 1);
        assert!(then.objects.is_empty());
    }

    /// The order is only told when it has to be, and with it or without, every change can be made and taken back.
    #[test]
    fn orders() {
        let mut rng = fastrand::Rng::with_seed(5);
        let mut told = 0;
        for _ in 0..5000 {
            let mut doc = Doc::new("a".into(), 0, Space::default());
            doc.objects = (1..=rng.u64(..6)).map(|i| Object::new(i, Kind::Line, 0)).collect();
            let mut after = doc.clone();
            for _ in 0..rng.usize(..3) {
                match rng.u8(..4) {
                    0 => after.objects.push(Object::new(10 + rng.u64(..90), Kind::Circle, 0)),
                    1 if !after.objects.is_empty() => drop(after.objects.remove(rng.usize(..after.objects.len()))),
                    2 => rng.shuffle(&mut after.objects),
                    3 if !after.objects.is_empty() => {
                        let i = rng.usize(..after.objects.len());
                        after.objects[i].arrow ^= true;
                    }
                    _ => {}
                }
            }
            let mut seen = std::collections::HashSet::new();
            after.objects.retain(|o| seen.insert(o.id));
            let (changes, order) = diff(&doc.objects, &after.objects);
            told += usize::from(order.is_some());
            let set = |f: fn(&Change) -> &Option<Object>| changes.iter().map(|c| (c.id, f(c).clone())).collect::<Vec<_>>();
            let mut d = doc.clone();
            d.apply(&set(|c| &c.after), order.as_ref().map(|o| &o[1][..]));
            assert_eq!(d.objects, after.objects);
            d.apply(&set(|c| &c.before), order.as_ref().map(|o| &o[0][..]));
            assert_eq!(d.objects, doc.objects);
        }
        assert!((500..4000).contains(&told), "{told}");
    }

    #[test]
    fn what_can_be_undone() {
        let edit = |seq: u64| Op { seq, action: "moved".into(), changes: vec![Change { id: 1, before: None, after: None }], ..Op::default() };
        let of = |action: &str, seq: u64, of: u64| Op { action: action.into(), of: Some(of), ..edit(seq) };
        let nothing = Op { changes: vec![], ..edit(9) };
        assert_eq!(stacks(&[edit(1), edit(2), of("undo", 3, 2), nothing]), (vec![0], vec![1]));
        assert_eq!(stacks(&[edit(1), edit(2), of("undo", 3, 2), of("undo", 4, 1), of("redo", 5, 1)]), (vec![0], vec![1]));
        // An agent took back the first one of two.
        assert_eq!(stacks(&[edit(1), edit(2), of("undo", 3, 1)]), (vec![0, 1, 2], vec![]));
    }
}
