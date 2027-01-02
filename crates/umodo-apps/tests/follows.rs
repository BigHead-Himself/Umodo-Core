//! Two parts of apps on a canvas with a wire between them: a folder, and a preview of what is chosen there.

use serde_json::json;
use umodo_try::{World, rest, until};

/// What is chosen in one part shows in the other, as long as there is a wire between them.
#[test]
fn a_part_follows_another_through_a_wire() {
    let w = World::new("parts-wired");
    let root = w.core.home.spaces().join("Shelf");
    std::fs::create_dir_all(root.join("_space/idex")).unwrap();
    std::fs::create_dir_all(w.home.join("studio/Box")).unwrap();
    for n in ["one", "two"] {
        std::fs::write(w.home.join(format!("studio/Box/{n}.txt")), format!("Words of number {n}")).unwrap();
    }
    std::fs::write(root.join("_space/id.json"), "{\"umodo\":\"id/1\",\"id\":\"sh3lf0000002\"}\n").unwrap();
    let ican = root.join("_space/idex/_.ican");
    let things = json!([
        {"ui": {"area": "contents", "app": "explorer", "opens": "../../../../studio/Box", "state": {"seek": {"umodo": "seek/1", "view": {"as": "list"}}}}, "id": "ex01", "at": [0, 0], "size": [420, 300], "placed": true},
        {"ui": {"area": "preview", "app": "explorer"}, "id": "ex02", "at": [480, 0], "size": [420, 300], "placed": true},
    ]);
    let canvas = |wires: serde_json::Value| json!({"umodo": "ican/1", "view": [450, 240, 1], "things": things, "wires": wires}).to_string();
    std::fs::write(&ican, canvas(json!([{"from": "ex01", "to": "ex02", "id": "w001", "type": "link"}]))).unwrap();

    let mut q = w.window("idex", "canvas", json!({ "path": root }));
    until(&mut q, "the folder is in its box", |q| q.says("one.txt") && q.says("two.txt"));
    assert!(!q.says("Words of number one"));
    // The preview of the folder lists its files too, further right.
    let click = |q: &mut umodo_try::Quiet, name: &str| {
        let at = q.stage.texts.iter().filter(|t| t.0 == name).map(|t| t.1.center()).min_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
        q.click_at(at.x, at.y);
    };
    click(&mut q, "one.txt");
    until(&mut q, "the preview shows the first one", |q| q.says("Words of number one"));
    click(&mut q, "two.txt");
    until(&mut q, "and then the second one", |q| q.says("Words of number two") && !q.says("Words of number one"));

    // Without the wire it stays as it is. The canvas itself is written down first.
    let still = |q: &mut umodo_try::Quiet| {
        for _ in 0..10 {
            std::thread::sleep(std::time::Duration::from_millis(200));
            rest(q);
        }
    };
    still(&mut q);
    std::fs::write(&ican, canvas(json!([]))).unwrap();
    still(&mut q);
    until(&mut q, "the folder is still there", |q| q.says("one.txt"));
    click(&mut q, "one.txt");
    rest(&mut q);
    std::thread::sleep(std::time::Duration::from_millis(300));
    rest(&mut q);
    assert!(q.says("Words of number two") && !q.says("Words of number one"), "nothing follows any more: {:?}", q.stage.texts.iter().map(|t| &t.0).collect::<Vec<_>>());
}
