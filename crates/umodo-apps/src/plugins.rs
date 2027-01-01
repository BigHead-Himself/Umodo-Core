//! Plugins: what adds something to apps. Gets and removes them, turns them on and off, and finds the one that breaks things.

use crate::catalog::{Entry, Goods, Shop};
use crate::kit::{control, row};
use egui::Ui;
use metalcore::*;
use serde_json::{Value, json};
use umodo_core::core;
use umodo_host::*;

pub const NAME: &str = "plugins";

struct Adds;

impl Goods for Adds {
    fn categories(&self, e: &Entry) -> Vec<(String, String)> {
        let mut fits = e.offer.fits.clone();
        if fits.is_empty() {
            fits = e.have.iter().flat_map(|h| h.manifest.adds.iter().map(|a| a.to.split(':').next().unwrap_or("").to_string())).collect();
        }
        if fits.is_empty() {
            return vec![("Umodo".into(), "layout-grid".into())];
        }
        fits.iter().map(|f| core().of(f, |m| (m.title.clone(), m.icon.clone())).unwrap_or_else(|| (theme::pretty(f), "puzzle".into()))).collect()
    }
    fn page(&mut self, ui: &mut Ui, _: &mut Cx, e: &Entry, _: Area) {
        crate::moapps::shows(ui, e);
    }
}

/// The search for the plugin that breaks something: those that may be it, and which of them are on now.
#[derive(Clone, Debug)]
struct Hunt {
    maybe: Vec<String>,
    on: Vec<String>,
}

impl Hunt {
    fn new(maybe: Vec<String>) -> Hunt {
        let on = maybe[..maybe.len().div_ceil(2)].to_vec();
        Hunt { maybe, on }
    }
    /// Whether it is still wrong with those that are on: half of them are out.
    fn next(self, wrong: bool) -> Result<Hunt, String> {
        let rest: Vec<String> = if wrong { self.on } else { self.maybe.into_iter().filter(|m| !self.on.contains(m)).collect() };
        if rest.len() == 1 { Err(rest[0].clone()) } else { Ok(Hunt::new(rest)) }
    }
}

pub struct Plugins {
    shop: Shop,
    hunt: Option<Hunt>,
    found: Option<String>,
}

impl Default for Plugins {
    fn default() -> Self {
        Plugins { shop: Shop::new(&["plugin"], "plugin", "puzzle"), hunt: None, found: None }
    }
}

impl Plugins {
    fn names(&self) -> Vec<String> {
        core().installed().into_iter().filter(|i| i.kind == "plugin" && !i.off).map(|i| i.name).collect()
    }

