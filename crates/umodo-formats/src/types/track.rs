//! Tracks: what happened, one line per event. The history of a file (`plan.stak.tcore`), and what trakore records about a
//! device, have the same lines.

use super::common::{Head, form, words};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// A moment: microseconds since 1970 (UTC), as programs write it, or a text like "2026-12-26T09:12:03.25Z".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Moment {
    Micros(i64),
    Text(String),
}

impl Default for Moment {
    fn default() -> Self {
        Moment::Micros(0)
    }
}

impl Moment {
    pub fn micros(&self) -> Option<i64> {
        match self {
            Moment::Micros(t) => Some(*t),
            Moment::Text(s) => crate::time::read_utc(s),
        }
    }
}

form! {
    /// The first line of a track.
    TrackHead {
        #[serde(flatten)]
        head: Head,
        ;
        /// For a track of a device: the device, what recorded it, and what it is: "pc-main/core/app.focus".
        track: Option<String>,
        /// For a history: the file that it belongs to. If the history lies beside a file that is called otherwise, it belongs
        /// to that one.
        item: Option<String>,
        /// What the values are, and the version of their meaning: "app.focus/1".
        kind: Option<String>,
        /// The same for a file with several kinds: {"draw.op": 1}.
        kinds: Map<String, Value>,
        shape: Option<Shape>,
        /// How exact the times are, in microseconds.
        precision_us: Option<i64>,
        /// The unit of the values, as UCUM writes it: "/min", "kg", "By/s".
        unit: Option<String>,
        /// What measured it: its `app` with its `version`, or its `maker` and `model`.
        source: Map<String, Value>,
        /// Why these records are kept: "recodoo-00012".
        pinned_by: Vec<String>,
    }

    /// Something that happened, or how something was from then on.
    Record {
        /// When: microseconds since 1970 (UTC). For things that last, when it began.
        t: Moment,
        ;
        /// How long it lasted, in microseconds.
        d: Option<i64>,
        /// The value. For several at once, with `step`: a list of them.
        v: Option<Value>,
        /// The time between the values of a list, in microseconds.
        step: Option<i64>,
        /// The kind, in a file with several.
        k: Option<String>,
        /// Its number in this file, from 1.
        seq: Option<u64>,
        /// Who: "user", "app:drawdoo", "agent:claude", "rule:work", "import:fit".
        by: Option<String>,
        /// What it is about, if that isn't the whole file: a time span, an item.
        of: Option<String>,
        /// Where it came from, if there are several sources.
        src: Option<String>,
        /// The device that it happened on, if there are several in this file.
        device: Option<String>,

        /// Histories: what was done, in a word or two: "drew", "moved".
        did: Option<String>,
        /// Histories: the same for people: "drew circle-4".
        note: Option<String>,
        /// Histories: what changed in the file.
        changes: Vec<Change>,
        /// Histories: the changes as they were meant, if they came out otherwise, because somebody else had changed the same.
        meant: Vec<Change>,
        /// Histories: the path of the pointer that led to it: x, y, and how many milliseconds before `t` that was, as a
        /// number below 0. `t` is when it was done.
        path: Vec<[f64; 3]>,
        /// Histories: it took back the change with this number.
        undoes: Option<u64>,
        /// Histories: it did the change with this number again.
        redoes: Option<u64>,
    }

    /// A change of one thing in a file: an object, a box, a clip, or the file itself. Things are found by their ids, wherever
    /// they are by then. In a page (`.stak`), the boxes are the list `page` of the file, and the lines of a box are its list
    /// `lines`.
    Change {
        ;
        /// The thing, by its id. Without it, the file as a whole.
        id: Option<String>,
        /// The keys that changed, with what they were. null: it wasn't there. `view/name` is the key `name` in `view`.
        was: Map<String, Value>,
        /// The same keys, with what they are now. null: it isn't there any more.
        now: Map<String, Value>,
        /// The thing is new: all of it.
        added: Option<Value>,
        /// The thing is gone: all that it was.
        removed: Option<Value>,
        /// Where it was added, was before it was removed, or was moved to.
        place: Option<Spot>,
        /// Where it was moved away from.
        from: Option<Spot>,
        /// Of this list, whose entries have no ids, only some have changed.
        list: Option<String>,
        /// Which is the first of them, counted from 0.
        at: Option<u32>,
        /// The entry before it, if some were only added or only removed. It helps to find the place again.
        after: Option<Value>,
        /// What stood there.
        were: Vec<Value>,
        /// What stands there now.
        are: Vec<Value>,
    }

    /// A place in a list of things.
    Spot {
        ;
        /// The thing that has the list. Without it, the file.
        r#in: Option<String>,
        /// The key of the list: "objects".
        list: String,
        /// The thing before it. Without it, it is the first.
        after: Option<String>,
        /// The thing after it. Without it, it is the last.
        before: Option<String>,
    }
}

words! {
    Shape {
        /// A value that holds until the next one.
        State,
        /// Something with a beginning and an end.
        Span,
        /// A value that was measured at a moment.
        Sample,
        /// Something that happened at a moment.
        Event,
    }
}
