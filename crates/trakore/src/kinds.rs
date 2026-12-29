//! The kinds of tracks that Umodo knows by itself. What a kind means is written down in `formats/kinds.md`.

use umodo_formats::types::track::Shape;

/// What everybody can know about a kind.
#[derive(Clone, Copy, Debug)]
pub struct Known {
    pub name: &'static str,
    pub title: &'static str,
    pub icon: &'static str,
    pub shape: Shape,
    /// As UCUM writes it.
    pub unit: &'static str,
    /// The key of the value that says what it was, if the value has several.
    pub main: &'static str,
    /// Where it stands among the tracks: "Devices", "Health", "Apps".
    pub group: &'static str,
    pub about: &'static str,
}

const fn k(name: &'static str, title: &'static str, icon: &'static str, shape: Shape, unit: &'static str, main: &'static str, group: &'static str, about: &'static str) -> Known {
    Known { name, title, icon, shape, unit, main, group, about }
}

pub const KINDS: &[Known] = &[
    k("app.focus", "Programs", "app-window", Shape::State, "", "app", "Devices", "Which program was in front, the title of its window, and its document."),
    k("device.active", "At the device", "mouse-pointer-2", Shape::State, "", "", "Devices", "Whether somebody was there: the mouse or the keys were used in the last minutes."),
    k("input.activity", "Keys and clicks", "keyboard", Shape::Sample, "/min", "keys", "Devices", "How many keys and clicks there were in a minute. Never which ones."),
    k("web.page", "Web pages", "globe", Shape::State, "", "site", "Devices", "Which page was open in the browser."),
    k("media.play", "Music and films", "music", Shape::State, "", "title", "Devices", "What was playing."),
    k("body.weight", "Weight", "scale", Shape::Sample, "kg", "", "Health", "Weighed by hand, or by a scale."),
    k("body.steps", "Steps", "footprints", Shape::Sample, "{steps}", "", "Health", "How many steps in the time that a record lasts."),
    k("body.heart-rate", "Heart rate", "heart-pulse", Shape::Sample, "/min", "", "Health", "Beats per minute."),
    k("body.sleep", "Sleep", "moon", Shape::Span, "", "", "Health", "From falling asleep to waking up."),
    k("food.meal", "Meals", "utensils", Shape::Event, "", "name", "Health", "What was eaten, with what is in it."),
    k("training.battery", "Batteries", "dumbbell", Shape::Span, "", "routine", "Health", "A training, from its first set to its last."),
    k("training.set", "Sets", "repeat", Shape::Span, "", "exercise", "Health", "One set of an exercise: repetitions, weight, and the time between the first and the last."),
    k("tracker.project", "Projects", "folder-kanban", Shape::Span, "", "project", "Projects", "What a stretch of time was for, as somebody said by hand."),
];

pub fn known(kind: &str) -> Option<&'static Known> {
    KINDS.iter().find(|k| k.name == kind)
}
