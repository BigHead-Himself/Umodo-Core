//! What the menus of windows, tabs, panels and corners have in them.

use crate::commands::Level;
use crate::layout::Geo;
use crate::model::*;
use crate::shell::{Shell, Versions};
use egui::{Id as Eid, Ui};
use metalcore::widgets::pop::{menu_check, menu_item, menu_line, menu_title, submenu};
use metalcore::widgets::toggle;
use metalcore::{Btn, Field, Metal, Num, th};
use serde_json::{Value, json};
use tmec::Id;
use umodo_host::{Area, Args, Edge, Manifest, Shown, Win};

/// The workspaces that are saved of a window, an app or an area, and a way to save this one.
pub fn saved(s: &Shell, ui: &mut Ui, win: Win, level: Level) {
    ui.set_width(240.0);
    let what = s.what(win, level);
    let key = Eid::unique(("name of a workspace", &what));
    let mut name: String = ui.data(|d| d.get_temp(key)).unwrap_or_default();
    ui.strong_text(match level { Level::Window => "Saved workspaces", Level::App(_) => "Saved for this app", Level::Inner(_) => "Saved for this area" });
    let mut save = false;
    ui.horizontal(|ui| {
        let f = Field::new(&mut name).faint("Name for this one").wide(170.0).id(Eid::unique(("save", &what))).show(ui);
        save = f.done;
        save |= ui.add_enabled(!name.trim().is_empty(), Btn::new("Save").icon("save")).clicked();
    });
    if save && !name.trim().is_empty() {
        let n = name.trim().to_string();
        s.later(move |s| s.save(win, level, &n, false));
        name.clear();
        metalcore::widgets::pop::close(ui);
    }
    ui.data_mut(|d| d.insert_temp(key, name));
    let all = s.desk.saved(&what);
    if all.is_empty() {
        ui.faint("None yet.");
        return;
    }
    menu_line(ui);
    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
        for (n, name) in all.iter().enumerate() {
            let hot = match level { Level::App(_) if n < 4 => format!("Esc+F{}", n + 1), Level::Inner(_) if n < 4 => format!("`+F{}", n + 1), _ => String::new() };
            if menu_item(ui, "bookmark", name, &hot).clicked() {
                let (what, name) = (what.clone(), name.clone());
                let (group, slot) = match level { Level::App(g) => (Some(g), None), Level::Inner(x) => (None, Some(x)), _ => (None, None) };
                s.later(move |s| {
                    let Some(k) = s.work(win) else { return };
                    let slot = slot.or(group.and_then(|g| k.apps[&g].now().last)).or(k.focus).unwrap_or_default();
                    let Some(group) = group.or(k.group_of(slot)).or(k.apps.keys().next().copied()) else { return };
                    s.load(Some((win, group, slot)), &what, &name, umodo_host::How::Here);
                });
                metalcore::widgets::pop::close(ui);
            }
        }
    });
}

/// The versions of an app, or of Umodo itself (""), the newest first.
pub fn versions(s: &Shell, ui: &mut Ui, app: &str, v: &Versions) {
    for x in v.all.iter().rev() {
        let now = *x == v.now;
        if menu_item(ui, if now { "check" } else { "history" }, x, if now { "runs" } else { "" }).clicked() && !now {
            s.desk.switch(app, x);
        }
    }
    menu_line(ui);
    let on = s.desk.setting("newest") == Value::Bool(true);
    if menu_item(ui, if on { "square-check" } else { "square" }, "Always open the newest versions", "").clicked() {
        s.later(move |s| s.run("umodo", "setting", Args(json!({"app": "umodo", "name": "newest", "value": !on})), None));
    }
}

/// The tab of a workspace.
pub fn work(s: &Shell, ui: &mut Ui, win: Win, n: usize, title: &str) {
    let key = Eid::unique(("title of a workspace", win, n));
    let mut name: String = ui.data(|d| d.get_temp(key)).unwrap_or(title.to_string());
    let f = Field::new(&mut name).wide(190.0).id(key).tip("The name of this workspace").show(ui);
    if f.response.changed() {
        let new = name.clone();
        s.later(move |s| {
            if let Some(k) = s.window_mut(win).and_then(|w| w.works.get_mut(n)) {
                k.title = new;
            }
            s.changed();
        });
    }
    ui.data_mut(|d| d.insert_temp(key, name));
    let pinned = s.window(win).and_then(|w| w.works.get(n)).is_some_and(|k| k.pinned);
    if menu_check(ui, pinned, "Pinned", "").clicked() {
        s.later(move |s| {
            if let Some(w) = s.window_mut(win) {
                w.works[n].pinned = !pinned;
                // Pinned ones come first.
                let on = w.works.remove(n);
                let to = w.works.iter().filter(|k| k.pinned).count().min(w.works.len());
                w.works.insert(to, on);
                w.active = to;
            }
            s.changed();
        });
    }
    if menu_item(ui, "copy", "Duplicate", "").clicked() {
        s.later(move |s| {
            let known = |n: &str| s.apps.manifest(n);
            let Some(a) = s.window(win).and_then(|w| w.works.get(n)).map(|k| write(k, &known)) else { return };
            let mut k = s.make(|m| m.read(&a));
            Shell::own_words(&s.words(), k.tabs_mut());
            if let Some(w) = s.window_mut(win) {
                w.works.insert(n + 1, k);
                w.active = n + 1;
            }
            s.changed();
        });
    }
    menu_line(ui);
    if menu_item(ui, "x", "Close", "").clicked() {
        s.later(move |s| s.close_work(win, Some(n)));
    }
    if menu_item(ui, "x", "Close the others", "").clicked() {
        s.later(move |s| {
            if let Some(w) = s.window_mut(win) {
                let k = w.works.remove(n);
                w.works.retain(|k| k.pinned);
                w.works.push(k);
                w.active = w.works.len() - 1;
            }
            s.changed();
        });
    }
}

