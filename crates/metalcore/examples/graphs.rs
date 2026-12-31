//! Pictures of the graphs: `cargo run -p metalcore --example graphs -- <folder>`.

use egui::{Color32, Ui, vec2};
use metalcore::graph::{self, Bubble, Bubbles, Form, Graph, Heat, Names, Node, Nodes, Ranges, Rings, Series, Share, Tie, Treemap};
use metalcore::render::Stage;
use metalcore::{Lane, Lanes, Span, Theme, th};

const HOUR: f64 = 3600e6;

fn noise(i: usize) -> f64 {
    ((i * 7919 + 13) % 101) as f64 / 101.0
}

fn cell(ui: &mut Ui, w: f32, h: f32, f: impl FnOnce(&mut Ui)) {
    ui.allocate_ui(vec2(w, h), |ui| {
        ui.set_min_size(vec2(w, h));
        f(ui)
    });
}

fn draw(ui: &mut Ui, view: &mut (f64, f64)) {
    let t = th(ui);
    let day = graph::days(2026, 11, 18) as f64 * 24.0 * HOUR;
    let c = |i: usize| t.hue([210.0, 140.0, 35.0, 280.0, 0.0][i % 5]);
    let series: Vec<Series> = (0..3).map(|k| Series::new(["Sleep", "Work", "Walks"][k], c(k), (0..30).map(|i| [day + i as f64 * 24.0 * HOUR, 2.0 + 6.0 * noise(i + k * 40)]).collect())).collect();
    let few: Vec<Series> = (0..2).map(|k| Series::new(["2025", "2026"][k], c(k), (0..6).map(|i| [i as f64, 10.0 + 60.0 * noise(i + k * 9)]).collect())).collect();
    let names: Vec<String> = ["Jan", "Feb", "Mar", "Apr", "May", "Jun"].map(String::from).to_vec();
    ui.horizontal(|ui| {
        cell(ui, 440.0, 220.0, |ui| { Graph::new("a", &series).time().unit("h").goal(8.0, "Goal").show(ui); });
        cell(ui, 440.0, 220.0, |ui| { Graph::new("b", &few).form(Form::Bars).names(&names).titles("Month", "Income").show(ui); });
    });
    ui.horizontal(|ui| {
        cell(ui, 440.0, 200.0, |ui| { Graph::new("c", &series).form(Form::Stack).time().show(ui); });
        let b: Vec<Bubble> = (0..12).map(|i| Bubble { name: format!("Item {i}"), x: noise(i) * 10.0, y: noise(i + 50) * 100.0, size: noise(i + 90) * 9.0, color: c(i) }).collect();
        cell(ui, 440.0, 200.0, |ui| { Bubbles::new("d", &b).titles("Price", "Rating", "Weight").trend(true).show(ui); });
    });
    ui.horizontal(|ui| {
        let s: Vec<Share> = (0..5).map(|i| Share { name: format!("Folder {i}"), value: 1.0 + noise(i) * 9.0, color: c(i), on: i == 1, parts: vec![Share { name: "One".into(), value: (1.0 + noise(i) * 9.0) * 0.6, color: c(i + 1), ..Default::default() }, Share { name: "Two".into(), value: (1.0 + noise(i) * 9.0) * 0.4, color: c(i + 2), ..Default::default() }] }).collect();
        cell(ui, 300.0, 180.0, |ui| { graph::treemap(ui, "e", &s, "GB", 180.0); });
        cell(ui, 180.0, 180.0, |ui| { graph::rings(ui, "f", &s, 176.0, "In all", &|v| format!("{v:.1} GB")); });
        let n: Vec<Node> = (0..9).map(|i| Node { name: format!("Note {i}"), icon: "file-text".into(), color: c(i), size: noise(i) as f32, group: None }).collect();
        cell(ui, 390.0, 180.0, |ui| { graph::nodes(ui, "g", &n, &[(0, 1), (0, 2), (0, 3), (3, 4), (3, 5), (6, 7), (7, 8), (0, 6)], 180.0); });
    });
    graph::heat_days(ui, "h", graph::days(2026, 6, 1), graph::days(2026, 11, 18), &|d| Some(noise(d as usize) * 8.0), Color32::from_rgb(70, 190, 110), 13.0, &|v| format!("{v:.1} h"));
    let span = |id: u64, a: f64, b: f64, text: &str, k: usize| Span { id, from: day + a * HOUR, to: day + b * HOUR, text: text.into(), icon: "file".into(), color: c(k), ..Default::default() };
    let lanes = vec![
        Lane { title: "Programs".into(), icon: "app-window".into(), spans: vec![span(1, 8.0, 9.5, "Obsidian", 3), span(2, 9.6, 12.0, "Blender", 2), span(3, 13.0, 16.2, "Excel", 1)], ..Default::default() },
        Lane { title: "Projects".into(), icon: "folder".into(), spans: vec![span(4, 8.0, 12.0, "Umodo", 0), Span { faint: true, ..span(5, 13.0, 17.0, "BigHead", 4) }], ..Default::default() },
        Lane { title: "Heart rate".into(), icon: "heart".into(), color: Some(c(4)), curve: (0..200).map(|i| (day + (7.0 + i as f64 * 0.06) * HOUR, 0.3 + 0.5 * noise(i / 6) as f32)).collect(), high: 40.0, ..Default::default() },
    ];
    Lanes::new("i", &lanes, view, (day, day + 24.0 * HOUR)).now(day + 14.5 * HOUR).chosen(Some(2)).edit(900e6).show(ui);
}

