//! The panels beside the editor: what can be added, the chosen item, the menu as a whole, and the menus in trees.

use umodo_host::Carry;
use super::*;
use crate::hotkeys;
use crate::kit::{Leaf, Twig, does_editor, hotk, icon_picker, picker, tree, typed};
use umodo_formats::types::common::{Color, Thing as One};
use umodo_formats::types::look::{Background, Looks};
use umodo_formats::types::menu::{At, Auto, Look, Place};
use umodo_formats::types::metal::Side;
use umodo_formats::types::run::{Hotkey, HotkeyType};

/// What a slot can hold.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Holds {
    Hotkeys,
    Doo,
    Auto,
    Category,
    Empty,
}

fn holds(p: &Part) -> Holds {
    match p.what.as_ref().map(|w| w.0) {
        None if is_empty(p) => Holds::Empty,
        Some(Control::Auto) => Holds::Auto,
        Some(Control::Doo) => Holds::Doo,
        Some(Control::Category) => Holds::Category,
        _ => Holds::Hotkeys,
    }
}

/// How an item looks and is used, beyond a plain button.
const SHOWN: &[(Control, &str, &str)] = &[
    (Control::Button, "Button", "square"),
    (Control::MenuButton, "Opens a menu", "square-menu"),
    (Control::Switch, "Switch", "toggle-right"),
    (Control::Checkbox, "Checkbox", "square-check"),
    (Control::Slider, "Slider", "sliders-horizontal"),
    (Control::Dial, "Dial", "gauge"),
    (Control::Number, "Number", "hash"),
    (Control::Field, "Text field", "text-cursor-input"),
    (Control::Dropdown, "Dropdown", "chevrons-up-down"),
    (Control::Buttons, "Row of buttons", "rows-2"),
    (Control::ColorPicker, "Color", "palette"),
    (Control::Label, "Text", "text"),
    (Control::Divider, "Line", "minus"),
    (Control::Gap, "Gap", "space"),
];

/// Everything that can be put into a slot.
fn offers(m: &Menu) -> Vec<Leaf> {
    let c = core();
    let mut l = vec![];
    let one = |at: String, id: String, title: String, icon: String, tip: String| Leaf { at, id, title, icon, tip, ..Default::default() };
    for d in c.doos.all.read().unwrap().iter().filter(|d| !d.twice && d.doc.good_for.contains(&umodo_formats::types::doo::GoodFor::Menu)) {
        l.push(one(if d.at.is_empty() { "Doos".into() } else { format!("Doos/{}", d.at) }, format!("doo {}", d.name), d.title.clone(), d.icon.clone(), d.about.clone()));
    }
    for (name, title, icon, group) in kit::all_doos(true).into_iter().filter(|d| d.3 != "Menus") {
        l.push(one(format!("Doos/All/{group}"), format!("doo {name}"), title, icon, String::new()));
    }
    for a in c.autos.all.read().unwrap().iter() {
        l.push(one("Automenus".into(), format!("automenu {}", a.name), a.title.clone(), a.icon.clone(), a.about.clone()));
    }
    let t = c.keys.all();
    for b in t.all.iter().filter(|b| b.does().is_some() && !b.off) {
        let of = kit::who(if b.user { "" } else { b.id.split('/').next().unwrap_or("") }).0;
        l.push(one(format!("Hotkeys/{of}"), format!("hotkey {}", b.id), b.hotkey.title.clone().unwrap_or_else(|| b.does().map_or(String::new(), |d| c.say_does(d))), "keyboard".into(), b.hotkey.hotkey.as_deref().map(kit::say_keys).unwrap_or_default()));
    }
    let mut had: Vec<String> = vec![];
    for f in c.menus.all.read().unwrap().iter() {
        for (_, p) in slots(&f.doc) {
            if let Some(s) = p.is(Control::Category).and_then(Value::as_str) && !had.iter().any(|x| x == s) {
                had.push(s.into());
                l.push(one("Categories".into(), format!("category {s}"), s.into(), p.more.icon.clone().unwrap_or("bookmark".into()), format!("Used in {}", f.title)));
            }
        }
    }
    l.push(one("Categories".into(), "category ".into(), "New category".into(), "bookmark-plus".into(), "A slot that stands for the items after it".into()));
    for f in c.menus.all.read().unwrap().iter().filter(|f| *f.doc != *m) {
        l.push(one("Menus".into(), format!("menu {}", f.name), f.title.clone(), f.icon.clone(), "A button that opens this menu".into()));
    }
    l
}

fn load_of(l: &Leaf) -> Load {
    let (kind, id) = l.id.split_once(' ').unwrap_or(("", ""));
    Load { kind: kind.into(), icon: l.icon.clone(), text: if kind == "category" { if id.is_empty() { "Category".into() } else { id.into() } } else { l.title.clone() }, items: vec![id.into()], ..Default::default() }
}

impl Menus {
    pub(super) fn adds(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let Some((_, m, _)) = self.now(area) else {
            show::nothing(ui, "square-menu", "No menu is open", "Choose one in the Menu Shelf, or make a new one.");
            return;
        };
        let w = ui.available_width();
        let focus = std::mem::take(&mut self.go) == "add";
        Field::new(&mut self.find).icon("search").faint("Search").wide(w).clear().focus(focus).show(ui);
        let l = offers(&m);
        let mut folds = std::mem::take(&mut self.folds);
        let mut put = None;
        let find = self.find.clone();
        tree(ui, "add", &find, &l, &[], &mut folds, |p| ["Automenus", "Categories"].contains(&p), |_, t, r| {
            if let Twig::Leaf(l) = t {
                cx.drag(&r, || load_of(l));
                if r.double_clicked() {
                    put = Some(load_of(l));
                }
            }
        });
        self.folds = folds;
        if let Some(l) = put {
            self.add(cx, area, &l);
        }
    }

    // ----- the item -----------------------------------------------------------------------------------------

