//! A window that lies over the screen, for an app that draws on it: its panels, the tips bar and what pops up are there, and
//! everything beside them belongs to what is behind. And what an app says in the tips bar and in the cheat sheet.

use egui::{Color32, Ui, pos2};
use serde_json::Value;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use umodo_sdk::*;
use umodo_shell::NoDesk;
use umodo_shell::quiet::Quiet;

#[derive(Default)]
struct Seen {
    views: Vec<String>,
    ran: Vec<String>,
    long: f64,
}

/// It works on something that the program around the windows has too, so it runs on its thread.
struct Draws(Rc<RefCell<Seen>>);

impl App for Draws {
    fn manifest(&self) -> Manifest {
        let mut m = Manifest::new("draws", "Draws", "pencil", 265.0, "Draws on the screen");
        let all = [Edge::Left, Edge::Right].into_iter().zip(["tools", "colors"]);
        m.areas.push(all.fold(AreaKind::new("board", "Board", "pencil", "Where it draws"), |a, (e, s)| a.panel(Panel::at(e).with(Division::new(200.0, &[s])))));
        m.sections = vec![Section::new("tools", "Tools", "pencil", "What it draws"), Section::new("colors", "Colors", "droplet", "In which colors")];
        m.commands = vec![Command::new("undo", "Undo", "undo-2", &["Ctrl+Z"]).area("board").group("Edit")];
        let t = |keys: &str, does: &str| Taken { group: "Edit".into(), keys: keys.into(), does: does.into(), about: "As long as it is held".into(), area: "board".into() };
        m.takes = vec![t("F2+Wheel", "Another size"), t("Ctrl+Z", "Takes it back")];
        m.tips = vec!["Something to know.".into()];
        m
    }
    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let name = if v.is_main() { "main" } else { v.section() };
        self.0.borrow_mut().views.push(name.into());
        if ui.button(format!("Press {name}")).clicked() {
            self.0.borrow_mut().ran.push(name.into());
        }
        let long = self.0.borrow().long;
        let length = Reading { name: "Length".into(), value: format!("{long} px"), room: "99999 px".into(), ..Default::default() };
        let color = Reading { name: "RGB".into(), value: "255, 0, 0".into(), color: Some([255, 0, 0]), ..Default::default() };
        cx.tips_bar(if long > 0.0 { TipsBar { does: vec![("Drag".into(), "Moves it".into())], read: vec![length, color] } } else { TipsBar::default() });
    }
    fn run(&mut self, _: &mut Cx, r: &Run) -> bool {
        self.0.borrow_mut().ran.push(r.command.clone());
        true
    }
}

fn open(over: bool) -> (Quiet, Rc<RefCell<Seen>>) {
    thread_local!(static SEEN: RefCell<Option<Rc<RefCell<Seen>>>> = const { RefCell::new(None) });
    let seen = Rc::new(RefCell::new(Seen::default()));
    SEEN.with(|s| *s.borrow_mut() = Some(seen.clone()));
    let mut q = Quiet::new(1000.0, 700.0, Hello::default(), Arc::new(NoDesk));
    let start = |bell| Ok(umodo_sdk::here(Box::new(Draws(SEEN.with(|s| s.borrow().clone().unwrap()))), Arc::new(NoServices), bell));
    q.shell.install(Draws(seen.clone()).manifest(), Arc::new(start));
    if over { q.shell.add_over("draws", "board", Value::Null) } else { q.shell.open_window("draws") };
    // What lies behind shows wherever nothing is drawn.
    q.stage.back = Color32::from_rgb(1, 2, 3);
    q.at(500.0, 350.0);
    (q, seen)
}

/// What the app shows has changed without anything that the windows know of.
fn changed(q: &mut Quiet, seen: &Rc<RefCell<Seen>>, long: f64) {
    seen.borrow_mut().long = long;
    q.shell.apps.say("draws", ToApp::Event { name: "changed".into(), with: Value::Null });
    q.settle();
}

