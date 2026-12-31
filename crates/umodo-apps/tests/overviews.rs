//! Two Overviews below each other, each with settings of its own, and what one can show besides boxes: what they hold, titles,
//! texts, one branch alone, and infos in columns. One test, since a process has one core.

mod trip;
use egui::{PointerButton, Rect, pos2};
use trip::*;

const SIZE: (f32, f32) = (1500.0, 1500.0);
/// Where the panel begins.
const SIDE: f32 = SIZE.0 - 270.0;

fn icon_at(q: &Quiet, name: &str, from: egui::Pos2) -> egui::Pos2 {
    let c = metalcore::icons::find(name).unwrap();
    q.stage.texts.iter().filter(|t| t.0.contains(c) && t.1.min.x > SIDE).map(|t| t.1.center()).min_by(|a, b| a.distance(from).total_cmp(&b.distance(from))).unwrap_or_else(|| panic!("no {name}"))
}

/// The part of the panel that an Overview has.
fn part(q: &Quiet, n: usize) -> Rect {
    let mut l: Vec<f32> = q.stage.texts.iter().filter(|t| matches!(t.0.as_str(), "Overview" | "Overview 2") && t.1.min.x > SIDE).map(|t| t.1.min.y).collect();
    l.sort_by(f32::total_cmp);
    l.push(SIZE.1 - 30.0);
    Rect::from_min_max(pos2(SIDE, l[n]), pos2(SIZE.0, l[n + 1]))
}

/// What the tree of an Overview says, from top to bottom, and where.
fn tree(q: &Quiet, n: usize) -> Vec<(String, Rect)> {
    let r = part(q, n);
    let from = q.stage.texts.iter().filter(|t| t.0 == "New Folder" && r.contains(t.1.center())).map(|t| t.1.max.y).next().expect("New Folder");
    let mut l: Vec<_> = q.stage.texts.iter().filter(|t| r.contains(t.1.center()) && t.1.min.y > from).map(|t| (t.0.trim_matches(|c: char| c >= '\u{E000}' || c == ' ').to_string(), t.1)).filter(|t| !t.0.is_empty() && t.0 != "S").collect();
    l.sort_by(|a, b| (a.1.center().y.round(), a.1.min.x).partial_cmp(&(b.1.center().y.round(), b.1.min.x)).unwrap());
    l
}

fn names(q: &Quiet, n: usize) -> Vec<String> {
    tree(q, n).into_iter().map(|t| t.0).collect()
}

fn at(q: &Quiet, n: usize, text: &str) -> Rect {
    tree(q, n).into_iter().find(|t| t.0 == text).unwrap_or_else(|| panic!("no {text:?} in {:?}", names(q, n))).1
}

/// Opens or packs one of the six.
fn turn(q: &mut Quiet, n: usize, which: usize) {
    let y = part(q, n).min.y + 43.0;
    q.click_at(SIDE + 35.0 + 40.0 * which as f32, y);
    rest(q);
}

fn click_in(q: &mut Quiet, n: usize, text: &str) {
    let c = at(q, n, text).center();
    q.click_at(c.x, c.y);
    rest(q);
}

fn space(root: &std::path::Path) {
    trip(root);
    let w = |p: &str, s: &str| std::fs::write(root.join(p), s).unwrap();
    w("Money.boxy", "{\"umodo\":\"boxy/1\",\"title\":\"Money\"}\n{\"embed\":\"Budget\",\"file\":\"Old/budget.csv\"}\n");
    w("Old/budget.csv", "hotels,820\n");
}

