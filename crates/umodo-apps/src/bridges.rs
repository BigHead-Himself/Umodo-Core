//! Bridges: which other programs Umodo can talk to, whether it does right now, and what they say.

use crate::catalog::{day, logo};
use crate::kit;
use egui::{Align2, Color32, Rect, Sense, Ui, pos2, vec2};
use metalcore::widgets::draw;
use metalcore::*;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::Duration;
use umodo_core::bridges::{Bridge, State};
use umodo_core::core;
use umodo_core::packages::{ASKS, Getting, Offer};
use umodo_explore::{Action, Did, Explorer, Explores, InfoKind, Item, Kind, Listed, Saved, Shared, Shown};
use umodo_formats::types::info::ViewKind;
use umodo_formats::types::run::Context as When;
use umodo_host::*;

/// A program with its bridge, or with the offer of one.
#[derive(Clone)]
struct One {
    offer: Offer,
    have: Option<Bridge>,
    newer: bool,
}

impl One {
    fn name(&self) -> &str {
        self.have.as_ref().map_or(&self.offer.name, |b| &b.name)
    }
    fn title(&self) -> &str {
        self.have.as_ref().map_or(&self.offer.title, |b| &b.title)
    }
    fn state(&self) -> &'static str {
        self.have.as_ref().map_or("missing", |b| core().bridges.state(b).word())
    }
    /// What the button on its card does, if something is to be done.
    fn button(&self) -> Option<(&'static str, &'static str, &'static str)> {
        match (&self.have, self.newer, self.state()) {
            (None, ..) => Some(("get", "Install", "download")),
            (_, true, _) => Some(("get", "Update", "circle-arrow-up")),
            (_, _, "silent") => Some(("repair", "Repair", "wrench")),
            _ => None,
        }
    }
}

const STATES: &[(&str, &str, &str, f32)] = &[("linked", "Connected", "plug-zap", 140.0), ("closed", "Program is closed", "plug", -1.0), ("silent", "Not connected", "unplug", 5.0), ("off", "Off", "power", -1.0), ("missing", "Not installed", "download", 210.0)];

fn say(state: &str) -> &'static str {
    STATES.iter().find(|s| s.0 == state).map_or("", |s| s.1)
}

fn color(t: &Theme, state: &str) -> Color32 {
    match state {
        "linked" => t.c.ok,
        "silent" => t.c.danger,
        _ => t.c.faint,
    }
}

fn all() -> Vec<One> {
    let c = core();
    let offers = c.packages.offers.read().unwrap();
    let new = c.updates();
    let mut l: Vec<One> = c.bridges.all.read().unwrap().iter().map(|b| One {
        offer: offers.iter().find(|o| o.kind == "bridge" && o.name == b.name).cloned().unwrap_or(Offer { name: b.name.clone(), title: b.title.clone(), icon: b.icon.clone(), about: b.about.clone(), hue: 210.0, ..Default::default() }),
        newer: new.iter().any(|o| o.name == b.name),
        have: Some(b.clone()),
    }).collect();
    for o in offers.iter().filter(|o| o.kind == "bridge") {
        if !l.iter().any(|x| x.name() == o.name) {
            l.push(One { offer: o.clone(), have: None, newer: false });
        }
    }
    l.sort_by_key(|x| (x.have.is_none(), x.title().to_lowercase()));
    l
}

/// How many hotkeys only work while a context holds.
fn users(context: &str) -> usize {
    core().keys.all().all.iter().filter(|b| b.when.iter().any(|w| matches!(w, When::Name(n) if n == context || n.strip_prefix(context).is_some_and(|r| r.starts_with('/'))))).count()
}

/// When a bridge said something last.
fn heard(name: &str) -> Option<i64> {
    core().bridges.messages.read().unwrap().iter().rev().find(|m| m.1 == name && !m.2).map(|m| m.0)
}