    /// Everything off, or half of them on at a time until the one is found.
    fn without(&mut self, ui: &mut Ui) {
        let c = core();
        let only = c.only_plugins();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            if let Some(f) = self.found.clone() {
                let title = self.shop.entry(&f).map_or(f.clone(), |e| e.offer.title.clone());
                ui.ent("bug", &format!("It is {title}."));
                if ui.btn("power-off", "Turn it off", "").clicked() {
                    let _ = c.switch_package(&f, false);
                    self.found = None;
                }
                if ui.btn("x", "Leave it on", "").clicked() {
                    self.found = None;
                }
                return;
            }
            match self.hunt.clone() {
                Some(h) => {
                    ui.ent("search", &format!("{} of {} plugins are on. Is it still wrong?", h.on.len(), h.maybe.len()));
                    for (wrong, text) in [(true, "Still wrong"), (false, "All well now")] {
                        if ui.btn(if wrong { "circle-alert" } else { "check" }, text, "").clicked() {
                            match h.clone().next(wrong) {
                                Ok(n) => {
                                    c.without_plugins(Some(n.on.clone()));
                                    self.hunt = Some(n);
                                }
                                Err(f) => {
                                    c.without_plugins(None);
                                    (self.hunt, self.found) = (None, Some(f));
                                }
                            }
                        }
                    }
                    if ui.ico("x", "End the search. All are as they were").clicked() {
                        c.without_plugins(None);
                        self.hunt = None;
                    }
                }
                None => {
                    let mut off = only.is_some();
                    if ui.lit(&mut off, "unplug", "Without plugins", "Turns all of them off until it is clicked again: the first thing to try when something is wrong").clicked() {
                        c.without_plugins(off.then(Vec::new));
                    }
                    if only.is_some() {
                        let l = self.names();
                        if ui.add_enabled(l.len() > 1, Btn::new("Find the one").icon("search").tip("Is it better without plugins? Then this turns half of them on at a time, and asks whether it is wrong again")).clicked() {
                            let h = Hunt::new(l);
                            c.without_plugins(Some(h.on.clone()));
                            self.hunt = Some(h);
                        }
                    }
                }
            }
        });
    }

    fn one(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let Some(e) = self.shop.picked().cloned() else {
            ui.faint("Open the page of a plugin, or pick one with W, A, S and D.");
            return;
        };
        let c = core();
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::Vec2::splat(26.0), egui::Sense::hover());
            crate::catalog::logo(ui, r, &e);
            ui.strong_text(&e.offer.title);
        });
        let Some(h) = &e.have else {
            ui.faint(&e.offer.about);
            if ui.add(Btn::new("Get").icon("download").main()).clicked() {
                self.shop.go(e.name());
            }
            return;
        };
        let mut on = !h.off;
        if toggle::switch(ui, &mut on, "On").changed() {
            self.shop.switch(cx, e.name());
        }
        // Where it is on. Without a choice: everywhere.
        let key = format!("only/{}", e.name());
        let only: Vec<String> = serde_json::from_value(c.settings.get(NAME, &key)).unwrap_or_default();
        nest("app-window", "In these apps").info(&if only.is_empty() { "all".to_string() } else { only.len().to_string() }).show(ui, |ui| {
            let mut l = only.clone();
            let mut all = only.is_empty();
            if toggle::check(ui, &mut all, "All that it is for").changed() {
                l.clear();
            }
            for (title, icon) in Adds.categories(&e) {
                let mut is = only.is_empty() || only.contains(&title);
                ui.horizontal(|ui| {
                    if toggle::check(ui, &mut is, "").changed() {
                        if l.is_empty() {
                            l = Adds.categories(&e).into_iter().map(|c| c.0).collect();
                        }
                        if is { l.push(title.clone()) } else { l.retain(|x| *x != title) }
                    }
                    ui.ent(&icon, &title);
                });
            }
            if l != only {
                let _ = c.settings.set(NAME, &key, Some(json!(l)).filter(|_| !l.is_empty()));
            }
        });
        let cost = cost(h);
        let slow = cost > 40.0;
        let t = th(ui);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::Vec2::splat(16.0), egui::Sense::hover());
            icons::paint(ui.painter(), r.center(), "gauge", 15.0, if slow { t.c.danger_text } else { t.c.muted });
            ui.colored(&format!("Adds {cost:.1} ms to the start"), if slow { t.c.danger_text } else { t.c.text_2 }).tip("How long its files take to read. Red: it is what slows Umodo down");
        });
        for i in &h.manifest.settings {
            let s = crate::kit::set_by(i);
            let mut v = c.settings.get(e.name(), &i.input);
            let title = i.value.title.clone().unwrap_or(theme::pretty(&i.input));
            let changed = c.settings.own(e.name(), &i.input).is_some();
            row(ui, &title, i.value.about.as_deref().unwrap_or(""), changed, |ui| {
                if control(ui, &s, &mut v, 130.0) {
                    let _ = c.settings.set(e.name(), &i.input, Some(v.clone()));
                }
            });
        }
    }
}