    pub(super) fn item(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let Some((file, m, slot)) = self.now(area) else {
            show::nothing(ui, "square-menu", "No menu is open", "");
            return;
        };
        let Some(was) = part_at(&m, &slot) else {
            show::nothing(ui, "square-dashed", "No slot is chosen", "Click one in the menu to say what it holds.");
            return;
        };
        let mut p = was.clone();
        let mut new = m.clone();
        let t = th(ui);
        let w = ui.available_width();
        let mut group = false;
        // Where the slot is then, if others beside it went.
        let mut at = slot.clone();
        flow::scroll_y(ui, "item", |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            let mut kind = holds(&p);
            let all = [Holds::Hotkeys, Holds::Doo, Holds::Auto, Holds::Category, Holds::Empty];
            let mut n = all.iter().position(|x| *x == kind);
            Drop::new([Choice::new("mouse-pointer-click", "Hotkeys").tip("A click runs something, and so can other hotkeys over it"), Choice::new("sliders-horizontal", "Doo").tip("What a doo asks for is set in the menu"), Choice::new("wand-sparkles", "Automenu").tip("Makes its slots by itself, from what it finds"), Choice::new("bookmark", "Category").tip("Stands for the items after it"), Choice::new("square-dashed", "Empty").tip("Only takes up room")]).wide(w).show(ui, &mut n);
            if let Some(n) = n && all[n] != kind {
                kind = all[n];
                p = match kind {
                    Holds::Hotkeys => Part { what: Some((Control::Button, json!(p.more.title.clone().unwrap_or("New item".into())))), more: More { icon: p.more.icon.clone(), ..Default::default() } },
                    Holds::Doo => Part { what: Some((Control::Doo, json!(""))), ..Default::default() },
                    Holds::Auto => {
                        let n = auto_name(&new, "umodo:apps");
                        new.autos.push(Auto { auto: n.clone(), runs: Does::Doo("umodo:apps".into()), ..Default::default() });
                        Part { what: Some((Control::Auto, json!(n))), ..Default::default() }
                    }
                    Holds::Category => Part { what: Some((Control::Category, json!("Category"))), more: More { icon: Some("bookmark".into()), ..Default::default() } },
                    Holds::Empty => Part::default(),
                };
            }
            match kind {
                Holds::Hotkeys => self.item_keys(ui, &file, &m, &slot, &mut p),
                Holds::Doo => group = self.item_doo(ui, &m, &slot, &mut p),
                Holds::Auto => {
                    if let Some(s) = self.item_auto(ui, cx, &mut new, &slot, &mut p) {
                        at = s;
                    }
                    if ui.add(Btn::new("Categories and hotkeys").icon("wand-sparkles").wide(w).hot("Shift+S").tip("What belongs to which category, and what keys do over its items")).clicked() {
                        cx.run(NAME, "automenu", Value::Null);
                    }
                }
                Holds::Category => {
                    self.name(ui, &file, &slot, &mut p, "Its name");
                    let mut c = p.more.tint.as_ref().and_then(|c| theme::parse(&c.0)).unwrap_or(t.c.accent_2);
                    let had = c;
                    Setv::new("palette", "Color").color(ui, &mut c, Some(t.c.accent_2));
                    if c != had {
                        p.more.tint = Some(Color(theme::write(c))).filter(|_| c != t.c.accent_2);
                    }
                    Setv::new("pin", "Stays in place").tip("While the others scroll").switch(ui, &mut p.more.frozen, false);
                }
                Holds::Empty => {
                    ui.faint("Empty slots keep items apart.");
                    if ui.add(Btn::new("Add something").icon("plus").wide(w).hot("Shift+A")).clicked() {
                        cx.run(NAME, "add", Value::Null);
                    }
                }
            }
        });
        if group {
            // The controls of a doo each get a slot of their own.
            if let Some(Spot::Slot(line, n)) = round::spot(&slot) && let Some(mut s) = round::get(&new, line) {
                let (name, shows) = (p.is(Control::Doo).and_then(Value::as_str).unwrap_or("").to_string(), p.more.shows.clone());
                s.widths.clear();
                s.slots.splice(n..n + 1, front::doo_parts(core(), &name, &shows));
                round::put(&mut new, line, s);
                self.keep(cx, &file, new);
            }
        } else if p != was || new != m {
            put_part(&mut new, &at, &p);
            self.keep(cx, &file, new);
            if at != slot && let Some(e) = self.about(area).and_then(|a| self.eds.get_mut(&a)) {
                e.slot = at.clone();
                e.on = at;
                e.more.clear();
            }
        }
    }

    /// Icon and title.
    fn name(&mut self, ui: &mut Ui, file: &MenuFile, slot: &str, p: &mut Part, faint: &str) {
        let w = ui.available_width();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if let Some(i) = icon_picker(ui, "icon", p.more.icon.as_deref().unwrap_or(""), "Another icon") {
                p.more.icon = Some(i).filter(|i| !i.is_empty());
            }
            let has_text = matches!(p.what.as_ref().map(|w| w.0), Some(Control::Button | Control::MenuButton | Control::Category | Control::Label));
            let mut s = if has_text { p.what.as_ref().and_then(|w| w.1.as_str()).unwrap_or("").to_string() } else { p.more.title.clone().unwrap_or_default() };
            let id = ("slot", &file.name, slot);
            if std::mem::take(&mut self.go) == "title" {
                go_to(ui, "typed", id);
            }
            if typed(ui, id, &mut s, faint, 1, w - th(ui).row() - 4.0) {
                if has_text {
                    if let Some(w) = &mut p.what {
                        w.1 = json!(s);
                    }
                } else {
                    p.more.title = Some(s).filter(|s| !s.is_empty());
                }
            }
        });
    }

    fn item_keys(&mut self, ui: &mut Ui, file: &MenuFile, m: &Menu, slot: &str, p: &mut Part) {
        let w = ui.available_width();
        let c = p.what.as_ref().map_or(Control::Button, |w| w.0);
        self.name(ui, file, slot, p, "Title");
        // Which category it belongs to.
        let cats: Vec<String> = slots(m).into_iter().filter_map(|(_, p)| p.is(Control::Category)?.as_str().map(str::to_string)).collect();
        if !cats.is_empty() || p.more.badge.is_some() {
            let mut n = p.more.badge.as_ref().and_then(|b| cats.iter().position(|c| c == b)).map(|n| n + 1).or(Some(0));
            Drop::new(std::iter::once(Choice::new("bookmark-x", "No category")).chain(cats.iter().map(|c| Choice::new("bookmark", c.as_str())))).wide(w).tip("The category that it belongs to, shown as a badge").show(ui, &mut n);
            p.more.badge = n.filter(|n| *n > 0).map(|n| cats[n - 1].clone());
        }
        // How it looks.
        let mut n = SHOWN.iter().position(|s| s.0 == c);
        let had = n;
        let known: Vec<Choice> = SHOWN.iter().map(|s| Choice::new(s.2, s.1)).collect();
        Drop::new(known).faint("Something else").wide(w).tip("What is in the slot").show(ui, &mut n);
        if n != had && let Some(n) = n {
            let text = p.what.as_ref().and_then(|w| w.1.as_str()).map(str::to_string);
            let to = SHOWN[n].0;
            let worded = |c: Control| matches!(c, Control::Button | Control::MenuButton | Control::Label);
            if worded(to) {
                p.what = Some((to, json!(if worded(c) { text.unwrap_or_default() } else { p.more.title.take().unwrap_or_default() })));
            } else {
                if worded(c) && p.more.title.is_none() {
                    p.more.title = text.filter(|t| !t.is_empty());
                }
                p.what = Some((to, match to { Control::Switch | Control::Checkbox => json!(false), Control::Slider | Control::Dial | Control::Number => json!(0), Control::Divider | Control::Gap => json!(true), _ => json!("") }));
                if matches!(to, Control::Slider | Control::Dial) && p.more.min.is_none() {
                    (p.more.min, p.more.max) = (Some(0.0), Some(100.0));
                }
            }
        }
        match c {
            Control::Slider | Control::Dial | Control::Number => {
                for (title, v, usual) in [("From", &mut p.more.min, 0.0), ("To", &mut p.more.max, 100.0), ("In steps of", &mut p.more.step, 0.0)] {
                    let mut n = v.unwrap_or(usual);
                    if Setv::new("", title).number(ui, &mut n, f64::MIN..=f64::MAX, 0.0, "") {
                        *v = Some(n);
                    }
                }
                let mut u = p.more.unit.clone().unwrap_or_default();
                if typed(ui, ("unit", slot), &mut u, "Unit, such as %", 1, w) {
                    p.more.unit = Some(u).filter(|u| !u.is_empty());
                }
            }
            Control::Dropdown | Control::Buttons => {
                let mut s: Vec<String> = p.more.choices.iter().map(|c| files::pick(c).1).collect();
                if (Tags { faint: "What there is to choose from", known: &[], hue: Some(-1.0) }).show(ui, &mut s) {
                    p.more.choices = serde_json::from_value(json!(s)).unwrap_or_default();
                }
            }
            Control::MenuButton => {
                let now = match p.more.menu.as_deref() { Some(umodo_formats::types::metal::Menulet::File(f)) => format!("{}.umenu", f.trim_end_matches(".umenu")), _ => String::new() };
                let all = || core().menus.all.read().unwrap().iter().map(|m| (format!("{}.umenu", m.name), m.title.clone(), m.icon.clone(), "Menus".to_string())).collect();
                if let Some(n) = picker(ui, "opens", &now, "The menu that it opens", w, all) {
                    p.more.menu = Some(Box::new(umodo_formats::types::metal::Menulet::File(n.trim_end_matches(".umenu").into())));
                }
            }
            _ => {}
        }
        if matches!(c, Control::Divider | Control::Gap | Control::Label) {
            return;
        }
        // What a click does, and then the other hotkeys over it.
        let click = if c == Control::Button { "Left click" } else { "When it changes" };
        if c != Control::MenuButton {
            nest("mouse", click).tint(220.0).id("click").tip("What it runs. Ctrl and a click choose it without running it").show(ui, |ui| {
                does_editor(ui, &format!("does{slot}"), &mut p.more.does);
            });
        }
        keys_list(ui, &format!("over{slot}"), &mut p.more.keys, OVER, "Another hotkey", "Keys that do something else while the mouse is over this item");
        let mut tip = p.more.tip.clone().unwrap_or_default();
        if typed(ui, ("tip", slot), &mut tip, "Tooltip", 2, w) {
            p.more.tip = Some(tip).filter(|s| !s.is_empty());
        }
    }

    /// True: its controls are to be put into slots of their own.
    fn item_doo(&mut self, ui: &mut Ui, m: &Menu, slot: &str, p: &mut Part) -> bool {
        let w = ui.available_width();
        let name = p.is(Control::Doo).and_then(Value::as_str).unwrap_or("").to_string();
        let all = || {
            let good: Vec<String> = core().doos.all.read().unwrap().iter().filter(|d| d.doc.good_for.contains(&umodo_formats::types::doo::GoodFor::Menu)).map(|d| d.name.clone()).collect();
            let (mut a, b): (Vec<kit::Pick>, Vec<kit::Pick>) = kit::all_doos(false).into_iter().filter(|d| d.3 != "Menus").partition(|d| good.contains(&d.0));
            a.iter_mut().for_each(|d| d.3 = "Made for menus".into());
            a.extend(b);
            a
        };
        if let Some(n) = picker(ui, "doo", &name, "Which doo", w, all) {
            *p = Part { what: Some((Control::Doo, json!(n))), ..Default::default() };
            return false;
        }
        if name.is_empty() {
            return false;
        }
        let inputs = core().inputs(&name);
        if inputs.is_empty() {
            ui.faint("It asks for nothing, so it is only a button.");
            if ui.add(Btn::new("Make it a button").icon("square").wide(w)).clicked() {
                *p = doo_part(&name);
            }
            return false;
        }
        let radial = type_of(m).0 != MenuType::Standard;
        let every: Vec<String> = std::iter::once("run".to_string()).chain(inputs.iter().map(|i| i.input.clone())).collect();
        let mut shown: Vec<String> = if p.more.shows.is_empty() { every.clone() } else { p.more.shows.clone() };
        let t = th(ui);
        for n in &every {
            let i = inputs.iter().find(|i| i.input == *n);
            let title = i.map_or("Its button".to_string(), |i| i.value.title.clone().unwrap_or(theme::pretty(n)));
            // Text needs room that a ring doesn't have.
            let fits = !radial || i.is_none_or(|i| !matches!(kit::set_by(i), SetBy::Text));
            let mut on = shown.contains(n) && fits;
            let had = on;
            nest("", &title).tint(280.0).id(("input", n)).show_with(ui, |ui| {
                ui.only_if(fits, |ui| {
                    toggle::check(ui, &mut on, "").tip(if fits { "It is in the menu" } else { "It can't be in this type of menu. Its value below is used" });
                });
            }, |ui| {
                let Some(i) = i else {
                    ui.faint("Runs it with the values below.");
                    return;
                };
                let mut v = p.more.with.get(n).or(i.value.default.as_ref()).cloned().unwrap_or(Value::Null);
                let wide = ui.available_width();
                if kit::control(ui, &kit::set_by(i), &mut v, wide) {
                    p.more.with.insert(n.clone(), v);
                }
                if let Some(a) = &i.value.about {
                    ui.faint(a);
                }
            });
            if on != had {
                if on { shown.push(n.clone()) } else { shown.retain(|x| x != n) }
                shown.sort_by_key(|s| every.iter().position(|e| e == s));
                p.more.shows = if shown.len() == every.len() || shown.is_empty() { vec![] } else { shown.clone() };
            }
        }
        let _ = (slot, t);
        radial && ui.add(Btn::new("A slot for each").icon("ungroup").wide(w).tip("Puts its controls into slots of their own")).clicked()
    }

    /// Returns where its slot is, if that is another place now.
    fn item_auto(&mut self, ui: &mut Ui, cx: &mut Cx, m: &mut Menu, slot: &str, p: &mut Part) -> Option<String> {
        let mut moved = None;
        let w = ui.available_width();
        let name = p.is(Control::Auto).and_then(Value::as_str).unwrap_or("").to_string();
        let c = core();
        let radial = type_of(m).0 != MenuType::Standard;
        let own = m.autos.good().find(|a| a.auto == name).cloned();
        let (mut runs, mut with) = own.as_ref().map_or((name.clone(), Map::new()), |a| kit::call_of(&a.runs));
        let before = (runs.clone(), with.clone());
        let all: Vec<umodo_core::autos::Auto> = c.autos.all.read().unwrap().clone();
        let mut n = all.iter().position(|a| a.name == runs || a.name.strip_prefix("umodo:") == Some(&runs));
        Drop::new(all.iter().map(|a| Choice::new(a.icon.as_str(), a.title.as_str()).tip(a.about.as_str()))).faint("Which automenu").wide(w).show(ui, &mut n);
        if let Some(a) = n.map(|n| &all[n]) {
            if a.name != runs && a.name.strip_prefix("umodo:") != Some(&runs) {
                runs = a.name.clone();
                with.clear();
            }
            auto_inputs(ui, a, &mut with);
        }
        let mut most = own.as_ref().and_then(|a| a.most).map_or(0.0, |m| m as f64);
        let had = most;
        Setv::new("list-end", "At most").tip("Things. 0 is all that there are; what has no room is scrolled").slide(ui, &mut most, 0.0, 60.0, 1.0, "", 0.0);
        if radial {
            // In this band, or in all of its group.
            let had = p.more.grows.is_some();
            let mut g = had;
            let line = match round::spot(slot) { Some(Spot::Slot(l, _)) => Some(l), _ => None };
            let (band, group, usual) = match line { Some(round::Line::Head { .. }) => ("heads", "pie", 4.0), Some(round::Line::Ray { .. }) => ("rays", "pie", 0.0), Some(round::Line::Curve { .. }) => ("rings", "slice", 3.0), _ => ("steps", "face", 9.0) };
            Setv::new("expand", "Grows in").tip(&format!("In its {group}, it goes on with other {band}. What has no room is scrolled")).choose(ui, &mut g, &[(false, "This band"), (true, "Its group")], Some(false));
            if g != had {
                match line.filter(|_| g).map(|l| round::own_group(m, l)) {
                    Some(Err(e)) => cx.toast("circle-alert", e),
                    Some(Ok(l)) => {
                        p.more.grows = Some(Side::Down);
                        moved = Some(round::path(m, Spot::Slot(l, 0))).filter(|s| s != slot);
                    }
                    None => (p.more.grows, p.more.lines) = (None, None),
                }
            }
            if g && had {
                let mut n = p.more.lines.map_or(usual, |n| n as f64);
                let title = theme::pretty(band);
                if Setv::new("list-end", &title).tip(if usual == 0.0 { "At most, before they are scrolled. 0: as many as there is room for" } else { "At most, before they are scrolled" }).slide(ui, &mut n, if usual == 0.0 { 0.0 } else { 1.0 }, 20.0, 1.0, "", usual).changed {
                    p.more.lines = Some(n as u32).filter(|_| n != usual);
                }
                if let Some(round::Line::Head { pie, .. } | round::Line::Ray { pie, .. }) = line && let Some(x) = m.pies.get_mut(pie) {
                    let usual = if band == "heads" { 4.0 } else { 1.0 };
                    let mut n = x.most.map_or(usual, |n| n as f64);
                    if Setv::new("ellipsis", "Slots in each").tip(&format!("So many, and then other {band}")).slide(ui, &mut n, 1.0, 12.0, 1.0, "", usual).changed {
                        x.most = Some(n as u32).filter(|_| n != usual);
                    }
                }
            }
        } else {
            let mut g = p.more.grows;
            Setv::new("expand", "Grows").choose(ui, &mut g, &[(None, "As its pane lies"), (Some(Side::Down), "Down"), (Some(Side::Right), "To the right")], Some(None));
            p.more.grows = g;
            let mut n = p.more.lines.unwrap_or(0) as f64;
            if Setv::new("list-end", "Rows").tip("So many are in sight at once, and more are scrolled. 0 is all").slide(ui, &mut n, 0.0, 40.0, 1.0, "", 0.0).changed {
                p.more.lines = Some(n as u32).filter(|n| *n > 0);
            }
        }
        Setv::new("bookmark", "Category item first").tip("Its first slot says what the others are").switch(ui, &mut p.more.category_first, false);
        let mut sort = own.as_ref().map_or(vec![], |a| a.sort.clone());
        let was = sort.clone();
        let mut k = Some(match sort.first().map(String::as_str) { None => 0, Some("title") => 1, Some("title desc") => 2, Some(_) => 3 });
        let words = sort.join(", ");
        let mut l = vec![Choice::new("", "As it finds them"), Choice::new("", "A to Z"), Choice::new("", "Z to A")];
        if k == Some(3) {
            l.push(Choice::new("", words.as_str()));
        }
        Drop::new(l).wide(w).tip("Their order").show(ui, &mut k);
        match k { Some(0) => sort.clear(), Some(1) => sort = vec!["title".into()], Some(2) => sort = vec!["title desc".into()], _ => {} }
        let mut slot = own.as_ref().and_then(|a| a.does.clone());
        let did = slot.clone();
        nest("mouse", "Left click").tint(220.0).id("auto-click").tip("What a click on one of them runs. Nothing: what the automenu itself says, such as to open it").closed().show(ui, |ui| {
            does_editor(ui, "auto-does", &mut slot);
        });
        if before != (runs.clone(), with.clone()) || most != had || sort != was || slot != did {
            let new = Auto { auto: name.clone(), runs: kit::does_of(&runs, with), most: Some(most as u32).filter(|m| *m > 0), sort, does: slot, ..own.clone().unwrap_or_default() };
            match m.autos.0.iter_mut().find(|a| matches!(a, One::Good(a) if a.auto == name)) {
                Some(a) => *a = One::Good(new),
                None => m.autos.push(new),
            }
        }
        moved
    }

    /// What the automenus of the menu are set to: what they ask for, their categories and what belongs to each, and the
    /// hotkeys over their things. It is all in the menu's file.
    pub(super) fn automenu(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let Some((file, m, slot)) = self.now(area) else {
            show::nothing(ui, "square-menu", "No menu is open", "");
            return;
        };
        let used: Vec<(String, String, Vec<String>)> = slots(&m).into_iter().filter_map(|(at, p)| Some((at, p.is(Control::Auto)?.as_str()?.to_string(), p.more.shows))).collect();
        let mut names: Vec<&String> = used.iter().map(|u| &u.1).collect();
        names.dedup();
        names.sort();
        names.dedup();
        if names.is_empty() {
            show::nothing(ui, "wand-sparkles", "No automenu is in this menu", "One goes into a slot from Add. It makes its items by itself.");
            return;
        }
        let id = ui.scope_id().with(("automenu", &file.name));
        // That of the chosen slot, or the last one.
        let of_slot = used.iter().find(|u| slot == u.0 || slot.starts_with(&format!("{}/auto/", u.0))).map(|u| u.1.clone());
        let last: Option<String> = ui.data(|d| d.get_temp(id));
        let name = of_slot.or(last).filter(|n| names.contains(&n)).unwrap_or(names[0].clone());
        let c = core();
        let mut new = m.clone();
        let own = match m.autos.good().find(|a| a.auto == name) {
            Some(a) => a.clone(),
            None => Auto { auto: name.clone(), runs: Does::Doo(name.clone()), ..Default::default() },
        };
        let mut a = own.clone();
        let (runs, mut with) = kit::call_of(&a.runs);
        let kind = c.autos.all.read().unwrap().iter().find(|x| x.name == runs || x.name.strip_prefix("umodo:") == Some(&runs)).cloned();
        let found = front::things_lately(c, &m, &name);
        let mut towers: Vec<(String, Vec<String>)> = used.iter().filter(|u| u.1 == name).map(|u| (u.0.clone(), u.2.clone())).collect();
        let had = towers.clone();
        flow::scroll_y(ui, "automenu", |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            let w = ui.available_width();
            if names.len() > 1 {
                let mut n = names.iter().position(|n| **n == name);
                Drop::new(names.iter().map(|n| Choice::new("wand-sparkles", n.as_str()))).wide(w).tip("Which automenu of this menu").show(ui, &mut n);
                if let Some(n) = n {
                    ui.data_mut(|d| d.insert_temp(id, names[n].clone()));
                }
            }
            if let Some(k) = kind.as_ref().filter(|k| !k.inputs.is_empty()) {
                nest(&k.icon, &k.title).tint(280.0).id("asks").tip(&k.about).show(ui, |ui| {
                    if auto_inputs(ui, k, &mut with) {
                        a.runs = kit::does_of(&runs, with.clone());
                    }
                });
            }
            nest("bookmark", "Categories").tint(35.0).id("cats").tip("What it finds is sorted into these. Only names that are entered here count").show(ui, |ui| categories(ui, &file.name, &mut a, &mut towers, &found));
            nest("keyboard", "Hotkeys over its items").tint(190.0).id("keys").closed().tip("They hold while the mouse is over any item that this automenu made").show(ui, |ui| {
                keys_list(ui, "auto", &mut a.keys, OVER, "Another hotkey", "Keys that do something with the item that the mouse is over");
            });
        });
        for (t, h) in towers.iter().zip(&had).filter(|(t, h)| t != h) {
            if let Some(mut p) = part_at(&new, &h.0) {
                p.more.shows = t.1.clone();
                put_part(&mut new, &h.0, &p);
            }
        }
        if a != own {
            match new.autos.0.iter_mut().find(|x| matches!(x, One::Good(x) if x.auto == name)) {
                Some(x) => *x = One::Good(a),
                None => new.autos.push(a),
            }
        }
        if new != m {
            self.keep(cx, &file, new);
        }
    }

    // ----- the menu -----------------------------------------------------------------------------------------

    pub(super) fn options(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let Some((file, m, slot)) = self.now(area) else {
            show::nothing(ui, "square-menu", "No menu is open", "");
            return;
        };
        let mut new = m.clone();
        let kind = type_of(&m);
        let radial = kind.0 != MenuType::Standard;
        let more = self.about(area).and_then(|a| self.eds.get(&a)).map_or(vec![], |e| e.more.clone());
        flow::scroll_y(ui, "options", |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            let w = ui.available_width();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if let Some(i) = icon_picker(ui, "menu-icon", new.head.icon.as_deref().unwrap_or(""), "Its icon") {
                    new.head.icon = Some(i).filter(|i| !i.is_empty());
                }
                let mut s = new.head.title.clone().unwrap_or(file.title.clone());
                if typed(ui, ("menu-title", &file.name), &mut s, "Title of the menu", 1, w - th(ui).row() - 4.0) {
                    new.head.title = Some(s).filter(|s| !s.is_empty());
                }
            });
            nest("keyboard", "Opens with").tint(190.0).show(ui, |ui| {
                let l = opened_by(&file.name);
                hotkeys::set_key(ui, cx, &format!("{}.umenu", file.name), kit::does_of(&format!("{}.umenu", file.name), Map::new()));
                for b in l.iter().skip(1) {
                    let r = ui.add(Btn::new(b.hotkey.hotkey.as_deref().map(kit::say_keys).unwrap_or_default()).icon("keyboard").flat().left().wide(ui.available_width()).tip("Another hotkey that opens it. A click shows it in Hotkeys"));
                    if r.clicked() {
                        cx.open_in("hotkeys", "explore", How::Best, Some(area), json!({"active": b.id}));
                    }
                }
                for b in l.iter().take(1) {
                    ui.faint(&if b.when.is_empty() { "Everywhere".to_string() } else { b.when.iter().map(kit::say_when).collect::<Vec<_>>().join(", ") });
                }
            });
            nest("mouse-pointer-click", "Hotkeys while it is open").tint(190.0).id("anywhere").closed().tip("They hold anywhere on the screen, not only over its items").show(ui, |ui| {
                keys_list(ui, "menu", &mut new.keys, ANYWHERE, "Another hotkey", "Keys that do something as long as the menu is open");
            });
            nest("crosshair", "Place").tint(5.0).show(ui, |ui| place(ui, &mut new));
            nest("brush", "Look").tint(300.0).show(ui, |ui| look(ui, &mut new));
            nest(kind.2, kind.1).tint(160.0).id("own").show(ui, |ui| {
                let mut k = Some(TYPES.iter().position(|t| t.0 == kind.0).unwrap());
                let had = k;
                Drop::new(TYPES.iter().map(|t| Choice::new(t.2, t.1).tip(t.3))).wide(ui.available_width()).tip("Its type. Items go to the slots of the new one, in their order").show(ui, &mut k);
                if k != had {
                    new = turned_into(&new, TYPES[k.unwrap()].0);
                    return;
                }
                if radial {
                    let mut a = new.turn.unwrap_or(0.0);
                    if Setv::new("rotate-cw", "Turned by").tip("Also with R and the wheel").slide(ui, &mut a, 0.0, 355.0, 5.0, "°", 0.0).changed {
                        new.turn = Some(a).filter(|a| *a != 0.0);
                    }
                    let mut s = new.center_size.unwrap_or(60.0);
                    if Setv::new("circle", "Center").tip("How large the circle in the middle is").slide(ui, &mut s, 20.0, 200.0, 2.0, "", 60.0).changed {
                        new.center_size = Some(s).filter(|s| *s != 60.0);
                    }
                    let mut u = new.upright;
                    if Setv::new("type", "Upright letters").tip("Letters stay upright when the menu is turned").switch(ui, &mut u, false).changed {
                        new.upright = u;
                    }
                    if kind.0 == MenuType::Rings {
                        for (n, r) in new.rings.iter_mut().enumerate() {
                            let mut h = r.height.unwrap_or(0.0);
                            if Setv::new("move-vertical", &format!("Ring {}", n + 1)).tip("How thick it is. 0: as its items need").slide(ui, &mut h, 0.0, 200.0, 2.0, "", 0.0).changed {
                                r.height = Some(h).filter(|h| *h > 0.0);
                            }
                        }
                    }
                } else {
                    let mut fixed = new.width.is_some();
                    if Setv::new("move-horizontal", "Width").choose(ui, &mut fixed, &[(false, "As its items need"), (true, "Always the same")], Some(false)).changed {
                        new.width = fixed.then_some(240.0);
                    }
                    let mut s = new.width.or(new.max_width).unwrap_or(720.0);
                    if Setv::new("ruler", if fixed { "Wide" } else { "At most" }).slide(ui, &mut s, 80.0, 1200.0, 5.0, "", if fixed { 240.0 } else { 720.0 }).changed {
                        if fixed { new.width = Some(s) } else { new.max_width = Some(s).filter(|s| *s != 720.0) }
                    }
                }
                let mut s = new.stays;
                if Setv::new("pin", "Stays open").tip("After something in it was clicked").switch(ui, &mut s, false).changed {
                    new.stays = s;
                }
            });
            self.joined(ui, &m, &mut new, &slot);
            // All chosen items.
            let l: Vec<String> = std::iter::once(slot.clone()).chain(more).filter(|p| part_at(&m, p).is_some()).collect();
            nest("square", &format!("Items ({})", l.len())).tint(280.0).id("items").tip("What all chosen items have. Ctrl and a click choose more of them").show(ui, |ui| {
                let parts: Vec<Part> = l.iter().filter_map(|p| part_at(&m, p)).collect();
                if parts.is_empty() {
                    ui.faint("No slot is chosen.");
                    return;
                }
                let mut set = |f: &dyn Fn(&mut Part, &str)| for (p, x) in l.iter().zip(&parts) {
                    let mut x = x.clone();
                    f(&mut x, p);
                    put_part(&mut new, p, &x);
                };
                if radial {
                    let last = l.iter().all(|p| matches!(round::spot(p), Some(Spot::Slot(b, n)) if round::get(&m, b).is_some_and(|s| s.slots.len() == n + 1)));
                    let mut on = parts.iter().all(|p| p.more.far);
                    ui.only_if(last, |ui| {
                        if Setv::new("scaling", "Grow item target").tip("The whole screen in its direction clicks it. Only for the outermost items").switch(ui, &mut on, false).changed {
                            set(&|p, _| p.more.far = on);
                        }
                    });
                }
                let mut on = parts.iter().all(|p| p.more.badge.is_some());
                if Setv::new("bookmark", "Category badge").tip("Shows the icon of its category").switch(ui, &mut on, false).changed {
                    let all = slots(&m);
                    set(&|p, path| {
                        let n = all.iter().position(|x| x.0 == path).unwrap_or(0);
                        p.more.badge = all[..n].iter().rev().chain(&all[n..]).find_map(|x| x.1.is(Control::Category)?.as_str().map(str::to_string)).filter(|_| on);
                    });
                }
                let mut n = parts[0].more.lines.unwrap_or(1) as f64;
                if Setv::new("wrap-text", "Lines of text").mixed(parts.iter().any(|p| p.more.lines != parts[0].more.lines)).number(ui, &mut n, 1.0..=6.0, 1.0, "") {
                    set(&|p, _| p.more.lines = Some(n as u32).filter(|n| *n > 1));
                }
                let mut big = parts.iter().all(|p| p.more.big);
                if Setv::new("circle-dot", "Large and round").switch(ui, &mut big, false).changed {
                    set(&|p, _| p.more.big = big);
                }
                // Radial menus put them above each other by themselves, where there is room.
                let button = |p: &Part| matches!(p.what.as_ref().map(|w| w.0), Some(Control::Button | Control::MenuButton));
                if !radial && parts.iter().all(button) {
                    let mut tile = parts.iter().all(|p| p.more.r#as.as_deref() == Some("tile"));
                    if Setv::new("grid-2x2", "Icon above the text").tip("Buttons as large as those of the Launcher").switch(ui, &mut tile, false).changed {
                        set(&|p, _| p.more.r#as = tile.then(|| "tile".into()));
                    }
                }
            });
            if !file.from.is_empty() {
                ui.faint("It comes with Umodo. Your first change makes a copy of it that is yours.");
            } else if core().home.shipped_folder().join("menus").join(format!("{}.umenu", file.name)).exists() {
                if ui.add(Btn::new("Back to how it came").icon("rotate-ccw").wide(w).tip("Takes your changes to this menu back")).clicked() {
                    let c = core();
                    c.step(&format!("Your \"{}\" is there again", file.title), &[file.path.clone()]);
                    if let Err(e) = c.throw_away(&file.path) {
                        cx.toast("circle-alert", e);
                    }
                    c.reload();
                }
            }
        });
        if new != m && core().menus.get(&file.name).is_some_and(|f| *f.doc == m) {
            self.keep(cx, &file, new);
        }
    }

    /// Other menus on its edges and slots.
    fn joined(&mut self, ui: &mut Ui, m: &Menu, new: &mut Menu, slot: &str) {
        use umodo_formats::types::menu::Joined;
        use umodo_formats::types::work::Edge as Side;
        nest("link", "Attached menus").tint(45.0).closed().tip("Menus that open together with this one, on one of its edges or slots").show(ui, |ui| {
            let w = ui.available_width();
            let mut gone = None;
            for (n, j) in new.joined.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    ui.add(Btn::new(core().menus.title(&j.menu)).icon("square-menu").left().flat().wide(w - 30.0).tip(match (&j.slot, j.edge) { (Some(s), _) => format!("On the slot \"{s}\""), (_, Some(e)) => format!("On the edge: {e:?}"), _ => String::new() }));
                    if ui.ico("x", "Take it off").clicked() {
                        gone = Some(n);
                    }
                });
                let mut where_ = if j.slot.is_some() { 4 } else { match j.edge { Some(Side::Left) => 0, Some(Side::Top) => 2, Some(Side::Bottom) => 3, _ => 1 } };
                let had = where_;
                Setv::new("anchor", "On").choose(ui, &mut where_, &[(0, "The left edge"), (1, "The right edge"), (2, "The top edge"), (3, "The bottom edge"), (4, "The chosen slot")], None);
                if where_ != had {
                    (j.edge, j.slot) = match where_ { 0 => (Some(Side::Left), None), 2 => (Some(Side::Top), None), 3 => (Some(Side::Bottom), None), 4 => (None, Some(slot.to_string())), _ => (Some(Side::Right), None) };
                }
                Setv::new("mouse-pointer", "Only with the mouse there").switch(ui, &mut j.on_hover, false);
            }
            if let Some(n) = gone {
                new.joined.remove(n);
            }
            let all = || core().menus.all.read().unwrap().iter().filter(|f| *f.doc != *m).map(|f| (format!("{}.umenu", f.name), f.title.clone(), f.icon.clone(), "Menus".to_string())).collect();
            if let Some(n) = picker(ui, "joined", "", "Attach a menu", w, all) {
                new.joined.push(Joined { menu: n.trim_end_matches(".umenu").into(), edge: Some(Side::Right), ..Default::default() });
            }
        });
    }

    // ----- all menus ----------------------------------------------------------------------------------------

    pub(super) fn tree(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area, by: &str) {
        let c = core();
        let w = ui.available_width();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            Field::new(&mut self.find_menu).icon("search").faint("Search").wide(w - 30.0).clear().show(ui);
            if ui.ico("plus", "New menu").clicked() {
                self.new_one(cx, area, MenuType::Standard, None);
            }
        });
        let open = self.now(area).map(|n| n.0.name).unwrap_or_default();
        let all: Vec<MenuFile> = c.menus.all.read().unwrap().clone();
        let mut l: Vec<Leaf> = vec![];
        let mut bare: Vec<(String, String)> = vec![];
        for m in &all {
            let keys = opened_by(&m.name);
            let one = |at: String, end: String| Leaf { at, id: m.name.clone(), title: m.title.clone(), icon: m.icon.clone(), tip: m.doc.head.about.clone().unwrap_or_default(), end, on: m.name == open, dim: false };
            let end = |b: &bindcore::Bound| b.hotkey.hotkey.as_deref().map(kit::say_keys).unwrap_or_default();
            match by {
                "by-context" => {
                    if keys.is_empty() {
                        l.push(one("No hotkey".into(), String::new()));
                    }
                    for b in &keys {
                        let at = kit::places(&b.when);
                        if at.is_empty() {
                            l.push(one("Everywhere".into(), end(b)));
                        }
                        l.extend(at.into_iter().map(|p| one(p, end(b))));
                    }
                }
                "by-folder" => l.push(one(m.doc.head.infos.0.get("folder").and_then(Value::as_str).unwrap_or("").into(), keys.first().map(end).unwrap_or_default())),
                _ => {
                    if m.doc.head.tags.is_empty() {
                        l.push(one("No tag".into(), String::new()));
                    }
                    l.extend(m.doc.head.tags.iter().map(|t| one(t.clone(), String::new())));
                }
            }
        }
        if by == "by-context" {
            bare.push(("Everywhere".into(), "globe".into()));
            for x in c.contexts() {
                let p = kit::places(&[umodo_formats::types::run::Context::Name(x.0.clone())]).pop().unwrap_or_default();
                let a = p.split('/').next().unwrap_or("").to_string();
                bare.push((a, c.of(x.0.split(':').next().unwrap_or(""), |m| m.icon.clone()).unwrap_or("layout-grid".into())));
                bare.push((p, "crosshair".into()));
            }
            let mut apps: Vec<String> = c.bridges.all.read().unwrap().iter().flat_map(|b| b.programs.clone()).chain(kit::open_programs()).filter(|a| !a.is_empty()).map(|a| theme::pretty(a.trim_end_matches(".exe"))).collect();
            apps.sort();
            apps.dedup();
            bare.push(("Programs".into(), "app-window".into()));
            bare.extend(apps.into_iter().map(|a| (format!("Programs/{a}"), "app-window".into())));
            // Those with menus come first.
            let used: Vec<String> = l.iter().map(|x| x.at.split('/').next().unwrap_or("").to_string()).collect();
            l.sort_by_key(|x| (x.at != "Everywhere", x.at == "No hotkey", x.at.clone(), x.title.clone()));
            bare.sort_by_key(|b| (!used.iter().any(|u| *u == b.0.split('/').next().unwrap_or("")), b.0.clone()));
        } else {
            l.sort_by_key(|x| (x.at == "No tag", x.at.to_lowercase(), x.title.to_lowercase()));
        }
        let mut folds = std::mem::take(&mut self.folds);
        let find = self.find_menu.clone();
        let (mut choose, mut moved, mut beside) = (None, None, None);
        let used: Vec<String> = l.iter().map(|x| x.at.clone()).collect();
        let t = th(ui);
        tree(ui, by, &find, &l, &bare, &mut folds, |p| used.iter().any(|u| u.starts_with(p)), |ui, x, r| match x {
            Twig::Leaf(l) => {
                cx.drag(&r, || Load { kind: "menu".into(), icon: l.icon.clone(), text: l.title.clone(), items: vec![l.id.clone()], ..Default::default() });
                if r.clicked() {
                    choose = Some(l.id.clone());
                }
                if r.middle_clicked() || r.double_clicked() && ui.input(|i| i.modifiers.command) {
                    beside = Some(l.id.clone());
                }
                pop::context_menu(&r, |ui| {
                    if pop::menu_item(ui, "play", "Try it", "").clicked() {
                        core().menus.ask(Ask::Show { name: l.id.clone(), with: Map::new() });
                    }
                    if pop::menu_item(ui, "panel-right", "Open beside", "").clicked() {
                        beside = Some(l.id.clone());
                    }
                });
            }
            Twig::Branch(p) => {
                if cx.over(&r, &["menu", "items"]).is_some() {
                    ui.painter().rect_stroke(r.rect, t.round_small(), Stroke::new(1.5, t.c.accent), StrokeKind::Inside);
                }
                if let Some(l) = cx.dropped(&r, &["menu", "items"]) {
                    moved = Some((l.items.clone(), p.to_string()));
                }
            }
        });
        self.folds = folds;
        if let Some(n) = choose {
            self.choose(cx, area, &n);
        }
        if let Some(n) = beside {
            cx.open("editor", How::Beside, Some(area), json!({"menu": n}));
        }
        if let Some((l, to)) = moved {
            for id in l {
                self.move_to(cx, &id, by, &to);
            }
        }
    }

    /// Into a context, a folder or a tag.
    fn move_to(&mut self, cx: &mut Cx, name: &str, by: &str, to: &str) {
        let Some(f) = core().menus.get(name) else { return };
        if by == "by-context" {
            let when = hotkeys::context_of(&Tree::Contexts, to);
            if when.is_empty() && to != "Everywhere" {
                return cx.toast("crosshair", "Drop it on one of the contexts in there");
            }
            match opened_by(name).first() {
                Some(b) => hotkeys::alter(cx, &b.id, "The menu opens where it did before", |h| h.when = when),
                // It has no keys yet: Hotkeys shows it among those that can't be used until it gets some.
                None => {
                    hotkeys::add(cx, Hotkey { does: Some(kit::does_of(&format!("{name}.umenu"), Map::new())), when, ..Default::default() });
                    cx.toast("keyboard", "Its hotkey has no keys yet. Set them in Menu Options");
                }
            }
            return;
        }
        let mut m = (*f.doc).clone();
        if by == "by-folder" {
            m.head.infos.put("folder", to.to_string());
        } else if to != "No tag" && !m.head.tags.iter().any(|t| t == to) {
            m.head.tags.push(to.into());
        }
        self.keep(cx, &f, m);
    }
}