pub(crate) fn items() -> Vec<Item> {
    let c = core();
    let time = |t: i64| json!(umodo_formats::time::utc_text(t));
    let mut out: Vec<Item> = all().iter().map(|x| {
        let s = x.state();
        let b = x.have.as_ref();
        let mut i = Item::new("bridge", x.name(), x.title(), &x.offer.icon)
            .hue(x.offer.hue as f32)
            .dim(b.is_none() || s == "off")
            .info("state", s)
            .info("version", b.map_or(String::new(), |b| b.version.clone()))
            .info("program", c.bridges.hello(x.name())["version"].as_str().unwrap_or("").to_string())
            .info("contexts", json!(b.map_or(0, |b| b.manifest.contexts.len())))
            .info("doos", json!(b.map_or(0, |b| b.manifest.doos.len())))
            .info("about", x.offer.about.clone());
        if let Some(t) = heard(x.name()) {
            i = i.info("heard", time(t));
        }
        i
    }).collect();
    let l = c.bridges.messages.read().unwrap();
    out.extend(l.iter().enumerate().rev().take(500).map(|(n, (at, name, to, text))| {
        let title = c.bridges.get(name).map_or(name.clone(), |b| b.title);
        Item::new("message", format!("message/{at}/{n}"), text.clone(), if *to { "arrow-up-right" } else { "arrow-down-left" })
            .hue(if *to { 210.0 } else { 140.0 })
            .info("of", title)
            .info("heard", time(*at))
            .info("way", if *to { "to" } else { "from" })
    }));
    out
}

pub struct Bridges {
    list: Shared,
    ex: Explores,
    marks: kit::Marks,
    /// The last test: which one, and how long the answer took.
    test: std::sync::Arc<std::sync::Mutex<Option<(String, Option<Result<Duration, String>>)>>>,
    /// Why one doesn't answer, after a click on its dot.
    why: Option<String>,
}

impl Default for Bridges {
    fn default() -> Self {
        let mut infos = vec![
            InfoKind::choice("state", "State", "plug-zap", STATES).wide(140.0),
            InfoKind::text("of", "Program", "app-window").filter().unseen(),
            InfoKind::choice("way", "Way", "arrow-left-right", &[("to", "To the program", "arrow-up-right", 210.0), ("from", "From the program", "arrow-down-left", 140.0)]).wide(140.0),
            InfoKind::new("heard", "Last heard from", "clock", Shown::Time),
            InfoKind::text("version", "Bridge", "tag"),
            InfoKind::text("program", "Program", "app-window"),
            InfoKind::new("contexts", "Contexts", "crosshair", Shown::Number(String::new())),
            InfoKind::new("doos", "Doos", "play", Shown::Number(String::new())),
            InfoKind::text("about", "Description", "align-left").wide(260.0).unseen(),
        ];
        infos.iter_mut().for_each(|i| i.edit = false);
        let list: Shared = Rc::new(RefCell::new(Listed::new(vec![Kind::new("bridge", "Bridges", "plug", ""), Kind::new("message", "Messages", "messages-square", "")], infos, &[])));
        let from = list.clone();
        let ex = Explores::new(&["explore"], move |_, shelf, pics| {
            let mut e = Explorer::new(Box::new(from.clone()), shelf, pics);
            e.extra = vec![("programs".into(), "Programs".into(), "layout-grid".into())];
            e.actions = vec![Action::new("test", "check", "Test it", "Ctrl+Enter"), Action::new("repair", "wrench", "Repair", ""), Action::new("get", "download", "Install or update", "G"), Action::new("remove", "trash-2", "Remove", "")];
            e.nothing = ("No bridges".into(), "A bridge lets Umodo know what is going on in another program, and act in it.".into());
            e
        });
        Bridges { list, ex, marks: Default::default(), test: Default::default(), why: None }
    }
}

impl Bridges {
    fn keep(&mut self) {
        let c = core();
        if self.marks.new(&[c.bridges.mark(), c.packages.mark.load(Ordering::Relaxed), c.keys.mark()]) {
            self.list.borrow_mut().set(items());
        }
    }

