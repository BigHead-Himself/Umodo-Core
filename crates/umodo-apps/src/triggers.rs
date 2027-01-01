//! Triggers: what happens by itself when something else happens.

use crate::kit::{self, does_editor, go_to, say_when, typed, when_editor, who};
use egui::{Sense, Ui, vec2};
use metalcore::*;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use umodo_core::core;
use umodo_core::triggers::Trigger;
use umodo_explore::{Action, Did, Explorer, Explores, InfoKind, Item, Kind, Listed, Saved, Shared, Shown, Tree};
use umodo_formats::types::common::{Duration, Head};
use umodo_formats::types::doo::{Case, Listener, When as Doc};
use umodo_formats::types::info::ViewKind;
use umodo_formats::types::run::{Context as When, Day, Does, Holds};
use umodo_host::*;

const HOUR: i64 = 3_600_000_000;

/// What a trigger can listen to: word, title, icon.
const LISTENS: &[(&str, &str, &str)] = &[
    ("at", "A time of the day", "clock"),
    ("every", "Again and again", "repeat"),
    ("context", "A context begins to hold", "scan-search"),
    ("track", "A track or a variable", "activity"),
    ("finds", "A file appears", "file-plus"),
    ("event", "An app says something", "megaphone"),
    ("program", "A program that listens", "ear"),
];

fn listens(l: &Listener) -> usize {
    if l.at.is_some() { 0 } else if l.every.is_some() { 1 } else if l.track.as_ref().is_some_and(|t| t.contains(':')) && l.is == Some(json!(true)) { 2 } else if l.track.is_some() { 3 } else if l.finds.is_some() { 4 } else if l.event.is_some() { 5 } else { 6 }
}

fn days(l: &[Day]) -> String {
    let all = |d: &[Day]| l.len() == d.len() && d.iter().all(|x| l.contains(x));
    use Day::*;
    if l.is_empty() || l.len() == 7 { String::new() } else if all(&[Mon, Tue, Wed, Thu, Fri]) { " on weekdays".into() } else if all(&[Sat, Sun]) { " at the weekend".into() } else { format!(" on {}", l.iter().map(|d| format!("{d:?}")).collect::<Vec<_>>().join(", ")) }
}