/// All apps, to take the place of the one in an area.
pub fn apps(s: &Shell, ui: &mut Ui, win: Win, group: Id) {
    let now = s.window(win).and_then(|w| w.now().apps.get(&group)).map(|a| a.now().app.clone()).unwrap_or_default();
    let item = |ui: &mut Ui, m: &Manifest| {
        let r = menu_item(ui, &m.icon, &m.title, "");
        if m.name == now {
            metalcore::widgets::pop::outline(ui, r.rect, th(ui).c.app);
        }
        if r.clicked() {
            let name = m.name.clone();
            s.later(move |s| s.switch_app(win, group, &name));
        }
    };
    for (title, kind) in [("Umodo", umodo_host::AppKind::Core), ("Apps", umodo_host::AppKind::Main), ("Yours", umodo_host::AppKind::User)] {
        let mut all: Vec<&Manifest> = s.apps.known.values().map(|k| &k.manifest).filter(|m| m.kind == kind).collect();
        if all.is_empty() {
            continue;
        }
        all.sort_by_key(|m| m.title.to_lowercase());
        menu_title(ui, title);
        all.into_iter().for_each(|m| item(ui, m));
    }
}

/// The areas of an app, to take the place of one.
pub fn areas(s: &Shell, ui: &mut Ui, win: Win, slot: Id) {
    let Some(k) = s.window(win).map(|w| w.now()) else { return };
    let Some(now) = k.inner.get(&slot).map(|i| i.now()) else { return };
    let host = k.group_of(slot).map(|g| k.apps[&g].now().app.clone()).unwrap_or(now.app.clone());
    let list = |ui: &mut Ui, m: &Manifest| {
        for a in m.areas.iter().filter(|a| !a.hidden) {
            let r = menu_item(ui, &a.icon, &a.title, "");
            if a.name == now.kind && m.name == now.app {
                metalcore::widgets::pop::outline(ui, r.rect, th(ui).c.inner);
            }
            if r.clicked() {
                let (app, kind) = (m.name.clone(), a.name.clone());
                s.later(move |s| s.switch_inner(win, slot, &app, &kind));
            }
        }
    };
    if let Some(m) = s.apps.known.get(&host).map(|k| &k.manifest) {
        menu_title(ui, &m.title);
        list(ui, m);
        match m.accepts {
            umodo_host::Accepts::Any => {
                menu_line(ui);
                for k in s.apps.known.values().filter(|k| k.manifest.name != host && k.manifest.areas.iter().any(|a| !a.hidden)) {
                    submenu(ui, &k.manifest.icon, &k.manifest.title, |ui| list(ui, &k.manifest));
                }
            }
            umodo_host::Accepts::Own if host != "idex" => {
                if let Some(k) = s.apps.known.get("idex") {
                    menu_title(ui, &k.manifest.title);
                    list(ui, &k.manifest);
                }
            }
            _ => (),
        }
    }
    // A narrow area has no spiral in its corner.
    let area = now.area;
    if s.live.get(&win).and_then(|l| l.geo.slot(slot)).is_some_and(|g| g.links && !g.spiral) && !s.partners(area).is_empty() {
        menu_line(ui);
        submenu(ui, "spline", "Links", |ui| links(s, ui, area));
    }
}

/// What an area is linked with, and what else it could be.
pub fn links(s: &Shell, ui: &mut Ui, area: Area) {
    let all = s.partners(area);
    menu_title(ui, if all.is_empty() { "There is nothing here that it could be linked with" } else { "Linked with" });
    for p in &all {
        if menu_check(ui, p.linked.is_some(), &p.title, "").clicked() {
            let (other, on) = (p.area, p.linked.is_some());
            s.later(move |s| if on { s.part(area, other) } else { s.connect(area, Some(other)) });
        }
    }
    if all.iter().any(|p| p.linked.is_some()) {
        menu_line(ui);
        if menu_item(ui, "unlink", "Take its links away", "Ctrl+click").clicked() {
            s.later(move |s| s.disconnect(area));
        }
    }
}

