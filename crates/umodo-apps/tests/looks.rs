//! How pages look: a theme, fonts and a width for all pages of a space, except where a page says it itself. One test, since a
//! process has one core.

use serde_json::{Value, json};
use umodo_shell::quiet::Quiet;
use umodo_try::{World, rest, until};

/// Pictures for whoever wants to look: where UMODO_LOOK says.
fn look(q: &Quiet, name: &str) {
    if let Ok(p) = std::env::var("UMODO_LOOK") {
        q.save(&format!("{p}/looks-{name}.png"));
    }
}

/// How large a text is drawn, and where it begins.
fn text(q: &Quiet, s: &str) -> egui::Rect {
    q.stage.texts.iter().filter(|t| t.0.starts_with(s)).map(|t| t.1).next().unwrap_or_else(|| panic!("nothing says {s:?}: {:?}", q.stage.texts.iter().map(|t| &t.0).collect::<Vec<_>>()))
}

fn wait_for(q: &mut Quiet, what: &str, f: impl Fn(&Quiet) -> bool) {
    until(q, what, f);
    rest(q);
}

#[test]
fn a_look_for_all_pages() {
    let w = World::new("looks");
    let space = w.core.home.spaces().join("Shelf");
    std::fs::create_dir_all(space.join("_space")).unwrap();
    std::fs::write(space.join("_space/id.json"), "{\"umodo\":\"space/1\",\"id\":\"sh3lf0000001\"}\n").unwrap();
    let page = |name: &str, head: &str| {
        let p = space.join(format!("{name}.stak"));
        std::fs::write(&p, format!("{{\"umodo\":\"stak/1\",\"title\":\"{name}\"{head}}}\n{{\"text\":\"About {name}\"}}\n{{\"box\":\"Inside {name}\",\"level\":1}}\n{{\"text\":\"Words in {name}\"}}\n")).unwrap();
        p
    };
    let (one, two, own) = (page("One", ""), page("Two", ""), page("Own", ",\"theme\":\"titles\",\"width\":500"));
    let canvas = space.join("_space/idex/_.ican");
    let said = |p: &std::path::Path| std::fs::read_to_string(p).unwrap_or_default();
    let all = || serde_json::from_str::<Value>(&said(&canvas)).unwrap_or_default()["pages"].clone();
    let open = |p: &std::path::Path| w.window("idex", "page", json!({ "path": p }));

    // As it is at first. In panels, the words of a box are further below its title.
    let mut q = open(&one);
    wait_for(&mut q, "the page", |q| q.says("Words in One"));
    let gap = |q: &Quiet, n: &str| text(q, &format!("Words in {n}")).min.y - text(q, &format!("Inside {n}")).max.y;
    let (titles, wide) = (gap(&q, "One"), text(&q, "About One").min.x);
    look(&q, "titles");

    // A theme for all pages of the space.
    q.over("Titles");
    q.click_at(text(&q, "Titles").min.x - 44.0, text(&q, "Titles").center().y);
    rest(&mut q);
    q.click("Panels");
    rest(&mut q);
    look(&q, "panels");
    let panels = gap(&q, "One");
    assert!(panels > titles + 1.0, "it is in panels: {panels} instead of {titles}");
    wait_for(&mut q, "it is written into the space, not into the page", |_| all() == json!({"theme": "panels"}) && !said(&one).contains("theme"));
    // The others too, except the one that says it itself.
    let mut p = open(&two);
    wait_for(&mut p, "the second page", |q| q.says("Words in Two"));
    assert_eq!(gap(&p, "Two"), panels);
    let mut p = open(&own);
    wait_for(&mut p, "the page with a look of its own", |q| q.says("Words in Own"));
    assert_eq!(gap(&p, "Own"), titles);
    assert!(text(&p, "About Own").min.x > wide + 50.0, "it is narrower too");
    look(&p, "own");
    // It can follow the others again.
    let undo = p.stage.texts.iter().find(|t| t.0 == "Panels").unwrap().1;
    p.click_at(undo.max.x + 24.0, undo.center().y);
    wait_for(&mut p, "it looks like the others", |q| gap(q, "Own") == panels);
    wait_for(&mut p, "and doesn't say it any more", |_| !said(&own).contains("theme") && said(&own).contains("\"width\":500"));

    // Ctrl+Z on the page takes the look of all of them back, and Ctrl+Y brings it again.
    let at = text(&q, "Words in One").center();
    q.click_at(at.x, at.y);
    q.hot("Ctrl+Z");
    wait_for(&mut q, "titles again", |q| gap(q, "One") == titles);
    q.hot("Ctrl+Y");
    wait_for(&mut q, "panels again", |q| gap(q, "One") == panels);

    // Fonts of all pages, and one of a single page.
    let high = text(&q, "Words in One").height();
    q.click("Fonts");
    rest(&mut q);
    q.double_click("10.5 pt");
    q.hot("Ctrl+A");
    q.write("21");
    q.hot("Enter");
    rest(&mut q);
    look(&q, "large");
    wait_for(&mut q, "the text is twice as large", |q| (text(q, "Words in One").height() / high - 2.0).abs() < 0.2);
    wait_for(&mut q, "that is written down too", |_| all()["fonts"]["text"] == json!("Inter 21"));
    let mut p = open(&two);
    wait_for(&mut p, "the second page once more", |q| q.says("Words in Two") && (text(q, "Words in Two").height() / high - 2.0).abs() < 0.2);

    // The canvas has it in "Canvas View".
    let mut c = w.window("idex", "canvas", json!({ "path": space }));
    wait_for(&mut c, "the canvas", |q| q.says("Words in Two"));
    let area = c.shell.window(c.win).unwrap().now().inner.values().next().unwrap().now().area;
    c.shell.section(area, "canvas-view", Some(true));
    rest(&mut c);
    c.click("Pages");
    rest(&mut c);
    look(&c, "canvas");
    // The word is there twice: as a theme, and further down as what a font is for.
    let at = text(&c, "Titles").center();
    c.click_at(at.x, at.y);
    wait_for(&mut c, "titles for all", |_| all() == json!({"fonts": {"text": "Inter 21"}}));
    look(&c, "canvas-titles");
    c.hot("Escape");
    c.hot("Ctrl+Z");
    wait_for(&mut c, "taken back on the canvas", |_| all()["theme"] == json!("panels"));
}
