//! Mini-Expos in a panel, and the trees beside the results. One test, since a process has one core.

use serde_json::json;
use umodo_shell::quiet::Quiet;
use umodo_try::{World, rest, until};

/// Pictures for whoever wants to look: where UMODO_LOOK says.
fn look(q: &Quiet, name: &str) {
    if let Ok(p) = std::env::var("UMODO_LOOK") {
        q.save(&format!("{p}/{name}.png"));
    }
}

fn click(q: &mut Quiet, text: &str) {
    q.click(text);
    rest(q);
}

fn sees(q: &Quiet, text: &str, x: std::ops::Range<f32>) -> bool {
    q.stage.texts.iter().any(|t| t.0 == text && x.contains(&t.1.center().x))
}

/// All places of a text, from top to bottom.
fn all(q: &Quiet, text: &str) -> Vec<egui::Pos2> {
    let mut l: Vec<_> = q.stage.texts.iter().filter(|t| t.0 == text).map(|t| t.1.center()).collect();
    l.sort_by(|a, b| a.y.total_cmp(&b.y));
    l
}

/// An icon near to a height, in a range of the window.
fn near(q: &Quiet, icon: &str, x: std::ops::Range<f32>, y: f32) -> egui::Pos2 {
    let c = metalcore::icons::find(icon).unwrap();
    q.stage.texts.iter().filter(|t| t.0.contains(c) && x.contains(&t.1.center().x)).map(|t| t.1.center()).min_by(|a, b| (a.y - y).abs().total_cmp(&(b.y - y).abs())).unwrap_or_else(|| panic!("no {icon}"))
}

const LEFT: std::ops::Range<f32> = 0.0..210.0;
const RIGHT: std::ops::Range<f32> = 1100.0..1400.0;

#[test]
fn searches_on_the_side() {
    let w = World::new("mini");
    let mut q = w.window("explorer", "contents", json!({ "path": w.home.join("studio/Harbor Lights") }));
    until(&mut q, "the folder", |q| q.says("Footage"));

    // The trees: searched with a field above them, and folders can show their things.
    click(&mut q, "Search folders");
    q.write("plates");
    until(&mut q, "one folder and what it is in", |q| sees(q, "Plates", LEFT) && !sees(q, "Music", LEFT));
    q.hot("Ctrl+A").hot("Backspace");
    until(&mut q, "all of them", |q| sees(q, "Music", LEFT));
    let arrow = q.stage.texts.iter().find(|t| t.0 == "Harbor Lights" && LEFT.contains(&t.1.min.x)).unwrap().1;
    q.click_at(arrow.min.x - 28.0, arrow.center().y);
    until(&mut q, "what is in it", |q| sees(q, "Stills", LEFT));
    let c = near(&q, "files", LEFT, 126.0);
    q.click_at(c.x, c.y);
    let cut = |q: &Quiet| q.stage.texts.iter().any(|t| t.0.starts_with("Harbor Lights ") && LEFT.contains(&t.1.min.x));
    until(&mut q, "a file among the folders", |q| cut(q));
    assert!(!sees(&q, "Banana", LEFT), "what isn't in a folder has no place in this tree");
    look(&q, "tree-things");
    q.click_at(c.x, c.y);
    until(&mut q, "only folders", |q| !cut(q));

    // A tag that is dropped on another one is inside of it from then on.
    let area = q.shell.window(q.win).and_then(|w| w.now().inner.values().next().map(|i| i.now().area)).unwrap();
    q.shell.section(area, "folders", Some(false));
    q.shell.section(area, "tags", Some(true));
    until(&mut q, "the tags", |q| sees(q, "writing", LEFT) && sees(q, "film", LEFT));
    look(&q, "tags-before");
    let at = |q: &Quiet, s: &str| q.stage.texts.iter().find(|t| t.0 == s && LEFT.contains(&t.1.center().x)).unwrap().1.center();
    let (a, b) = (at(&q, "writing"), at(&q, "film"));
    q.drag((a.x, a.y), (b.x, b.y));
    until(&mut q, "a tag inside of another", |q| !sees(q, "writing", LEFT) || at(q, "writing").x > a.x + 8.0);
    look(&q, "tags-after");

    // Contexts: only those in which two hotkeys are the same.
    q.shell.section(area, "tags", Some(false));
    q.shell.section(area, "contexts", Some(true));
    until(&mut q, "the contexts", |q| q.says("Search contexts"));
    look(&q, "contexts-all");
    let c = near(&q, "merge", LEFT, 126.0);
    q.click_at(c.x, c.y);
    rest(&mut q);
    look(&q, "contexts-clash");
    q.click_at(c.x, c.y);
    q.shell.section(area, "contexts", Some(false));

    // Two Mini-Expos in the panel at the right, which are searched on their own.
    q.shell.section(area, "mini", Some(true));
    rest(&mut q);
    let plus = near(&q, "plus", RIGHT, 70.0);
    q.click_at(plus.x, plus.y);
    rest(&mut q);
    look(&q, "mini-plus");
    click(&mut q, "Mini-Expo");
    until(&mut q, "two of them", |q| all(q, "Mini-Expo").len() == 1 && all(q, "Mini-Expo 2").len() == 1);
    look(&q, "mini-two");

    // Each has a search of its own, and results also where there is little room.
    let field = |q: &Quiet, n: &str| {
        let head = all(q, n)[0];
        let c = metalcore::icons::find("search").unwrap();
        q.stage.texts.iter().filter(|t| t.0.contains(c) && RIGHT.contains(&t.1.min.x) && t.1.min.y > head.y).map(|t| t.1.center()).min_by(|a, b| a.y.total_cmp(&b.y)).unwrap()
    };
    // The wheel brings the results of the first one into sight, and what is above them back again.
    let down = |q: &mut Quiet, by: f32| {
        let c = all(q, "Mini-Expo 2")[0];
        q.at(c.x, c.y + 100.0).wheel(by);
        rest(q);
    };
    for (name, words) in [("Mini-Expo 2", "invoice"), ("Mini-Expo", "rough cut")] {
        let f = field(&q, name);
        q.click_at(f.x + 60.0, f.y);
        q.hot("Ctrl+A").write(words);
        rest(&mut q);
    }
    down(&mut q, -300.0);
    until(&mut q, "an invoice", |q| sees(q, "invoice 1184.pdf", RIGHT));
    look(&q, "mini-found");
    assert!(sees(&q, "Script", 210.0..1100.0) && !sees(&q, "invoice 1184.pdf", 210.0..1100.0), "the results beside it stay as they are");
    down(&mut q, 300.0);
    assert!(sees(&q, "invoice", RIGHT) && sees(&q, "rough cut", RIGHT), "each has words of its own");

    // After a restart they are as they were.
    let was = q.shell.as_work();
    let mut q = w.window("explorer", "contents", json!({}));
    let win = q.win;
    q.shell.open_work(&was, Some(win));
    until(&mut q, "both searches again", |q| sees(q, "invoice", RIGHT) && sees(q, "rough cut", RIGHT) && sees(q, "Script", 210.0..1100.0));
}