/// Jumping to a page or a canvas.
pub fn jump(s: &Shell, ui: &mut Ui, geo: &Geo, group: Id, slot: Option<Id>) {
    let win = geo.win;
    let go = |command: &'static str, new: bool| {
        s.later(move |s| s.jump(win, group, slot, command, new));
    };
    let on = slot.and_then(|x| geo.slot(x)).filter(|i| i.app == "idex").map(|i| i.kind.clone());
    if on.as_deref() != Some("page") && menu_item(ui, "file-text", "Jump to the page", "`+drag down").clicked() {
        go("page", false);
    }
    if on.as_deref() != Some("canvas") && menu_item(ui, "waypoints", "Jump to the canvas", "`+right drag").clicked() {
        go("canvas", false);
    }
    if menu_item(ui, "file-plus", "Jump to a new page", "").clicked() {
        go("page", true);
    }
    if menu_item(ui, "waypoints", "Jump to a new canvas", "").clicked() {
        go("canvas", true);
    }
    menu_line(ui);
    if menu_item(ui, "pin", "Pin the box of this area", "").clicked() {
        go("pin", false);
    }
    if let Some(k) = on {
        menu_line(ui);
        let other = if k == "page" { "canvas" } else { "page" };
        if menu_item(ui, "arrow-left-right", &format!("Slide to the {other}"), "Alt+wheel").clicked() {
            go("slide", false);
        }
    }
}

/// How the tabs of an area are.
pub fn bar(s: &Shell, ui: &mut Ui, geo: &Geo, group: Id, slot: Option<Id>) {
    let win = geo.win;
    let Some(k) = s.window(win).map(|w| w.now()) else { return };
    let (mut b, looks): (Bar, Vec<TabLook>) = match slot {
        Some(x) => { let i = &k.inner[&x]; (i.bar.clone(), i.tabs.iter().map(|t| t.look.clone()).collect()) }
        None => { let a = &k.apps[&group]; (a.bar.clone(), a.tabs.iter().map(|t| t.look.clone()).collect()) }
    };
    let was = b.clone();
    ui.set_width(250.0);
    if !b.edge.upright() {
        ui.horizontal(|ui| {
            ui.faint("Rows, at most");
            ui.add(Num::new(&mut b.rows).range(1.0, 6.0).wide(70.0));
        });
    }
    ui.horizontal(|ui| {
        ui.faint("Tabs are");
        let mut even = usize::from(b.even);
        toggle::segments(ui, &mut even, &[(0, "", "As long as their titles", ""), (1, "", "Even", "")]);
        b.even = even == 1;
    });
    ui.faint("A new tab has");
    let same = if slot.is_some() { "area" } else { "app" };
    toggle::radios(ui, &mut b.new, &[(NewTab::Launcher, if slot.is_some() { "The list of areas" } else { "The launcher" }), (NewTab::Same, &format!("The same {same}")), (NewTab::Last, &format!("The same {same}, with what it shows"))]);
    if b != was {
        s.later(move |s| {
            let Some(k) = s.work(win) else { return };
            match slot {
                Some(x) => k.inner.get_mut(&x).unwrap().bar = b,
                None => k.apps.get_mut(&group).unwrap().bar = b,
            }
            s.changed();
        });
    }
    menu_line(ui);
    let all = |f: fn(&TabLook) -> bool| looks.iter().all(f);
    for (what, on, set) in [
        ("icons", !all(|l| l.no_icon), (|l: &mut TabLook, on| l.no_icon = on) as fn(&mut TabLook, bool)),
        ("titles", !all(|l| l.no_title), |l, on| l.no_title = on),
        ("badges", !all(|l| l.no_badge), |l, on| l.no_badge = on),
    ] {
        if menu_check(ui, on, &format!("Show {what}"), "").clicked() {
            s.later(move |s| s.looks(win, group, slot, None, |l| set(l, on)));
        }
    }
    ui.faint("Badges of all tabs");
    badge(s, ui, win, group, slot, None, looks.first().and_then(|l| l.badge));
}

/// The hue of badges.
fn badge(s: &Shell, ui: &mut Ui, win: Win, group: Id, slot: Option<Id>, n: Option<usize>, now: Option<f32>) {
    let mut h = now.unwrap_or(0.0);
    let colors: Vec<egui::Color32> = (0..=12).map(|n| metalcore::theme::hsv(n as f32 * 30.0, 62.0, 90.0)).collect();
    ui.horizontal(|ui| {
        ui.spacing_mut().slider_width = 150.0;
        let r = ui.add(metalcore::Slide::new(&mut h, 0.0, 360.0).colors(colors).long(170.0).name("Hue"));
        let reset = ui.add(Btn::new("").icon("rotate-ccw").flat().small().tip("The color of the app"));
        if r.changed() || reset.clicked() {
            let new = (!reset.clicked()).then_some(h);
            s.later(move |s| s.looks(win, group, slot, n, |l| l.badge = new));
        }
    });
}