    fn act(&mut self, cx: &mut Cx, what: &str, name: &str) {
        let c = core();
        let one = all().into_iter().find(|x| x.name() == name);
        let r = match (what, one.and_then(|o| o.have)) {
            ("get", _) => { c.get_soon("bridge", name); Ok(()) }
            ("toggle", Some(b)) => c.switch_package(name, b.off),
            ("remove", Some(b)) => c.remove_package(name, false).map(|_| cx.toast("trash-2", format!("The bridge to {} is gone", b.title))),
            ("repair", Some(b)) => match c.bridges.put(c, &b) {
                Ok(l) if l.is_empty() => { c.bridges.wrong.write().unwrap().remove(name); c.bridges.close(name); cx.toast("wrench", format!("The bridge to {} starts again", b.title)); Ok(()) }
                Ok(_) => { cx.toast("wrench", if b.help.is_empty() { format!("It is back in its place. It works once {} was started again.", b.title) } else { b.help.clone() }); Ok(()) }
                Err(e) => Err(e),
            },
            ("test", Some(b)) => {
                *self.test.lock().unwrap() = Some((name.into(), None));
                let (to, w) = (self.test.clone(), cx.waker.clone());
                std::thread::spawn(move || {
                    let r = core().bridges.test(&b.name);
                    *to.lock().unwrap() = Some((b.name, Some(r)));
                    w.wake();
                });
                Ok(())
            }
            _ => Ok(()),
        };
        if let Err(e) = r {
            cx.toast("circle-alert", e);
        }
        self.keep();
    }