/// Hotkeys that are often wanted over items.
const OVER: &[(&str, &str)] = &[("RMouse", "Right click"), ("MMouse", "Middle click"), ("Shift+LMouse", "Shift and left click"), ("Ctrl+LMouse", "Ctrl and left click"), ("Alt+LMouse", "Alt and left click"), ("WheelUp", "Wheel up"), ("WheelDown", "Wheel down"), ("Delete", "Delete")];
/// And anywhere while a menu is open.
const ANYWHERE: &[(&str, &str)] = &[("RMouse", "Right click"), ("MMouse", "Middle click"), ("Tab", "Tab"), ("Space", "Space"), ("Enter", "Enter"), ("F5", "F5")];

/// Hotkeys with what each one runs, and a button for another.
fn keys_list(ui: &mut Ui, id: &str, l: &mut Vec<Hotkey>, usual: &[(&str, &str)], add: &str, tip: &str) {
    let mut gone = None;
    for (n, h) in l.iter_mut().enumerate() {
        let title = h.hotkey.as_deref().map(kit::say_keys).unwrap_or("Keys?".into());
        let kind = h.r#type.clone().unwrap_or(HotkeyType::Press);
        let say = if kind == HotkeyType::Press { title } else { format!("{title} ({kind:?})") };
        nest("keyboard", &say).tint(190.0).id(("key", id, n)).show_with(ui, |ui| {
            if ui.add(Btn::new("").icon("x").small().flat().tip("Take it out")).clicked() {
                gone = Some(n);
            }
        }, |ui| {
            keys_row(ui, ("keys", id, n), h);
            does_editor(ui, &format!("key{id}{n}"), &mut h.does);
            if h.r#type == Some(HotkeyType::Twice) {
                does_editor(ui, &format!("twice{id}{n}"), &mut h.does_twice);
            }
            Setv::new("pin", "The menu stays open").tip("After these keys").switch(ui, &mut h.stays, false);
        });
    }
    if let Some(n) = gone {
        l.remove(n);
    }
    let b = ui.add(Btn::new(add).icon("plus").wide(ui.available_width()).tip(tip));
    pop::menu(&b, |ui| {
        for (k, text) in usual {
            if !l.iter().any(|h| h.hotkey.as_deref() == Some(k)) && pop::menu_item(ui, "keyboard", text, &kit::say_keys(k)).clicked() {
                l.push(Hotkey { hotkey: Some(k.to_string()), ..Default::default() });
            }
        }
        pop::menu_line(ui);
        if pop::menu_item(ui, "keyboard", "Other keys", "").clicked() {
            l.push(Hotkey::default());
        }
    });
}