/// A tab of an app or of an area.
pub fn tab(s: &Shell, ui: &mut Ui, win: Win, group: Id, slot: Option<Id>, n: usize) {
    let Some(k) = s.window(win).map(|w| w.now()) else { return };
    let look = match slot { Some(x) => k.inner.get(&x).and_then(|i| i.tabs.get(n)).map(|t| t.look.clone()), None => k.apps.get(&group).and_then(|i| i.tabs.get(n)).map(|t| t.look.clone()) }.unwrap_or_default();
    submenu(ui, "palette", "Color of its badge", |ui| badge(s, ui, win, group, slot, Some(n), look.badge));
    for (what, on, set) in [("icon", !look.no_icon, (|l: &mut TabLook, on| l.no_icon = on) as fn(&mut TabLook, bool)), ("title", !look.no_title, |l, on| l.no_title = on), ("badge", !look.no_badge, |l, on| l.no_badge = on)] {
        if menu_check(ui, on, &format!("Show {what}"), "").clicked() {
            s.later(move |s| s.looks(win, group, slot, Some(n), |l| set(l, on)));
        }
    }
    menu_line(ui);
    if menu_check(ui, look.pinned, "Pinned", "").clicked() {
        s.later(move |s| s.pin(win, group, slot, n));
    }
    if menu_item(ui, "copy", "Duplicate", "").clicked() {
        s.later(move |s| s.duplicate(win, group, slot, n));
    }
    if menu_item(ui, "external-link", if slot.is_some() { "Send flying" } else { "Into a window of its own" }, "").clicked() {
        s.later(move |s| match slot {
            Some(x) => {
                if let Some(i) = s.work(win).and_then(|k| k.inner.get_mut(&x)) {
                    i.active = n;
                }
                s.fly(win, x);
            }
            None => s.move_out(win, group, n),
        });
    }
    if let Some(a) = slot.and_then(|x| Some(k.inner.get(&x)?.tabs.get(n)?.area)).filter(|a| !s.partners(*a).is_empty()) {
        submenu(ui, "spline", "Links", |ui| links(s, ui, a));
    }
    menu_line(ui);
    if menu_item(ui, "x", "Close", if slot.is_some() { "Right-click+W" } else { "Ctrl+W" }).clicked() {
        s.later(move |s| match slot { Some(x) => s.close_inner(win, x, n), None => s.close_app(win, group, n) });
    }
}

// ----- panels ------------------------------------------------------------------------------------------------

fn sides(e: Edge) -> (&'static str, &'static str) {
    if e.upright() { ("left", "right") } else { ("up", "down") }
}

/// Sections that are hidden, whichever panel had them last. A click brings one into this division.
#[allow(clippy::too_many_arguments)]
pub fn hidden(s: &Shell, ui: &mut Ui, geo: &Geo, all: &Panels, m: &Manifest, group: Id, slot: Option<Id>, edge: Edge, n: usize) {
    let win = geo.win;
    // Those that there can be many of come back as often as somebody wants.
    let many: Vec<&umodo_host::Section> = m.sections.iter().filter(|a| a.many && all.find(&a.name).is_some()).collect();
    for a in &many {
        if menu_item(ui, &a.icon, &a.title, "").clicked() {
            let name = a.name.clone();
            s.later(move |s| {
                if let Some(p) = s.panels(win, group, slot) {
                    p.add(&name, edge, n);
                }
                s.changed();
            });
        }
    }
    for x in all.hidden() {
        let Some(a) = s.section_of(geo, slot, group, &x.name).filter(|a| !a.many) else { continue };
        if menu_item(ui, &a.icon, &a.title, "").clicked() {
            let name = x.name.clone();
            s.later(move |s| {
                if let Some(p) = s.panels(win, group, slot) {
                    p.bring(&name, edge, n);
                }
                s.changed();
            });
        }
    }
}