/// "At 18:00 on weekdays"
pub fn say_on(l: &Listener) -> String {
    let long = |d: &Option<Duration>| d.as_ref().map_or(String::new(), |d| d.0.clone());
    match listens(l) {
        0 => format!("At {}{}", l.at.as_deref().unwrap_or(""), days(&l.days)),
        1 => format!("Every {}{}", long(&l.every), days(&l.days)),
        2 => format!("{}{}", say_when(&When::Name(l.track.clone().unwrap_or_default())), if l.r#for.is_some() { format!(" for {}", long(&l.r#for)) } else { String::new() }),
        3 => format!("{} is {}{}", l.track.as_deref().unwrap_or(""), l.is.as_ref().map_or("on".into(), |v| v.as_str().map_or(v.to_string(), str::to_string)), if l.r#for.is_some() { format!(" for {}", long(&l.r#for)) } else { String::new() }),
        4 => format!("A file appears: {}", l.finds.as_deref().unwrap_or("").trim_start_matches("@file ")),
        5 => format!("{} happens", l.event.as_deref().unwrap_or("")),
        _ => l.program.as_ref().map_or("Nothing yet".into(), |p| format!("{} says so", core().say_does(p))),
    }
}

fn made_by(d: &Doc) -> String {
    d.head.infos.0.get("made-by").and_then(Value::as_str).unwrap_or("").into()
}

/// An AI made it, and nobody has looked at it so far.
fn unseen(d: &Doc) -> bool {
    !made_by(d).is_empty() && d.head.infos.0.get("seen") != Some(&json!(true))
}

pub(crate) fn items() -> Vec<Item> {
    let c = core();
    c.triggers.all.read().unwrap().iter().map(|t| {
        let (n, last) = c.log.of(&t.name);
        let state = if t.trouble.is_some() { "wrong" } else if t.doc.off { "off" } else if last.as_ref().is_some_and(|r| r.ok == Some(false)) { "failed" } else { "on" };
        let runs: Vec<Value> = c.log.all.read().unwrap().iter().filter(|r| r.what == t.name && r.kind == "trigger").map(|r| json!(umodo_formats::time::utc_text(r.at))).collect();
        let does = t.doc.cases.iter().map(|x| c.say_does(&x.does)).chain([c.say_does(&t.doc.does)]).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("; ");
        let ai = made_by(&t.doc);
        let mut i = Item::new("trigger", t.name.clone(), t.title.clone(), LISTENS[listens(&t.doc.on)].2)
            .at(t.doc.head.infos.0.get("folder").and_then(Value::as_str).unwrap_or(""))
            .dim(t.doc.off)
            .info("listens", say_on(&t.doc.on))
            .info("does", does)
            .info("state", state)
            .info("runs", json!(n))
            .info("contexts", json!(kit::places(&t.doc.when)))
            .info("tags", json!(t.doc.head.tags))
            .info("made-by", if ai.is_empty() { if t.from.is_empty() { "You".to_string() } else { who(&t.from).0 } } else { ai })
            .info("about", t.doc.head.about.clone().unwrap_or_default())
            .info("rating", t.doc.head.infos.0.get("rating").cloned().unwrap_or(Value::Null));
        if let Some(r) = last {
            i = i.info("last-run", json!(umodo_formats::time::utc_text(r.at)));
            if r.ok == Some(false) {
                i = i.info("trouble", r.say.lines().next().unwrap_or("").to_string());
            }
        }
        if !runs.is_empty() {
            i = i.info("ran", json!(runs));
        }
        if let Some(e) = &t.trouble {
            i = i.info("trouble", e.clone());
        }
        if unseen(&t.doc) {
            i = i.hue(45.0).info("new", json!(true));
        }
        i
    }).collect()
}

/// One item per run, for the log.
fn runs() -> Vec<Item> {
    let c = core();
    let l = c.log.all.read().unwrap();
    l.iter().rev().filter(|r| r.kind == "trigger").take(1000).map(|r| {
        let t = c.triggers.get(&r.what);
        Item::new("run", format!("run/{}", r.id), t.as_ref().map_or(r.what.clone(), |t| t.title.clone()), if r.ok == Some(false) { "circle-alert" } else { "check" })
            .hue(if r.ok == Some(false) { 5.0 } else { 140.0 })
            .info("last-run", json!(umodo_formats::time::utc_text(r.at)))
            .info("of", t.map_or(r.what.clone(), |t| t.title))
            .info("took", json!(r.took as f64 / 1e6))
            .info("state", if r.ok == Some(false) { "failed" } else { "on" })
            .info("trouble", r.say.clone())
    }).collect()
}

pub(crate) fn infos() -> Vec<InfoKind> {
    vec![
        InfoKind::text("listens", "Listens to", "ear").wide(210.0),
        InfoKind::text("does", "Runs", "play").wide(200.0),
        InfoKind::choice("state", "State", "circle-dot", &[("on", "On", "check", 140.0), ("off", "Off", "power", -1.0), ("failed", "Failed", "circle-alert", 5.0), ("wrong", "Can't be read", "file-warning", 5.0)]),
        InfoKind::new("last-run", "Last run", "clock", Shown::Time),
        InfoKind::new("runs", "Runs", "hash", Shown::Number(String::new())),
        InfoKind { edit: false, ..InfoKind::new("contexts", "Contexts", "crosshair", Shown::Tags) }.unseen(),
        InfoKind::text("made-by", "Made by", "user").filter().unseen(),
        InfoKind::text("of", "Trigger", "zap").unseen(),
        InfoKind::new("took", "Took", "timer", Shown::Duration).unseen(),
        InfoKind::text("trouble", "What came of it", "message-square-text").unseen(),
        InfoKind::text("about", "Description", "align-left").unseen(),
        InfoKind::tags().unseen(),
        InfoKind::stars().unseen(),
    ]
}

pub struct Triggers {
    list: Shared,
    ex: Explores,
    marks: kit::Marks,
    name: Option<String>,
}

impl Default for Triggers {
    fn default() -> Self {
        let l = Listed::new(vec![Kind::new("trigger", "Triggers", "zap", ""), Kind::new("run", "Runs", "history", "")], infos(), &[Tree::Folders, Tree::Tags, Tree::Contexts]);
        let list: Shared = Rc::new(RefCell::new(l));
        let from = list.clone();
        let ex = Explores::new(&["explore"], move |_, shelf, pics| {
            let mut e = Explorer::new(Box::new(from.clone()), shelf, pics);
            e.new = Some(("New trigger".into(), "Something that happens by itself".into()));
            e.end = vec![("silence".into(), "bell-off".into(), "Silence".into(), "No trigger runs for an hour. Once more: until tomorrow. Then: they run again".into(), false)];
            e.folders = true;
            e.actions = vec![Action::new("run", "play", "Try it", "Ctrl+Enter"), Action::new("show", "folder-search", "Show on disk", "")];
            e.nothing = ("No triggers".into(), "A trigger runs doos when something happens: a time, a new file, a program in front.".into());
            e
        });
        Triggers { list, ex, marks: Default::default(), name: None }
    }
}

impl Triggers {
    fn keep(&mut self) {
        let c = core();
        if self.marks.new(&[c.triggers.mark(), c.log.mark.load(Ordering::Relaxed), c.doos.mark()]) {
            let mut l = items();
            l.extend(runs());
            self.list.borrow_mut().set(l);
        }
    }

    fn save(&mut self, cx: &mut Cx, t: &Trigger, doc: Doc) {
        let c = core();
        c.step(&format!("\"{}\" is as before", t.title), &[t.path.clone()]);
        if let Err(e) = c.triggers.save(c, &t.name, doc) {
            cx.toast("circle-alert", e);
        }
        self.keep();
    }

    fn new_one(&mut self, cx: &mut Cx, area: Area) {
        let c = core();
        let p = umodo_core::uses::free_name(&c.home.assets("triggers"), "New trigger", ".uwhen");
        let name = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let doc = Doc { head: Head { title: Some(name.clone()), ..Head::new("when", 1) }, on: Listener { at: Some("18:00".into()), ..Default::default() }, does: Does::Several(vec![]), off: true, ..Default::default() };
        c.step("The new trigger is gone", &[p]);
        if let Err(e) = c.triggers.save(c, &name, doc) {
            cx.toast("circle-alert", e);
            return;
        }
        self.keep();
        if let Some(e) = self.ex.get(area) {
            e.again();
            e.pick(&name);
        }
        self.name = Some(name);
        cx.say(Say::Section { area, name: "editor".into(), show: Some(true) });
    }

    fn editor(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let c = core();
        let id = self.ex.active(Some(area)).map(|i| if i.kind == "run" { i.text("of").to_string() } else { i.id.clone() });
        let Some(t) = id.and_then(|id| c.triggers.get(&id).or_else(|| c.triggers.all.read().unwrap().iter().find(|t| t.title == id).cloned())) else {
            show::nothing(ui, "zap", "No trigger is chosen", "Click one to see what it waits for, and what it does then.");
            return;
        };
        let th = th(ui);
        let mut d = t.doc.clone();
        if unseen(&d) {
            d.head.infos.put("seen", json!(true));
        }
        let mine = t.from.is_empty();
        flow::scroll_y(ui, "editor", |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            let w = ui.available_width();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if self.name.as_ref() == Some(&t.name) {
                    self.name = None;
                    go_to(ui, "typed", ("name", &t.name));
                }
                let mut n = t.title.clone();
                if typed(ui, ("name", &t.name), &mut n, "Name", 1, w - 44.0) {
                    d.head.title = Some(n);
                }
                let mut on = !d.off;
                if toggle::switch(ui, &mut on, "").tip(if on { "Turn off" } else { "Turn on" }).clicked() {
                    d.off = !on;
                }
            });
            if let Some(e) = &t.trouble {
                ui.colored(&format!("It can't be read: {e}"), th.c.danger_text);
            }
            nest("ear", "When").tint(5.0).fixed().show(ui, |ui| on_editor(ui, &t.name, &mut d.on));
            nest("crosshair", "Only if").tint(5.0).fixed().tip("All of them have to hold, in every case").show(ui, |ui| {
                when_editor(ui, &format!("when{}", t.name), &mut d.when);
            });
            let many = d.cases.len();
            let (mut gone, mut up) = (None, None);
            for (n, x) in d.cases.iter_mut().enumerate() {
                let holds = c.holds(&x.when);
                let title = x.title.clone().unwrap_or_else(|| if x.when.is_empty() { "Always".into() } else { format!("If {}", x.when.iter().map(say_when).collect::<Vec<_>>().join(" and ")) });
                nest("git-branch", &title).id(("case", &t.name, n)).tint(220.0).show_with(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 1.0;
                    if ui.add(Btn::new("").icon("x").small().flat().tip("Take this case out")).clicked() {
                        gone = Some(n);
                    }
                    if n > 0 && ui.add(Btn::new("").icon("arrow-up").small().flat().tip("Try this one before the one above")).clicked() {
                        up = Some(n);
                    }
                    if holds {
                        let (r, resp) = ui.allocate_exact_size(vec2(10.0, 14.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 3.0, th.c.accent);
                        resp.tip("It holds now");
                    }
                }, |ui| {
                    when_editor(ui, &format!("case{}{n}", t.name), &mut x.when);
                    let mut does = Some(x.does.clone()).filter(|d| *d != Does::Several(vec![]) && *d != Does::default());
                    if does_editor(ui, &format!("does{}{n}", t.name), &mut does) {
                        x.does = does.unwrap_or(Does::Several(vec![]));
                    }
                });
            }
            if let Some(n) = gone {
                d.cases.remove(n);
            }
            if let Some(n) = up {
                d.cases.swap(n, n - 1);
            }
            nest("play", if many == 0 { "Then" } else { "In all other cases" }).id(("does", &t.name)).tint(220.0).fixed().show(ui, |ui| {
                let mut does = Some(d.does.clone()).filter(|d| *d != Does::Several(vec![]) && *d != Does::default());
                if does_editor(ui, &format!("does{}", t.name), &mut does) {
                    d.does = does.clone().unwrap_or(Does::Several(vec![]));
                }
                if does.is_none() && many > 0 {
                    ui.faint("Nothing happens then.");
                }
            });
            if ui.add(Btn::new("Something else in a certain case").icon("git-branch-plus").wide(w).tip("Cases are tried from top to bottom, and the first one that holds runs")).clicked() {
                d.cases.push(Case::default());
                if let Some(x) = d.cases.last_mut() {
                    x.does = Does::Several(vec![]);
                    x.when = vec![When::Is(Box::new(Holds { days: vec![Day::Mon, Day::Tue, Day::Wed, Day::Thu, Day::Fri], ..Default::default() }))];
                    x.title = Some("If it is a weekday".into());
                }
            }
            let mut rest = d.rest.as_ref().and_then(Duration::micros).unwrap_or(0) as f64 / 1e6;
            let was = rest;
            Setv::new("", "At most once every").tip("0: as often as it happens").slide(ui, &mut rest, 0.0, 3600.0, 1.0, "s", 0.0);
            if rest != was {
                d.rest = (rest > 0.0).then(|| Duration(format!("{}s", rest as i64)));
            }
            toggle::switch(ui, &mut d.asks_first, "Ask me first").tip("A small window asks \"Run\" or \"Not now\" instead of running");
            let known: Vec<String> = vec![];
            (Tags { faint: "Tags", known: &known, hue: None }).show(ui, &mut d.head.tags);
            let mut a = d.head.about.clone().unwrap_or_default();
            if typed(ui, ("about", &t.name), &mut a, "Description", 2, w) {
                d.head.about = Some(a).filter(|a| !a.is_empty());
            }
            ui.horizontal(|ui| {
                if ui.add(Btn::new("Try it").icon("play").main().tip("As if it had just happened").hot("Ctrl+Enter")).clicked() {
                    self.tried(cx, area, &t);
                }
                if mine && ui.btn("trash-2", "Delete", "").clicked() {
                    self.delete(cx, vec![t.clone()]);
                }
            });
            let ai = made_by(&d);
            ui.ent(if ai.is_empty() { "user" } else { "bot" }, &if ai.is_empty() { if mine { "Made by you".to_string() } else { format!("Comes with {}", who(&t.from).0) } } else { format!("Made by {ai}") });
        });
        if d != t.doc {
            self.save(cx, &t, d);
        }
    }

    fn tried(&mut self, cx: &mut Cx, area: Area, t: &Trigger) {
        let (c, t) = (core().clone(), t.clone());
        std::thread::spawn(move || {
            let _ = c.try_trigger(&t, Default::default());
        });
        cx.say(Say::Section { area, name: "runs".into(), show: Some(true) });
    }

    fn delete(&mut self, cx: &mut Cx, l: Vec<Trigger>) {
        let c = core();
        let l: Vec<Trigger> = l.into_iter().filter(|t| t.from.is_empty()).collect();
        c.step("The triggers are back", &l.iter().map(|t| t.path.clone()).collect::<Vec<_>>());
        for t in &l {
            if let Err(e) = c.throw_away(&t.path) {
                cx.toast("circle-alert", e);
            }
        }
        c.reload();
        cx.undo_toast("trash-2", format!("{} deleted", l.len()), "undo", Value::Null);
    }

    fn runs(&mut self, ui: &mut Ui, area: Area) {
        let c = core();
        let t = th(ui);
        let id = self.ex.active(Some(area)).filter(|i| i.kind == "trigger").map(|i| i.id.clone());
        let now = c.now();
        let l: Vec<_> = c.log.all.read().unwrap().iter().rev().filter(|r| r.kind == "trigger" && id.as_ref().is_none_or(|i| *i == r.what)).take(100).cloned().collect();
        if l.is_empty() {
            ui.faint("It hasn't run so far.");
            return;
        }
        flow::scroll_y(ui, "runs", |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for r in &l {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    let ok = r.ok != Some(false);
                    let (q, _) = ui.allocate_exact_size(vec2(16.0, t.row()), Sense::hover());
                    icons::paint(ui.painter(), q.center(), match r.ok { None => "loader", Some(true) => "check", Some(false) => "circle-alert" }, 13.0, if ok { t.hue(140.0) } else { t.c.danger_text });
                    let a = ui.add(egui::Label::new(egui::RichText::new(umodo_core::ago(r.at, &now)).font(t.font()).color(t.c.text)));
                    a.tip(umodo_formats::time::say(r.at, &now.zone));
                    ui.faint(&crate::doos::took(std::time::Duration::from_micros(r.took.max(0) as u64)));
                });
                let s = r.say.lines().next().unwrap_or("");
                if !s.is_empty() {
                    ui.add(egui::Label::new(egui::RichText::new(s).font(t.small()).color(if r.ok == Some(false) { t.c.danger_text } else { t.c.muted })).wrap());
                }
            }
        });
    }

    fn did(&mut self, cx: &mut Cx) {
        let c = core();
        for (area, d) in self.ex.did(cx) {
            match d {
                Did::Open(..) => cx.say(Say::Section { area, name: "editor".into(), show: Some(true) }),
                Did::Set(ids, info, v) => for id in ids {
                    let Some(t) = c.triggers.get(&id) else { continue };
                    let mut d = t.doc.clone();
                    match info.as_str() {
                        "title" => d.head.title = v.as_str().map(str::to_string),
                        "about" => d.head.about = v.as_str().map(str::to_string).filter(|s| !s.is_empty()),
                        "tags" => d.head.tags = serde_json::from_value(v.clone()).unwrap_or_default(),
                        k => d.head.infos.put(k, v.clone()),
                    }
                    self.save(cx, &t, d);
                },
                Did::Move(ids, tree, to, _) => for id in ids {
                    let Some(t) = c.triggers.get(&id) else { continue };
                    let mut d = t.doc.clone();
                    match tree {
                        Tree::Folders => d.head.infos.put("folder", to.clone()),
                        _ => if !d.head.tags.contains(&to) { d.head.tags.push(to.clone()) },
                    }
                    self.save(cx, &t, d);
                },
                Did::NewFolder(Tree::Folders, p) => self.list.borrow_mut().folders.push(umodo_explore::Fold { path: p, ..Default::default() }),
                Did::Act(n, l) => {
                    let l: Vec<Trigger> = l.iter().filter_map(|i| c.triggers.get(&i.id)).collect();
                    match n.as_str() {
                        "new" => self.new_one(cx, area),
                        "silence" => {
                            let (on, until) = (c.quiet.load(Ordering::Relaxed), c.quiet_until.load(Ordering::Relaxed));
                            let now = c.now();
                            let left = until - now.at;
                            if !on {
                                c.silence(true, Some(HOUR));
                                cx.toast("bell-off", "Triggers are silent for an hour");
                            } else if until != 0 && left <= HOUR {
                                let l = now.local();
                                let gone = (l.hour() as i64 * 3600 + l.minute() as i64 * 60 + l.second() as i64) * 1_000_000;
                                c.silence(true, Some(24 * HOUR - gone));
                                cx.toast("bell-off", "Triggers are silent until tomorrow");
                            } else {
                                c.silence(false, None);
                                cx.toast("bell", "Triggers run again");
                            }
                        }
                        "toggle" => for t in l {
                            let mut d = t.doc.clone();
                            d.off = !d.off;
                            self.save(cx, &t, d);
                        },
                        "run" => for t in l {
                            self.tried(cx, area, &t);
                        },
                        "show" => if let Some(t) = l.first() {
                            let _ = c.sys.show(&t.path);
                        },
                        "delete" => self.delete(cx, l),
                        "duplicate" => for t in l {
                            let p = umodo_core::uses::free_name(&c.home.assets("triggers"), &t.name, ".uwhen");
                            let n = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                            let mut d = t.doc.clone();
                            d.head.title = Some(n.clone());
                            d.off = true;
                            if let Err(e) = c.triggers.save(c, &n, d) {
                                cx.toast("circle-alert", e);
                            }
                        },
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }
}

/// What a trigger waits for, and what that needs.
fn on_editor(ui: &mut Ui, id: &str, l: &mut Listener) {
    let w = ui.available_width();
    let now = listens(l);
    let mut n = Some(now);
    Drop::new(LISTENS.iter().map(|x| Choice::new(x.2, x.1))).wide(w).show(ui, &mut n);
    if let Some(n) = n.filter(|n| *n != now) {
        let days = std::mem::take(&mut l.days);
        *l = match LISTENS[n].0 {
            "at" => Listener { at: Some("18:00".into()), days, ..Default::default() },
            "every" => Listener { every: Some(Duration("1h".into())), days, ..Default::default() },
            "context" => Listener { track: Some("core:text-field".into()), is: Some(json!(true)), ..Default::default() },
            "track" => Listener { track: Some("app.idle".into()), is: Some(json!(">5m")), ..Default::default() },
            "finds" => Listener { finds: Some("@file in:downloads ext:pdf".into()), ..Default::default() },
            "event" => Listener { event: Some("drawdoo:saved".into()), ..Default::default() },
            _ => Listener { program: Some(Does::default()), ..Default::default() },
        };
        return;
    }
    let word = |ui: &mut Ui, title: &str, tip: &str, v: &mut Option<String>| {
        let mut s = v.clone().unwrap_or_default();
        let t = th(ui);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let (r, x) = ui.allocate_exact_size(vec2(w * 0.3, t.row()), Sense::hover());
            metalcore::draw::put(ui.painter(), r, metalcore::draw::line(ui, title, t.font(), t.c.text_2, r.width()), t.c.text_2);
            x.tip(tip);
            let left = ui.available_width();
            if typed(ui, (title, id), &mut s, "", 1, left) {
                *v = Some(s);
            }
        });
    };
    match LISTENS[now].0 {
        "at" => word(ui, "At", "As 18:00", &mut l.at),
        "every" => {
            let mut s = l.every.as_ref().map(|d| d.0.clone());
            word(ui, "Every", "As 15m, 1h30m, 4d", &mut s);
            l.every = s.map(Duration);
        }
        "context" => {
            let c = l.track.clone().unwrap_or_default();
            if let Some(p) = kit::picker(ui, &format!("context{id}"), "", &say_when(&When::Name(c)), w, || core().contexts().into_iter().map(|x| (x.0.clone(), x.1, "scan-search".into(), theme::pretty(x.0.split(':').next().unwrap_or("")))).collect()) {
                l.track = Some(p);
            }
        }
        "track" => {
            word(ui, "Track", "The name of a track, like app.idle, or of a variable", &mut l.track);
            let mut s = l.is.as_ref().map(|v| v.as_str().map_or(v.to_string(), str::to_string));
            word(ui, "Is", "A value, or >10, <5, 3..4", &mut s);
            l.is = s.map(|s| serde_json::from_str(&s).unwrap_or(json!(s)));
        }
        "finds" => {
            word(ui, "Finds", "A search, as in the Explorer: @file in:downloads ext:pdf", &mut l.finds);
            ui.faint("Runs once for each new file. {file} is its path.");
        }
        "event" => word(ui, "Event", "What an app announces, like drawdoo:saved", &mut l.event),
        _ => {
            let mut d = l.program.clone().filter(|d| *d != Does::default());
            if does_editor(ui, &format!("program{id}"), &mut d) {
                l.program = Some(d.unwrap_or_default());
            }
            ui.faint("It keeps running, and prints a line whenever it happens.");
        }
    }
    if now == 2 || now == 3 {
        let mut s = l.r#for.as_ref().map(|d| d.0.clone());
        word(ui, "For", "It must have been so for this long, as 10m", &mut s);
        l.r#for = s.filter(|s| !s.trim().is_empty()).map(Duration);
    }
    if now < 2 {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
            for d in Day::ALL {
                let on = l.days.contains(d);
                if ui.add(Btn::new(format!("{d:?}")).small().on(on).tip("None: on all days")).clicked() {
                    if on { l.days.retain(|x| x != d) } else { l.days.push(*d) }
                    l.days.sort_by_key(|x| Day::ALL.iter().position(|y| y == x));
                }
            }
        });
    }
}

