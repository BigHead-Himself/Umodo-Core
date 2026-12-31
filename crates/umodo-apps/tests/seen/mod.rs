//! What the tests of the views share: the results in the middle, the bottom row with the options, and what is saved of them.
//! The options are set where people set them.
#![allow(dead_code)]

use egui::{Rect, pos2};
pub use serde_json::{Value, json};
pub use umodo_shell::quiet::Quiet;
pub use umodo_try::{World, rest, until};

/// Pictures for whoever wants to look: where UMODO_LOOK says.
pub fn look(q: &Quiet, name: &str) {
    if let Ok(p) = std::env::var("UMODO_LOOK") {
        q.save(&format!("{p}/view-{name}.png"));
    }
}

/// The window is wide enough for all buttons to say what they are.
pub const WIDE: f32 = 2500.0;
/// Where the bottom row begins, and where it ends.
pub const LOW: (f32, f32) = (942.0, 976.0);

/// Where the results say this.
pub fn at(q: &Quiet, text: &str) -> Vec<Rect> {
    let all = Rect::from_min_max(pos2(212.0, 158.0), pos2(WIDE - 305.0, LOW.0));
    q.stage.texts.iter().filter(|t| t.0 == text && all.contains(t.1.center())).map(|t| t.1).collect()
}

pub fn one(q: &Quiet, text: &str) -> Rect {
    at(q, text).first().copied().unwrap_or_else(|| panic!("the results don't say {text:?}, but {:?}", q.stage.texts.iter().filter(|t| t.1.min.x > 212.0 && t.1.max.x < WIDE - 305.0).map(|t| &t.0).collect::<Vec<_>>()))
}

/// What is saved with the search about its view.
pub fn saved(q: &Quiet) -> Value {
    fn go(v: &Value) -> Option<Value> {
        match v {
            Value::Object(m) if m.get("seek").is_some_and(|s| s.is_object()) => Some(m["seek"]["view"].clone()),
            Value::Object(m) => m.values().find_map(go),
            Value::Array(l) => l.iter().find_map(go),
            _ => None,
        }
    }
    go(&serde_json::to_value(q.shell.as_work()).unwrap()).unwrap_or_default()
}

/// The bottom row, without what the panels say beside it.
pub fn row(q: &Quiet) -> Vec<(String, Rect)> {
    q.stage.texts.iter().filter(|t| t.1.min.y > LOW.0 && t.1.max.y < LOW.1 && t.1.min.x > 212.0 && t.1.max.x < WIDE - 305.0).cloned().collect()
}

pub fn offers(q: &Quiet, text: &str) -> bool {
    row(q).iter().any(|t| t.0 == text)
}

pub fn press(q: &mut Quiet, text: &str) {
    let l = row(q);
    let r = l.iter().find(|t| t.0 == text).unwrap_or_else(|| panic!("the bottom row lacks {text:?}: {:?}", l.iter().map(|t| &t.0).collect::<Vec<_>>())).1;
    q.click_at(r.center().x, r.center().y);
    rest(q);
}

/// Clicks something in what has popped up last.
pub fn pick(q: &mut Quiet, text: &str) {
    let r = q.stage.texts.iter().rev().find(|t| t.0 == text).unwrap_or_else(|| panic!("nothing popped up that says {text:?}: {:?}", q.stage.texts.iter().map(|t| &t.0).collect::<Vec<_>>())).1;
    q.click_at(r.center().x, r.center().y);
    rest(q);
}

/// Chooses something in the menu of a button.
pub fn choose(q: &mut Quiet, button: &str, what: &str) {
    press(q, button);
    pick(q, what);
}

/// A button of the bottom row that is only an icon.
pub fn press_icon(q: &mut Quiet, name: &str) {
    let c = metalcore::icons::find(name).unwrap();
    let r = row(q).into_iter().find(|t| t.0.contains(c)).unwrap_or_else(|| panic!("the bottom row lacks {name:?}")).1;
    q.click_at(r.center().x, r.center().y);
    rest(q);
}

/// The options that aren't always in sight.
pub fn more(q: &mut Quiet) {
    press_icon(q, "ellipsis");
}

/// Back to the default view.
pub fn as_usual(q: &mut Quiet) {
    press_icon(q, "undo-2");
}

/// The control of an option in there: right of its name.
pub fn control(q: &Quiet, title: &str) -> egui::Pos2 {
    let r = q.stage.texts.iter().rev().find(|t| t.0 == title && t.1.max.y < LOW.0).unwrap_or_else(|| panic!("there is no option {title:?}: {:?}", q.stage.texts.iter().map(|t| &t.0).collect::<Vec<_>>())).1;
    pos2((r.min.x + 126.0).max(r.max.x + 20.0), r.center().y)
}

/// Turns an option on or off, chooses one of several, or writes a number.
pub fn set(q: &mut Quiet, title: &str, to: Option<&str>) {
    more(q);
    let c = control(q, title);
    match to {
        // What is typed as it is: "1 MB", or anything behind "=".
        Some(s) if s.starts_with('=') || s.ends_with(" MB") => {
            q.click_at(c.x + 20.0, c.y);
            q.hot("Ctrl+A");
            q.write(s.trim_start_matches('='));
            q.hot("Enter");
        }
        Some(n) if n.parse::<f64>().is_ok() => {
            // A word stands for no limit. A click on it makes it a number.
            let word = |q: &Quiet| q.stage.texts.iter().rev().find(|t| (t.1.center().y - c.y).abs() < 3.0 && t.1.min.x > c.x && t.0.contains(char::is_alphanumeric)).cloned().unwrap();
            let w = word(q);
            q.click_at(w.1.center().x, w.1.center().y);
            rest(q);
            if w.0.parse::<f64>().is_err() {
                let w = word(q);
                q.click_at(w.1.center().x, w.1.center().y);
                rest(q);
            }
            q.hot("Ctrl+A");
            q.write(n);
            q.hot("Enter");
        }
        Some(s) => {
            q.click_at(c.x + 20.0, c.y);
            rest(q);
            pick(q, s);
        }
        None => { q.click_at(c.x, c.y); }
    }
    rest(q);
    q.hot("Escape");
    rest(q);
}

