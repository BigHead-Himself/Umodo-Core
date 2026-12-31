//! Parts of apps in boxes: a folder of Explorer on a canvas and in a page.

use serde_json::json;
use umodo_try::{World, rest, run, until};

#[test]
fn parts_of_apps_in_boxes() {
    let w = World::new("parts");
    let root = w.core.home.spaces().join("Shelf");
    std::fs::create_dir_all(root.join("_space/idex")).unwrap();
    std::fs::create_dir_all(w.home.join("studio/Box/inner")).unwrap();
    for n in 0..60 {
        std::fs::write(w.home.join(format!("studio/Box/f{n:02}.txt")), "x").unwrap();
    }
    std::fs::write(w.home.join("studio/Box/inner/deep.txt"), "x").unwrap();
    std::fs::write(root.join("_space/id.json"), "{\"umodo\":\"id/1\",\"id\":\"sh3lf0000001\"}\n").unwrap();
    let ican = root.join("_space/idex/_.ican");
    std::fs::write(&ican, r#"{"umodo":"ican/1","view":[320,240,1],"things":[{"ui":{"area":"contents","app":"explorer","opens":"../../../../studio/Box","state":{"seek":{"umodo":"seek/1","view":{"as":"list"}}}},"id":"ex01","at":[0,0],"size":[420,300],"placed":true}]}"#).unwrap();

    let mut q = w.window("idex", "canvas", json!({ "path": root }));
    until(&mut q, "the folder is in the box", |q| q.says("f03.txt"));
    // It is as large as the canvas is seen.
    let big = q.need("f03.txt");
    let at = (big.center().x, big.center().y);
    q.at(at.0, at.1);
    q.wheel(-150.0);
    rest(&mut q);
    let small = q.need("f03.txt");
    assert!(small.height() < big.height() * 0.8, "the canvas zooms while nobody is in the box: {big:?} {small:?}");
    run(&mut q, "idex", "fit", json!({}));
    rest(&mut q);
    let was = std::cell::Cell::new(0.0);
    until(&mut q, "the canvas stands still", |q| {
        let h = q.need("f03.txt").height();
        h == was.replace(h)
    });
    // After a click into it, the wheel is for the folder.
    let f = q.need("f03.txt");
    q.click("f03.txt");
    q.wheel(-400.0);
    rest(&mut q);
    assert!(!q.says("f03.txt"), "the folder scrolls once somebody is in the box");
    // The first and the last one may be cut by the edges of the box.
    let same: Vec<f32> = q.stage.texts.iter().filter(|t| t.0.starts_with('f') && t.0.ends_with(".txt")).map(|t| t.1.height()).collect();
    assert!(same.len() > 4 && (same.iter().copied().fold(0.0, f32::max) - f.height()).abs() < 0.6, "the canvas stays as it is: {f:?} {same:?}");
    q.wheel(900.0);
    // Where it goes is written down on the canvas, and what it shows is still there after a while.
    until(&mut q, "the start of the folder", |q| q.says("inner"));
    q.double_click("inner");
    until(&mut q, "another folder is in the box", |q| q.says("deep.txt"));
    until(&mut q, "the canvas knows the folder", |_| std::fs::read_to_string(&ican).is_ok_and(|s| s.contains("studio/Box/inner\"")));
    let text = std::fs::read_to_string(&ican).unwrap();
    assert!(!text.contains(&w.home.to_string_lossy().replace('\\', "\\\\")) && !text.contains(&w.home.to_string_lossy().replace('\\', "/")), "addresses are said from the space on: {text}");
    // Keys go to it, and Esc leaves it.
    assert!(q.shell.guest(q.win).is_some_and(|g| g.app == "explorer"));
    q.hot("Escape");
    assert!(q.shell.guest(q.win).is_none());

    // The same in a page.
    let page = root.join("Papers.boxy");
    std::fs::write(&page, "{\"umodo\":\"boxy/1\",\"title\":\"Papers\"}\n{\"text\":\"What came in:\"}\n{\"embed\":\"Papers\",\"ui\":{\"area\":\"contents\",\"app\":\"explorer\",\"opens\":\"../../../../studio/Box\"},\"height\":300}\n{\"text\":\"And after it.\"}\n").unwrap();
    let mut q = w.window("idex", "page", json!({ "path": page }));
    until(&mut q, "the folder is in the page", |q| q.says("inner") && q.says("And after it."));
    let (a, b, c) = (q.need("What came in:"), q.need("inner"), q.need("And after it."));
    assert!(a.max.y < b.min.y && b.max.y < c.min.y, "it stands between the lines");
    q.double_click("inner");
    until(&mut q, "another folder is in the page", |q| q.says("deep.txt"));
    until(&mut q, "the page knows the folder", |_| std::fs::read_to_string(&page).is_ok_and(|s| s.contains("studio/Box/inner\"")));
}