#[test]
fn two_overviews() {
    let w = World::new("overviews");
    let root = w.core.home.spaces().join("Portugal");
    space(&root);
    let mut q = w.window("idex", "canvas", json!({ "path": root }));
    q.size(SIZE.0, SIZE.1);
    until(&mut q, "the tree", |q| names(q, 0).iter().any(|t| t == "Flights"));

    // What boxes hold, titles and texts are under what they belong to.
    turn(&mut q, 0, 2);
    assert!(at(&q, 0, "Budget").min.x > at(&q, 0, "Money").min.x + 10.0, "{:?}", names(&q, 0));
    turn(&mut q, 0, 3);
    assert!(at(&q, 0, "What was left").min.x > at(&q, 0, "Costs").min.x + 10.0);
    turn(&mut q, 0, 5);
    let x = |q: &Quiet, s: &str| at(q, 0, s).min.x;
    assert!(x(&q, "Mostly for hotels.") > x(&q, "Costs") + 10.0 && x(&q, "A second night in Porto.") > x(&q, "What was left") + 10.0, "a text is under its title: {:?}", names(&q, 0));
    look(&q, "overview-all");
    turn(&mut q, 0, 5);
    turn(&mut q, 0, 3);
    turn(&mut q, 0, 2);

    // Only one branch, and all of them again.
    let all = names(&q, 0);
    let r = at(&q, 0, "Report");
    for alone in [true, false] {
        let r = if alone { r } else { at(&q, 0, "Report") };
        q.at(r.center().x, r.center().y);
        rest(&mut q);
        let s = q.stage.texts.iter().find(|t| t.0 == "S" && t.1.min.x > SIDE && (t.1.center().y - r.center().y).abs() < 6.0).map(|t| t.1.center()).expect("the button that leaves only this");
        q.click_at(s.x, s.y);
        rest(&mut q);
        if alone {
            assert_eq!(names(&q, 0), ["Report", "Costs", "Flights"]);
            look(&q, "overview-solo");
        }
    }
    assert_eq!(names(&q, 0), all);

    // The middle button goes to a box on the canvas, which stands in the middle then.
    let c = at(&q, 0, "Money").center();
    q.press(c.x, c.y, PointerButton::Middle);
    until(&mut q, "the box in the middle", |q| q.stage.texts.iter().any(|t| t.0 == "Money" && t.1.max.x < SIDE && (t.1.center().x - SIDE / 2.0).abs() < 200.0 && (t.1.center().y - SIZE.1 / 2.0).abs() < 200.0));

    // A second one, below the first.
    let c = icon_at(&q, "plus", pos2(SIDE + 40.0, 70.0));
    q.click_at(c.x, c.y);
    rest(&mut q);
    look(&q, "overview-plus");
    let c = q.stage.texts.iter().rev().find(|t| t.0 == "Overview").unwrap().1.center();
    q.click_at(c.x, c.y);
    until(&mut q, "two of them", |q| q.stage.texts.iter().any(|t| t.0 == "Overview 2"));
    rest(&mut q);
    turn(&mut q, 1, 1);
    turn(&mut q, 1, 4);
    look(&q, "overview-two");
    let has = |q: &Quiet, n: usize, s: &str| names(q, n).iter().any(|t| t == s);
    assert!(has(&q, 0, "Costs") && !has(&q, 0, "Madeira"), "{:?}", names(&q, 0));
    assert!(!has(&q, 1, "Costs") && has(&q, 1, "Madeira"), "{:?}", names(&q, 1));

    // Its infos are chosen for it alone, and stand in columns there. The head of a column sorts by it.
    let main = q.win;
    let r = part(&q, 1);
    let c = q.stage.texts.iter().find(|t| t.0 == "INFO" && r.contains(t.1.center())).unwrap().1.center();
    q.click_at(c.x, c.y);
    q.newest(980.0, 700.0);
    rest(&mut q);
    look(&q, "overview-infos");
    let y = q.need("Size").center().y;
    q.click_at(32.0, y);
    rest(&mut q);
    look(&q, "overview-infos-size");
    q.win = main;
    q.size(SIZE.0, SIZE.1);
    rest(&mut q);
    look(&q, "overview-column");
    until(&mut q, "a column", |q| has(q, 1, "Size") && !has(q, 0, "Size"));
    look(&q, "overview-column");
    click_in(&mut q, 1, "Size");
    look(&q, "overview-sorted");
    let l = names(&q, 1);
    let at = |s: &str| l.iter().position(|t| t == s).unwrap_or_else(|| panic!("no {s:?} in {l:?}"));
    assert!(at("Old") < at("Ideas") && at("Ideas") < at("Packing") && at("Packing") < at("Money") && at("Money") < at("Report"), "folders, and then the smallest first: {l:?}");

    // After a restart, both are as they were.
    let was = (names(&q, 0), names(&q, 1));
    let work = q.shell.as_work();
    let mut q = w.window("explorer", "contents", json!({}));
    let win = q.win;
    q.shell.open_work(&work, Some(win));
    q.size(SIZE.0, SIZE.1);
    until(&mut q, "both again", |q| q.stage.texts.iter().any(|t| t.0 == "Overview 2") && (names(q, 0), names(q, 1)) == was);

    // Another column, and the names decide the order again after a third click.
    click_in(&mut q, 1, "Size");
    let l = names(&q, 1);
    assert!(l.iter().position(|t| t == "Report") < l.iter().position(|t| t == "Ideas"), "the other way around: {l:?}");
}
