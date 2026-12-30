//! The steps of a drawdoo's history while a program works with it. One step is one change: what was done, when (Unix ms),
//! and every object it touched as it was before and after (None: not there), plus the layer order when it changed and, for
//! drags and free-hand lines, the path of the pointer. Undo and redo are steps too ("undo" of step 41), so the history
//! also tells what was taken back. Drawdoo keeps the undo and redo stacks; an app that changes a drawdoo notes its change
//! with `record`. In the file (`file`), a step holds only what is different.

use crate::model::{Doc, Id, Ids, Object};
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
    /// drawn); file (renamed); found (what was there before the history began). Another app's change: a word of its own (e.g. "added").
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
    /// Whether it changed the drawing by itself (not an undo, a redo, a lookup, points hidden or shown, or a file event).
    pub fn is_edit(&self) -> bool {
        !matches!(self.action.as_str(), "undo" | "redo" | "targets" | "file" | "found" | "hid" | "showed") && (!self.changes.is_empty() || self.order.is_some())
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

/// For a program that went on while its drawdoo was being saved, if somebody else had changed that too. `doc` and `steps` are
/// what the files say now. Does `mine` from the step `from` on once more on top of that: of an object, only what the step
/// changed. `free`: the numbers for new objects and points that were free before those steps.
pub fn again(doc: &mut Doc, steps: &[Op], mine: &[Op], from: usize, free: Ids) -> Vec<Op> {
    // What is new in them gets numbers that the others' new things don't have.
    let (objects, points) = (doc.ids.next_object.saturating_sub(free.next_object), doc.ids.next_point.saturating_sub(free.next_point));
    let number = |id: Id| if id >= free.next_object { id + objects } else { id };
    let object = |o: &Option<Object>| {
        let mut o = o.clone()?;
        (o.id, o.parent) = (number(o.id), o.parent.map(number));
        let born = o.born.iter_mut().flat_map(|b| &mut b.points);
        o.points.iter_mut().chain(born).filter(|p| p.id >= free.next_point).for_each(|p| p.id += points);
        Some(o)
    };
    let mut out: Vec<Op> = vec![];
    for op in mine.iter().skip(from) {
        let before = doc.objects.clone();
        for c in &op.changes {
            let (id, was, is) = (number(c.id), object(&c.before), object(&c.after));
            for o in [&was, &is].into_iter().flatten() {
                doc.ids.next_object = doc.ids.next_object.max(o.id + 1);
                doc.ids.next_point = o.points.iter().map(|p| p.id + 1).fold(doc.ids.next_point, Id::max);
            }
            let now = doc.get(id).cloned();
            let is = match (&now, was, is) {
                (Some(now), Some(was), Some(is)) => Some(merged(now, &was, is)),
                // The others have deleted it.
                (None, Some(_), _) => None,
                (_, _, is) => is,
            };
            doc.apply(&[(id, is)], None);
        }
        if let Some([_, order]) = &op.order {
            // What the others have added stays above what it was above.
            let at: HashMap<Id, usize> = order.iter().enumerate().map(|(i, id)| (number(*id), i + 1)).collect();
            let mut place = 0;
            let mut keyed: Vec<(usize, Object)> = std::mem::take(&mut doc.objects)
                .into_iter()
                .map(|o| {
                    place = at.get(&o.id).copied().unwrap_or(place);
                    (place, o)
                })
                .collect();
            keyed.sort_by_key(|k| k.0);
            doc.objects = keyed.into_iter().map(|k| k.1).collect();
        }
        let (changes, order) = diff(&before, &doc.objects);
        // The step that it took back or did again can have another number now.
        let of = op.of.and_then(|n| {
            let i = mine.iter().position(|o| o.seq == n)?;
            let its = |o: &&Op| o.t == mine[i].t && o.action == mine[i].action;
            if i >= from { out.get(i - from) } else { steps.iter().find(its) }.map(|o| o.seq)
        });
        doc.last_seq += 1;
        doc.modified = op.t;
        out.push(Op { seq: doc.last_seq, changes, order, of, ..op.clone() });
    }
    out
}

/// The object as it is now, with what was changed from `was` to `is`.
fn merged(now: &Object, was: &Object, is: Object) -> Object {
    macro_rules! each {
        ($($f:ident),*) => { Object { id: now.id, $($f: if was.$f == is.$f { now.$f.clone() } else { is.$f }),* } };
    }
    each!(name, renamed, kind, closed, arrow, color, fill, created, modified, points, parent, picture, born, comments, points_at, parent_here, lock_aspect, sticky)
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
    fn steps_done_while_somebody_else_changed_it() {
        fn line(doc: &mut Doc, name: &str) {
            let mut o = Object::new(doc.ids.object(), Kind::Line, 1);
            o.name = name.into();
            o.points = (0..2).map(|i| Point::new(doc.ids.point(), i as f64, 0.0, 2.0, 0.0, 1)).collect();
            doc.objects.push(o);
        }
        let mut doc = Doc::new("a".into(), 0, Space::default());
        line(&mut doc, "one");
        line(&mut doc, "two");
        let mut steps = vec![record(&mut doc, &[], "user", "drew", "", 1).unwrap()];
        let free = doc.ids;
        // The others give the first one a colour, delete the second one and draw a third one.
        let mut theirs = doc.clone();
        let was = theirs.objects.clone();
        theirs.objects[0].color[0] = 99.0;
        theirs.objects.remove(1);
        line(&mut theirs, "their three");
        steps.push(record(&mut theirs, &was, "agent:x", "changed", "", 2).unwrap());
        // The program moves the first one, colours the second one, draws one, puts that at the bottom, and takes the move back.
        let mut mine = steps[..1].to_vec();
        let does: [fn(&mut Doc); 4] = [|d| d.objects[0].points[0].y = 7.0, |d| d.objects[1].color[0] = 50.0, |d| line(d, "my three"), |d| d.objects.rotate_right(1)];
        for (i, f) in does.into_iter().enumerate() {
            let was = doc.objects.clone();
            f(&mut doc);
            mine.push(record(&mut doc, &was, "user", "changed", "", 10 + i as i64).unwrap());
        }
        let (changes, order) = mine[1].back();
        mine.push(Op { seq: 9, action: "undo".into(), t: 20, of: Some(2), changes, order, ..Op::default() });
        assert_eq!(doc.objects[0].id, theirs.objects[1].id, "both have the same number");
        let mut now = theirs.clone();
        let done = again(&mut now, &steps, &mine, 1, free);
        assert_eq!(now.objects.iter().map(|o| (o.name.as_str(), o.color[0], o.points[0].y)).collect::<Vec<_>>(), [("my three", 0.0, 0.0), ("one", 99.0, 0.0), ("their three", 0.0, 0.0)]);
        let ids: std::collections::HashSet<Id> = now.objects.iter().map(|o| o.id).collect();
        let points: std::collections::HashSet<Id> = now.objects.iter().flat_map(|o| &o.points).map(|p| p.id).collect();
        assert_eq!((ids.len(), points.len()), (3, 6));
        assert!(now.ids.next_object > *ids.iter().max().unwrap() && now.ids.next_point > *points.iter().max().unwrap());
        assert_eq!(done.iter().map(|o| (o.seq, o.changes.len(), o.of)).collect::<Vec<_>>(), [(3, 1, None), (4, 0, None), (5, 1, None), (6, 0, None), (7, 1, Some(3))]);
        // All of it can be taken back.
        let mut then = now.clone();
        rewind(&mut then, &done, 5);
        assert_eq!(then.objects, theirs.objects);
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