pub fn option(q: &Quiet, name: &str) -> Value {
    saved(q)["options"][name].clone()
}

/// The picture of the results alone, to see whether something about it has changed.
pub fn picture(q: &Quiet) -> Vec<egui::Color32> {
    let i = &q.stage.image;
    let k = i.size[0] as f32 / q.stage.size.x;
    let (x, y) = (((212.0 * k) as usize, ((WIDE - 305.0) * k) as usize), ((158.0 * k) as usize, ((LOW.0 - 4.0) * k) as usize));
    (y.0..y.1).flat_map(|r| i.pixels[r * i.size[0] + x.0..r * i.size[0] + x.1].iter().copied()).collect()
}

/// Sets an option. The results look different at once, and it is saved.
pub fn changes(q: &mut Quiet, title: &str, to: Option<&str>, name: &str, kept: Value) {
    let was = picture(q);
    // With enough room, some of them stand in the bottom row.
    match (row(q).into_iter().find(|t| t.0.starts_with(&format!("{title}: "))), to) {
        (Some(b), Some(s)) => choose(q, &b.0, s),
        _ => set(q, title, to),
    }
    assert!(picture(q) != was, "{title}: {to:?} changes nothing");
    assert_eq!(option(q, name), kept, "{title}: {to:?}");
}

/// All options that a chart can have.
const ALL: &[&str] = &[
    "Sum up by", "One for each", "Lines", "Points", "Gaps stay open", "Average of the last", "Several values", "Area below", "Ranges", "Values", "Table below", "Start at zero", "Logarithmic", "Line at", "Its name",
    "Line at the average", "Most bars", "Names", "Line through the middle", "Smallest", "Largest", "Levels in sight", "Smallest with a name", "Small ones together", "Hole", "Written on it", "Most slices", "Colors",
    "Middle value", "In 5 steps", "Folders and parents", "Siblings", "Tags", "Links in texts", "Other links", "Without links too", "Distance",
];

/// Which of them are offered now, besides those that are always in sight.
pub fn offered(q: &mut Quiet) -> Vec<&'static str> {
    let count = |q: &Quiet, s: &str| q.stage.texts.iter().filter(|t| t.0 == s).count();
    let was: Vec<usize> = ALL.iter().map(|s| count(q, s)).collect();
    more(q);
    let row = row(q);
    let l = ALL.iter().zip(was).filter(|(s, n)| count(q, s) > *n || row.iter().any(|t| t.0.starts_with(&format!("{s}: ")))).map(|x| *x.0).collect();
    q.hot("Escape");
    rest(q);
    l
}

/// Does a chart say this?
pub fn says(q: &Quiet, text: &str) -> bool {
    !at(q, text).is_empty()
}

/// What stands at the marks of the axis that goes up, and at those of a second one.
pub fn marks(q: &Quiet) -> Vec<String> {
    q.stage.texts.iter().filter(|t| t.1.min.y > 158.0 && t.1.max.y < LOW.0 - 30.0 && (t.1.min.x > 212.0 && t.1.max.x < 300.0 || t.1.min.x > WIDE - 380.0 && t.1.max.x < WIDE - 305.0)).map(|t| t.0.clone()).filter(|t| t.starts_with(|c: char| c.is_ascii_digit())).collect()
}

/// In the same row or column: letters begin a little further left or right.
pub fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 4.5
}

/// How often the results show an icon.
pub fn icons(q: &Quiet, name: &str) -> usize {
    let c = metalcore::icons::find(name).unwrap();
    q.stage.texts.iter().filter(|t| t.0.contains(c) && t.1.min.x > 212.0 && t.1.max.x < WIDE - 305.0 && t.1.min.y > 158.0 && t.1.max.y < LOW.0).count()
}

/// What a button of the bottom row says when there isn't room for its name as well.
pub fn either(q: &Quiet, title: &str, value: &str) -> String {
    let long = format!("{title}: {value}");
    if offers(q, &long) { long } else { value.into() }
}

/// The menu of the head of a column, and something in it.
pub fn head(q: &mut Quiet, column: &str, what: &[&str]) {
    let r = q.stage.texts.iter().find(|t| t.0 == column && t.1.min.x > 212.0 && t.1.max.y < 185.0).unwrap_or_else(|| panic!("there is no column {column:?}")).1;
    q.right_click_at(r.center().x, r.center().y);
    rest(q);
    for w in what {
        pick(q, w);
    }
}

/// The Explorer with what is in a folder of the made-up world, in a wide window.
pub fn open(w: &World, folder: &str) -> Quiet {
    let mut q = w.window("explorer", "contents", json!({ "path": w.home.join(folder), "seek": { "umodo": "seek/1" } }));
    q.size(WIDE, 1000.0);
    until(&mut q, "the folder", |q| row(q).iter().any(|t| t.0.ends_with(" things")));
    rest(&mut q);
    q
}