/// How long the files of a plugin take to read, in milliseconds. Measured once per version.
fn cost(h: &umodo_core::packages::Installed) -> f64 {
    use std::sync::Mutex;
    static SEEN: Mutex<std::collections::BTreeMap<String, f64>> = Mutex::new(std::collections::BTreeMap::new());
    let key = h.folder.to_string_lossy().into_owned();
    if let Some(v) = SEEN.lock().unwrap().get(&key) {
        return *v;
    }
    let at = std::time::Instant::now();
    let mut n = 0;
    for p in umodo_core::home::files(&h.folder.join("assets"), &[], &[]) {
        n += std::fs::read_to_string(&p).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()).map_or(0, |_| 1);
    }
    // While everything stands still for a demonstration, the clock isn't asked.
    let ms = if core().stands_at().is_some() { n as f64 * 0.3 } else { at.elapsed().as_secs_f64() * 1000.0 };
    SEEN.lock().unwrap().insert(key, ms);
    ms
}

impl App for Plugins {
    fn manifest(&self) -> Manifest {
        let mut commands = Shop::commands("explore", "plugin");
        commands.push(Command::new("switch", "On or off", "power", &["O"]).area("explore").group("Plugins"));
        commands.push(Command::new("without", "Without plugins", "unplug", &[]).group("Plugins").about("Turns all of them off until it is run again"));
        Manifest {
            kind: AppKind::Core,
            areas: vec![AreaKind::new("explore", "Plugins", "puzzle", "Gets plugins, and turns them on and off")
                .panel(Panel::at(Edge::Top).with(Division::bar("without")))
                .panel(Panel::at(Edge::Left).with(Division::new(210.0, &["filters"])).closed())
                .panel(Panel::at(Edge::Right).with(Division::new(240.0, &["plugin"]).inactive(&["downloads"])))],
            sections: vec![
                Section::new("without", "Without plugins", "unplug", "Turns all of them off, and finds the one that is to blame").bare(),
                Section::new("plugin", "Plugin", "puzzle", "Where it is on, what it costs, and its settings").fills(),
                Section::new("filters", "Filters", "filter", "Which plugins are shown"),
                Section::new("downloads", "Downloads", "download", "What is being got"),
            ],
            commands,
            contexts: vec![
                Context::new("plugins:on", "A plugin is on", "With its name after it: plugins:on/text-tools"),
                Context::new("plugins:none", "Without plugins", "All of them are off for now"),
            ],
            tips: vec!["O turns the plugin that is picked on or off.".into(), "Something is wrong? \"Without plugins\" says whether one of them is to blame.".into()],
            ..Manifest::new(NAME, "Plugins", "puzzle", 285.0, "Gets plugins, and turns them on and off")
        }
    }

    fn open(&mut self, _: &mut Cx, a: Area, _: &str, state: &Value) {
        self.shop.open(a, state);
    }
    fn close(&mut self, _: &mut Cx, a: Area) {
        self.shop.close(a);
    }
    fn save(&self, a: Area) -> Value {
        self.shop.save(a)
    }

    fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        match r.command.as_str() {
            "switch" => {
                if let Some(n) = self.shop.picked().map(|e| e.offer.name.clone()) {
                    self.shop.switch(cx, &n);
                }
                true
            }
            "without" => {
                let on = core().only_plugins().is_some();
                core().without_plugins((!on).then(Vec::new));
                self.hunt = None;
                true
            }
            _ => self.shop.run(cx, r),
        }
    }

    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        self.shop.entries(&Adds);
        match v.section() {
            "without" => v.first_row(ui, |ui| self.without(ui)),
            "filters" => self.shop.filters(ui),
            "downloads" => self.shop.downloads(ui),
            "plugin" => self.one(ui, cx),
            _ => self.shop.view(ui, cx, v, &mut Adds),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Hunt;

    /// Whichever it is, it is found by saying whether it is still wrong.
    #[test]
    fn the_one_is_found() {
        let all: Vec<String> = (0..11).map(|n| format!("p{n}")).collect();
        for bad in &all {
            let mut h = Hunt::new(all.clone());
            let mut n = 0;
            let found = loop {
                n += 1;
                assert!(n < 6);
                let wrong = h.on.contains(bad);
                match h.next(wrong) {
                    Ok(x) => h = x,
                    Err(f) => break f,
                }
            };
            assert_eq!(&found, bad);
        }
    }
}