    /// The programs as cards.
    fn cards(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let l = all();
        let Some(e) = self.ex.get(area) else { return };
        let picked = e.active.as_ref().map(|a| a.id.clone());
        let find = e.ask.find.replace("@bridge", "").trim().to_lowercase();
        let l: Vec<One> = l.into_iter().filter(|x| find.is_empty() || x.title().to_lowercase().contains(&find)).collect();
        let mut done: Option<(&str, String)> = None;
        let mut pick = None;
        flow::scroll_y(ui, "programs", |ui| {
            ui.add_space(4.0);
            Flow::new(210.0, 84.0).show(ui, l.len(), |ui, n| {
                let x = &l[n];
                let t = th(ui);
                let r = ui.max_rect();
                let resp = ui.interact(r, ui.scope_id().with(("card", x.name())), Sense::click());
                let on = picked.as_deref() == Some(x.name());
                let rest = t.said_color("card", "fill").unwrap_or(t.c.raised);
                let look = draw::Look { fill: if on { theme::mix(rest, t.c.accent, 0.12) } else if resp.hovered() { theme::mix(rest, t.c.hover, 0.5) } else { rest }, lit: false, ..draw::look(&t, "card", &resp, on) };
                draw::encase(ui.painter(), &t, r, t.round_of("card"), &look);
                let pic = Rect::from_min_size(r.min + vec2(10.0, 12.0), vec2(40.0, 40.0));
                let mut o = crate::catalog::Entry { offer: x.offer.clone(), have: None, newer: false, part: false };
                if x.have.as_ref().is_none_or(|b| b.off) {
                    o.offer.hue = 220.0;
                }
                logo(ui, pic, &o);
                let left = pic.max.x + 10.0;
                let g = draw::line(ui, x.title(), t.strong(), t.c.text_strong, r.max.x - left - 8.0);
                draw::put(ui.painter(), Rect::from_min_size(pos2(left, r.min.y + 13.0), g.size()), g, t.c.text_strong);
                let s = x.state();
                let y = r.min.y + 41.0;
                let dot = pos2(left + 4.0, y);
                if s == "off" || s == "missing" { ui.painter().circle_stroke(dot, 3.5, egui::Stroke::new(1.0, t.c.faint)); } else { ui.painter().circle_filled(dot, 4.0, color(&t, s)); }
                ui.painter().text(pos2(left + 13.0, y), Align2::LEFT_CENTER, say(s), t.small(), if s == "silent" { t.c.danger_text } else { t.c.muted });
                if s == "silent" {
                    let w = ui.interact(Rect::from_min_max(pos2(left, y - 9.0), pos2(r.max.x - 8.0, y + 9.0)), ui.scope_id().with(("dot", x.name())), Sense::click()).tip("Click for what to do about it");
                    if w.clicked() {
                        done = Some(("why", x.name().into()));
                    }
                }
                let mut low = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(left, r.max.y - 28.0), r.max - vec2(8.0, 5.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
                match core().packages.getting.read().unwrap().get(x.name()) {
                    Some(Getting::At(p)) => { show::progress(&mut low, *p, 90.0, "", None); }
                    Some(Getting::Failed(e)) => { low.colored("It couldn't be got", t.c.danger_text).tip(e.clone()); }
                    None => if let Some((what, text, icon)) = x.button() && low.add(Btn::new(text).icon(icon).small().main()).clicked() {
                        done = Some((what, x.name().into()));
                    },
                }
                let resp = resp.tip(&x.offer.about);
                if resp.clicked() {
                    pick = Some(x.name().to_string());
                }
            });
        });
        if let Some(p) = pick && let Some(e) = self.ex.get(area) {
            e.pick(&p);
        }
        match done {
            Some(("why", n)) => {
                if let Some(e) = self.ex.get(area) {
                    e.pick(&n);
                }
                self.why = Some(n);
                cx.say(Say::Section { area, name: "bridge".into(), show: Some(true) });
            }
            Some((what, n)) => self.act(cx, what, &n),
            None => (),
        }
    }

    fn side(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let c = core();
        let id = self.ex.active(Some(area)).map(|i| if i.kind == "message" { i.text("of").to_string() } else { i.id.clone() });
        let Some(x) = id.and_then(|id| all().into_iter().find(|x| x.name() == id || x.title() == id)) else {
            show::nothing(ui, "plug", "No program is chosen", "Click one to see what its bridge tells, and what it may do.");
            return;
        };
        let t = th(ui);
        let s = x.state();
        let mut done: Option<&str> = None;
        flow::scroll_y(ui, "bridge", |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            let w = ui.available_width();
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
                logo(ui, r, &crate::catalog::Entry { offer: x.offer.clone(), have: None, newer: false, part: false });
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.strong_text(x.title());
                    ui.colored(say(s), if s == "linked" { t.c.ok } else if s == "silent" { t.c.danger_text } else { t.c.muted });
                });
            });
            let Some(b) = &x.have else {
                ui.md(if x.offer.text.is_empty() { &x.offer.about } else { &x.offer.text });
                if ui.add(Btn::new("Install").icon("download").main().wide(w)).clicked() {
                    done = Some("get");
                }
                return;
            };
            let mut on = !b.off;
            if toggle::switch(ui, &mut on, "On").clicked() {
                done = Some("toggle");
            }
            let hello = c.bridges.hello(&b.name);
            let mut facts = vec![format!("Bridge {}", b.version)];
            if let Some(v) = hello["version"].as_str() {
                facts.push(format!("{} {v}", b.title));
            }
            facts.push(heard(&b.name).map_or("never heard".into(), |h| format!("heard {}", umodo_core::ago(h, &c.now()))));
            ui.faint(&facts.join("  \u{b7}  "));
            if x.newer && ui.add(Btn::new(format!("Update to {}", x.offer.version)).icon("circle-arrow-up").main().wide(w)).clicked() {
                done = Some("get");
            }
            if s == "silent" || self.why.as_deref() == Some(&b.name) {
                nest("circle-alert", "What to do").id("why").tint(5.0).fixed().show(ui, |ui| {
                    let e = c.bridges.wrong.read().unwrap().get(&b.name).map(|w| w.1.clone());
                    if let Some(e) = e {
                        ui.colored(&e, t.c.danger_text);
                    }
                    ui.md(if b.help.is_empty() { "Close the program and open it again. If that doesn't help, press **Repair**." } else { &b.help });
                    if b.addon.is_some() && !c.bridges.is_put(c, b) {
                        ui.faint("Its part in the program is missing or older. Repair puts it back.");
                    }
                });
            }
            let asks = &b.manifest.asks;
            nest("lock", "What it may do").id("may").info(&asks.len().to_string()).show(ui, |ui| {
                for a in asks {
                    let mut on = !c.denied(&b.name, a);
                    let text = ASKS.iter().find(|x| x.0 == a).map_or(theme::pretty(a), |x| x.1.to_string());
                    if toggle::switch(ui, &mut on, &text).changed() {
                        let _ = c.alter_package(&b.name, |u| if on { u.denies.retain(|d| d != a) } else { u.denies.push(a.clone()) });
                    }
                }
            });
            let l = &b.manifest.contexts;
            nest("crosshair", "Contexts").id("contexts").info(&l.len().to_string()).tip("What it tells about its program. Hotkeys can wait for it").show(ui, |ui| {
                for x in l {
                    let title = x.title.clone().unwrap_or_else(|| theme::pretty(x.name.split(':').next_back().unwrap_or(&x.name)));
                    let holds = c.holds(&[When::Name(x.name.clone())]);
                    let n = users(&x.name);
                    flow::ends(ui, |ui| {
                        let (r, d) = ui.allocate_exact_size(vec2(12.0, t.row()), Sense::hover());
                        ui.painter().circle_filled(r.center(), 3.5, if holds { t.c.ok } else { t.c.faint });
                        d.tip(if holds { "It holds now" } else { "It doesn't hold now" });
                        ui.colored(&title, if holds { t.c.text_strong } else { t.c.text }).tip(format!("{}\n`{}`", x.about.as_deref().unwrap_or(""), x.name));
                    }, |ui| {
                        if n > 0 && ui.add(Btn::new(n.to_string()).icon("keyboard").small().flat().tip("Hotkeys that wait for it")).clicked() {
                            cx.open_in("hotkeys", "explore", How::Best, Some(area), json!({"find": format!("contexts:=\"{title}\"")}));
                        }
                    });
                }
            });
            let l = &b.manifest.doos;
            nest("play", "Doos").id("doos").info(&l.len().to_string()).tip("What can be done in the program. Two clicks open one in Doos").show(ui, |ui| {
                for x in l {
                    let title = x.title.clone().unwrap_or_else(|| theme::pretty(x.name.split(':').next_back().unwrap_or(&x.name)));
                    let r = ui.add(Btn::new(title).icon(x.icon.clone().unwrap_or(b.icon.clone())).flat().left().fill().tip(format!("{}\n`{}`", x.about.as_deref().unwrap_or(""), x.name)));
                    if r.double_clicked() {
                        cx.open_in("doos", "explore", How::Best, Some(area), json!({"active": x.name}));
                    }
                    cx.drag(&r, || Load { kind: "doo".into(), icon: "play".into(), text: x.title.clone().unwrap_or(x.name.clone()), items: vec![x.name.clone()], ..Default::default() });
                }
            });
            ui.horizontal(|ui| {
                if ui.add(Btn::new("Test it").icon("check").main().hot("Ctrl+Enter").tip("Asks something, and says how long the answer took")).clicked() {
                    done = Some("test");
                }
                if ui.btn("wrench", "Repair", "Puts it back where the program looks for add-ons").clicked() {
                    done = Some("repair");
                }
            });
            match self.test.lock().unwrap().as_ref().filter(|x| x.0 == b.name) {
                Some((_, None)) => { ui.faint("Waiting for the answer\u{2026}"); }
                Some((_, Some(Ok(d)))) => { ui.ent("circle-check", &format!("It answered after {:.0} ms", d.as_secs_f64() * 1000.0)); }
                Some((_, Some(Err(e)))) => { ui.colored(e, t.c.danger_text); }
                None => (),
            }
            if !b.programs.is_empty() {
                ui.faint(&format!("Belongs to {}", b.programs.join(", ")));
            }
            if !x.offer.updated.is_empty() {
                ui.faint(&format!("By {}, {}", x.offer.by, day(&x.offer.updated)));
            }
        });
        if let Some(d) = done {
            let n = x.name().to_string();
            self.act(cx, d, &n);
        }
    }

    fn did(&mut self, cx: &mut Cx) {
        for (area, d) in self.ex.did(cx) {
            match d {
                Did::Open(..) | Did::Picked => cx.say(Say::Section { area, name: "bridge".into(), show: Some(true) }),
                Did::Act(n, l) => for i in l.iter().filter(|i| i.kind == "bridge") {
                    self.act(cx, if n == "delete" { "remove" } else { &n }, &i.id.clone());
                },
                _ => (),
            }
        }
    }
}