/// Everything about a division of a panel.
pub fn division(s: &Shell, ui: &mut Ui, geo: &Geo, group: Id, slot: Option<Id>, edge: Edge, n: usize) {
    let win = geo.win;
    let Some(k) = s.window(win).map(|w| w.now()) else { return };
    let panels = match slot { Some(x) => &k.inner[&x].now().panels, None => &k.apps[&group].now().panels };
    let side = panels.side(edge);
    let Some(d) = side.divisions.get(n).cloned() else { return };
    let (before, after) = sides(edge);
    // The first division is the one at the edge of the area.
    let (to_before, to_after): (i32, i32) = if edge.first() { (-1, 1) } else { (1, -1) };
    let has = |by: i32| { let i = n as i32 + by; i >= 0 && (i as usize) < side.divisions.len() };
    let change = move |f: Box<dyn FnOnce(&mut Side)>| {
        s.later(move |s| {
            if let Some(p) = s.panels(win, group, slot) {
                f(p.side_mut(edge));
            }
            s.changed();
        });
    };
    let mut tabs = d.shown == Shown::Tabs;
    if toggle::radios(ui, &mut tabs, &[(true, "Sections as tabs"), (false, "Sections as buttons")]) {
        change(Box::new(move |side| side.divisions[n].shown = if tabs { Shown::Tabs } else { Shown::Buttons }));
    }
    menu_line(ui);
    for (by, word) in [(to_before, before), (to_after, after)] {
        if menu_item(ui, "between-vertical-end", &format!("New division to the {word}"), "").clicked() {
            change(Box::new(move |side| {
                let at = if by < 0 { n } else { n + 1 };
                // It starts with the last section that this one shows, or else it would be empty.
                let d = &mut side.divisions[n];
                let i = d.sections.iter().rposition(|x| x.state == State::Active).filter(|_| d.active().count() > 1);
                let mut first: Vec<Sec> = i.map(|i| vec![d.sections.remove(i)]).unwrap_or_default();
                if first.is_empty() {
                    first = d.sections.iter().position(|x| x.state != State::Active).map(|i| Sec { state: State::Active, ..d.sections.remove(i) }).into_iter().collect();
                }
                if first.is_empty() {
                    return;
                }
                let new = Div { size: d.size, sections: first, shown: d.shown, hover: d.hover, ..Default::default() };
                side.divisions.insert(at, new);
            }));
        }
    }
    // Bars that are always there, such as the one with an address, take nothing in and stay where they are.
    let has = |by: i32| has(by) && !side.divisions[(n as i32 + by) as usize].is_bar();
    for (by, word) in [(to_before, before), (to_after, after)] {
        if ui.only_if(has(by), |ui| menu_item(ui, "combine", &format!("Join with the {word} one"), "")).clicked() {
            change(Box::new(move |side| {
                let d = side.divisions.remove(n);
                let to = if by < 0 { n - 1 } else { n };
                side.divisions[to].sections.extend(d.sections);
                side.divisions[to].sections.sort_by_key(|x| x.state as u8);
            }));
        }
    }
    for (by, word) in [(to_before, before), (to_after, after)] {
        if ui.only_if(has(by), |ui| menu_item(ui, "arrow-left-right", &format!("Swap with the {word} one"), "")).clicked() {
            change(Box::new(move |side| side.divisions.swap(n, (n as i32 + by) as usize)));
        }
    }
    if menu_item(ui, "flip-horizontal", if edge.upright() { "Swap the left and right panels" } else { "Swap the top and bottom panels" }, "").clicked() {
        s.later(move |s| {
            if let Some(p) = s.panels(win, group, slot) {
                p.0.swap(edge as usize, edge.other() as usize);
            }
            s.changed();
        });
    }
    menu_line(ui);
    let other = if slot.is_some() { "app" } else { "area" };
    let active: Vec<String> = d.sections.iter().map(|x| x.name.clone()).collect();
    let app = s.about(geo, slot, group).map(|a| a.0).unwrap_or_default();
    let m = s.apps.known.get(&app).map(|k| k.manifest.clone()).unwrap_or_default();
    if panels.hidden().next().is_some() {
        submenu(ui, "plus", "Bring back a hidden section", |ui| hidden(s, ui, geo, panels, &m, group, slot, edge, n));
    }
    // What is lent stays with the area that it is lent to.
    let lent = crate::lent::is_in(&d);
    submenu(ui, "move-up-right", &format!("Give a section to the {other}"), |ui| {
        for name in &active {
            let Some(a) = m.section(name) else { continue };
            if menu_item(ui, &a.icon, &a.title, "").clicked() {
                let name = name.clone();
                s.later(move |s| s.give(win, group, slot, edge, Some((n, Some(name)))));
            }
        }
    });
    if !lent && menu_item(ui, "move-up-right", &format!("Give this division to the {other}"), "").clicked() {
        s.later(move |s| s.give(win, group, slot, edge, Some((n, None))));
    }
    if !side.divisions.iter().any(crate::lent::is_in) && menu_item(ui, "move-up-right", &format!("Give the whole panel to the {other}"), "").clicked() {
        s.later(move |s| s.give(win, group, slot, edge, None));
    }
    menu_line(ui);
    if menu_check(ui, !d.stays, "Closes with its panel", "").clicked() {
        change(Box::new(move |side| side.divisions[n].stays = !side.divisions[n].stays));
    }
    if menu_check(ui, d.fixed, "Its size is fixed", "").clicked() {
        change(Box::new(move |side| {
            let to = !side.divisions[n].fixed;
            // Those nearer to the edge are fixed with it.
            side.divisions.iter_mut().enumerate().filter(|(i, _)| *i == n || (to && *i < n)).for_each(|(_, d)| d.fixed = to);
        }));
    }
    let mut hover = d.hover;
    if toggle::radios(ui, &mut hover, &[(false, "Pushes the area aside"), (true, "Lies over the area")]) {
        // Everything nearer to the middle than one that lies over the area does so too.
        change(Box::new(move |side| side.divisions.iter_mut().enumerate().filter(|(i, _)| if hover { *i >= n } else { *i <= n }).for_each(|(_, d)| d.hover = hover)));
    }
    if lent {
        return;
    }
    menu_line(ui);
    if menu_item(ui, "maximize-2", "Maximize", "Ctrl+F11").clicked() {
        s.later(move |s| {
            if let Some(k) = s.work(win) {
                k.full = Some(Full::Division { group, slot, edge, n });
            }
        });
    }
    if menu_item(ui, "external-link", "Send flying", "").clicked() {
        s.later(move |s| s.fly_panel(win, group, slot, edge, n, None));
    }
}

