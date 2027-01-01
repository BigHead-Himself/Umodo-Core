//! Hotkeys: every hotkey and hotstring there is, what it runs and where, and which keys are still free.

use crate::kit::{self, does_editor, go_to, hotk, places, say_keys, typed, used_by, when_editor, who};
use bindcore::{Bound, Code, Table};
use egui::{Align2, Rect, Sense, Ui, pos2, vec2};
use metalcore::widgets::draw::{line, put};
use metalcore::*;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;
use umodo_core::core;
use umodo_explore::{Action, Did, Explorer, Explores, Fold, InfoKind, Item, Kind, Listed, Saved, Shared, Shown, Tree};
use umodo_formats::types::common::Duration;
use umodo_formats::types::info::ViewKind;
use umodo_formats::types::run::{Context as When, Does, Holds, Hotkey, HotkeyType};
use umodo_host::*;

pub(crate) const TYPES: &[(HotkeyType, &str, &str, &str)] = &[
    (HotkeyType::Press, "press", "Press", "Runs once when the last key goes down"),
    (HotkeyType::Drag, "drag", "Drag", "Lasts as long as the key is held: the last key or button that it presses stays down until then"),
    (HotkeyType::Twice, "twice", "Twice", "One thing when pressed once, another when pressed twice"),
    (HotkeyType::Loop, "loop", "Loop", "Again and again while the key is held"),
    (HotkeyType::Release, "release", "Release", "Runs when the key goes up"),
    (HotkeyType::Quick, "quick", "Quick", "Only if the key goes up again quickly, without moving the mouse much"),
];

fn type_name(b: &Bound) -> &'static str {
    if b.hotkey.hotstring.is_some() { "Hstring" } else { TYPES.iter().find(|t| t.0 == b.kind).map_or("Press", |t| t.2) }
}

/// "Ctrl+G (Press)"
pub fn title(b: &Bound) -> String {
    format!("{} ({})", b.hotkey.hotkey.as_deref().map_or_else(|| b.text.clone(), say_keys), type_name(b))
}

fn folder(b: &Bound) -> String {
    b.hotkey.infos.0.get("folder").and_then(Value::as_str).unwrap_or("").into()
}

fn tags(h: &Hotkey) -> Vec<String> {
    h.infos.0.get("tags").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
}

pub fn items(t: &Table) -> Vec<Item> {
    let c = core();
    let clash: HashSet<usize> = t.clashes().into_iter().flat_map(|(a, b)| [a, b]).collect();
    let wrong: BTreeMap<&str, &str> = t.wrong.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    t.all.iter().enumerate().map(|(n, b)| {
        let set = &t.sets[b.set].name;
        let (of, icon) = who(if b.user { "" } else { set.split('/').next().unwrap_or(set) });
        let (count, last) = c.counts.of(&format!("hotkey/{}", b.id));
        let does = [b.hotkey.does.as_ref(), b.hotkey.does_twice.as_ref(), b.hotkey.does_after.as_ref()].into_iter().flatten().map(|d| c.say_does(d)).collect::<Vec<_>>().join(", then ");
        let state = if wrong.contains_key(b.id.as_str()) { "wrong" } else if b.off { "off" } else if clash.contains(&n) { "clash" } else if !b.user && c.keys.is_changed(&b.id) { "changed" } else { "on" };
        let mut i = Item::new(if b.hotkey.hotstring.is_some() { "hotstring" } else { "hotkey" }, b.id.clone(), title(b), if b.hotkey.hotstring.is_some() { "text-cursor-input" } else { "keyboard" })
            .at(folder(b))
            .dim(b.off)
            .info("does", does)
            .info("name", b.hotkey.title.clone().unwrap_or_default())
            .info("keys", b.hotkey.hotkey.as_deref().map(say_keys).unwrap_or(b.text.clone()))
            .info("type", type_name(b))
            .info("contexts", json!(places(&b.when)))
            .info("of", of)
            .info("state", state)
            .info("tags", json!(tags(&b.hotkey)))
            .info("rating", b.hotkey.infos.0.get("rating").cloned().unwrap_or(Value::Null))
            .info("about", b.hotkey.about.clone().unwrap_or_default());
        if let Some(w) = wrong.get(b.id.as_str()) {
            i = i.info("trouble", *w);
        }
        if count > 0 {
            i = i.info("used", json!(count)).info("last-used", json!(umodo_formats::time::utc_text(last)));
        }
        for (k, v) in &b.hotkey.infos.0 {
            if !["folder", "tags", "rating"].contains(&k.as_str()) {
                i = i.info(k, v.clone());
            }
        }
        let _ = icon;
        i
    }).collect()
}

pub(crate) fn infos() -> Vec<InfoKind> {
    vec![
        InfoKind::text("does", "Runs", "play").wide(190.0),
        InfoKind::text("name", "Name", "text").wide(150.0).unseen(),
        InfoKind::tags().unseen(),
        InfoKind { edit: false, ..InfoKind::new("contexts", "Contexts", "crosshair", Shown::Tags) }.wide(200.0),
        InfoKind::choice("type", "Type", "shapes", &[("Press", "Press", "arrow-down-to-line", 210.0), ("Drag", "Drag", "move", 190.0), ("Twice", "Twice", "copy", 280.0), ("Loop", "Loop", "repeat", 35.0), ("Release", "Release", "arrow-up-from-line", 160.0), ("Quick", "Quick", "zap", 55.0), ("Hstring", "Hstring", "text-cursor-input", 330.0)]),
        InfoKind::text("of", "Comes from", "package").filter().wide(110.0),
        InfoKind::choice("state", "State", "circle-dot", &[("on", "On", "check", 140.0), ("changed", "Changed", "pencil", 210.0), ("clash", "Same keys twice", "triangle-alert", 40.0), ("off", "Off", "power", -1.0), ("wrong", "Can't be used", "circle-alert", 5.0)]),
        InfoKind::new("used", "Used", "hash", Shown::Number(String::new())).about("How often it was pressed"),
        InfoKind::new("last-used", "Last used", "clock", Shown::Time).unseen(),
        InfoKind::stars().unseen(),
        InfoKind::text("about", "Description", "align-left").unseen(),
    ]
}

