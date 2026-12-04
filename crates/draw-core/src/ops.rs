//! The log of a drawdoo (`<name>.ops.jsonl`): an append-only list of operations. One operation is one change:
//! what was done, when (Unix ms), and every object it touched as it was before and after (None: not there),
//! plus the layer order when it changed and, for drags and free-hand lines, the path of the pointer. Undo and
//! redo are operations too ("undo" of op 41), so the log also tells what was taken back. Drawdoo keeps the undo
//! and redo stacks; an app that changes a drawdoo adds its change with `record`.

use crate::model::{Doc, Id, Object};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub id: Id,
    pub before: Option<Object>,
    pub after: Option<Object>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Op {
    pub seq: u64,
    pub t: i64,
    /// Drawdoo's: drew, extended, inserted, moved, deleted-points, deleted-segments, curvature, thickness,
    /// rotated, scaled, colour, layer, renamed, arrow, closed, joined, pasted, aligned, copied-curvature,
    /// copied-thickness, copied-colour; undo, redo; targets (what an object points at, found after it was
    /// drawn); file (renamed, opened). Another app's change: a word of its own (e.g. "added").
    pub action: String,
    /// In words, for a reader: "drew circle-4".
    pub note: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<Change>,
    /// The layer order (bottom first) before and after, when it changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<[Vec<Id>; 2]>,
    /// The pointer during the gesture: x, y, ms since its start.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub path: Vec<[f64; 3]>,
    /// For undo and redo: the operation taken back or done again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
}

impl Op {
    /// Whether it changed the drawing (not an undo, a redo, a lookup or a file event).
    pub fn is_edit(&self) -> bool {
        !matches!(self.action.as_str(), "undo" | "redo" | "targets" | "file")
    }
}

/// The diff between the objects before and after a change.
pub fn diff(before: &[Object], after: &[Object]) -> (Vec<Change>, Option<[Vec<Id>; 2]>) {
    let mut changes = Vec::new();
    for b in before {
        match after.iter().find(|a| a.id == b.id) {
            Some(a) if a == b => {}
            Some(a) => changes.push(Change { id: b.id, before: Some(b.clone()), after: Some(a.clone()) }),
            None => changes.push(Change { id: b.id, before: Some(b.clone()), after: None }),
        }
    }
    for a in after {
        if !before.iter().any(|b| b.id == a.id) {
            changes.push(Change { id: a.id, before: None, after: Some(a.clone()) });
        }
    }
    let ob: Vec<Id> = before.iter().map(|o| o.id).collect();
    let oa: Vec<Id> = after.iter().map(|o| o.id).collect();
    let order = (ob != oa).then_some([ob, oa]);
    (changes, order)
}

/// A change an app made to `doc` (its objects were `before`), as the operation for the log: numbered after
/// the doc's last one, at time `t` (Unix ms); the doc's `last_seq` and `modified` follow. None: nothing changed.
/// Append it with `file::append_log`, then write the snapshot (`file::write`).
pub fn record(doc: &mut Doc, before: &[Object], action: &str, note: &str, t: i64) -> Option<Op> {
    let (changes, order) = diff(before, &doc.objects);
    if changes.is_empty() && order.is_none() {
        return None;
    }
    doc.last_seq += 1;
    doc.modified = t;
    Some(Op { seq: doc.last_seq, t, action: action.into(), note: note.into(), changes, order, path: Vec::new(), of: None, data: None })
}

/// The drawdoo as it was at time `until` (Unix ms): the operations after it taken back, newest first. Returns
/// how many were taken back.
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

/// What each object pointed at by time `until`: the latest "targets" operation for it.
pub fn targets_until(ops: &[Op], until: i64) -> std::collections::HashMap<Id, serde_json::Value> {
    let mut out = std::collections::HashMap::new();
    for op in ops.iter().filter(|o| o.action == "targets" && o.t <= until) {
        if let Some(d) = &op.data {
            if let (Some(id), Some(t)) = (d.get("object").and_then(|x| x.as_u64()), d.get("targets")) {
                out.insert(id, t.clone());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Kind, Object, Point, Space};

    #[test]
    fn a_recorded_change_can_be_taken_back() {
        let mut doc = Doc::new(1, "drawdoo-00001".into(), 0, Space::default());
        let before = doc.objects.clone();
        let mut o = Object::new(doc.ids.object(), Kind::Line, 10);
        o.points = vec![Point::new(doc.ids.point(), 0.0, 0.0, 2.0, 0.0, 10), Point::new(doc.ids.point(), 50.0, 0.0, 2.0, 0.0, 10)];
        doc.objects.push(o);
        let op = record(&mut doc, &before, "added", "added line-1", 10).unwrap();
        assert_eq!((op.seq, doc.last_seq, doc.modified, op.changes.len()), (1, 1, 10, 1));
        let same = doc.objects.clone();
        assert!(record(&mut doc, &same, "added", "nothing", 11).is_none());
        let mut then = doc.clone();
        assert_eq!(rewind(&mut then, &[op], 5), 1);
        assert!(then.objects.is_empty());
    }
}
