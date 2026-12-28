//! Every control of default metal, drawn into pictures without a window:
//! `cargo run -p metalcore --example gallery -- <folder>`

use egui::{Color32, Ui, vec2};
use metalcore::render::Stage;
use metalcore::*;

#[derive(Clone)]
struct State {
    on: [bool; 8],
    n: usize,
    text: String,
    long: String,
    int: i32,
    float: f64,
    low: f64,
    high: f64,
    pick: Option<usize>,
    stars: u32,
    color: Color32,
    ms: i64,
    day: Option<jiff::civil::Date>,
    tags: Vec<String>,
    tab: usize,
    shares: Vec<f32>,
    hotkey: String,
}

fn state() -> State {
    State {
        on: [true, false, true, false, true, false, true, false],
        n: 1,
        text: "Lisbon in March".into(),
        long: "First line\nSecond line, longer than the first one\nThird".into(),
        int: 12,
        float: 0.35,
        low: 20.0,
        high: 65.0,
        pick: Some(1),
        stars: 3,
        color: Color32::from_rgb(74, 222, 170),
        ms: 50_700_000,
        day: Some(jiff::civil::date(2026, 11, 20)),
        tags: vec!["travel".into(), "food".into(), "museums".into()],
        tab: 0,
        shares: vec![0.5, 0.5],
        hotkey: "Ctrl+Shift+P".into(),
    }
}

fn left(ui: &mut Ui, s: &mut State) {
    nest("mouse-pointer-click", "Buttons").info("12").show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.btn("play", "Run", "Runs it once\nCtrl+Enter");
            ui.add(Btn::new("Install").icon("download").main());
            ui.add(Btn::new("Delete").icon("trash-2").danger());
            ui.add(Btn::new("Menu").arrow());
        });
        ui.horizontal(|ui| {
            for (i, icon) in ["bold", "italic", "underline", "strikethrough"].into_iter().enumerate() {
                if ui.add(Btn::new("").icon(icon).on(s.on[i]).tip(icon)).clicked() {
                    s.on[i] = !s.on[i];
                }
            }
            divider(ui);
            toggle::segments(ui, &mut s.n, &[(0, "list", "List", "A list"), (1, "layout-grid", "Grid", "A grid"), (2, "table", "Table", "A table")]);
        });
        ui.horizontal(|ui| {
            ui.add(Btn::new("").icon("star").big().tip("Favorite"));
            ui.add(Btn::new("").icon("mic").big().main());
            ui.add(Btn::new("").icon("bot").big().on(true));
            ui.add_enabled(false, Btn::new("Not now").icon("clock"));
            ui.add(Btn::new("Flat one").icon("feather").flat());
        });
        flow::Flow::new(90.0, 26.0).show(ui, 5, |ui, i| {
            ui.add(Btn::new(["Copy", "Cut", "Paste", "Duplicate", "Move to…"][i]).icon(["copy", "scissors", "clipboard", "copy-plus", "folder-input"][i]).fill());
        });
    });
    nest("toggle-right", "Yes or no").show(ui, |ui| {
        ui.horizontal(|ui| {
            toggle::check(ui, &mut s.on[0], "Bookmarks");
            toggle::check(ui, &mut s.on[1], "History");
            toggle::switch(ui, &mut s.on[2], "Sync");
            toggle::switch(ui, &mut s.on[3], "");
        });
        ui.horizontal(|ui| {
            toggle::radios(ui, &mut s.n, &[(0, "Day"), (1, "Week"), (2, "Month")]);
            toggle::rate(ui, &mut s.stars, 5);
            button::padlock(ui, &mut s.on[4], "Lock");
            button::eye(ui, &mut s.on[5], "Show");
        });
    });
    nest("sliders-horizontal", "Values").show(ui, |ui| {
        Setv::new("move-horizontal", "Width").slide(ui, &mut s.int, 0.0, 40.0, 1.0, "px", 8);
        Setv::new("blend", "Opacity").copy(true).slide(ui, &mut s.float, 0.0, 1.0, 0.01, "", 0.35);
        Setv::new("palette", "Color").color(ui, &mut s.color, Some(Color32::RED));
        Setv::new("moon", "Dark").switch(ui, &mut s.on[6], true);
        Setv::new("align-left", "Direction").mixed(true).choose(ui, &mut s.n, &[(0, "Row"), (1, "Column"), (2, "Grid")], Some(1));
        ui.add(Slide::range(&mut s.low, &mut s.high, 0.0, 100.0).step(5.0).marks([25.0, 50.0, 75.0]));
    });
}

