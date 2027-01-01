//! What an app can do with the sections around its areas: show one in a window of its own, have several of a kind, keep the
//! panels and bring them back; and hotkeys that somebody gives to things of the app while it runs.

use egui::Ui;
use serde_json::{Value, json};
use std::sync::Arc;
use umodo_host::*;
use umodo_shell::NoDesk;
use umodo_shell::model::{Panels, State};
use umodo_shell::quiet::Quiet;

#[derive(Default)]
struct Songs {
    kept: Value,
    said: String,
}

impl App for Songs {
    fn manifest(&self) -> Manifest {
        let mut m = Manifest::new("songs", "Songs", "music", 40.0, "Has panels to play with");
        m.areas.push(AreaKind::new("main", "Main", "music", "All of it").panel(Panel::at(Edge::Left).with(Division::new(200.0, &["list"]))).panel(Panel::at(Edge::Right).with(Division::new(150.0, &["words"]).hidden(&["infos"]))));
        m.sections = vec![Section::new("list", "List", "list", "Songs").many(), Section::new("words", "Words", "text", "What is sung"), Section::new("infos", "Infos", "info", "Which infos are shown")];
        m.commands = [("fly", "F6"), ("keep", "F7"), ("back", "F8"), ("give", "F9")].map(|(n, k)| Command::new(n, n, "square", &[k])).to_vec();
        m.commands.push(Command::new("play", "Play", "play", &[]));
        m
    }
    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        cx.context("songs:here");
        ui.label(match v.part {
            Part::Section(name) => format!("This is {name}, {}", if v.flat { "flat" } else { "upright" }),
            _ => self.said.clone(),
        });
    }
    fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        let area = r.area.unwrap_or_default();
        match r.command.as_str() {
            "fly" => cx.fly(area, "infos", [320.0, 240.0]),
            "keep" => cx.arrangement(area),
            "back" => cx.arrange(area, self.kept.clone()),
            "give" => cx.hotkeys("songs:here", vec![("Ctrl+Shift+J".into(), "play".into(), json!({ "song": "Time" }).into())]),
            "play" => self.said = format!("Plays {}", r.args.text("song")),
            _ => return false,
        }
        true
    }
    fn event(&mut self, _: &mut Cx, name: &str, with: &Value) {
        if name == "arrangement" {
            self.kept = with["ui"].clone();
            self.said = "It is kept".into();
        }
    }
}

fn open() -> Quiet {
    let mut q = Quiet::new(1000.0, 700.0, Hello::default(), Arc::new(NoDesk));
    let start = |bell| Ok(umodo_host::start("songs", || Box::new(Songs::default()), Arc::new(NoServices), bell));
    q.shell.install(Songs::default().manifest(), Arc::new(start));
    q.shell.open_window("songs");
    q.settle();
    q.at(500.0, 350.0);
    q
}

#[test]
fn a_section_flies_and_is_closed_by_the_same() {
    let mut q = open();
    assert!(!q.says("This is infos, upright"));
    q.hot("F6");
    let new = q.shell.windows.last().unwrap().id;
    assert!(new != q.win && q.shell.windows.len() == 2);
    assert_eq!(q.shell.sizes[&new], egui::vec2(320.0, 240.0));
    let first = std::mem::replace(&mut q.win, new);
    q.settle();
    assert!(q.says("This is infos, upright") && !q.says("This is words, upright"), "only that section");
    q.win = first;
    q.at(500.0, 350.0).hot("F6");
    assert_eq!(q.shell.windows.len(), 1, "once more, and it is gone");
}

#[test]
fn a_kind_can_be_there_several_times() {
    let mut q = open();
    let strip = |q: &Quiet| q.shell.live[&q.win].geo.inner[0].sides.iter().find(|s| s.edge == Edge::Left).unwrap().divisions[0].strip.clone().unwrap();
    for _ in 0..2 {
        let plus = strip(&q).plus.expect("a plus: there can always be one more").center();
        q.click_at(plus.x, plus.y);
        // The menu lies over the section of that name.
        let n = q.stage.texts.iter().rposition(|t| t.0 == "List").unwrap();
        let c = q.stage.texts[n].1.center();
        q.click_at(c.x, c.y);
    }
    for s in ["This is list, upright", "This is list~2, upright", "This is list~3, upright", "List 2", "List 3"] {
        assert!(q.says(s), "{s}: {:?}", q.stage.texts);
    }
    // One that is hidden is gone, and its number is free again. The first one is only hidden.
    let win = q.win;
    let panels = |q: &mut Quiet, f: &dyn Fn(&mut Panels)| {
        let w = q.shell.windows.iter_mut().find(|w| w.id == win).unwrap();
        f(&mut w.now_mut().inner.values_mut().next().unwrap().now_mut().panels);
        q.settle();
    };
    panels(&mut q, &|p| ["list~2", "list"].iter().for_each(|n| p.side_mut(Edge::Left).divisions[0].set(n, State::Hidden)));
    assert!(!q.says("This is list, upright") && !q.says("List 2") && q.says("This is list~3, upright"));
    panels(&mut q, &|p| (0..2).for_each(|_| p.add("list", Edge::Left, 0)));
    assert!(q.says("This is list, upright") && q.says("This is list~2, upright") && q.says("This is list~3, upright"));
}

#[test]
fn panels_are_kept_and_brought_back() {
    let mut q = open();
    let wide = |q: &Quiet| q.shell.live[&q.win].geo.inner[0].sides.iter().find(|s| s.edge == Edge::Left).unwrap().divisions[0].rect.width();
    let was = wide(&q);
    q.hot("F7");
    assert!(q.says("It is kept"));
    let h = q.shell.live[&q.win].geo.inner[0].sides.iter().find(|s| s.edge == Edge::Left).unwrap().handle.unwrap().center();
    q.drag((h.x, h.y), (h.x + 80.0, h.y));
    q.at(500.0, 350.0).hot("`+D");
    assert!(wide(&q) > was + 60.0 && !q.says("This is words, upright"));
    q.at(500.0, 350.0).hot("F8");
    assert!((wide(&q) - was).abs() < 1.0 && q.says("This is words, upright"), "{} {was}", wide(&q));
}

#[test]
fn hotkeys_that_come_while_it_runs() {
    let mut q = open();
    q.hot("Ctrl+Shift+J");
    assert!(!q.says("Plays Time"));
    q.hot("F9").hot("Ctrl+Shift+J");
    assert!(q.says("Plays Time"));
}