/// What an automenu asks for. True if something changed.
fn auto_inputs(ui: &mut Ui, a: &umodo_core::autos::Auto, with: &mut Map<String, Value>) -> bool {
    let w = ui.available_width();
    let mut changed = false;
    for i in &a.inputs {
        let mut v = with.get(&i.input).or(i.value.default.as_ref()).cloned().unwrap_or(Value::Null);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let t = th(ui);
            let (r, l) = ui.allocate_exact_size(vec2((w * 0.36).min(110.0), t.row()), Sense::hover());
            let text = i.value.title.clone().unwrap_or(theme::pretty(&i.input));
            put(ui.painter(), r.with_min_x(r.min.x + 6.0), widgets::draw::line(ui, &text, t.font(), t.c.text_2, r.width() - 6.0), t.c.text_2);
            if let Some(a) = &i.value.about {
                l.tip(a);
            }
            let left = ui.available_width();
            if kit::control(ui, &kit::set_by(i), &mut v, left) {
                with.insert(i.input.clone(), v);
                changed = true;
            }
        });
    }
    changed
}

/// Its name as an entry: the program or file, else what people see.
fn entry_of(t: &umodo_formats::types::menu::Thing) -> Option<String> {
    front::names_of(t).into_iter().next().filter(|n| !n.is_empty())
}