impl App for Triggers {
    fn manifest(&self) -> Manifest {
        let mut sections = umodo_explore::sections();
        sections.insert(0, Section::new("editor", "Trigger Editor", "zap", "What it waits for, and what runs then").fills());
        sections.insert(1, Section::new("runs", "Runs", "history", "The last runs, and what came of them").fills());
        let mut cmds = umodo_explore::commands(&["explore"]);
        cmds.push(Command::new("run", "Try it", "play", &["Ctrl+Enter"]).group("Items").about("Does what the trigger does, as if it had just happened"));
        cmds.push(Command::new("undo", "Take the last change back", "undo-2", &["Ctrl+Z"]).group("Edit"));
        cmds.push(Command::new("redo", "Make it again", "redo-2", &["Ctrl+Y"]).group("Edit"));
        let mut contexts = umodo_explore::contexts();
        contexts.push(Context::new("triggers:quiet", "Triggers are silent", "No trigger runs, for an hour or until tomorrow"));
        Manifest {
            kind: AppKind::Core,
            areas: vec![umodo_explore::area("explore", "Triggers", "zap", "What happens by itself", &[Tree::Folders, Tree::Tags, Tree::Contexts], &["editor", "runs"]).up()],
            sections,
            commands: cmds,
            contexts,
            tips: vec!["Cases are tried from top to bottom, and the first one that holds runs.".into(), "A trigger that fails three times in a row turns itself off.".into()],
            ..Manifest::new("triggers", "Triggers", "zap", 50.0, "What happens by itself, and when")
        }
    }