fn right(ui: &mut Ui, s: &mut State) {
    nest("pencil", "Text").show(ui, |ui| {
        Field::new(&mut s.text).icon("search").clear().faint("Search").show(ui);
        Field::new(&mut s.long).lines(3).show(ui);
        Tags { faint: "Add a tag", known: &["trains".into(), "food".into()], hue: Some(200.0) }.show(ui, &mut s.tags);
        ui.horizontal(|ui| {
            Drop::new([Choice::new("folder", "Folders"), Choice::new("tag", "Tags"), Choice::line(""), Choice::new("crosshair", "Contexts")]).show(ui, &mut s.pick);
            ui.add(Num::new(&mut s.int).arrows().unit("px").wide(80.0));
            hotkey_button(ui, &mut s.hotkey, "No hotkey");
        });
        ui.horizontal(|ui| {
            TimeBox::new(&mut s.ms).show(ui);
            Day::new(&mut s.day, jiff::civil::date(2026, 11, 18)).show(ui);
            color_button(ui, &mut s.color, true, "The color of the lines");
            number::dial(ui, &mut s.float, 0.0, 1.0, 0.01, 34.0, "Turn");
        });
    });
    nest("layers", "Levels").show(ui, |ui| {
        nest("box", "Second level").show(ui, |ui| {
            nest("", "Third level").show(ui, |ui| {
                ui.ent("file-text", "Notes about the trip");
                ui.faint("Changed yesterday");
            });
            nest("", "Folded").closed().show(ui, |_| ());
        });
        nest("", "With a small header").mini().show(ui, |ui| {
            ui.md("Some **bold** and *slanted* text with `code`, ~~gone~~ and [a link](x).");
        });
        columns_of_segs(ui);
    });
    let t = th(ui);
    nest("chart-line", "Shown").show(ui, |ui| {
        Tabs::new(&[("chart-line", "Lines"), ("chart-pie", "Shares"), ("", "Text")]).counts(&[3, 5]).show(ui, &mut s.tab);
        ui.horizontal(|ui| {
            show::spark(ui, &[3.0, 5.0, 4.0, 8.0, 7.0, 9.0, 6.0, 11.0], vec2(90.0, 26.0), t.c.accent);
            show::bars(ui, &[3.0, 5.0, 4.0, 8.0, 7.0, 9.0, 6.0, 11.0], vec2(70.0, 26.0), t.c.accent_2);
            show::pie(ui, &[(3.0, t.hue(160.0)), (2.0, t.hue(280.0)), (1.0, t.hue(40.0))], 26.0);
            show::ring(ui, 0.7, 30.0, "dumbbell");
            show::ring(ui, 1.2, 30.0, "flame");
            show::sound(ui, &[0.2, 0.5, 0.9, 0.4, 0.7, 0.3, 0.8, 0.5, 0.2, 0.6, 0.9, 0.3], 30.0, t.c.danger);
        });
        show::progress(ui, 0.75, ui.available_width(), "120 of 160 g", Some(0.8));
        show::progress(ui, 1.2, ui.available_width(), "72 of 60 g", None);
        show::progress(ui, 0.4, ui.available_width(), "", None);
        ui.horizontal(|ui| {
            show::chip(ui, "tag", "travel", Some(200.0));
            show::chip(ui, "", "museums", Some(30.0));
            show::chip(ui, "", "plain", None);
            key_caps(ui, "Ctrl+Shift+P");
            ui.faint("日本語 한국어 العربية 🙂🚲");
        });
    });
}

fn columns_of_segs(ui: &mut Ui) {
    let mut shares = vec![1.0, 1.0, 1.0];
    flow::columns(ui, "segs", &mut shares, 60.0, |ui, i| {
        let s = match i {
            0 => seg().badge("", "Raised"),
            1 => seg().sunken().badge("", "Sunken"),
            _ => seg().moat().sunken().tint(190.0).badge("", "Moat"),
        };
        s.show(ui, |ui| {
            ui.add(Btn::new("One").fill());
        });
    });
}

fn draw(ui: &mut Ui, s: &mut State) {
    let t = th(ui);
    egui::CentralPanel::default().frame(egui::Frame::new().fill(t.c.panel).inner_margin(10)).show(ui, |ui| {
        let mut shares = std::mem::take(&mut s.shares);
        flow::split(ui, "two", &mut shares, 200.0, |ui, i| if i == 0 { left(ui, s) } else { right(ui, s) });
        s.shares = shares;
    });
}

fn main() {
    let to = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or("gallery".into()));
    std::fs::create_dir_all(&to).unwrap();
    for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
        let mut stage = Stage::new(900.0, 760.0).with_theme(theme);
        let mut s = state();
        stage.settle(|ui| draw(ui, &mut s));
        stage.save(&to.join(format!("{name}.png")));
    }
    // Something open, and a tooltip.
    let mut stage = Stage::new(900.0, 760.0);
    let mut s = state();
    stage.settle(|ui| draw(ui, &mut s));
    let at = std::env::args().skip(2).filter_map(|a| a.split_once(',').map(|(x, y)| (x.parse::<f32>().unwrap(), y.parse::<f32>().unwrap()))).collect::<Vec<_>>();
    for (i, (x, y)) in at.iter().enumerate() {
        stage.mouse(*x, *y);
        stage.settle(|ui| draw(ui, &mut s));
        stage.save(&to.join(format!("over-{i}.png")));
        for down in [true, false] {
            stage.button(*x, *y, egui::PointerButton::Primary, down);
            stage.frame(0.02, |ui| draw(ui, &mut s));
        }
        stage.settle(|ui| draw(ui, &mut s));
        stage.save(&to.join(format!("click-{i}.png")));
        stage.key(egui::Key::Escape, true);
        stage.settle(|ui| draw(ui, &mut s));
    }
}