/// The categories of an automenu, what belongs to each, and in which of its towers each one is.
fn categories(ui: &mut Ui, menu: &str, a: &mut Auto, towers: &mut [(String, Vec<String>)], found: &[umodo_formats::types::menu::Thing]) {
    use umodo_formats::types::menu::Category;
    let t = th(ui);
    let w = ui.available_width();
    let mut known: Vec<String> = found.iter().filter_map(entry_of).collect();
    known.sort_by_key(|k| k.to_lowercase());
    known.dedup();
    let names: Vec<String> = a.categories.iter().map(|c| c.category.clone()).collect();
    let split = towers.iter().any(|t| !t.1.is_empty());
    let (mut gone, mut up, mut renamed) = (None, None, None);
    let many = a.categories.len();
    let mut only = None;
    for (n, c) in a.categories.iter_mut().enumerate() {
        let count = found.iter().filter(|t| t.category.as_ref() == Some(&c.category) && t.title.is_some()).count();
        let (icon, title) = (c.icon.clone().unwrap_or("bookmark".into()), c.category.clone());
        nest(&icon, &title).tint(35.0).id(("cat", menu, n)).closed().info(&count.to_string()).show_with(ui, |ui| {
            if n > 0 && ui.add(Btn::new("").icon("arrow-up").small().flat().tip("Before the one above")).clicked() {
                up = Some(n);
            }
            if ui.add(Btn::new("").icon("x").small().flat().tip("Take the category out")).clicked() {
                gone = Some(n);
            }
        }, |ui| {
            let w = ui.available_width();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if let Some(i) = icon_picker(ui, ("cat-icon", n), c.icon.as_deref().unwrap_or(""), "Its icon") {
                    c.icon = Some(i).filter(|i| !i.is_empty());
                }
                let mut s = c.category.clone();
                if typed(ui, ("cat-name", menu, n), &mut s, "Its name", 1, w - t.row() - 4.0) && !s.trim().is_empty() && !names.contains(&s) {
                    renamed = Some((c.category.clone(), s.clone()));
                    c.category = s;
                }
            });
            ui.push_id(("entries", n), |ui| Tags { faint: "Programs, files or titles", known: &known, hue: None }.show(ui, &mut c.entries));
            if Setv::new("inbox", "Everything else, too").tip("What belongs to no other category").switch(ui, &mut c.rest, false).changed && c.rest {
                only = Some(n);
            }
            let mut color = c.tint.as_ref().and_then(|c| theme::parse(&c.0)).unwrap_or(t.c.accent_2);
            let had = color;
            Setv::new("palette", "Color").color(ui, &mut color, Some(t.c.accent_2));
            if color != had {
                c.tint = Some(Color(theme::write(color))).filter(|_| color != t.c.accent_2);
            }
            if towers.len() > 1 {
                let all: Vec<String> = (1..=towers.len()).map(|n| format!("Tower {n}")).collect();
                let mut at = towers.iter().position(|t| t.1.contains(&c.category));
                let was = at;
                Drop::new(all.iter().map(|t| Choice::new("columns-3", t.as_str()))).faint(if split { "In no tower" } else { "In all towers" }).wide(w).tip("Which slot of this automenu shows it").show(ui, &mut at);
                if let Some(to) = at.filter(|_| at != was) {
                    for t in towers.iter_mut() {
                        t.1.retain(|s| *s != c.category);
                    }
                    towers[to].1.push(c.category.clone());
                }
            }
            nest("keyboard", "Hotkeys over its items").tint(190.0).id(("cat-keys", n)).closed().show(ui, |ui| {
                keys_list(ui, &format!("cat{n}"), &mut c.keys, OVER, "Another hotkey", "Keys that do something with the item of this category that the mouse is over");
            });
        });
    }
    if let Some((from, to)) = renamed {
        for s in towers.iter_mut().flat_map(|t| &mut t.1).filter(|s| **s == from) {
            *s = to.clone();
        }
    }
    if let Some(n) = only {
        a.categories.iter_mut().enumerate().filter(|(i, _)| *i != n).for_each(|(_, c)| c.rest = false);
    }
    if let Some(n) = up {
        a.categories.swap(n, n - 1);
    }
    if let Some(n) = gone {
        let c = a.categories.remove(n);
        towers.iter_mut().for_each(|t| t.1.retain(|s| *s != c.category));
    }
    // In a tower, they go in the same order as here.
    let order: Vec<&String> = a.categories.iter().map(|c| &c.category).collect();
    for t in towers.iter_mut() {
        t.1.sort_by_key(|s| order.iter().position(|o| *o == s));
    }
    let mut add = |a: &mut Auto, c: Category| {
        if split && let Some(t) = towers.last_mut() {
            t.1.push(c.category.clone());
        }
        a.categories.push(c);
    };
    let free = |base: &str| if names.iter().any(|n| n == base) { (2..).map(|n| format!("{base} {n}")).find(|b| !names.contains(b)).unwrap() } else { base.to_string() };
    if ui.add(Btn::new("Another category").icon("plus").wide(w)).clicked() {
        add(a, Category { category: free("New category"), icon: Some("bookmark".into()), ..Default::default() });
    }
    if many == 0 {
        // Those that it brings itself.
        let mut own: Vec<Category> = vec![];
        for t in found {
            let (Some(c), Some(e)) = (&t.category, entry_of(t)) else { continue };
            match own.iter_mut().find(|o| o.category == *c) {
                Some(o) if o.entries.contains(&e) => {}
                Some(o) => o.entries.push(e),
                None => own.push(Category { category: c.clone(), entries: vec![e], ..Default::default() }),
            }
        }
        if !own.is_empty() && ui.add(Btn::new("Start with its own").icon("wand-sparkles").wide(w).tip("Makes categories of those that it sorts its items into now")).clicked() {
            own.into_iter().for_each(|c| add(a, c));
        }
        return;
    }
    Setv::new("square-dashed", "Empty ones, too").tip("Shows the categories that nothing belongs to now").switch(ui, &mut a.empty, false);
    // What it finds that no category names.
    let rest: Vec<String> = a.categories.iter().filter(|c| c.rest).map(|c| c.category.clone()).collect();
    let mut loose: Vec<(String, String, String)> = found.iter().filter(|t| t.category.as_ref().is_none_or(|c| rest.contains(c))).filter_map(|t| Some((entry_of(t)?, t.title.clone().unwrap_or_default(), t.icon.clone().unwrap_or("circle".into())))).collect();
    loose.sort_by_key(|l| l.0.to_lowercase());
    loose.dedup_by(|a, b| a.0.eq_ignore_ascii_case(&b.0));
    loose.retain(|l| !a.categories.iter().any(|c| c.entries.iter().any(|e| front::plain_name(e) == front::plain_name(&l.0))));
    if loose.is_empty() {
        return;
    }
    nest("inbox", "Not in a category yet").tint(5.0).id("loose").info(&loose.len().to_string()).tip("What it finds now. A click says where it belongs").show(ui, |ui| {
        let w = ui.available_width();
        for (e, title, icon) in &loose {
            let b = ui.add(Btn::new(e.as_str()).icon(icon.as_str()).left().flat().wide(w).tip(if title == e { "Put it into a category".to_string() } else { format!("{title}\nPut it into a category") }));
            pop::menu(&b, |ui| {
                pop::menu_title(ui, "Belongs to");
                for c in &mut a.categories {
                    if pop::menu_item(ui, c.icon.as_deref().unwrap_or("bookmark"), &c.category, "").clicked() {
                        c.entries.push(e.clone());
                    }
                }
            });
        }
    });
}