/// What they offer besides.
fn more(ui: &mut Ui) {
    let t = th(ui);
    let day = graph::days(2026, 11, 18) as f64 * 24.0 * HOUR;
    let c = |i: usize| t.hue([210.0, 140.0, 35.0, 280.0, 0.0][i % 5]);
    let names: Vec<String> = ["January", "February", "March", "April", "May", "June"].map(String::from).to_vec();
    let few: Vec<Series> = (0..3).map(|k| Series::new(["Walks", "Work", "Sleep"][k], c(k), (0..6).map(|i| [i as f64, 10.0 + 60.0 * noise(i + k * 9)]).collect())).collect();
    let far: Vec<Series> = vec![Series::new("Size", c(0), (0..14).map(|i| [day + i as f64 * 24.0 * HOUR, 40000.0 * noise(i + 3)]).collect()), Series::new("Rating", c(2), (0..14).map(|i| [day + i as f64 * 24.0 * HOUR, if i == 5 { f64::NAN } else { 1.0 + 4.0 * noise(i + 30) }]).collect())];
    let size = |v: f64| format!("{:.0} kB", v / 1000.0);
    let stars = |v: f64| format!("{v:.1}");
    ui.horizontal(|ui| {
        cell(ui, 440.0, 220.0, |ui| { Graph::new("a", &few).form(Form::Pile).names(&names).flip(true).values(true).titles("Month", "Hours").show(ui); });
        cell(ui, 440.0, 220.0, |ui| { Graph::new("b", &far).time().ranges(Ranges::Own).smooth(true).says(vec![&size, &stars]).show(ui); });
    });
    ui.horizontal(|ui| {
        cell(ui, 440.0, 200.0, |ui| { Graph::new("c", &few).form(Form::Pile).names(&names).shares(true).values(true).chosen(&[2.0]).show(ui); });
        let l = [Series::new("Files", c(3), (0..6).map(|i| [i as f64, 10f64.powf(noise(i) * 5.0)]).collect())];
        cell(ui, 440.0, 200.0, |ui| { Graph::new("d", &l).form(Form::Bars).names(&names).log(true).values(true).goal(900.0, "Goal").show(ui); });
    });
    ui.horizontal(|ui| {
        cell(ui, 440.0, 180.0, |ui| { Graph::new("e", &few[..2]).form(Form::Area).names(&names).smooth(true).values(true).show(ui); });
        let b: Vec<Bubble> = (0..14).map(|i| Bubble { name: format!("Item {i}"), x: day + noise(i) * 900.0 * HOUR, y: 10f64.powf(noise(i + 50) * 4.0), size: noise(i + 90) * 9.0, color: c(i) }).collect();
        cell(ui, 440.0, 180.0, |ui| { Bubbles::new("f", &b).time(true).titles("Created", "Size", "Rating").log(true).names(Names::Chosen).chosen(&[1, 4].into()).sizes(4.0, 30.0).show(ui); });
    });
    ui.horizontal(|ui| {
        let s: Vec<Share> = (0..5).map(|i| Share { name: format!("Folder {i}"), value: 1.0 + noise(i) * 9.0, color: c(i), ..Default::default() }).collect();
        cell(ui, 200.0, 170.0, |ui| { Treemap::new("g", &s).depth(1).least(60.0).show(ui); });
        cell(ui, 170.0, 170.0, |ui| { Rings::new("h", &s, 166.0, &|v| format!("{v:.1} GB")).hole(false).values(true).show(ui); });
        let n: Vec<Node> = (0..9).map(|i| Node { name: format!("Note {i}"), icon: "file-text".into(), color: c(i % 3), size: noise(i) as f32, group: Some(i % 3) }).collect();
        cell(ui, 490.0, 170.0, |ui| { Nodes::new("i", &n, &[(0, 1, Tie::Child), (0, 2, Tie::Child), (1, 2, Tie::Sibling), (3, 4, Tie::Child), (3, 5, Tie::Other), (6, 7, Tie::Sibling), (7, 8, Tie::Child), (0, 6, Tie::Other)]).chosen(&[3].into()).show(ui); });
    });
    ui.horizontal(|ui| {
        let days: Vec<String> = graph::WEEKDAYS.map(String::from).to_vec();
        let v = |x: usize, y: usize| (noise(x * 7 + y) > 0.12).then(|| (noise(x + y * 31) * 20.0 - 8.0).round());
        let say = |v: f64| format!("{v:.0}");
        Heat::new("j", &names, &days, t.c.accent, &v).cell(62.0, 21.0).two(t.hue(0.0), 0.0).values(&say).legend().show(ui, &|x, y, v| (format!("{} {}", names[x], days[y]), say(v)));
        ui.add_space(12.0);
        Heat::new("k", &names, &days, t.hue(140.0), &v).cell(62.0, 21.0).steps(true).legend().show(ui, &|x, y, v| (format!("{} {}", names[x], days[y]), say(v)));
    });
}

fn main() {
    let to = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or("graphs".into()));
    std::fs::create_dir_all(&to).unwrap();
    for (name, theme) in [("graphs-dark", Theme::dark()), ("graphs-light", Theme::light())] {
        let day = graph::days(2026, 11, 18) as f64 * 24.0 * HOUR;
        let mut view = (day + 7.0 * HOUR, day + 18.0 * HOUR);
        let mut stage = Stage::new(920.0, 940.0).with_theme(theme);
        stage.settle(|ui| draw(ui, &mut view));
        stage.mouse(200.0, 120.0);
        stage.settle(|ui| draw(ui, &mut view));
        stage.save(&to.join(format!("{name}.png")));
        stage.mouse(-10.0, -10.0);
        stage.settle(more);
        stage.save(&to.join(format!("{name}-more.png")));
    }
}