fn behind(q: &Quiet, x: usize, y: usize) -> bool {
    q.stage.image.pixels[y * q.stage.image.size[0] + x] == Color32::from_rgb(1, 2, 3)
}

#[test]
fn only_what_is_opened_lies_over_the_screen() {
    let (mut q, seen) = open(true);
    let takes = |q: &Quiet, x: f32, y: f32| q.shell.takes(q.win, pos2(x, y));
    for (x, y) in [(2, 2), (998, 2), (3, 350), (996, 350), (500, 350), (300, 670)] {
        assert!(behind(&q, x, y) && !takes(&q, x as f32, y as f32), "nothing is at {x}, {y}");
    }
    assert!(!behind(&q, 500, 690) && takes(&q, 500.0, 690.0), "the tips bar is at the very bottom");
    assert!(!seen.borrow().views.contains(&"main".to_string()), "the app isn't asked for what it has on the screen itself");

    // Near an edge its handle comes up, and only there.
    q.at(20.0, 200.0);
    assert!(!behind(&q, 5, 350) && behind(&q, 996, 350) && takes(&q, 5.0, 350.0) && !takes(&q, 20.0, 200.0));
    q.at(200.0, 200.0);
    assert!(behind(&q, 5, 350) && !takes(&q, 5.0, 350.0), "it is gone again");
    // The outermost line of pixels belongs to it too.
    q.at(0.0, 350.0).click_at(0.0, 350.0);
    assert!(q.says("Press tools") && !q.says("Press colors") && takes(&q, 100.0, 300.0) && !takes(&q, 400.0, 300.0));
    q.click("Press tools");
    assert_eq!(seen.borrow().ran, ["tools"]);
    // Dragging opens one too, as wide as it is dragged.
    q.at(998.0, 340.0).drag((998.0, 340.0), (700.0, 340.0));
    assert!(q.says("Press colors") && takes(&q, 720.0, 300.0) && !takes(&q, 680.0, 300.0));

    // How they are can be kept, and comes back.
    let area = q.shell.area_of(q.win).unwrap();
    let kept = q.shell.arrangement(area);
    let (mut other, _) = open(true);
    assert!(!other.says("Press colors"));
    let area = other.shell.area_of(other.win).unwrap();
    other.shell.arrange(area, &kept);
    other.settle();
    assert!(other.says("Press colors") && other.says("Press tools"));
}

#[test]
fn an_app_says_what_can_be_done_now() {
    let (mut q, seen) = open(false);
    assert!(q.says("Undo") && q.says("Something to know.") && !q.says("Length"), "its hotkeys, as long as it says nothing");
    changed(&mut q, &seen, 412.0);
    for s in ["Drag", "Moves it", "Length", "412 px", "RGB", "255, 0, 0"] {
        assert!(q.says(s), "{s} is missing");
    }
    assert!(!q.says("Undo") && !q.says("Something to know."));
    // What is measured keeps its place whatever it is.
    let at = q.need("Length");
    changed(&mut q, &seen, 9.0);
    assert!(q.need("Length") == at && (q.need("9 px").min.x - at.max.x - 5.0).abs() < 1.0);
    changed(&mut q, &seen, 0.0);
    assert!(q.says("Undo"));
}

#[test]
fn the_cheat_sheet_has_the_keys_that_an_area_takes() {
    let (mut q, seen) = open(true);
    q.hot("Esc+Alt");
    assert_eq!(q.shell.windows.len(), 2);
    q.newest(900.0, 600.0);
    q.settle();
    assert!(q.says("Another size") && q.says("F2") && q.says("Wheel"));
    assert!(q.says("Undo") && !q.says("Takes it back"), "what is a hotkey isn't said twice");
    q.write("size");
    assert!(q.says("Another size") && !q.says("Undo"));
    // Nothing runs with Enter, and the sheet stays: the keys themselves do it.
    q.hot("Enter");
    assert!(seen.borrow().ran.is_empty() && q.shell.windows.len() == 2);
}
