//! Two apps to look at windows with: a launcher, and one with everything that an app can have.

use egui::Ui;
use metalcore::{Btn, Metal, Theme, Tips, show};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use umodo_host::*;

#[derive(Default)]
pub struct Launcher {
    find: String,
}

impl App for Launcher {
    fn manifest(&self) -> Manifest {
        let mut m = Manifest::new("launcher", "Launcher", "rocket", 260.0, "Opens apps, areas and settings");
        m.areas.push(AreaKind::new("main", "Launcher", "rocket", "All apps"));
        m
    }
    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, _: &View) {
        metalcore::Field::new(&mut self.find).faint("Find an app").icon("search").show(ui);
        ui.add_space(8.0);
        if ui.add(Btn::new("Trees").icon("tree-pine").big()).clicked() {
            cx.open_in("trees", "", How::Here, None, Value::Null);
        }
    }
}

#[derive(Default)]
pub struct Trees {
    picked: BTreeMap<Area, usize>,
    note: String,
    evergreen: bool,
    high: f64,
}

const ALL: [(&str, &str, f64); 12] = [("Oak", "Quercus robur", 40.0), ("Beech", "Fagus sylvatica", 35.0), ("Scots pine", "Pinus sylvestris", 30.0), ("Silver birch", "Betula pendula", 25.0), ("Norway spruce", "Picea abies", 45.0), ("Ash", "Fraxinus excelsior", 35.0), ("Lime", "Tilia cordata", 32.0), ("Rowan", "Sorbus aucuparia", 12.0), ("Alder", "Alnus glutinosa", 25.0), ("Yew", "Taxus baccata", 20.0), ("Hornbeam", "Carpinus betulus", 24.0), ("Larch", "Larix decidua", 40.0)];

