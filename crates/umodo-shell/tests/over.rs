//! A window that lies over the screen, for an app that draws on it: its panels, the tips bar and what pops up are there, and
//! everything beside them belongs to what is behind. And what an app says in the tips bar and in the cheat sheet.

use egui::{Color32, Key, Ui, pos2};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use umodo_host::*;
use umodo_shell::Desk;
use umodo_shell::quiet::Quiet;

#[derive(Default)]
struct Seen {
    views: Vec<String>,
    ran: Vec<String>,
    long: f64,
    typed: String,
    /// What it was told.
    told: Vec<(String, Value)>,
}

struct Draws(Arc<Mutex<Seen>>);

/// It draws on this part of the desktop, with this many pixels for a point.
const AT: [i32; 4] = [100, 50, 2100, 1450];
fn here() -> Over {
    Over { kind: "board".into(), at: AT, scale: 2.0, tips: Some(TipsBar::default()), ..Default::default() }
}

impl App for Draws {
    fn manifest(&self) -> Manifest {
        let mut m = Manifest::new("draws", "Draws", "pencil", 265.0, "Draws on the screen");
        let all = [Edge::Left, Edge::Right].into_iter().zip(["tools", "colors"]);
        m.areas.push(all.fold(AreaKind::new("board", "Board", "pencil", "Where it draws"), |a, (e, s)| a.panel(Panel::at(e).with(Division::new(200.0, &[s])))));
        m.sections = vec![Section::new("tools", "Tools", "pencil", "What it draws"), Section::new("colors", "Colors", "droplet", "In which colors")];
        m.commands = vec![Command::new("undo", "Undo", "undo-2", &["Ctrl+Z"]).area("board").group("Edit")];
        let t = |keys: &str, does: &str| Taken { group: "Edit".into(), keys: keys.into(), does: does.into(), about: "As long as it is held".into(), area: "board".into() };
        m.takes = vec![t("F2+Wheel", "Another size"), t("Ctrl+Z", "Takes it back"), t("Q", "By hand"), Taken { area: "over-screen".into(), ..t("G", "A picture of the screen") }];
        m.commands.push(Command::new("look", "Look at it", "eye", &["Q"]).area("list"));
        m.tips = vec!["Something to know.".into()];
        m
    }
    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let name = if v.is_main() { "main" } else { v.section() };
        let mut s = self.0.lock().unwrap();
        s.views.push(name.into());
        if ui.button(format!("Press {name}")).clicked() {
            s.ran.push(name.into());
        }
        if name == "tools" {
            ui.add(egui::TextEdit::singleline(&mut s.typed).hint_text("Its name"));
        }
        let long = s.long;
        let length = Reading { name: "Length".into(), value: format!("{long} px"), room: "99999 px".into(), ..Default::default() };
        let color = Reading { name: "RGB".into(), value: "255, 0, 0".into(), color: Some([255, 0, 0]), ..Default::default() };
        cx.tips_bar(if long > 0.0 { TipsBar { does: vec![("Drag".into(), "Moves it".into())], read: vec![length, color] } } else { TipsBar::default() });
    }
    fn run(&mut self, _: &mut Cx, r: &Run) -> bool {
        self.0.lock().unwrap().ran.push(r.command.clone());
        true
    }
    fn event(&mut self, cx: &mut Cx, name: &str, with: &Value) {
        match name {
            "draw" => cx.say(Say::Over(serde_json::from_value(with.clone()).unwrap())),
            "crash" => panic!("on purpose"),
            _ => self.0.lock().unwrap().told.push((name.into(), with.clone())),
        }
    }
}

/// It remembers what it is told to.
#[derive(Default)]
struct Keeps(Mutex<BTreeMap<String, Value>>);

impl Desk for Keeps {
    fn run(&self, what: &str, _: &Value, _: Option<Area>) -> Result<Value, String> {
        Err(what.into())
    }
    fn remember(&self, what: &str, value: &Value) {
        self.0.lock().unwrap().insert(what.into(), value.clone());
    }
    fn remembered(&self, what: &str) -> Value {
        self.0.lock().unwrap().get(what).cloned().unwrap_or_default()
    }
}

fn say(q: &mut Quiet, name: &str, with: Value) {
    q.shell.apps.say("draws", ToApp::Event { name: name.into(), with });
}