/// Keys and their type, in one row.
fn keys_row(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, h: &mut Hotkey) {
    let w = ui.available_width();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let mut k = h.hotkey.clone().unwrap_or_default();
        if hotk(ui, id, &mut k, "Its keys", w - 92.0) {
            h.hotkey = Some(k);
        }
        let had = h.r#type.clone().unwrap_or(HotkeyType::Press);
        let mut n = hotkeys::TYPES.iter().position(|t| t.0 == had);
        Drop::new(hotkeys::TYPES.iter().map(|x| Choice::new("", x.2).tip(x.3))).wide(88.0).show(ui, &mut n);
        if let Some(n) = n && hotkeys::TYPES[n].0 != had {
            h.r#type = Some(hotkeys::TYPES[n].0.clone()).filter(|_| n > 0);
        }
    });
}

/// Where it opens.
fn place(ui: &mut Ui, m: &mut Menu) {
    let mut p = m.place.clone().unwrap_or_default();
    let w = ui.available_width();
    let mut at = p.at.unwrap_or(At::Mouse);
    Setv::new("crosshair", "Opens at").choose(ui, &mut at, &[(At::Mouse, "The mouse"), (At::Caller, "The menu that called it"), (At::Opposite, "The other side of that menu"), (At::Item, "Beside the item"), (At::Monitor, "A screen"), (At::Window, "A window"), (At::Region, "A part of a window")], Some(At::Mouse));
    p.at = Some(at).filter(|a| *a != At::Mouse);
    if matches!(at, At::Monitor | At::Window | At::Region) {
        let mut of = p.of.clone().unwrap_or_default();
        if typed(ui, "place-of", &mut of, if at == At::Monitor { "Which screen: 1 is the leftmost" } else { "Which program, like blender.exe" }, 1, w) {
            p.of = Some(of).filter(|o| !o.is_empty());
        }
        if at == At::Region {
            let mut r = p.region.clone().unwrap_or_default();
            if typed(ui, "place-region", &mut r, "Which part, as its bridge names it", 1, w) {
                p.region = Some(r).filter(|r| !r.is_empty());
            }
        }
        let mut s = p.spot.unwrap_or([0.5, 0.5]);
        for (n, title) in ["From the left", "From the top"].iter().enumerate() {
            let mut x = (s[n] * 100.0).round();
            if Setv::new(if n == 0 { "move-horizontal" } else { "move-vertical" }, title).slide(ui, &mut x, 0.0, 100.0, 1.0, "%", 50.0).changed {
                s[n] = x / 100.0;
                p.spot = Some(s).filter(|s| *s != [0.5, 0.5]);
            }
        }
    }
    let mut o = p.offset.unwrap_or([0.0, 0.0]);
    for (n, title) in ["Sideways", "Up or down"].iter().enumerate() {
        if Setv::new(if n == 0 { "move-horizontal" } else { "move-vertical" }, title).tip("How far from there").number(ui, &mut o[n], -4000.0..=4000.0, 1.0, "") {
            p.offset = Some(o).filter(|o| *o != [0.0, 0.0]);
        }
    }
    let radial = type_of(m).0 != MenuType::Standard;
    let usual = if radial { "center" } else { "top-left" };
    let mut by = p.by.clone().unwrap_or(usual.into());
    let words: Vec<(String, &str)> = [("center", "Its center"), ("top-left", "Its top left corner"), ("top", "Its top edge"), ("top-right", "Its top right corner"), ("left", "Its left edge"), ("right", "Its right edge"), ("bottom-left", "Its bottom left corner"), ("bottom", "Its bottom edge"), ("bottom-right", "Its bottom right corner")].iter().map(|x| (x.0.to_string(), x.1)).collect();
    if Setv::new("anchor", "With").tip("Which point of the menu goes there").choose(ui, &mut by, &words, Some(usual.to_string())).changed {
        p.by = Some(by).filter(|b| b != usual);
    }
    let mut mv = !p.leave_mouse;
    if Setv::new("mouse-pointer", "Move the mouse").tip("If there is no room for the menu around it").switch(ui, &mut mv, true).changed {
        p.leave_mouse = !mv;
    }
    let mut d = (p.dim.unwrap_or(0.0) * 100.0).round();
    if Setv::new("blend", "Fade the caller").tip("How much the menu that called it is faded").slide(ui, &mut d, 0.0, 100.0, 5.0, "%", 0.0).changed {
        p.dim = Some(d / 100.0).filter(|d| *d > 0.0);
    }
    m.place = Some(p).filter(|p| *p != Place::default());
}