#[derive(Default)]
struct Board {
    held: Vec<Code>,
    /// Empty: everywhere.
    of: String,
}

pub struct Hotkeys {
    list: Shared,
    ex: Explores,
    marks: kit::Marks,
    board: Board,
    /// "Press to find" is on.
    presses: bool,
    listen: Option<Area>,
}

impl Default for Hotkeys {
    fn default() -> Self {
        let mut l = Listed::new(vec![Kind::new("hotkey", "Hotkeys", "keyboard", ""), Kind::new("hotstring", "Hotstrings", "text-cursor-input", "")], infos(), &[Tree::Contexts, Tree::Folders, Tree::Tags]);
        l.folders = vec![];
        let list: Shared = Rc::new(RefCell::new(l));
        let from = list.clone();
        let ex = Explores::new(&["explore"], move |_, shelf, pics| {
            let mut e = Explorer::new(Box::new(from.clone()), shelf, pics);
            e.new = Some(("New hotkey".into(), "Keys that run something".into()));
            e.extra = vec![("cheat".into(), "Cheat sheet".into(), "scroll-text".into()), ("keyboard".into(), "Keyboard".into(), "keyboard".into())];
            e.end = vec![("press".into(), "keyboard".into(), String::new(), "Press to find: the search takes the keys that are pressed".into(), false)];
            e.folders = true;
            e.actions = vec![Action::new("run", "play", "Run it now", "Ctrl+Enter"), Action::new("back", "rotate-ccw", "Back to how it was brought", "")];
            e.nothing = ("No hotkeys".into(), "A new one is made with N.".into());
            e
        });
        Hotkeys { list, ex, marks: Default::default(), board: Board::default(), presses: false, listen: None }
    }
}

/// Changes a hotkey, with a way back.
pub(crate) fn alter(cx: &mut Cx, id: &str, what: &str, f: impl FnOnce(&mut Hotkey)) {
    let c = core();
    let p = c.keys.all().get(id).filter(|b| b.user).map_or_else(|| c.keys.mine(), |b| b.file(&c.keys.all()).to_path_buf());
    c.step(what, &[p]);
    match c.keys.alter(id, f) {
        Ok(()) => c.reload_keys(),
        Err(e) => cx.toast("circle-alert", e),
    }
}

pub(crate) fn add(cx: &mut Cx, h: Hotkey) -> Option<String> {
    let c = core();
    c.step("New hotkey", &[c.keys.mine()]);
    match c.keys.add(h) {
        Ok(id) => {
            c.reload_keys();
            Some(id)
        }
        Err(e) => {
            cx.toast("circle-alert", e);
            None
        }
    }
}

impl Hotkeys {
    fn keep(&mut self) {
        let c = core();
        if self.marks.new(&[c.keys.mark(), c.doos.mark(), c.menus.mark(), c.bridges.mark()]) {
            self.list.borrow_mut().set(items(&c.keys.all()));
        }
    }

    fn new_one(&mut self, cx: &mut Cx, area: Area, keys: Option<String>) {
        let (at, when) = self.ex.get(area).map_or((String::new(), vec![]), |e| match e.ask.tree { Tree::Folders => (e.ask.at.clone(), vec![]), _ => (String::new(), context_of(&e.ask.tree, &e.ask.at)) });
        let mut h = Hotkey { hotkey: Some(keys.clone().unwrap_or("F13".into())), when, ..Default::default() };
        if !at.is_empty() {
            h.infos.put("folder", at);
        }
        if let Some(id) = add(cx, h) {
            self.keep();
            if let Some(e) = self.ex.get(area) {
                e.again();
                e.pick(&id);
            }
            cx.say(Say::Section { area, name: "editor".into(), show: Some(true) });
            if keys.is_none() {
                self.listen = Some(area);
            }
        }
    }

    // ----- the editor -----------------------------------------------------------------------------------------------