fn open(over: bool) -> (Quiet, Arc<Mutex<Seen>>) {
    let seen = Arc::new(Mutex::new(Seen::default()));
    let mut q = Quiet::new(1000.0, 700.0, Hello::default(), Arc::new(Keeps::default()));
    let s = seen.clone();
    let run = move |bell| {
        let s = s.clone();
        Ok(umodo_host::start("draws", move || Box::new(Draws(s)), Arc::new(NoServices), bell))
    };
    q.shell.install(Draws(seen.clone()).manifest(), Arc::new(run));
    if over {
        say(&mut q, "draw", json!(here()));
        for _ in 0..1000 {
            q.shell.before(&q.stage.ctx);
            if !q.shell.windows.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    } else {
        q.shell.open_window("draws");
    }
    // What lies behind shows wherever nothing is drawn.
    q.stage.back = Color32::from_rgb(1, 2, 3);
    q.at(500.0, 350.0);
    (q, seen)
}

/// What the app shows has changed without anything that the windows know of.
fn changed(q: &mut Quiet, seen: &Mutex<Seen>, long: f64) {
    seen.lock().unwrap().long = long;
    say(q, "changed", Value::Null);
    q.settle();
}

fn behind(q: &Quiet, x: usize, y: usize) -> bool {
    q.stage.image.pixels[y * q.stage.image.size[0] + x] == Color32::from_rgb(1, 2, 3)
}

fn takes(q: &Quiet, x: f32, y: f32) -> bool {
    q.shell.taken(q.win).iter().any(|r| r.contains(pos2(x, y)))
}

/// What the app was told last of its window over the screen. Until it has heard it.
fn told(q: &mut Quiet, seen: &Mutex<Seen>, is: impl Fn(&Value) -> bool) -> Value {
    let mut last = Value::Null;
    for _ in 0..400 {
        q.shell.tell_over();
        q.frame();
        last = seen.lock().unwrap().told.iter().rev().find(|t| t.0 == "over").map(|t| t.1.clone()).unwrap_or_default();
        if is(&last) {
            return last;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("{last}")
}

#[test]
fn only_what_is_opened_lies_over_the_screen() {
    let (mut q, seen) = open(true);
    for (x, y) in [(2, 2), (998, 2), (3, 350), (996, 350), (500, 350), (300, 670)] {
        assert!(behind(&q, x, y) && !takes(&q, x as f32, y as f32), "nothing is at {x}, {y}");
    }
    assert!(!behind(&q, 500, 690) && takes(&q, 500.0, 690.0), "the tips bar is at the very bottom");
    assert!(!seen.lock().unwrap().views.contains(&"main".to_string()), "the app isn't asked for what it has on the screen itself");

    // Near an edge its handle comes up, and only there.
    q.at(20.0, 200.0);
    assert!(!behind(&q, 5, 350) && behind(&q, 996, 350) && takes(&q, 5.0, 350.0) && !takes(&q, 20.0, 200.0));
    q.at(200.0, 200.0);
    assert!(behind(&q, 5, 350) && !takes(&q, 5.0, 350.0), "it is gone again");
    // The outermost line of pixels belongs to it too.
    q.at(0.0, 350.0).click_at(0.0, 350.0);
    assert!(q.says("Press tools") && !q.says("Press colors") && takes(&q, 100.0, 300.0) && !takes(&q, 400.0, 300.0));
    q.click("Press tools");
    assert_eq!(seen.lock().unwrap().ran, ["tools"]);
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
fn the_app_hears_what_it_has_to_leave_to_the_panels() {
    let (mut q, seen) = open(true);
    let clear = |t: &Value| t["clear"].as_array().unwrap().iter().map(|v| v.as_i64().unwrap() as i32).collect::<Vec<_>>();
    let t = told(&mut q, &seen, |t| t["clear"].is_array());
    assert_eq!((clear(&t)[0], clear(&t)[1], clear(&t)[2]), (AT[0], AT[1], AT[2]), "in pixels of the desktop");
    assert!(clear(&t)[3] < AT[3] && t["keys"] == false, "the tips bar is at the bottom");
    assert_eq!(t["area"], json!(q.shell.area_of(q.win)));
    q.at(0.0, 350.0).click_at(0.0, 350.0);
    let t = told(&mut q, &seen, |t| clear(t)[0] > AT[0]);
    assert!((480..=520).contains(&clear(&t)[0]), "200 points, and the handle: {t}");

    // A field that is written in gets the keys of the app that has caught them.
    q.click("Its name");
    told(&mut q, &seen, |t| t["keys"] == true);
    q.stage.key(Key::A, true).text("a").key(Key::A, false);
    q.settle();
    assert_eq!(seen.lock().unwrap().typed, "a");
    q.click_at(600.0, 300.0);
    told(&mut q, &seen, |t| t["keys"] == false);
}

#[test]
fn it_goes_with_the_app_and_comes_back_as_it_was() {
    let (mut q, _) = open(true);
    // It doesn't count as a window of Umodo's: nothing of it is there after a new start, and it ends nothing.
    let kept = serde_json::to_string(&q.shell.as_work()).unwrap();
    assert!(!kept.contains("draws"), "{kept}");
    q.at(0.0, 350.0).click_at(0.0, 350.0);
    assert!(q.says("Press tools"));
    let first = q.win;
    let gone = |q: &mut Quiet| {
        for _ in 0..1000 {
            q.shell.before(&q.stage.ctx);
            if q.shell.windows.is_empty() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("it is still there");
    };
    say(&mut q, "draw", Value::Null);
    gone(&mut q);
    assert!(q.shell.is_over(first).is_none() && !q.shell.asks.iter().any(|a| matches!(a, umodo_shell::Ask::Quit)));
    // What its tips bar says comes with it, and it can do without one.
    let back = |q: &mut Quiet, tips| {
        say(q, "draw", json!(Over { tips, ..here() }));
        for _ in 0..1000 {
            q.shell.before(&q.stage.ctx);
            if let Some(w) = q.shell.windows.last() {
                q.win = w.id;
                q.settle();
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("it doesn't come");
    };
    back(&mut q, Some(TipsBar { does: vec![("Click".into(), "Ends it".into())], read: vec![] }));
    assert!(q.says("HOTKEYS") && q.says("Ends it") && q.says("Press tools"), "and the panel is open again");
    say(&mut q, "draw", json!(Over { tips: None, ..here() }));
    for _ in 0..200 {
        q.frame();
        if !q.says("HOTKEYS") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(!q.says("HOTKEYS") && q.shell.windows.len() == 1);
    // When the app breaks, nothing of it stays on the screen.
    say(&mut q, "crash", Value::Null);
    gone(&mut q);
}

#[test]
fn an_app_says_what_can_be_done_now() {
    let (mut q, seen) = open(false);
    assert!(!q.shell.contexts(q.win).contains("draws:over-screen"));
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
    assert!(q.says("By hand") && q.says("Look at it"), "the same key is for something else in another area");
    // Some keys are only for what lies over the screen.
    let held = |q: &Quiet| q.shell.windows.iter().map(|w| q.shell.contexts(w.id).contains("draws:over-screen")).collect::<Vec<_>>();
    assert!(q.says("A picture of the screen") && held(&q) == [true, true]);
    q.write("size");
    assert!(q.says("Another size") && !q.says("Undo"));
    // Nothing runs with Enter, and the sheet stays: the keys themselves do it.
    q.hot("Enter");
    assert!(seen.lock().unwrap().ran.is_empty() && q.shell.windows.len() == 2);
}

#[test]
fn questions_wait_while_an_app_draws() {
    let (mut q, _) = open(true);
    let button = vec![("Install".into(), String::new(), String::new(), Args(Value::Null))];
    q.shell.ask("plug", "There is a bridge", button);
    q.shell.toast("check", "It is saved", None);
    q.settle();
    assert!(q.stage.find("It is saved").is_some() && q.stage.find("There is a bridge").is_none());
    for _ in 0..8 {
        q.wait(6.0);
    }
    assert!(q.stage.find("It is saved").is_none());
    assert_eq!(q.shell.toasts.len(), 1, "it is there still");
}

#[test]
fn an_area_can_be_shown_there_itself() {
    let (mut q, seen) = open(true);
    let here = |shows: bool| Over { shows, moves: true, takes: vec![[1100, 650, 1300, 750]], tips: None, ..here() };
    assert!(!q.says("Press main"));
    say(&mut q, "draw", json!(here(true)));
    for _ in 0..400 {
        q.frame();
        if q.says("Press main") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    q.settle();
    // Two pixels are a point, and its left upper corner is at 100, 50.
    assert!(q.says("Press main") && takes(&q, 550.0, 325.0) && !takes(&q, 480.0, 325.0) && !takes(&q, 20.0, 650.0));
    assert!(behind(&q, 700, 500), "nothing is behind it");
    // Dragged to another place, it takes the mouse where it took it.
    q.shell.over_moved(q.win, [200, 40, 2200, 1440]);
    assert_eq!(q.shell.is_over(q.win).map(|o| (o.at, o.takes[0])), Some(([200, 40, 2200, 1440], [1200, 640, 1400, 740])));
    assert!(takes(&q, 550.0, 325.0) && !takes(&q, 480.0, 325.0));
    for _ in 0..400 {
        if seen.lock().unwrap().told.iter().any(|t| t.0 == "over-moved" && t.1["at"] == json!([200, 40, 2200, 1440])) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the app wasn't told");
}

#[test]
fn a_line_lies_over_the_windows_of_all_programs() {
    let (mut q, _) = open(false);
    let note = |name: &str, text: &str| Note { name: name.into(), icon: "mic".into(), text: text.into(), ..Default::default() };
    // Where nothing can, it is a toast.
    q.shell.note("draws", note("", "Nobody floats"));
    q.settle();
    assert!(q.shell.notes.is_empty() && q.says("Nobody floats"));
    q.shell.has_notes = true;
    q.shell.note("draws", note("", "One"));
    q.shell.note("draws", note("other", "Two"));
    q.shell.note("draws", note("", "Three"));
    q.shell.note("else", note("", "Four"));
    let all = |q: &Quiet| q.shell.notes.iter().map(|n| n.note.text.clone()).collect::<Vec<_>>();
    assert_eq!(all(&q), ["Two", "Three", "Four"], "one takes the place of the one with its name");
    q.shell.note("draws", note("other", ""));
    assert_eq!(all(&q), ["Three", "Four"]);
    let mut size = egui::Vec2::ZERO;
    q.stage.frame(0.1, |ui| size = umodo_shell::view::note(ui, "mic", "Short"));
    let mut long = egui::Vec2::ZERO;
    q.stage.frame(0.1, |ui| long = umodo_shell::view::note(ui, "mic", &"A line that goes on. ".repeat(20)));
    assert!(size.x < 130.0 && size.y < 75.0 && long.x > 400.0 && long.x < 480.0 && long.y > size.y + 40.0, "{size} {long}");
}
