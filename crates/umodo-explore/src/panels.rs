//! The sections around the results, and what pops up over them.

use crate::explorer::{Did, Edit, Explorer};
use crate::source::{Tree, plain};
use egui::Ui;
use metalcore::pop::{Ended, Pop};
use serde_json::json;
use umodo_formats::types::info::ViewKind;
use umodo_host::{AreaKind, Cx, Division, Edge, Panel, Section, View};

/// The sections that every area with results can have.
pub fn sections() -> Vec<Section> {
    vec![
        Section::new("select", "Item Selector", "search", "Which things are searched, and where").bare(),
        Section::new("seeks", "Seeks", "book", "Saved searches, ready to be shown again").rows(),
        Section::new("filters", "Filters", "funnel", "Only things whose infos are as they are set here").fills().rows(),
        Section::new("tags", "Tags", "tag", "Only what has certain tags. Ctrl adds a tag, Alt leaves it out").fills(),
        Section::new("folders", "Folders", "folder-tree", "The folders, one below the other").fills(),
        Section::new("contexts", "Contexts", "crosshair", "Where things can be used").fills(),
        Section::new("view", "View Selector", "layout-grid", "How the results are shown, sorted and grouped").bare(),
        Section::new("infos", "Info Selector", "list-checks", "Which infos are shown, and where").fills(),
        Section::new("spy", "Infos", "info", "All infos of what is selected, and of what it is linked with").fills().head(24.0),
        Section::new("preview", "Preview", "eye", "What the selected thing looks like").fills().head(24.0),
        Section::new("mini", "Mini-Expo", "folder-search", "A smaller search of its own, for things on the side").fills().many(),
    ]
}

/// An area with results and the usual panels around it. `right`: the sections at the right, those of the app first.
pub fn area(name: &str, title: &str, icon: &str, about: &str, trees: &[Tree], right: &[&str]) -> AreaKind {
    let mut left: Vec<&str> = trees.iter().map(|t| ["folders", "tags", "contexts"][*t as usize]).collect();
    left.push("filters");
    let mut l: Vec<&str> = right.to_vec();
    l.extend(["spy", "mini"].into_iter().filter(|s| !right.contains(s)));
    let r = Division::new(300.0, &l[..1]).inactive(&l[1..]).hidden(&["infos"]);
    let r = Panel::at(Edge::Right).with(r);
    AreaKind::new(name, title, icon, about)
        .gives(&["item"])
        .panel(Panel::at(Edge::Top).with(Division::bar("select")).with(Division::new(0.0, &["seeks"])))
        .panel(Panel::at(Edge::Left).with(Division::new(210.0, &left[..1]).inactive(&left[1..])))
        .panel(if right.is_empty() { r.closed() } else { r })
        .panel(Panel::at(Edge::Bottom).with(Division::bar("view")).closed())
}

impl Explorer {
    /// Draws one of the [`sections`]. False: it isn't one of them.
    pub fn section(&mut self, ui: &mut Ui, cx: &mut Cx, name: &str, v: &View) -> bool {
        self.area = v.area;
        self.refresh(&cx.now());
        match name.split('~').next().unwrap_or(name) {
            "select" => self.select(ui, cx, v),
            "seeks" => self.seeks_section(ui, cx, v),
            "filters" => self.filters_section(ui, cx, v),
            "tags" => self.branch_section(ui, cx, Tree::Tags),
            "folders" => self.branch_section(ui, cx, Tree::Folders),
            "contexts" => self.branch_section(ui, cx, Tree::Contexts),
            "view" => self.view_section(ui, cx, v),
            "infos" => {
                self.infos_at = ui.input(|i| i.time);
                if !self.mini_infos(ui, cx, v) {
                    self.infos_section(ui, cx, v);
                }
            }
            "spy" => self.spy(ui, cx),
            "preview" => self.preview(ui, cx),
            "mini" => self.mini_section(ui, cx, v),
            _ => return false,
        }
        true
    }

    // ---- What pops up.

    pub(crate) fn pops(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let ctx = ui.ctx().clone();
        let all = ui.max_rect();
        self.saving_pop(ui, cx);
        match self.pop {
            Some("filters") => self.quick_pop(ui, cx),
            Some("views") => self.views_pop(ui, cx),
            _ => {}
        }
        self.ask_pop(ui, cx);
        if self.preview {
            match self.active.clone().or(self.over.clone()) {
                Some(i) => {
                    let wide = 420.0f32.min(all.width() - 20.0).max(200.0);
                    let p = Pop::long(("look", ui.scope_id()), &i.icon, "Preview").at(Explorer::pop_at(all, wide)).wide(wide).show(&ctx, |ui| self.look_at(ui, cx, &i));
                    if p.ended.is_some() {
                        self.preview = false;
                    }
                }
                None => self.preview = false,
            }
        }
        // Tags are written in a pop-up where there is no place for them on the thing itself.
        let in_table = self.kind_of_view() == ViewKind::Table && self.columns().iter().any(|c| c.0.name == "tags");
        if let Some(e) = self.edit.take_if(|e| e.info == "tags" && !in_table) {
            let mut l: Vec<String> = e.text.split(", ").filter(|s| !s.is_empty()).map(String::from).collect();
            let known: Vec<String> = self.source.values(&crate::Ask::default(), "tags").into_iter().map(|v| plain(&v.0)).collect();
            let p = Pop::long(("tags", ui.scope_id()), "tag", "Tags").at(Explorer::pop_at(all, 320.0)).wide(320.0).confirm(Some("Save")).show(&ctx, |ui| {
                metalcore::Tags { faint: "Add a tag", known: &known, hue: None }.show(ui, &mut l);
            });
            match p.ended {
                None => self.edit = Some(Edit { text: l.join(", "), ..e }),
                Some(Ended::Left) => {}
                _ => {
                    let ids = if !e.also.is_empty() { e.also } else if self.selected.contains(&e.id) { self.selected.iter().cloned().collect() } else { vec![e.id] };
                    self.did.push(Did::Set(ids, "tags".into(), json!(l)));
                }
            }
        }
    }
}