impl App for Bridges {
    fn manifest(&self) -> Manifest {
        let mut sections = umodo_explore::sections();
        sections.insert(0, Section::new("bridge", "Bridge", "plug", "What it tells, what it may do, and whether it answers").fills());
        let mut cmds = umodo_explore::commands(&["explore"]);
        cmds.retain(|c| c.name != "item-new");
        let mut contexts = umodo_explore::contexts();
        contexts.push(Context::new("bridges:connected", "A bridge answers", "With the name of a program: bridges:connected/blender. The contexts of that program only hold while this does"));
        Manifest {
            kind: AppKind::Core,
            areas: vec![umodo_explore::area("explore", "Bridges", "plug", "Programs that Umodo can talk to", &[], &["bridge"]).up()],
            sections,
            commands: cmds.into_iter().chain([
                Command::new("test", "Test it", "check", &["Ctrl+Enter"]).group("Items").about("Asks something, and says how long the answer took"),
                Command::new("get", "Install a bridge", "download", &[]).quiet(),
                Command::new("never", "Never offer this bridge", "ban", &[]).quiet(),
            ]).collect(),
            contexts,
            settings: vec![Setting::new("Bridges", "offers", "Say when there is a bridge", "Once for each program that is open and has none", SetBy::Switch, true)],
            tips: vec!["Red means that the program is open and its bridge doesn't answer. A click on the dot says what to do.".into(), "Contexts of a program only hold while its bridge answers.".into()],
            ..Manifest::new("bridges", "Bridges", "plug", 175.0, "Other programs, what they tell, and what can be done in them")
        }
    }