    fn editor(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let Some(id) = self.ex.active(Some(area)).map(|i| i.id.clone()) else {
            show::nothing(ui, "keyboard", "No hotkey is chosen", "Click one to change its keys, where it works and what it runs.");
            return;
        };
        let c = core();
        let t = c.keys.all();
        let Some(b) = t.get(&id) else { return };
        let th = th(ui);
        let mut h = b.hotkey.clone();
        let was = h.clone();
        let hstring = h.hotstring.is_some();
        if self.listen == Some(area) {
            self.listen = None;
            go_to(ui, "hotk", ("keys", &id));
        }
        flow::scroll_y(ui, "editor", |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            let w = ui.available_width();
            // Its keys, its type, and whether it is on.
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let room = w - 98.0 - 44.0;
                if hstring {
                    let mut s = h.hotstring.clone().unwrap_or_default();
                    if typed(ui, ("letters", &id), &mut s, "What is typed", 1, room) {
                        h.hotstring = Some(s);
                    }
                } else {
                    let mut k = h.hotkey.clone().unwrap_or_default();
                    if hotk(ui, ("keys", &id), &mut k, "Its keys", room) {
                        h.hotkey = Some(k);
                    }
                }
                let kind = if hstring { 6 } else { TYPES.iter().position(|x| x.0 == b.kind).unwrap_or(0) };
                let mut n = Some(kind);
                Drop::new(TYPES.iter().map(|x| Choice::new("", x.2).tip(x.3)).chain([Choice::new("", "Hstring").tip("A hotstring: letters that are typed")])).wide(94.0).show(ui, &mut n);
                if let Some(n) = n.filter(|n| *n != kind) {
                    if n == 6 {
                        (h.hotkey, h.hotstring, h.r#type) = (None, Some("##".into()), None);
                    } else {
                        h.r#type = Some(TYPES[n].0.clone()).filter(|_| n > 0);
                        // These only belong to one of the types.
                        h.does_twice.take_if(|_| h.r#type != Some(HotkeyType::Twice));
                        h.does_after.take_if(|_| h.r#type != Some(HotkeyType::Drag));
                        if hstring {
                            (h.hotkey, h.hotstring) = (Some("F13".into()), None);
                        }
                    }
                }
                let mut on = !b.off;
                if toggle::switch(ui, &mut on, "").tip(if on { "Turn off" } else { "Turn on" }).clicked() {
                    h.off = !on;
                }
            });
            if !hstring {
                let common = [("LMouse", "Left click"), ("MMouse", "Middle click"), ("RMouse", "Right click"), ("WheelUp", "Wheel up"), ("WheelDown", "Wheel down"), ("CapsLock", "CapsLock"), ("Esc", "Esc")];
                let more = ui.add(Btn::new("With the mouse…").small().flat().arrow().tip("Keys that can't be pressed into the field above"));
                pop::menu(&more, |ui| {
                    for (k, text) in common {
                        if pop::menu_item(ui, "mouse", text, k).clicked() {
                            let held = h.hotkey.as_deref().and_then(|x| umodo_formats::keys::Keys::read(x).ok()).map(|x| x.held.iter().map(|k| format!("{k}+")).collect::<String>()).unwrap_or_default();
                            h.hotkey = Some(format!("{held}{k}"));
                        }
                    }
                });
            }
            self.timing(ui, b, &mut h);
            // What is wrong or risky with it.
            if let Some((_, e)) = t.wrong.iter().find(|x| x.0 == id) {
                ui.colored(&format!("It can't be used: {e}"), th.c.danger_text);
            }
            if b.is_risky() && !b.off {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let left = ui.available_width() - 92.0;
                    let r = ui.scope_builder(egui::UiBuilder::new().max_rect(Rect::from_min_size(ui.cursor().min, vec2(left, 40.0))), |ui| ui.ent("triangle-alert", "Interferes with typing")).inner;
                    r.tip("This hotkey can interfere with typing text.");
                    if ui.btn("", "Not in texts", "It rests while a text field has the caret").clicked() {
                        h.when.push(When::Name("!core:text-field".into()));
                    }
                });
            }
            let n = t.all.iter().position(|x| x.id == id).unwrap_or(0);
            let same: Vec<&Bound> = t.clashes().into_iter().filter_map(|(x, y)| if x == n { Some(y) } else if y == n { Some(x) } else { None }).map(|i| &t.all[i]).collect();
            if !same.is_empty() {
                let r = ui.add(Btn::new(format!("{} other{} the same keys", same.len(), if same.len() == 1 { " uses" } else { "s use" })).icon("triangle-alert").arrow().left().wide(w).tip("The most specific one runs; of equals, yours, then the first"));
                pop::menu(&r, |ui| {
                    for x in &same {
                        if pop::menu_item(ui, "keyboard", &format!("{}: {}", title(x), x.does().map_or(String::new(), |d| c.say_does(d))), &places(&x.when).join(", ")).clicked()
                            && let Some(e) = self.ex.get(area)
                        {
                            e.pick(&x.id);
                        }
                    }
                });
            }
            nest("crosshair", "Contexts").tint(5.0).fixed().tip("All of them have to hold. For one or the other, make two hotkeys").show(ui, |ui| {
                let mut l: Vec<When> = h.when.iter().filter(|w| **w != When::Is(Default::default())).cloned().collect();
                if when_editor(ui, &format!("when{id}"), &mut l) {
                    h.when = l;
                }
            });
            let (first, then) = match b.kind {
                HotkeyType::Twice => ("Once", Some(("copy", "Twice", &mut h.does_twice))),
                HotkeyType::Drag => ("While it is held", Some(("flag", "When it is let go", &mut h.does_after))),
                _ => ("Runs", None),
            };
            nest("play", first).tint(220.0).fixed().show_with(ui, |ui| {
                if ui.add(Btn::new("").icon("play").small().flat().tip("Run it now").hot("Ctrl+Enter")).clicked() {
                    run(b);
                }
            }, |ui| {
                does_editor(ui, &format!("does{id}"), &mut h.does);
            });
            if let Some((icon, title, does)) = then {
                nest(icon, title).tint(220.0).fixed().show(ui, |ui| {
                    does_editor(ui, &format!("then{id}"), does);
                });
            }
            let mut name = h.title.clone().unwrap_or_default();
            if typed(ui, ("name", &id), &mut name, "Name, for cheat sheets", 1, w) {
                h.title = Some(name).filter(|s| !s.is_empty());
            }
            let mut f = folder(b);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if typed(ui, ("folder", &id), &mut f, "Folder", 1, w - 30.0) {
                    h.infos.put("folder", f.trim().replace('\\', "/"));
                }
                let r = ui.ico("folder-tree", "Folders that there are");
                pop::menu(&r, |ui| {
                    let mut l: Vec<String> = t.all.iter().map(folder).filter(|f| !f.is_empty()).collect();
                    l.sort();
                    l.dedup();
                    egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| for x in l {
                        if pop::menu_item(ui, "folder", &x, "").clicked() {
                            h.infos.put("folder", x);
                        }
                    });
                });
            });
            let mut l = tags(&h);
            let known: Vec<String> = { let mut k: Vec<String> = t.all.iter().flat_map(|b| tags(&b.hotkey)).collect(); k.sort(); k.dedup(); k };
            if (Tags { faint: "Tags", known: &known, hue: None }).show(ui, &mut l) {
                h.infos.put("tags", json!(l));
            }
            let mut a = h.about.clone().unwrap_or_default();
            if typed(ui, ("about", &id), &mut a, "Description, for cheat sheets", 3, w) {
                h.about = Some(a).filter(|s| !s.is_empty());
            }
            let (of, icon) = who(if b.user { "" } else { t.sets[b.set].name.split('/').next().unwrap_or("") });
            if !b.user {
                ui.ent(&icon, &format!("Comes from {of}"));
                if c.keys.is_changed(&id) && ui.btn("rotate-ccw", &format!("Back to how {of} set it"), "").clicked() {
                    back(cx, &id);
                }
            } else if ui.btn("trash-2", "Delete", "").clicked() {
                self.delete(cx, vec![id.clone()]);
            }
            let (count, last) = c.counts.of(&format!("hotkey/{id}"));
            ui.faint(&if count == 0 { "Never pressed so far".to_string() } else { format!("Pressed {count} times, the last time {}", umodo_core::ago(last, &c.now())) });
        });
        if h != was {
            let what = format!("{} is as before", title(b));
            alter(cx, &id, &what, |x| *x = h);
        }
    }

    /// What only some types need.
    fn timing(&mut self, ui: &mut Ui, b: &Bound, h: &mut Hotkey) {
        let ms = |ui: &mut Ui, name: &str, tip: &str, d: &mut Option<Duration>, usual: i64| {
            let mut v = d.as_ref().and_then(|d| d.micros()).map_or(usual, |m| m / 1000) as f64;
            let was = v;
            Setv::new("", name).tip(tip).slide(ui, &mut v, 10.0, 2000.0, 10.0, "ms", usual as f64);
            if v != was {
                *d = Some(Duration(format!("{}ms", v as i64)));
            }
        };
        if h.hotstring.is_some() {
            let now = usize::from(h.then.as_deref() == Some("nothing"));
            let mut n = now;
            Setv::new("", "Runs").choose(ui, &mut n, &[(0, "After a space or a sign"), (1, "At once")], Some(0));
            if n != now {
                h.then = (n == 1).then(|| "nothing".into());
            }
            return;
        }
        match b.kind {
            HotkeyType::Twice => ms(ui, "Between presses", "How long it waits for the second press", &mut h.within, 250),
            HotkeyType::Quick => ms(ui, "Quick is", "The key has to go up again within this time", &mut h.within, if b.key.is_some_and(|k| k.is_mouse()) { 250 } else { 350 }),
            HotkeyType::Loop => {
                ms(ui, "Every", "The time between two runs", &mut h.every, 50);
                let mut n = h.times.unwrap_or(0) as f64;
                Setv::new("", "Times").tip("0: until the key is let go").slide(ui, &mut n, 0.0, 100.0, 1.0, "", 0.0);
                let n = (n as u32 > 0).then_some(n as u32);
                if n != h.times {
                    h.times = n;
                }
            }
            _ => {}
        }
        let mut p = h.passes;
        toggle::switch(ui, &mut p, "The keys also do what they usually do").tip("Other programs get the keys too");
        h.passes = p;
    }

    fn delete(&mut self, cx: &mut Cx, ids: Vec<String>) {
        let c = core();
        let t = c.keys.all();
        c.step(&if ids.len() == 1 { "The hotkey is back".to_string() } else { format!("{} hotkeys are back", ids.len()) }, &[c.keys.mine()]);
        let mut off = 0;
        // From the end, since they are found by their places.
        let mut l: Vec<&String> = ids.iter().collect();
        l.sort_by_key(|id| std::cmp::Reverse(t.get(id).map_or(0, |b| b.n)));
        for id in l {
            off += usize::from(t.get(id).is_some_and(|b| !b.user));
            if let Err(e) = c.keys.remove(id) {
                cx.toast("circle-alert", e);
            }
            c.reload_keys();
        }
        cx.undo_toast("trash-2", if off == 0 { format!("{} deleted", ids.len()) } else { format!("{off} turned off: those of programs aren't deleted") }, "undo", Value::Null);
    }

    fn did(&mut self, cx: &mut Cx) {
        for (area, d) in self.ex.did(cx) {
            match d {
                Did::Open(..) => {
                    cx.say(Say::Section { area, name: "editor".into(), show: Some(true) });
                    self.listen = Some(area);
                }
                Did::Picked => {}
                Did::Set(ids, info, v) => {
                    for id in ids {
                        alter(cx, &id, "The hotkey is as before", |h| match info.as_str() {
                            "title" => h.title = v.as_str().map(str::to_string).filter(|s| !s.is_empty()),
                            "about" => h.about = v.as_str().map(str::to_string).filter(|s| !s.is_empty()),
                            k => h.infos.put(k, v.clone()),
                        });
                    }
                }
                Did::Move(ids, tree, to, keep) => {
                    for id in ids {
                        alter(cx, &id, "The hotkey is where it was", |h| match tree {
                            Tree::Folders => h.infos.put("folder", to.clone()),
                            Tree::Tags => {
                                let mut l = tags(h);
                                if !l.contains(&to) {
                                    l.push(to.clone());
                                }
                                h.infos.put("tags", json!(l));
                            }
                            Tree::Contexts => {
                                let new = context_of(&tree, &to);
                                if keep { h.when.extend(new) } else { h.when = new }
                            }
                        });
                    }
                }
                Did::NewFolder(Tree::Folders, p) => {
                    self.list.borrow_mut().folders.push(Fold { path: p, ..Default::default() });
                    if let Some(e) = self.ex.get(area) {
                        e.again();
                    }
                }
                Did::Act(n, l) => {
                    let ids: Vec<String> = l.iter().map(|i| i.id.clone()).collect();
                    match n.as_str() {
                        "new" => self.new_one(cx, area, None),
                        "press" => {
                            self.presses = !self.presses;
                            if self.presses {
                                core().recorder.begin();
                            }
                        }
                        "delete" => self.delete(cx, ids),
                        "toggle" => for id in ids {
                            let off = core().keys.all().get(&id).is_some_and(|b| b.off);
                            alter(cx, &id, "The hotkey is as before", |h| h.off = !off);
                        },
                        "duplicate" => {
                            let t = core().keys.all();
                            for id in &ids {
                                if let Some(b) = t.get(id) {
                                    add(cx, Hotkey { id: None, ..b.hotkey.clone() });
                                }
                            }
                        }
                        "run" => {
                            let t = core().keys.all();
                            ids.iter().filter_map(|id| t.get(id)).for_each(run);
                        }
                        "back" => ids.iter().for_each(|id| back(cx, id)),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }

    // ----- the cheat sheet ------------------------------------------------------------------------------------------

    fn cheat(&mut self, ui: &mut Ui, area: Area) {
        let Some(e) = self.ex.get(area) else { return };
        // One's own first, then those that work everywhere, then those of Umodo's apps.
        let mut groups: BTreeMap<(u8, String), Vec<Item>> = BTreeMap::new();
        for i in e.all(5000) {
            let first = if i.text("of") == "Yours" { 0 } else if core().keys.is_of_app(&i.id) { 2 } else { 1 };
            groups.entry((first, if i.at.is_empty() { i.text("of").to_string() } else { i.at.clone() })).or_default().push(i);
        }
        if groups.is_empty() {
            show::nothing(ui, "scroll-text", "No hotkeys", "Nothing fits the search.");
            return;
        }
        let t = th(ui);
        let mut pick = None;
        flow::scroll_y(ui, "cheat", |ui| {
            let all = ui.available_width();
            let n = ((all + 10.0) / 290.0).floor().max(1.0) as usize;
            let w = (all - 10.0 * (n as f32 - 1.0)) / n as f32;
            let row = t.row() + 1.0;
            // Into the column that is shortest so far, in their order.
            let mut high = vec![0.0f32; n];
            let mut cols: Vec<Vec<(&(u8, String), &Vec<Item>)>> = vec![vec![]; n];
            for (k, l) in &groups {
                let c = (0..n).min_by(|a, b| high[*a].total_cmp(&high[*b])).unwrap();
                high[c] += 40.0 + l.len() as f32 * row;
                cols[c].push((k, l));
            }
            let top = ui.cursor().min;
            let mut low = top.y;
            for (c, col) in cols.iter().enumerate() {
                let r = Rect::from_min_size(top + vec2(c as f32 * (w + 10.0), 0.0), vec2(w, f32::INFINITY));
                let o = ui.scope_builder(egui::UiBuilder::new().id_salt(c).max_rect(r).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
                    ui.set_width(w);
                    for (k, l) in col {
                        nest("", &k.1.replace('/', " › ")).id(("cheat", k)).show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            for i in l.iter() {
                                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), t.row()), Sense::click());
                                if resp.hovered() {
                                    ui.painter().rect_filled(r, t.round_small(), t.c.hover);
                                }
                                let caps = ui.scope_builder(egui::UiBuilder::new().max_rect(r.shrink2(vec2(3.0, 2.0))), |ui| key_caps(ui, i.text("keys"))).inner.rect;
                                let name = if i.text("name").is_empty() { i.text("does") } else { i.text("name") };
                                let room = Rect::from_min_max(pos2((caps.max.x + 8.0).max(r.min.x + 92.0), r.min.y), r.max);
                                put(ui.painter(), room, line(ui, name, t.font(), t.c.text_2, room.width()), t.c.text_2);
                                if !i.text("about").is_empty() {
                                    resp.clone().tip(i.text("about"));
                                }
                                if resp.clicked() {
                                    pick = Some(i.id.clone());
                                }
                            }
                        });
                        ui.add_space(6.0);
                    }
                });
                low = low.max(o.response.rect.max.y);
            }
            ui.advance_cursor_after_rect(Rect::from_min_max(top, pos2(top.x + all, low)));
        });
        if let Some(p) = pick {
            e.pick(&p);
        }
    }

    // ----- the keyboard ---------------------------------------------------------------------------------------------

    fn keyboard(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let c = core();
        let t = th(ui);
        let tab = c.keys.all();
        const LEADS: &[&str] = &["Ctrl", "Shift", "Alt", "Win", "CapsLock", "Esc", "Tab", "Space", "[Backquote]"];
        let code = |n: &str| umodo_formats::keys::Key::read(n).ok().and_then(|k| Code::of(&k, &|c| core().sys.layout(c)));
        // Holding the key itself does the same.
        let m = ui.input(|i| i.modifiers);
        let mut held: Vec<Code> = self.board.held.clone();
        if ui.ctx().memory(|m| m.focused().is_none()) {
            for (on, c) in [(m.ctrl, Code::CTRL), (m.shift, Code::SHIFT), (m.alt, Code::ALT)] {
                if on && !held.contains(&c) {
                    held.push(c);
                }
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
            for l in LEADS {
                let Some(k) = code(l) else { continue };
                let on = held.contains(&k);
                if ui.hbtn(on, "", &if *l == "[Backquote]" { "`".to_string() } else { l.to_string() }, "Hotkeys with this key held. Holding the key itself does the same").clicked() {
                    if self.board.held.contains(&k) { self.board.held.retain(|x| *x != k) } else { self.board.held.push(k) }
                }
            }
            flow::gap(ui, 8.0);
            let mut places: Vec<(String, String, String)> = vec![(String::new(), "Everywhere".into(), "globe".into()), ("umodo".into(), "Umodo's windows".into(), "app-window".into())];
            places.extend(c.apps.read().unwrap().iter().map(|m| (m.name.clone(), m.title.clone(), m.icon.clone())));
            places.extend(c.bridges.all.read().unwrap().iter().map(|b| (b.programs.first().cloned().unwrap_or(b.name.clone()), b.title.clone(), b.icon.clone())));
            let mut n = places.iter().position(|p| p.0 == self.board.of);
            Drop::new(places.iter().map(|p| Choice::new(p.2.as_str(), p.1.as_str()))).tip("The program to look at. Those that work everywhere are always counted").wide(160.0).show(ui, &mut n);
            if let Some(n) = n {
                self.board.of = places[n].0.clone();
            }
        });
        ui.add_space(4.0);
        let of = self.board.of.clone();
        let here = |b: &Bound| {
            let set = &tab.sets[b.set].name;
            let app = |w: &When| match w {
                When::Name(n) => n.trim_start_matches('!').split(':').next().is_some_and(|x| x == of),
                When::Is(h) => h.app.as_ref().is_some_and(|a| a.all().iter().any(|a| a.eq_ignore_ascii_case(&of))) || h.area.as_ref().is_some_and(|a| a.split('/').next() == Some(&of)),
            };
            let free = b.when.iter().all(|w| match w { When::Name(n) => n.starts_with('!') || n.starts_with("core:"), When::Is(h) => h.app.is_none() && h.area.is_none() });
            free && !c.keys.is_of_app(&b.id) || *set == of || !of.is_empty() && b.when.iter().any(app)
        };
        let mut by: BTreeMap<Code, Vec<&Bound>> = BTreeMap::new();
        for b in tab.all.iter().filter(|b| !b.off && b.key.is_some() && b.held.len() == held.len() && b.held.iter().all(|h| held.iter().any(|x| x == h || x.any_side() == h.any_side())) && here(b)) {
            by.entry(b.key.unwrap()).or_default().push(b);
        }
        let (rows, wide) = board();
        let avail = ui.available_size();
        let u = ((avail.x - 4.0) / wide).clamp(26.0, 64.0);
        let hi = (u * 0.98).max(30.0);
        let mut open = None;
        flow::scroll_y(ui, "board", |ui| {
            let (all, _) = ui.allocate_exact_size(vec2(avail.x, hi * rows.len() as f32 + 8.0), Sense::hover());
            let left = all.min.x + ((avail.x - wide * u) / 2.0).max(0.0);
            for (y, row) in rows.iter().enumerate() {
                let mut x = 0.0;
                for k in row {
                    if let Some(name) = k.0 {
                        let r = Rect::from_min_size(pos2(left + x * u, all.min.y + y as f32 * hi), vec2(k.1 * u, hi)).shrink(1.5);
                        let kc = code(name);
                        let l: Vec<&Bound> = kc.map(|c| by.iter().filter(|(k, _)| **k == c || k.any_side() == c.any_side() && c.is_modifier()).flat_map(|x| x.1.iter().copied()).collect()).unwrap_or_default();
                        let lead = kc.is_some_and(|c| held.iter().any(|h| *h == c || h.any_side() == c.any_side()));
                        let resp = ui.interact(r, ui.scope_id().with(("key", name)), Sense::click());
                        let p = ui.painter();
                        let base = theme::mix(t.c.raised, t.c.accent, match l.len() { 0 => 0.0, 1 => 0.22, 2 => 0.34, 3 => 0.44, _ => 0.55 });
                        let fill = if lead { t.c.accent } else if resp.hovered() { theme::mix(base, t.c.text_strong, 0.08) } else { base };
                        p.rect(r, t.round_small(), fill, egui::Stroke::new(1.0, t.c.border), egui::StrokeKind::Inside);
                        let shown = say_keys(name);
                        let ink = if lead { t.c.on_accent } else { t.c.muted };
                        p.text(r.min + vec2(4.0, 2.0), Align2::LEFT_TOP, short(&shown), egui::FontId::new((u * 0.2).clamp(8.0, 11.0), t.small().family), ink);
                        if let Some(b) = l.first() {
                            let s = b.hotkey.title.clone().unwrap_or_else(|| b.does().map_or(String::new(), |d| c.say_does(d)));
                            let mut j = egui::text::LayoutJob::simple(s, egui::FontId::new((u * 0.19).clamp(8.0, 11.0), t.small().family), t.c.text, r.width() - 6.0);
                            j.wrap.max_rows = 2;
                            j.wrap.break_anywhere = false;
                            let g = ui.ctx().fonts_mut(|f| f.layout_job(j));
                            ui.painter().galley(pos2(r.min.x + 4.0, r.max.y - g.size().y - 3.0), g, t.c.text);
                        }
                        let resp = if l.is_empty() { resp.tip(format!("{shown} is free. A click makes a hotkey with it")) } else {
                            resp.tip(l.iter().take(8).map(|b| format!("{}: {}", title(b), b.does().map_or(String::new(), |d| c.say_does(d)))).collect::<Vec<_>>().join("\n"))
                        };
                        if resp.clicked() {
                            open = Some((name, l.first().map(|b| b.id.clone())));
                        }
                    }
                    x += k.1;
                }
            }
            // All of them once more, to read.
            let mut l: Vec<&&Bound> = by.values().flatten().collect();
            l.sort_by_key(|b| b.hotkey.hotkey.clone());
            if l.is_empty() {
                return;
            }
            let with = if held.is_empty() { "Without another key held".to_string() } else { format!("With {}", held.iter().map(|h| say_keys(&h.any_side().name())).collect::<Vec<_>>().join(" and ")) };
            nest("", &with).id("board-list").info(&l.len().to_string()).show(ui, |ui| {
                Flow::new(230.0, t.row()).show(ui, l.len(), |ui, n| {
                    let b = l[n];
                    let r = ui.available_rect_before_wrap();
                    let resp = ui.interact(r, ui.scope_id().with(("line", &b.id)), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(r, t.round_small(), t.c.hover);
                    }
                    let caps = ui.scope_builder(egui::UiBuilder::new().max_rect(r.shrink2(vec2(3.0, 2.0))), |ui| key_caps(ui, &say_keys(b.hotkey.hotkey.as_deref().unwrap_or("")))).inner.rect;
                    let s = b.hotkey.title.clone().unwrap_or_else(|| b.does().map_or(String::new(), |d| c.say_does(d)));
                    let room = Rect::from_min_max(pos2((caps.max.x + 8.0).max(r.min.x + 92.0), r.min.y), r.max);
                    put(ui.painter(), room, line(ui, &s, t.font(), t.c.text_2, room.width()), t.c.text_2);
                    if resp.clicked() {
                        open = Some(("", Some(b.id.clone())));
                    }
                });
            });
        });
        match open {
            Some((_, Some(id))) => {
                if let Some(e) = self.ex.get(area) {
                    e.pick(&id);
                }
                cx.say(Say::Section { area, name: "editor".into(), show: Some(true) });
            }
            Some((k, None)) => {
                let keys = written(&held, k);
                self.new_one(cx, area, Some(keys));
            }
            None => {}
        }
    }
}

