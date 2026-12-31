//! Automenus in radial menus, in the editor: one fills its band or all of its group, and what has no room is scrolled.

mod seen;
use seen::*;
use std::sync::Arc;
use umodo_core::sys::{Sys, Window};
use umodo_try::run;

/// Fourteen windows are open.
struct Many;
impl Sys for Many {
    fn windows(&self) -> Vec<Window> {
        (1..=14).map(|n| Window { id: n, title: format!("Window {n}"), app: "notepad.exe".into(), path: "C:/Windows/notepad.exe".into(), ..Default::default() }).collect()
    }
}

fn wings() -> Value {
    json!({
        "umodo": "menu/1", "title": "Around", "icon": "compass", "type": "wings", "center": {"button": "", "icon": "x"},
        "autos": [{"auto": "windows", "runs": "umodo:windows"}],
        "right": [{"steps": [{"auto": "windows"}, {}]}],
        "left": [{"steps": [{"button": "Here"}, {"button": "There"}]}]
    })
}

/// The names of the windows that are in sight in the menu, from the first one on.
fn windows(q: &Quiet) -> Vec<u32> {
    q.stage.texts.iter().filter(|t| t.1.min.x > 250.0 && t.1.max.x < 1500.0).filter_map(|t| t.0.strip_prefix("Window ")?.parse().ok()).collect()
}

#[test]
fn an_automenu_fills_its_group() {
    let w = World::on("radial", Arc::new(Many), vec![]);
    std::fs::write(w.core.home.assets("menus").join("Around.umenu"), wings().to_string()).unwrap();
    w.core.menus.load(&w.core.home);
    let file = || -> Value { serde_json::from_str(&w.file("assets/menus/Around.umenu")).unwrap() };
    let mut q = w.window("menus", "editor", json!({"menu": "Around"}));
    q.size(1700.0, 1000.0);
    rest(&mut q);
    // In its band alone there are three beside each other, and the wheel goes on to the others.
    assert_eq!(windows(&q), [1, 2, 3]);
    let turn = |q: &mut Quiet, by: f32| {
        let r = q.stage.texts.iter().find(|t| t.0.starts_with("Window ") && t.1.min.x > 250.0).unwrap().1;
        q.at(r.center().x, r.center().y);
        q.wheel(by);
        rest(q);
    };
    turn(&mut q, -80.0);
    assert_eq!(windows(&q), [3, 4, 5]);
    turn(&mut q, 400.0);
    q.click("Window 1");
    rest(&mut q);
    look(&q, "radial-1");
    // In its group, one step is below the other. The step that was empty is gone.
    q.click("This band");
    rest(&mut q);
    q.click("Its group");
    rest(&mut q);
    look(&q, "radial-2");
    assert_eq!(file()["right"], json!([{"steps": [{"auto": "windows", "grows": "down"}]}]));
    assert_eq!(windows(&q), (1..=9).collect::<Vec<_>>());
    turn(&mut q, -80.0);
    assert_eq!(windows(&q), (3..=11).collect::<Vec<_>>());
    // Fewer of them, and what they are first.
    let row = q.need("Steps").center().y;
    let n = q.stage.texts.iter().find(|t| t.0 == "9" && (t.1.center().y - row).abs() < 4.0).expect("how many there are").1.center();
    q.click_at(n.x, n.y);
    q.hot("Ctrl+A");
    q.write("4");
    q.hot("Enter");
    rest(&mut q);
    let r = q.need("Category item first");
    q.click_at(r.max.x + 24.0, r.center().y);
    rest(&mut q);
    look(&q, "radial-3");
    assert_eq!(file()["right"], json!([{"steps": [{"auto": "windows", "grows": "down", "category-first": true, "lines": 4}]}]));
    assert_eq!(windows(&q).len(), 3);
    assert!(q.stage.texts.iter().any(|t| t.0 == "Open windows" && t.1.min.x > 250.0));
    // Only other faces can be added beside it.
    run(&mut q, "menus", "tiling", Value::Null);
    look(&q, "radial-4");
    // All of it can be taken back.
    for _ in 0..3 {
        run(&mut q, "menus", "undo", Value::Null);
    }
    rest(&mut q);
    assert_eq!(file()["right"], wings()["right"]);
}
