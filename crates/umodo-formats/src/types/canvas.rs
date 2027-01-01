//! A canvas (`_.ican`): where the boxes of a space lie, and what connects them.

use super::common::{Head, Things, form, words};
use super::look::Fonts;
use super::metal::{Fold, Layout, Tiles};
use super::work::Ui;
use crate::schema::{Grade, Problem};
use std::collections::HashSet;

form! {
    /// A canvas. What a box holds is in the box's own file; here is only where it lies.
    Canvas {
        #[serde(flatten)]
        head: Head,
        /// What lies on the canvas, from the back to the front.
        things: Things<Thing>,
        ;
        /// Lines between them. Those that make a stak are in the stak instead.
        wires: Things<Line>,
        /// The place that is shown when it opens: x, y, and how much larger than life.
        view: Option<[f64; 3]>,
        /// The distance between the dots, in points.
        grid: Option<f64>,
        /// How the pages of the space look, for all that a page doesn't say itself.
        pages: Option<Pages>,
        /// The number of its last change in its history.
        seq: Option<u64>,
    }

    /// How pages look.
    Pages {
        ;
        /// "titles" or "panels".
        theme: Option<String>,
        /// The size of the font for titles is that of a box right on the page. All others go with it.
        fonts: Option<Fonts>,
        /// How wide they are, in points.
        width: Option<f64>,
    }

    /// Something on the canvas. One of the first six keys says what it is.
    Thing {
        ;
        /// A box: its file, from the folder of the space. "trip/_.stak" with an `id` is one box of that stak.
        r#box: Option<String>,
        /// A box that only holds parts of apps, in its slots, and so has no file.
        ui: Option<Tiles<Ui>>,
        /// Objects of the space's drawdoo that lie at this height among the boxes, by their ids.
        draws: Vec<String>,
        /// A frame around other things. Its value is its title.
        frame: Option<String>,
        /// The screen, as a frame with what was drawn over it, also beyond its edges: the file of that drawdoo, from the folder of
        /// the space. A place in the drawdoo is as far from the corner of the main monitor as here from the corner of the frame.
        screen: Option<String>,
        /// A box of another kind, that a plugin brings.
        other: Option<String>,

        /// Its name in this file. For a box of a stak, its id in the stak.
        id: Option<String>,
        /// The left upper corner: how far to the right, and how far down, in points.
        at: Option<[f64; 2]>,
        /// How wide, and how high. 0 for a height that follows from what is in it.
        size: Option<[f64; 2]>,
        /// The user put it there. Without it, Umodo did, and may move it.
        placed: bool,
        /// How far it is turned, in degrees clockwise.
        turn: Option<f64>,
        /// The other thing that it moves with: a box, a frame, or an object of the drawdoo.
        r#in: Option<String>,
        /// For the first box of a branch: how the branch is drawn.
        grows: Option<Grows>,
        fold: Option<Fold>,
        /// It can't be moved.
        locked: bool,
        /// The object of the drawdoo that gives the box its shape.
        shape: Option<String>,
        /// A hue from 0 to 360.
        #[schemars(range(min = 0, max = 360))]
        tint: Option<f64>,
        title: Option<String>,
    }

    /// A line between two things.
    Line {
        /// Where it begins: the id of a thing, or an output of a part in it: "c7k2.selection".
        from: String,
        /// Where it ends: the id of a thing, or an input of a part in it: "t5m8.search".
        to: String,
        ;
        id: Option<String>,
        /// "relation" if left out.
        r#type: Option<LineType>,
        /// What is written on it.
        title: Option<String>,
        /// An arrow at its end, at its beginning, or at both.
        arrow: Option<Arrow>,
        /// The points that it goes through.
        points: Vec<[f64; 2]>,
        #[schemars(range(min = 0, max = 360))]
        tint: Option<f64>,
        dashed: bool,
    }
}

words! {
    Grows {
        /// Around the box, with a line to each.
        Radial,
        /// One after the other, each with a line to the next.
        Line,
    }
    LineType {
        /// They belong together.
        Relation,
        /// What is chosen in one shows in the other.
        Link,
        /// Values flow from an output to an input.
        Flow,
    }
    Arrow { End, Start, Both, None }
}

impl Thing {
    pub fn kinds(&self) -> Vec<&'static str> {
        [
            ("box", self.r#box.is_some()),
            ("ui", self.ui.is_some()),
            ("draws", !self.draws.is_empty()),
            ("frame", self.frame.is_some()),
            ("screen", self.screen.is_some()),
            ("other", self.other.is_some()),
        ]
        .into_iter()
        .filter(|x| x.1)
        .map(|x| x.0)
        .collect()
    }
    /// What others call it by.
    pub fn name(&self) -> Option<&str> {
        self.id.as_deref().or(self.r#box.as_deref())
    }
}

impl Canvas {
    pub fn check(&self, out: &mut Vec<Problem>) {
        let mut names = HashSet::new();
        for (i, t) in self.things.each() {
            let at = format!("/things/{i}");
            let kinds = t.kinds();
            if kinds.len() != 1 {
                out.push(Problem {
                    grade: Grade::Wrong,
                    at: at.clone(),
                    say: format!(
                        "needs one of box, ui, draws, frame, screen, other{}",
                        if kinds.is_empty() { String::new() } else { format!(", but has {}", kinds.join(" and ")) }
                    ),
                });
            }
            if let Some(n) = t.name() {
                if !names.insert(n) {
                    out.push(Problem { grade: Grade::Wrong, at: at.clone(), say: format!("\"{n}\" is on the canvas twice") });
                }
            } else if t.draws.is_empty() {
                out.push(Problem { grade: Grade::Odd, at: at.clone(), say: "has no id; Umodo gives it one when it opens the file".into() });
            }
            if let Some(u) = &t.ui {
                u.check(&format!("{at}/ui"), out);
                u.slots().into_iter().for_each(|(here, u)| u.check(&format!("{at}/ui{here}"), out));
            }
        }
        for (i, w) in self.wires.each() {
            for (word, end) in [("from", &w.from), ("to", &w.to)] {
                // What flows can come from a line within a box, which only the file of the box knows.
                if w.r#type == Some(LineType::Flow) {
                    continue;
                }
                // A box in a stak that has no place here yet is still there, so this isn't an error.
                let whole = names.contains(end.as_str());
                if !whole && !end.rsplit_once('.').is_some_and(|(n, _)| names.contains(n)) {
                    out.push(Problem { grade: Grade::Odd, at: format!("/wires/{i}/{word}"), say: format!("\"{end}\" isn't on the canvas") });
                }
            }
        }
    }
}
