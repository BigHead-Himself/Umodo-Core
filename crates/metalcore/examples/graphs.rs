//! Pictures of the graphs: `cargo run -p metalcore --example graphs -- <folder>`.

use egui::{Color32, Ui, vec2};
use metalcore::graph::{self, Bubble, Form, Graph, Node, Series, Share};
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
        cell(ui, 440.0, 200.0, |ui| { graph::bubbles(ui, "d", &b, false, ("Price", "Rating"), 200.0); });
    });
    ui.horizontal(|ui| {
        let s: Vec<Share> = (0..5).map(|i| Share { name: format!("Folder {i}"), value: 1.0 + noise(i) * 9.0, color: c(i), parts: vec![Share { name: "One".into(), value: (1.0 + noise(i) * 9.0) * 0.6, color: c(i + 1), ..Default::default() }, Share { name: "Two".into(), value: (1.0 + noise(i) * 9.0) * 0.4, color: c(i + 2), ..Default::default() }] }).collect();
        cell(ui, 300.0, 180.0, |ui| { graph::treemap(ui, "e", &s, "GB", 180.0); });
        cell(ui, 180.0, 180.0, |ui| { graph::rings(ui, "f", &s, 176.0, "In all", &|v| format!("{v:.1} GB")); });
        let n: Vec<Node> = (0..9).map(|i| Node { name: format!("Note {i}"), icon: "file-text".into(), color: c(i), size: noise(i) as f32 }).collect();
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
    }
}