/// Closing a division, and what becomes of its sections.
pub fn close(s: &Shell, ui: &mut Ui, geo: &Geo, group: Id, slot: Option<Id>, edge: Edge, n: usize) {
    let win = geo.win;
    let Some(k) = s.window(win).map(|w| w.now()) else { return };
    let panels = match slot { Some(x) => &k.inner[&x].now().panels, None => &k.apps[&group].now().panels };
    let side = panels.side(edge);
    let Some(d) = side.divisions.get(n) else { return };
    let count = d.sections.iter().filter(|s| s.state != State::Hidden).count();
    let (before, after) = sides(edge);
    let (a, b): (i32, i32) = if edge.first() { (-1, 1) } else { (1, -1) };
    let several = side.divisions.iter().filter(|d| !d.stays && !d.is_gone()).count() > 1;
    let text = match (several, count) {
        (false, _) => "Close the panel".to_string(),
        (_, 1) => "Close it and hide its section".to_string(),
        _ => format!("Close it and hide its {count} sections"),
    };
    if menu_item(ui, "x", &text, "").clicked() {
        s.later(move |s| {
            if let Some(p) = s.panels(win, group, slot) {
                p.side_mut(edge).close(n);
            }
            s.changed();
        });
    }
    for (by, word) in [(a, before), (b, after)] {
        let there = n as i32 + by >= 0 && side.divisions.get((n as i32 + by) as usize).is_some_and(|d| !d.is_bar());
        if there && menu_item(ui, "combine", &format!("Close it, its sections go to the {word} one"), "").clicked() {
            s.later(move |s| {
                if let Some(p) = s.panels(win, group, slot) {
                    let side = p.side_mut(edge);
                    let d = side.divisions.remove(n);
                    let to = if by < 0 { n - 1 } else { n };
                    side.divisions[to].sections.extend(d.sections);
                    side.divisions[to].sections.sort_by_key(|x| x.state as u8);
                }
                s.changed();
            });
        }
    }
}

/// What can be done with a section.
#[allow(clippy::too_many_arguments)]
pub fn section(s: &Shell, ui: &mut Ui, geo: &Geo, group: Id, slot: Option<Id>, edge: Edge, n: usize, name: &str) {
    let win = geo.win;
    let name = name.to_string();
    let go = |ui: &mut Ui, icon: &str, text: &str, f: fn(&mut Side, usize, usize)| {
        if menu_item(ui, icon, text, "").clicked() {
            let name = name.clone();
            s.later(move |s| {
                if let Some(p) = s.panels(win, group, slot) {
                    let side = p.side_mut(edge);
                    if let Some(i) = side.divisions.get(n).and_then(|d| d.sections.iter().position(|x| x.name == name)) {
                        f(side, n, i);
                    }
                }
                s.changed();
            });
        }
    };
    let up = edge.upright();
    go(ui, "arrow-up-to-line", "Send to the start", |s, n, i| { let x = s.divisions[n].sections.remove(i); s.divisions[n].sections.insert(0, x); });
    go(ui, "arrow-down-to-line", "Send to the end", |s, n, i| { let x = s.divisions[n].sections.remove(i); let at = s.divisions[n].active().count(); s.divisions[n].sections.insert(at, x); });
    go(ui, if up { "arrow-up" } else { "arrow-left" }, if up { "Move up" } else { "Move left" }, |s, n, i| if i > 0 { s.divisions[n].sections.swap(i, i - 1) });
    go(ui, if up { "arrow-down" } else { "arrow-right" }, if up { "Move down" } else { "Move right" }, |s, n, i| if i + 1 < s.divisions[n].active().count() { s.divisions[n].sections.swap(i, i + 1) });
    menu_line(ui);
    go(ui, "eye-off", "Put away", |s, n, i| { let name = s.divisions[n].sections[i].name.clone(); s.divisions[n].set(&name, State::Inactive) });
    if crate::lent::from(&name).is_none() {
        if menu_item(ui, "maximize-2", "Maximize", "").clicked() {
            let name = name.clone();
            s.later(move |s| s.fly_panel(win, group, slot, edge, n, Some((name, true))));
        }
        if menu_item(ui, "external-link", "Send flying", "").clicked() {
            s.later(move |s| s.fly_panel(win, group, slot, edge, n, Some((name, false))));
        }
    }
    menu_line(ui);
    submenu(ui, "settings-2", "This part of the panel", |ui| division(s, ui, geo, group, slot, edge, n));
}

impl Shell {
    /// Changes how tabs look: one of them, or all of a bar.
    fn looks(&mut self, win: Win, group: Id, slot: Option<Id>, n: Option<usize>, f: impl Fn(&mut TabLook)) {
        let Some(k) = self.work(win) else { return };
        let mut all: Vec<&mut TabLook> = match slot {
            Some(x) => k.inner.get_mut(&x).map(|i| i.tabs.iter_mut().map(|t| &mut t.look).collect()).unwrap_or_default(),
            None => k.apps.get_mut(&group).map(|a| a.tabs.iter_mut().map(|t| &mut t.look).collect()).unwrap_or_default(),
        };
        all.iter_mut().enumerate().filter(|(i, _)| n.is_none_or(|n| n == *i)).for_each(|(_, l)| f(l));
        self.changed();
    }