/// How it looks.
fn look(ui: &mut Ui, m: &mut Menu) {
    let c = core();
    let l = umodo_core::services::themes(c);
    let own = matches!(m.look, Some(Look::Own(_)));
    let mut n = Some(match &m.look { None => 0, Some(Look::File(f)) => l.iter().position(|t| t.0 == f.trim_end_matches(".ulook")).map_or(0, |n| n + 1), Some(Look::Own(_)) => l.len() + 1 });
    let had = n;
    let w = ui.available_width();
    let mut words = vec![Choice::new("layers", "Like everything")];
    words.extend(l.iter().map(|t| Choice::new("palette", t.0.as_str())));
    words.push(Choice::new("paintbrush", "Its own background"));
    Drop::new(words).wide(w).tip("The theme that it is drawn with").show(ui, &mut n);
    if n != had {
        m.look = match n {
            Some(n) if n == l.len() + 1 => Some(Look::Own(Box::new(Looks { background: Some(Background { picture: Some("screen".into()), blur: Some(8.0), dark: Some(0.7), ..Default::default() }), ..Default::default() }))),
            Some(n) if n > 0 => Some(Look::File(l[n - 1].0.clone())),
            _ => None,
        };
        return;
    }
    if !own {
        return;
    }
    let Some(Look::Own(k)) = &mut m.look else { return };
    let mut b = k.background.clone().unwrap_or_default();
    let mut kind = match b.picture.as_deref() { Some("screen") => 1, Some(_) => 2, None => 0 };
    let was = kind;
    Setv::new("image", "Background").choose(ui, &mut kind, &[(0, "A color"), (1, "The screen behind it"), (2, "A picture")], None);
    if kind != was {
        b.picture = match kind { 1 => Some("screen".into()), 2 => Some(String::new()), _ => None };
    }
    if kind == 2 {
        let mut f = b.picture.clone().unwrap_or_default();
        if typed(ui, "background", &mut f, "Path of the picture", 1, w) {
            b.picture = Some(f);
        }
    }
    let t = th(ui);
    let mut x = b.color.as_ref().and_then(|c| theme::parse(&c.0)).unwrap_or(t.c.panel);
    if Setv::new("palette", "Color").color(ui, &mut x, Some(t.c.panel)).changed {
        b.color = Some(Color(theme::write(x))).filter(|_| x != t.c.panel);
    }
    if kind > 0 {
        let mut s = b.blur.unwrap_or(0.0);
        if Setv::new("droplets", "Blur").slide(ui, &mut s, 0.0, 30.0, 1.0, "", 8.0).changed {
            b.blur = Some(s);
        }
        let mut d = (b.dark.unwrap_or(0.78) * 100.0).round();
        if Setv::new("contrast", "Covered by the color").slide(ui, &mut d, 0.0, 100.0, 5.0, "%", 70.0).changed {
            b.dark = Some(d / 100.0);
        }
    }
    k.background = Some(b);
}

