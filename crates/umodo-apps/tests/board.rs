//! The board and the lanes with what each of them offers. One test in a file, since a process has one core.

mod seen;
use seen::*;

/// The names of the columns from left to right.
fn columns(q: &Quiet, all: &[&str]) -> Vec<String> {
    let mut l: Vec<(i32, String)> = q.stage.texts.iter().filter(|t| all.contains(&t.0.as_str()) && t.1.min.x > 212.0 && t.1.max.x < WIDE - 305.0 && t.1.min.y > 158.0 && t.1.max.y < 200.0).map(|t| (t.1.min.x as i32, t.0.clone())).collect();
    l.sort();
    l.into_iter().map(|x| x.1).collect()
}

const KINDS: &[&str] = &["Folders", "Pictures", "Sound", "Videos", "Documents", "Notes", "Code", "Compressed files", "Programs", "Fonts", "Files"];

#[test]
fn board() {
    let w = World::new("board");
    let mut q = open(&w, "studio/Harbor Lights");
    board_view(&mut q);
    lanes_view(&mut q);
}

fn board_view(q: &mut Quiet) {
    press(q, "Board");
    look(q, "board");
    // A column for each kind, also those that nothing has.
    let all = columns(q, KINDS);
    assert!(all.starts_with(&["Folders".into(), "Files".into(), "Pictures".into(), "Sound".into()]), "{all:?}");
    press(q, "Empty columns");
    let usual = ["Folders", "Pictures", "Sound", "Videos", "Documents", "Notes"];
    assert_eq!((columns(q, KINDS), option(q, "empty")), (usual.map(String::from).to_vec(), json!(false)));
    let b = either(q, "Columns", "Usual order");
    choose(q, &b, "Fullest first");
    assert_eq!((columns(q, KINDS)[0].as_str(), option(q, "board-order")), ("Pictures", json!("most")));
    let b = either(q, "Columns", "Fullest first");
    choose(q, &b, "By name");
    assert_eq!(columns(q, KINDS), ["Documents", "Folders", "Notes", "Pictures", "Sound", "Videos"]);
    // One that is dragged by its name goes where it is let go.
    let at = |q: &Quiet, s: &str| q.stage.texts.iter().find(|t| t.0 == s && t.1.min.x > 212.0 && t.1.max.x < WIDE - 305.0 && t.1.min.y > 158.0 && t.1.max.y < 200.0).unwrap().1.center();
    let (a, b) = (at(q, "Videos"), at(q, "Documents"));
    q.drag((a.x, a.y), (b.x, b.y));
    rest(q);
    look(q, "board-moved");
    assert_eq!(columns(q, KINDS), ["Videos", "Documents", "Folders", "Notes", "Pictures", "Sound"]);
    assert_eq!((option(q, "board-order"), option(q, "hand")[0].clone()), (json!("hand"), json!("video")));
    // The same with its menu, and the most that a column may hold.
    head(q, "Videos", &["Move right"]);
    assert_eq!(columns(q, KINDS)[..2], ["Documents", "Videos"]);
    head(q, "Videos", &["Most in this column", "8"]);
    assert_eq!(option(q, "limits"), json!({ "video": 8 }));
    assert!(q.says("9 / 8"), "how many it holds, of how many");
    look(q, "board-limit");
    let b = either(q, "Most in a column", "Any number");
    press(q, &b);
    pick(q, "Any number");
    q.hot("Escape");
    rest(q);
    let most = option(q, "board-most").as_f64().unwrap();
    assert!(q.says(&format!("12 / {most}")) && q.says("9 / 8"), "a number for all, and one of its own");
    head(q, "Videos", &["Usual order of the columns"]);
    assert_eq!(columns(q, KINDS), usual);
}

fn lanes_view(q: &mut Quiet) {
    press(q, "Lanes");
    look(q, "lanes");
    // What the board had doesn't show here.
    assert!(!offers(q, "Empty columns"));
    choose(q, "Group by", "Kind");
    look(q, "lanes-grouped");
    let lanes: Vec<String> = KINDS.iter().filter(|k| !at(q, k).is_empty()).map(|k| k.to_string()).collect();
    assert_eq!(lanes, ["Folders", "Pictures", "Sound", "Videos", "Documents", "Notes"]);
    let side = (one(q, "Pictures"), one(q, "Videos"));
    assert!(near(side.0.min.x, side.1.min.x) && side.0.max.y < side.1.min.y, "{side:?}");
    set(q, "Direction", Some("Downwards"));
    look(q, "lanes-down");
    assert_eq!(option(q, "way"), "down");
    let side = (one(q, "Pictures"), one(q, "Videos"));
    assert!((side.0.center().y - side.1.center().y).abs() < 3.0 && side.0.max.x < side.1.min.x, "{side:?}");
    set(q, "Free time", None);
    assert_eq!(option(q, "free"), true);
    choose(q, "Start: Auto", "Made");
    assert_eq!(saved(q)["x"], "created");
    look(q, "lanes-made");
}