    /// Pinned tabs come first, in the order in which they were pinned.
    fn pin(&mut self, win: Win, group: Id, slot: Option<Id>, n: usize) {
        fn go<T>(all: &mut Vec<T>, active: &mut usize, n: usize, look: fn(&mut T) -> &mut TabLook) {
            if n >= all.len() {
                return;
            }
            let on = !look(&mut all[n]).pinned;
            look(&mut all[n]).pinned = on;
            let was = *active == n;
            let x = all.remove(n);
            let to = all.iter_mut().filter_map(|x| look(x).pinned.then_some(())).count();
            all.insert(to, x);
            *active = if was { to } else { (*active + usize::from(to <= *active && n > *active)).saturating_sub(usize::from(n < *active && to >= *active)) };
        }
        let Some(k) = self.work(win) else { return };
        match slot {
            Some(x) => { if let Some(i) = k.inner.get_mut(&x) { go(&mut i.tabs, &mut i.active, n, |t| &mut t.look) } }
            None => { if let Some(a) = k.apps.get_mut(&group) { go(&mut a.tabs, &mut a.active, n, |t| &mut t.look) } }
        }
        self.changed();
    }

    fn duplicate(&mut self, win: Win, group: Id, slot: Option<Id>, n: usize) {
        match slot {
            Some(x) => {
                let Some(t) = self.window(win).and_then(|w| w.now().inner.get(&x)).and_then(|i| i.tabs.get(n)).cloned() else { return };
                let new = self.make(|m| m.tab(&t.app, &t.kind, t.state.clone()));
                if let Some(i) = self.work(win).and_then(|k| k.inner.get_mut(&x)) {
                    i.tabs.insert(n + 1, InnerTab { area: new.area, since: new.area, opened: false, ..t });
                    i.active = n + 1;
                }
            }
            None => {
                let known = |n: &str| self.apps.manifest(n);
                let Some(k) = self.window(win).map(|w| w.now()) else { return };
                let a = umodo_formats::types::work::Areas::One(write_app_n(k, group, n, &known));
                let mut new = self.make(|m| m.read(&a));
                Self::own_words(&self.words(), new.tabs_mut());
                let g = *new.apps.keys().next().unwrap();
                if let (Some(t), Some(k)) = (new.take_app(g, 0), self.work(win)) {
                    k.put_app(group, t);
                }
            }
        }
        self.changed();
    }

    /// An app tab gets a window of its own.
    fn move_out(&mut self, win: Win, group: Id, n: usize) {
        self.carry = Some(crate::shell::Carry::App { win, work: 0, group, n });
        crate::view::take_out(self, win);
    }

    /// Gives sections of a panel of an app to the area that was used last, or the other way around.
    fn give(&mut self, win: Win, group: Id, slot: Option<Id>, edge: Edge, what: Option<(usize, Option<String>)>) {
        let other = if slot.is_some() { None } else { self.work(win).and_then(|k| k.apps[&group].now().last) };
        if slot.is_none() && other.is_none() {
            return;
        }
        let Some(p) = self.panels(win, group, slot) else { return };
        let side = p.side_mut(edge);
        let moved: Vec<Div> = match what {
            None => std::mem::take(&mut side.divisions),
            Some((n, None)) if n < side.divisions.len() => vec![side.divisions.remove(n)],
            Some((n, Some(name))) if n < side.divisions.len() => {
                let d = &mut side.divisions[n];
                let i = d.sections.iter().position(|x| x.name == name).unwrap();
                let one = d.sections.remove(i);
                let new = Div { size: d.size, sections: vec![Sec { state: State::Active, ..one }], ..Default::default() };
                if d.sections.is_empty() {
                    side.divisions.remove(n);
                }
                vec![new]
            }
            _ => return,
        };
        if let Some(q) = self.panels(win, group, other) {
            let side = q.side_mut(edge);
            side.turn(true);
            side.divisions.extend(moved);
        }
        self.changed();
    }