/// The same items in a menu of another type.
pub fn turned_into(m: &Menu, kind: MenuType) -> Menu {
    let mut items: Vec<Part> = slots(m).into_iter().filter(|s| s.0 != "/center").map(|s| s.1).filter(|p| !is_empty(p)).collect();
    if kind != MenuType::Standard {
        // An automenu that shows several groups below each other gets a band for each of them.
        items = items.into_iter().flat_map(|p| {
            let all: Vec<String> = p.text(Control::Auto).filter(|_| p.more.shows.len() != 1).and_then(|n| m.autos.good().find(|a| a.auto == n)).map(|a| a.categories.iter().map(|c| c.category.clone()).filter(|c| p.more.shows.is_empty() || p.more.shows.contains(c)).collect()).unwrap_or_default();
            if all.len() < 2 {
                return vec![p];
            }
            all.into_iter().map(|c| { let mut p = p.clone(); (p.more.shows, p.more.category_first, p.more.grows) = (vec![c], true, Some(umodo_formats::types::metal::Side::Down)); p }).collect()
        }).collect();
    }
    let mut new = if kind == MenuType::Standard { Menu::default() } else { round::fresh(kind) };
    new.head = m.head.clone();
    (new.autos, new.place, new.look, new.stays) = (m.autos.clone(), m.place.clone(), m.look.clone(), m.stays);
    if kind == MenuType::Standard {
        let l = if items.is_empty() { vec![Part::default(); 4] } else { items };
        new.r#type = None;
        new.layout = Some(column(l));
        return new;
    }
    // As many bands as it takes, each with its share.
    let free = round::lines(&new).len();
    let mut n = 0;
    while round::lines(&new).len() < items.len().min(24) && n < 40 {
        let l = round::lines(&new);
        let by = l[n % free.max(1) % l.len()];
        round::act(&mut new, Act::Band { by, after: true });
        n += 1;
    }
    let l = round::lines(&new);
    for (n, p) in items.into_iter().enumerate() {
        let line = l[n % l.len()];
        let mut s = round::get(&new, line).unwrap_or_default();
        if n < l.len() { s.slots = vec![p] } else { s.slots.push(p) }
        round::put(&mut new, line, s);
    }
    new
}