    fn start(&mut self, _: &mut Cx) {
        self.ex.shelve(Some(&core().home.assets("seeks").join("triggers")), vec![
            Saved::new("Table", "table-2", ViewKind::Table, "@trigger", "").about("All triggers"),
            Saved::new("Log", "chart-gantt", ViewKind::Lanes, "@run", "of;last-run;took;trouble").axes("last-run", "").group("of").about("When which one ran"),
            Saved::new("Runs", "history", ViewKind::Table, "@run", "last-run;took;state;trouble").sort("-last-run").about("Every run, the newest first"),
            Saved::new("Made by AI", "bot", ViewKind::Table, "@trigger !made-by:=You", "listens;does;state;made-by").about("Those that an AI or an app made"),
            Saved::new("Failed", "circle-alert", ViewKind::Table, "state:failed;wrong @trigger", "listens;state;trouble;last-run").about("Those whose last run failed"),
        ]);
    }

    fn open(&mut self, _: &mut Cx, a: Area, kind: &str, state: &Value) {
        self.keep();
        self.ex.open(a, kind, state);
    }
    fn close(&mut self, _: &mut Cx, a: Area) {
        self.ex.close(a);
    }
    fn save(&self, a: Area) -> Value {
        self.ex.save(a)
    }
    fn tick(&mut self, cx: &mut Cx) {
        self.keep();
        if core().quiet.load(Ordering::Relaxed) {
            cx.context("triggers:quiet");
        }
    }

    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let on = core().quiet.load(Ordering::Relaxed);
        if let Some(e) = self.ex.get(v.area) {
            e.end[0].4 = on;
        }
        if !self.ex.view(ui, cx, v) {
            match v.section() {
                "editor" => self.editor(ui, cx, v.area),
                "runs" => self.runs(ui, v.area),
                _ => {}
            }
        }
        self.did(cx);
    }

    fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        match r.command.as_str() {
            "undo" | "redo" => match core().go_back(r.command == "redo") {
                Some(s) => cx.toast("undo-2", s),
                None => cx.toast("undo-2", "There is nothing more to take back"),
            },
            _ => {
                let yes = self.ex.run(cx, r);
                self.did(cx);
                return yes;
            }
        }
        true
    }
}