impl App for Trees {
    fn manifest(&self) -> Manifest {
        let mut m = Manifest::new("trees", "Trees", "tree-pine", 130.0, "Looks after a list of trees");
        m.kind = AppKind::Main;
        m.areas.push(
            AreaKind::new("explore", "Explore", "list-tree", "All trees")
                .panel(Panel::at(Edge::Top).with(Division::new(40.0, &["select"]).fixed()))
                .panel(Panel::at(Edge::Left).with(Division::new(190.0, &["filters", "tags"]).inactive(&["folders"])))
                .panel(Panel::at(Edge::Right).with(Division::new(210.0, &["info"]).hidden(&["links"]).tabs()).closed()),
        );
        m.areas.push(AreaKind::new("picture", "Picture", "image", "A picture of the tree that is picked"));
        m.sections = vec![
            Section::new("select", "Item Selector", "filter", "Which trees are shown").bare(),
            Section::new("filters", "Filters", "sliders-horizontal", "Only trees that are like this"),
            Section::new("tags", "Tags", "tag", "Groups of trees"),
            Section::new("folders", "Folders", "folder", "Where the trees are"),
            Section::new("info", "Info Spy", "info", "Everything about a tree"),
            Section::new("links", "Links", "link", "What a tree is linked to"),
            Section::new("work", "Work", "axe", "What is to be done with the trees"),
        ];
        m.panels.push(Panel::at(Edge::Bottom).with(Division::new(90.0, &["work"])));
        m.commands = vec![
            Command::new("new", "New tree", "plus", &["N"]).about("Plants one").area("explore"),
            Command::new("cut", "Cut down", "axe", &["X"]).about("Removes the tree").area("explore").when("explorer:over-item"),
            Command::new("water", "Water all", "droplets", &["Ctrl+G"]).about("Gives all trees water"),
        ];
        m.tips = vec!["A click picks a tree; its **picture** follows.".into()];
        m
    }
    fn open(&mut self, _: &mut Cx, area: Area, _: &str, state: &Value) {
        self.picked.insert(area, state["at"].as_u64().unwrap_or(0) as usize);
        self.high = 45.0;
    }
    fn save(&self, area: Area) -> Value {
        json!({ "at": self.picked.get(&area) })
    }
    fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        match r.command.as_str() {
            "water" => cx.toast("droplets", "All trees have water"),
            "new" => cx.undo_toast("tree-pine", "Planted an oak", "cut", json!({})),
            "cut" => cx.toast("axe", "Cut down"),
            _ => return false,
        }
        true
    }
    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let t = Theme::of(ui.ctx());
        let at = self.picked.entry(v.area).or_default();
        let part = match &v.part { Part::Main => "", Part::Section(s) | Part::Head(s) => s.as_str() };
        match part {
            "" if v.kind == "explore" => {
                for (n, x) in ALL.iter().enumerate().filter(|(_, x)| x.2 <= self.high) {
                    let r = ui.add(Btn::new(x.0).icon("tree-pine").on(*at == n).flat().left().fill());
                    if r.clicked() {
                        *at = n;
                        cx.title(v.area, x.0, "tree-pine");
                    }
                    if r.contains_pointer() {
                        cx.context("explorer:over-item");
                    }
                    r.tip(format!("**{}**\n*{}*, up to {} m high", x.0, x.1, x.2));
                }
            }
            "" => {
                let x = ALL[*at];
                let r = ui.max_rect();
                ui.painter().rect_filled(r, 0.0, metalcore::theme::mix(t.c.bg, t.hue(200.0), 0.2));
                let c = r.center();
                let h = (x.2 as f32 * 5.0).min(r.height() * 0.8);
                ui.painter().rect_filled(egui::Rect::from_center_size(c + egui::vec2(0.0, h * 0.3), egui::vec2(h * 0.07, h * 0.4)), 2.0, t.hue(30.0));
                ui.painter().circle_filled(c - egui::vec2(0.0, h * 0.12), h * 0.3, t.hue(120.0));
                ui.painter().text(egui::pos2(c.x, r.max.y - 16.0), egui::Align2::CENTER_CENTER, x.1, t.title(), t.c.text_strong);
            }
            "select" => {
                v.first_row(ui, |ui| {
                    ui.btn("plus", "New", "Plant a tree");
                    metalcore::Field::new(&mut self.note).faint("Search").icon("search").wide(180.0).show(ui);
                });
            }
            "filters" => {
                ui.faint("Highest, in meters");
                ui.add(metalcore::Slide::new(&mut self.high, 5.0, 45.0).name("Height"));
                metalcore::widgets::toggle::check(ui, &mut self.evergreen, "Evergreen");
            }
            "tags" => {
                ui.horizontal_wrapped(|ui| {
                    for (n, x) in ["forest", "garden", "street", "park", "hedge"].iter().enumerate() {
                        show::chip(ui, "tag", x, Some(n as f32 * 70.0));
                    }
                });
            }
            "folders" => {
                for x in ["North", "South", "By the river"] {
                    ui.ent("folder", x);
                }
            }
            "info" => {
                let x = ALL[*at];
                ui.strong_text(x.0);
                ui.faint(x.1);
                ui.md("Trees keep the *soil* where it is, and the air **cool**.");
            }
            "work" => {
                ui.horizontal(|ui| {
                    ui.btn("droplets", "Water", "Gives water");
                    ui.btn("scissors", "Trim", "Makes it smaller");
                    ui.faint("Nothing is due today.");
                });
            }
            _ => { ui.faint("Nothing yet."); }
        }
    }
}

/// Pages and canvases, only as far as windows need them.
#[derive(Default)]
pub struct Idex;

impl App for Idex {
    fn manifest(&self) -> Manifest {
        let mut m = Manifest::new("idex", "Idex", "waypoints", 45.0, "Pages and canvases");
        m.accepts = Accepts::Any;
        m.areas = vec![AreaKind::new("page", "Page", "file-text", "Text and boxes, one below the other"), AreaKind::new("canvas", "Canvas", "waypoints", "Boxes, wherever they are put")];
        m
    }
    fn view(&mut self, ui: &mut Ui, _: &mut Cx, v: &View) {
        ui.strong_text(&format!("This is a {}", v.kind));
    }
}