    fn start(&mut self, _: &mut Cx) {
        self.ex.shelve(Some(&core().home.assets("seeks").join("bridges")), vec![
            Saved::new("Programs", "layout-grid", ViewKind::Cards, "@bridge", "").extra("programs").about("Each program, and whether its bridge answers"),
            Saved::new("All", "table-2", ViewKind::Table, "@bridge", "state;version;program;heard;contexts;doos").about("All bridges with their versions"),
            Saved::new("Messages", "messages-square", ViewKind::Table, "@message", "of;way;heard").sort("-heard").about("What went back and forth, the newest first"),
        ]);
    }

    fn open(&mut self, _: &mut Cx, a: Area, kind: &str, state: &Value) {
        self.keep();
        self.ex.open(a, kind, state);
        if let Some(n) = state["bridge"].as_str() && let Some(e) = self.ex.get(a) {
            e.pick(n);
        }
    }
    fn close(&mut self, _: &mut Cx, a: Area) {
        self.ex.close(a);
    }
    fn save(&self, a: Area) -> Value {
        self.ex.save(a)
    }
    fn tick(&mut self, _: &mut Cx) {
        self.keep();
    }

    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        if !self.ex.view(ui, cx, v) {
            if v.section() == "bridge" {
                self.side(ui, cx, v.area);
            } else if v.is_main() {
                self.cards(ui, cx, v.area);
            }
        }
        self.did(cx);
    }

    fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        let name = r.args.0["name"].as_str().map(str::to_string).or_else(|| self.ex.active(r.area).filter(|i| i.kind == "bridge").map(|i| i.id.clone()));
        match (r.command.as_str(), name) {
            ("get" | "test", Some(n)) => self.act(cx, &r.command, &n),
            // It has been said once, and isn't said again.
            ("never", _) => (),
            _ => {
                let yes = self.ex.run(cx, r);
                self.did(cx);
                return yes;
            }
        }
        true
    }
}

/// Used by the page of a program in other apps.
pub fn is_linked(name: &str) -> bool {
    core().bridges.get(name).is_some_and(|b| core().bridges.state(&b) == State::Linked)
}