/// "Ctrl+Shift+" and a key.
fn written(held: &[Code], key: &str) -> String {
    held.iter().map(|h| h.any_side().name() + "+").collect::<String>() + key
}

fn short(k: &str) -> &str {
    match k {
        "Backspace" => "Back", "PrintScreen" => "Print", "ScrollLock" => "Scroll", "PageUp" => "PgUp", "PageDown" => "PgDn", "Insert" => "Ins", "Delete" => "Del", "CapsLock" => "Caps",
        "Click" => "Left", "MMouse" => "Mid", "Right-click" => "Right", "WheelUp" => "Wh \u{2191}", "WheelDown" => "Wh \u{2193}",
        "Up" => "\u{2191}", "Down" => "\u{2193}", "Left" => "\u{2190}", "Right" => "\u{2192}",
        "LCtrl" | "RCtrl" => "Ctrl", "LShift" | "RShift" => "Shift", "LAlt" => "Alt", "RAlt" => "AltGr", "LWin" | "RWin" => "Win",
        k => k,
    }
}

type Row = Vec<(Option<&'static str>, f32)>;

/// The keyboard and the mouse, row by row, each key with its width. How wide all of it is.
fn board() -> (Vec<Row>, f32) {
    let r = |l: &[(&'static str, f32)]| -> Row { l.iter().map(|(k, w)| ((!k.is_empty()).then_some(*k), *w)).collect() };
    let rows = vec![
        r(&[("Esc", 1.0), ("", 0.6), ("F1", 1.0), ("F2", 1.0), ("F3", 1.0), ("F4", 1.0), ("", 0.4), ("F5", 1.0), ("F6", 1.0), ("F7", 1.0), ("F8", 1.0), ("", 0.4), ("F9", 1.0), ("F10", 1.0), ("F11", 1.0), ("F12", 1.0), ("", 0.6), ("PrintScreen", 1.0), ("ScrollLock", 1.0), ("Pause", 1.0)]),
        r(&[("[Backquote]", 1.0), ("1", 1.0), ("2", 1.0), ("3", 1.0), ("4", 1.0), ("5", 1.0), ("6", 1.0), ("7", 1.0), ("8", 1.0), ("9", 1.0), ("0", 1.0), ("-", 1.0), ("=", 1.0), ("Backspace", 1.4), ("", 0.6), ("Insert", 1.0), ("Home", 1.0), ("PageUp", 1.0)]),
        r(&[("Tab", 1.4), ("Q", 1.0), ("W", 1.0), ("E", 1.0), ("R", 1.0), ("T", 1.0), ("Y", 1.0), ("U", 1.0), ("I", 1.0), ("O", 1.0), ("P", 1.0), ("[", 1.0), ("]", 1.0), ("\\", 1.0), ("", 0.6), ("Delete", 1.0), ("End", 1.0), ("PageDown", 1.0)]),
        r(&[("CapsLock", 1.7), ("A", 1.0), ("S", 1.0), ("D", 1.0), ("F", 1.0), ("G", 1.0), ("H", 1.0), ("J", 1.0), ("K", 1.0), ("L", 1.0), (";", 1.0), ("'", 1.0), ("Enter", 1.7), ("", 0.6), ("LMouse", 1.0), ("MMouse", 1.0), ("RMouse", 1.0)]),
        r(&[("LShift", 2.2), ("Z", 1.0), ("X", 1.0), ("C", 1.0), ("V", 1.0), ("B", 1.0), ("N", 1.0), ("M", 1.0), (",", 1.0), (".", 1.0), ("/", 1.0), ("RShift", 2.2), ("", 0.6), ("WheelUp", 1.0), ("Up", 1.0), ("WheelDown", 1.0)]),
        r(&[("LCtrl", 1.4), ("LWin", 1.1), ("LAlt", 1.1), ("Space", 6.4), ("RAlt", 1.1), ("RWin", 1.1), ("Menu", 0.8), ("RCtrl", 1.4), ("", 0.6), ("Left", 1.0), ("Down", 1.0), ("Right", 1.0)]),
    ];
    let w = rows.iter().map(|r| r.iter().map(|k| k.1).sum::<f32>()).fold(0.0, f32::max);
    (rows, w)
}

/// What a place in the tree of contexts stands for.
pub(crate) fn context_of(tree: &Tree, at: &str) -> Vec<When> {
    if *tree != Tree::Contexts || at.is_empty() {
        return vec![];
    }
    let c = core();
    let (a, b) = at.split_once('/').unwrap_or((at, ""));
    if a == "Programs" && !b.is_empty() {
        let app = c.sys.windows().into_iter().map(|w| w.app).chain(c.bridges.all.read().unwrap().iter().flat_map(|b| b.programs.clone())).find(|x| theme::pretty(x.trim_end_matches(".exe")) == b).unwrap_or(format!("{}.exe", b.to_lowercase()));
        return vec![When::Is(Box::new(Holds { app: serde_json::from_value(json!(app)).ok(), ..Default::default() }))];
    }
    if let Some(x) = c.contexts().into_iter().find(|x| kit::places(&[When::Name(x.0.clone())]).first().is_some_and(|p| p == at)) {
        return vec![When::Name(x.0)];
    }
    vec![]
}

fn run(b: &Bound) {
    if let Some(d) = b.does() {
        core().run(d, Default::default());
    }
}

fn back(cx: &mut Cx, id: &str) {
    let c = core();
    c.step("The change is there again", &[c.keys.mine()]);
    match c.keys.back(id) {
        Ok(()) => c.reload_keys(),
        Err(e) => cx.toast("circle-alert", e),
    }
}

impl App for Hotkeys {
    fn manifest(&self) -> Manifest {
        let mut sections = umodo_explore::sections();
        sections.insert(0, Section::new("editor", "Hotkey Editor", "keyboard", "The keys, where they work, and what they run").fills());
        let mut cmds = umodo_explore::commands(&["explore"]);
        cmds.push(Command::new("run", "Run it now", "play", &["Ctrl+Enter"]).area("explore").group("Items"));
        cmds.push(Command::new("undo", "Take the last change back", "undo-2", &["Ctrl+Z"]).group("Edit"));
        cmds.push(Command::new("redo", "Make it again", "redo-2", &["Ctrl+Y", "Ctrl+Shift+Z"]).group("Edit"));
        let mut contexts = umodo_explore::contexts();
        contexts.push(Context::new("hotkeys:recording", "Keys are being set", "A field waits for the keys of a hotkey, so no hotkey runs"));
        contexts.push(Context::new("hotkeys:off", "Hotkeys are off", "All hotkeys have been turned off"));
        Manifest {
            kind: AppKind::Core,
            areas: vec![umodo_explore::area("explore", "Hotkeys", "keyboard", "All hotkeys and hotstrings", &[Tree::Contexts, Tree::Folders, Tree::Tags], &["editor"]).up()],
            sections,
            commands: cmds,
            contexts,
            tips: vec!["Enter, then the keys: that changes a hotkey.".into(), "The keyboard shows which keys are still free.".into()],
            ..Manifest::new("hotkeys", "Hotkeys", "keyboard", 265.0, "All hotkeys, what they run and where")
        }
    }

    fn start(&mut self, _: &mut Cx) {
        self.ex.shelve(Some(&core().home.assets("seeks").join("hotkeys")), vec![
            Saved::new("Cheat sheet", "scroll-text", ViewKind::Table, "state:on;changed;clash", "").about("All hotkeys at a glance, by their folders").extra("cheat"),
            Saved::new("Table", "table-2", ViewKind::Table, "", "").about("All of them, with what they run"),
            Saved::new("Contexts", "crosshair", ViewKind::Table, "", "does;type;of;state").about("By where they work").group("contexts"),
            Saved::new("Keyboard", "keyboard", ViewKind::Table, "", "").about("Which keys are taken, and which are free").extra("keyboard"),
            Saved::new("Clashes", "triangle-alert", ViewKind::Table, "state:clash", "does;contexts;of").about("Those that share their keys and can hold at the same time").group("keys"),
            Saved::new("Never used", "archive", ViewKind::Table, "used:\"\" state:on", "does;contexts;of").about("For cleaning up"),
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
        if core().recorder.is_on() {
            cx.context("hotkeys:recording");
        }
        if !core().settings.is_on("umodo", "hotkeys-on") {
            cx.context("hotkeys:off");
        }
    }

    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        if self.presses {
            if let Some(k) = core().recorder.take() {
                self.presses = false;
                if let Some(e) = self.ex.get(v.area) {
                    e.ask.find = format!("keys:=\"{}\"", say_keys(&k));
                }
            } else if !core().recorder.is_on() {
                self.presses = false;
            }
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
        }
        let on = self.presses;
        if let Some(e) = self.ex.get(v.area) {
            e.end[0].4 = on;
        }
        if !self.ex.view(ui, cx, v) {
            if v.section() == "editor" {
                self.editor(ui, cx, v.area);
            } else if v.is_main() {
                match self.ex.get(v.area).and_then(|e| e.custom.clone()).as_deref() {
                    Some("keyboard") => self.keyboard(ui, cx, v.area),
                    _ => self.cheat(ui, v.area),
                }
            }
        }
        self.did(cx);
    }

    fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        match r.command.as_str() {
            "undo" | "redo" => match core().go_back(r.command == "redo") {
                Some(s) => cx.toast(if r.command == "redo" { "redo-2" } else { "undo-2" }, s),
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

/// Which hotkeys run something, for the editors of other apps.
pub fn keys_for(ui: &mut Ui, cx: &mut Cx, area: Area, name: &str) {
    let l: Vec<_> = core().uses_of(name).into_iter().filter(|u| u.app == "hotkeys").collect();
    used_by(ui, cx, area, &l);
}

/// Sets the hotkey that runs `does`: the first one there is, or a new one.
pub fn set_key(ui: &mut Ui, cx: &mut Cx, name: &str, does: Does) {
    let c = core();
    let t = c.keys.all();
    let b = c.uses_of(name).into_iter().find(|u| u.app == "hotkeys").and_then(|u| t.get(&u.id).cloned());
    let mut k = b.as_ref().and_then(|b| b.hotkey.hotkey.clone()).unwrap_or_default();
    let w = ui.available_width();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if hotk(ui, ("set", name), &mut k, "Its keys", w - 34.0) {
            match &b {
                Some(b) => alter(cx, &b.id.clone(), "The hotkey is as before", |h| h.hotkey = Some(k.clone())),
                None => {
                    add(cx, Hotkey { hotkey: Some(k.clone()), does: Some(does), ..Default::default() });
                }
            }
        }
        if let Some(b) = &b && ui.ico("external-link", "Its contexts, in Hotkeys").clicked() {
            cx.open_in("hotkeys", "explore", How::Best, None, json!({"active": b.id}));
        }
    });
}