    /// A division of a panel, or one of its sections, gets a window of its own.
    fn fly_panel(&mut self, win: Win, group: Id, slot: Option<Id>, edge: Edge, n: usize, one: Option<(String, bool)>) {
        let Some(k) = self.work(win) else { return };
        let from = slot.or(k.apps[&group].now().last);
        let Some(tab) = from.and_then(|x| k.inner.get(&x)).map(|i| i.now().clone()) else { return };
        let size = self.live.get(&win).and_then(|l| match slot { Some(x) => l.geo.slot(x).map(|g| &g.sides), None => l.geo.group(group).map(|g| &g.sides) }.and_then(|s| s.iter().find(|s| s.edge == edge)).and_then(|s| s.divisions.iter().find(|d| d.n == n)).map(|d| match &one {
            Some((name, _)) => d.sections.iter().find(|x| x.name == *name).map_or(d.rect.size(), |x| egui::vec2(d.rect.width(), x.body.height() + 16.0)),
            None => d.rect.size(),
        }));
        let Some(d) = self.division(win, group, slot, edge, n) else { return };
        let mut new = d.clone();
        let whole = one.as_ref().is_some_and(|o| o.1);
        match &one {
            Some((name, _)) => {
                new.sections.retain(|x| x.name == *name);
                if !whole {
                    d.set(name, State::Inactive);
                }
            }
            None => {
                let side = self.panels(win, group, slot).unwrap().side_mut(edge);
                side.divisions.remove(n);
            }
        }
        (new.hover, new.stays, new.scroll, new.size) = (false, false, 0.0, 0.0);
        self.window_of(tab, new, size.map(|s| if whole { s * 2.0 } else { s }));
    }

    /// A window with nothing but a division of an area's panels.
    fn window_of(&mut self, tab: InnerTab, d: Div, size: Option<egui::Vec2>) -> Win {
        let app = tab.app.clone();
        let mut w = self.make(|m| m.work(&app, "", Value::Null));
        let x = *w.inner.keys().next().unwrap();
        let mut panels = Panels::default();
        *panels.side_mut(Edge::Right) = Side { open: true, usual: false, away: false, divisions: vec![d] };
        w.inner.get_mut(&x).unwrap().tabs = vec![InnerTab { panels, ..tab }];
        w.full = Some(Full::Division { group: *w.apps.keys().next().unwrap(), slot: Some(x), edge: Edge::Right, n: 0 });
        let id = self.add_window(w, true);
        if let Some(s) = size {
            self.sizes.insert(id, s);
        }
        id
    }

    /// Shows a section of an area in a small window over the middle of it, or over another place. It stays above the window that
    /// the area is in, and is closed when the same is asked once more. Returns the window if there is a new one.
    pub(crate) fn fly_section(&mut self, area: Area, name: &str, size: [f32; 2], over: Option<egui::Pos2>) -> Option<Win> {
        let is = |t: &InnerTab| t.area == area && t.panels.side(Edge::Right).divisions.first().is_some_and(|d| d.sections.len() == 1 && d.sections[0].name == name);
        let there = self.windows.iter().filter(|w| w.popup && w.works.iter().all(|k| matches!(k.full, Some(Full::Division { .. })))).find(|w| w.works.iter().flat_map(|k| k.tabs()).any(is)).map(|w| w.id);
        if let Some(w) = there {
            self.close_window(w);
            return None;
        }
        let (win, k, slot, _) = self.find(area)?;
        let tab = self.window(win).and_then(|w| w.works.get(k)).and_then(|k| k.inner.get(&slot)).map(|i| i.now().clone())?;
        // Where it is a panel's already, it is shown there.
        if tab.panels.shows(name) {
            self.section(area, name, Some(true));
            return None;
        }
        let middle = over.or(self.live.get(&win).and_then(|l| l.geo.slot(slot)).map(|i| i.main.center()));
        let d = Div { sections: vec![Sec { name: name.into(), state: State::Active, ..Default::default() }], ..Default::default() };
        let id = self.window_of(tab, d, Some(size.into()));
        self.comes_from(id, win);
        if let (Some(at), Some(w)) = (middle, self.places.get(&win).copied()) {
            // How many pixels a point has, by how large the window is in both.
            let k = self.live.get(&win).map_or(1.0, |l| w.width() / l.geo.all.width().max(1.0));
            let s = egui::vec2(size[0], size[1]) * k;
            let r = egui::Rect::from_center_size(w.min + at.to_vec2() * k, s);
            // All of it is on the monitor.
            let on = self.monitors.iter().copied().find(|m| m.contains(r.center())).unwrap_or(r);
            let by = egui::vec2((on.min.x - r.min.x).max(0.0) - (r.max.x - on.max.x).max(0.0), (on.min.y - r.min.y).max(0.0) - (r.max.y - on.max.y).max(0.0));
            self.places.insert(id, r.translate(by));
        }
        Some(id)
    }

    /// Jumps to a page or a canvas, with an area in a box there.
    fn jump(&mut self, win: Win, group: Id, slot: Option<Id>, command: &str, new: bool) {
        if !self.apps.known.contains_key("idex") {
            return self.toast("circle-alert", "Idex isn't there, which has the pages and canvases", None);
        }
        let Some(k) = self.window(win).map(|w| w.now()) else { return };
        let Some(from) = slot.or(k.apps[&group].now().last).and_then(|x| k.inner.get(&x)).map(|i| i.now().area) else { return };
        match command {
            "pin" => self.run("idex", "pin-area", Args(json!({ "from": from })), Some(from)),
            "slide" => self.run("idex", "slide", Args::default(), Some(from)),
            _ => {
                let Some((geo, time)) = self.live.get(&win).map(|l| (l.geo.clone(), l.time)) else { return };
                self.leap(&geo, group, slot, command, new, None, time);
            }
        }
    }
}
