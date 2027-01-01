//! Menus: builds the menus that hotkeys open. Standard ones are panes and slots, tiled as boxes and windows are; radial ones
//! lie around the mouse, and are tiled the same way around a circle.

pub mod round;
mod side;
pub mod tower;

use crate::kit::{self, Marks, go_to};
use metalcore::widgets::draw::put;
use egui::emath::TSTransform;
use egui::{Key, LayerId, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2};
use metalcore::files::{self, Behind};
use metalcore::*;
use round::{Act, Rim, Spot, What};
use serde_json::{Map, Value, json};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tmec::grips::Level;
use tmec::{Hand, Mouse, Op, Target};
use tower::Tower;
use umodo_core::core;
use umodo_core::menus::draw::{self, Radial};
use umodo_core::menus::{Ask, MenuFile, front};
use umodo_explore::{Action, Did, Explorer, Explores, InfoKind, Item, Kind, Listed, Saved, Shared, Shown, Tree};
use umodo_formats::types::common::Head;
use umodo_formats::types::info::ViewKind;
use umodo_formats::types::menu::{Menu, MenuType, Thing};
use umodo_formats::types::metal::{Column, Control, Layout, More, Part, Sizes, Tiles};
use umodo_formats::types::run::Does;
use umodo_host::*;

/// The types: value, title, icon, what it is.
pub const TYPES: &[(MenuType, &str, &str, &str)] = &[
    (MenuType::Standard, "Standard", "square-menu", "Panes of rows and columns"),
    (MenuType::Wings, "Radial-wings", "align-center-horizontal", "Straight steps to the left and right of the mouse"),
    (MenuType::Shine, "Radial-shine", "sun", "Rays and heads around the mouse"),
    (MenuType::Rings, "Radial-rings", "loader-pinwheel", "Curves in rings around the mouse"),
];

pub fn type_of(m: &Menu) -> &'static (MenuType, &'static str, &'static str, &'static str) {
    let k = m.r#type.unwrap_or(MenuType::Standard);
    TYPES.iter().find(|t| t.0 == k).unwrap()
}

/// What can be dropped on a slot.
const LOADS: &[&str] = &["doo", "automenu", "hotkey", "category", "menu", "items", "files"];

#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Mode {
    /// Small, where it opens on a screen.
    Screen,
    #[default]
    Real,
    /// As large as there is room.
    Fit,
}

/// An edge of a radial menu that is being dragged: which one, from where, and how everything was then.
struct Taken {
    edge: Rim,
    from: Pos2,
    menu: Menu,
    lay: Radial,
}

/// One area of the editor.
#[derive(Default)]
struct Ed {
    menu: String,
    mode: Mode,
    /// Another menu that is shown under it, to line them up.
    under: String,
    /// The path of the chosen slot, and those that are chosen too.
    slot: String,
    more: Vec<String>,
    /// The mouse in standard menus. Its `bullets` is tiling mode, for radial ones too.
    hand: Hand,
    tower: Option<(Arc<Menu>, Tower)>,
    /// How it is while an edge is dragged.
    draft: Option<Menu>,
    taken: Option<Taken>,
    /// The slot whose bullets show in a radial menu.
    on: String,
    /// Where the menu was drawn: its left top corner, or the middle of a radial one, and how large.
    at: Option<(Pos2, f32)>,
    turned: f32,
}

/// What was copied.
#[derive(Clone)]
enum Clip {
    Tower(Arc<tmec::Clip>, BTreeMap<String, Part>),
    Slots(Vec<Part>),
}

/// Pictures of menus, drawn on a thread of their own.
#[derive(Default)]
pub(crate) struct Pics {
    /// For which content, and where.
    all: BTreeMap<String, (u64, PathBuf)>,
    new: Arc<Mutex<Vec<(String, u64, PathBuf)>>>,
    mark: Arc<AtomicU64>,
    busy: Arc<Mutex<()>>,
    wake: Option<Waker>,
}

impl Pics {
    pub(crate) fn start(&mut self, w: Waker) {
        self.wake = Some(w);
    }

    /// Another number when a picture is new.
    pub(crate) fn mark(&self) -> u64 {
        self.mark.load(Ordering::Relaxed)
    }

    pub(crate) fn take(&mut self) {
        for (n, h, p) in self.new.lock().unwrap().drain(..) {
            if let Some((_, old)) = self.all.insert(n, (h, p.clone())) && old != p {
                let _ = std::fs::remove_file(old);
            }
        }
    }

    /// The picture of a menu. An older one, or none, until it is there.
    pub(crate) fn get(&mut self, f: &MenuFile) -> Option<PathBuf> {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        serde_json::to_string(&*f.doc).unwrap_or_default().hash(&mut h);
        core().settings.mark().hash(&mut h);
        let h = h.finish();
        match self.all.get(&f.name) {
            Some((x, p)) if *x == h => return Some(p.clone()).filter(|p| p.exists()),
            old => {
                let old = old.map(|o| o.1.clone());
                self.all.insert(f.name.clone(), (h, old.clone().unwrap_or_default()));
                let p = core().home.local("cache").join("menus").join(format!("{}-{h:x}.png", f.name));
                let (new, mark, busy, wake, f) = (self.new.clone(), self.mark.clone(), self.busy.clone(), self.wake.clone(), f.clone());
                std::thread::spawn(move || {
                    let _one = busy.lock();
                    let img = front::picture(core(), f.clone(), 1.5);
                    if umodo_core::pictures::write(&p, &img).is_ok() {
                        new.lock().unwrap().push((f.name, h, p));
                        mark.fetch_add(1, Ordering::Relaxed);
                        if let Some(w) = wake {
                            w.wake();
                        }
                    }
                });
                old.filter(|p| p.exists())
            }
        }
    }
}

pub struct Menus {
    list: Shared,
    ex: Explores,
    marks: Marks,
    pics: Pics,
    eds: BTreeMap<Area, Ed>,
    /// The editor that was used last: the panels are about its menu.
    last: Option<Area>,
    clip: Option<Clip>,
    icons: umodo_core::pictures::Icons,
    /// What is searched for in Add, and in the trees.
    find: String,
    find_menu: String,
    /// Folders that are open or closed by hand.
    folds: BTreeMap<String, bool>,
    /// Where the caret goes next: "title" or "add".
    go: &'static str,
}

/// What stands behind a menu that is only looked at.
struct Show<'a> {
    menu: &'a Menu,
    icons: &'a mut umodo_core::pictures::Icons,
    slot: &'a str,
}

impl Behind for Show<'_> {
    fn things(&mut self, name: &str) -> Vec<Thing> {
        front::things_lately(core(), self.menu, name)
    }
    fn auto_slot(&self, name: &str) -> (Option<Part>, Option<Does>) {
        front::auto_slot(core(), self.menu, name)
    }
    fn category(&self, auto: &str, name: &str) -> Part {
        front::category(self.menu, auto, name)
    }
    fn head(&self, auto: &str) -> Part {
        front::head(core(), self.menu, auto)
    }
    fn doo(&mut self, name: &str, shows: &[String]) -> Vec<Part> {
        front::doo_parts(core(), name, shows)
    }
    fn picture(&mut self, ctx: &egui::Context, path: &str, size: f32) -> Option<egui::TextureHandle> {
        self.icons.get(ctx, &core().sys, path, size)
    }
    fn marked(&self, path: &str) -> bool {
        !self.slot.is_empty() && self.slot == path
    }
}

// ----- slots by their paths -----------------------------------------------------------------------------------

/// Paths are those in the file: "/layout/stacked/0/row/1", "/rings/0/curves/2".
pub fn part_at(m: &Menu, path: &str) -> Option<Part> {
    serde_json::to_value(m).ok()?.pointer(path).and_then(|v| serde_json::from_value(v.clone()).ok())
}

pub fn put_part(m: &mut Menu, path: &str, p: &Part) -> bool {
    let (Ok(mut v), Ok(p)) = (serde_json::to_value(&*m), serde_json::to_value(p)) else { return false };
    let Some(x) = v.pointer_mut(path) else { return false };
    *x = p;
    let Ok(n) = serde_json::from_value(v) else { return false };
    *m = n;
    true
}

/// All slots in reading order.
pub fn slots(m: &Menu) -> Vec<(String, Part)> {
    let mut l: Vec<(String, Part)> = vec![];
    if let Some(c) = &m.center {
        l.push(("/center".into(), c.clone()));
    }
    if type_of(m).0 == MenuType::Standard {
        l.clear();
        l.extend(m.layout.iter().flat_map(|t| t.slots()).map(|(p, s)| (format!("/layout{p}"), s.clone())));
    } else {
        for line in round::lines(m) {
            let s = round::get(m, line).unwrap_or_default();
            l.extend(s.slots.into_iter().enumerate().map(|(n, p)| (round::path(m, Spot::Slot(line, n)), p)));
        }
    }
    l
}

/// The text by which people know a slot.
pub fn say_part(p: &Part) -> (String, String) {
    let icon = p.more.icon.clone();
    let Some((c, v)) = &p.what else { return ("Empty".into(), icon.unwrap_or("square-dashed".into())) };
    let v = v.as_str().unwrap_or("");
    let text = if !v.is_empty() && !matches!(c, Control::Auto | Control::Doo) { v.to_string() } else { p.more.title.clone().or(p.more.tip.clone()).unwrap_or_default() };
    match c {
        Control::Auto => (format!("Automenu {v}"), "wand-sparkles".into()),
        Control::Doo => { let (t, i) = core().say_doo(v); (t, i) }
        Control::Category => (text, icon.unwrap_or("bookmark".into())),
        c => (if text.is_empty() { theme::pretty(c.word()) } else { text }, icon.unwrap_or(match c { Control::Divider => "minus", Control::Gap => "space", _ => "square" }.into())),
    }
}

pub fn is_empty(p: &Part) -> bool {
    p.what.is_none() && p.more.title.is_none() && p.more.icon.is_none()
}

/// One pane with a column of slots.
pub fn column(l: Vec<Part>) -> Tiles<Part> {
    Tiles::Column(Column { column: l, sizes: None, narrow: None, pane: Default::default() })
}

/// Automenus that no slot speaks of any more are taken out, and a slot of one that isn't there gets it.
fn tidy(m: &mut Menu) {
    let used: Vec<String> = slots(m).iter().filter_map(|(_, p)| p.is(Control::Auto)?.as_str().map(str::to_string)).collect();
    m.autos.0.retain(|a| !matches!(a, umodo_formats::types::common::Thing::Good(a) if !used.contains(&a.auto)));
}

/// A name for an automenu in a menu: "windows", "windows-2".
fn auto_name(m: &Menu, full: &str) -> String {
    let base = full.rsplit([':', '/']).next().unwrap_or(full).split('.').next().unwrap_or("auto").to_string();
    let there = |n: &str| m.autos.good().any(|a| a.auto == n);
    if !there(&base) { base } else { (2..).map(|n| format!("{base}-{n}")).find(|n| !there(n)).unwrap() }
}

/// The slot for a doo: a button that runs it, or its controls if it is made for menus and asks for something.
fn doo_part(name: &str) -> Part {
    let c = core();
    let (title, icon) = c.say_doo(name);
    let menoo = c.doos.get(name).is_some_and(|d| d.doc.good_for.contains(&umodo_formats::types::doo::GoodFor::Menu) && !d.inputs.is_empty());
    if menoo {
        return Part::new(Control::Doo, name);
    }
    Part { what: Some((Control::Button, json!(title))), more: More { icon: Some(icon).filter(|i| i != "circle-help"), does: Some(kit::does_of(name, Map::new())), ..Default::default() } }
}

/// Puts what is carried into a slot. Where it is now, since a doo can take several.
fn fill(m: &mut Menu, path: &str, l: &Load) -> bool {
    let first = l.items.first().cloned().unwrap_or_default();
    let button = |does: Does| Part { what: Some((Control::Button, json!(l.text))), more: More { icon: Some(l.icon.clone()).filter(|i| !i.is_empty()), does: Some(does), ..Default::default() } };
    let kind = if l.kind == "items" { l.with["kind"].as_str().unwrap_or("") } else { &l.kind };
    let p = match kind {
        "doo" => {
            let p = doo_part(&first);
            // Around a circle, each of its controls has a slot of its own.
            if p.is(Control::Doo).is_some() && let Some(Spot::Slot(line, n)) = round::spot(path) {
                let Some(mut s) = round::get(m, line) else { return false };
                s.widths.clear();
                s.slots.splice(n..n + 1, front::doo_parts(core(), &first, &[]));
                round::put(m, line, s);
                return true;
            }
            p
        }
        "automenu" => {
            let n = auto_name(m, &first);
            m.autos.push(umodo_formats::types::menu::Auto { auto: n.clone(), runs: Does::Doo(first), ..Default::default() });
            // It has its pane or its band to itself.
            Part { what: Some((Control::Auto, json!(n))), more: Default::default() }
        }
        "category" => Part { what: Some((Control::Category, json!(if l.text.is_empty() { "Category" } else { &l.text }))), more: More { icon: Some(l.icon.clone()).filter(|i| !i.is_empty()), ..Default::default() } },
        "hotkey" => match core().keys.all().get(&first).and_then(|b| b.does().cloned()) {
            Some(d) => button(d),
            None => Part { what: Some((Control::Button, json!("New item"))), more: Default::default() },
        },
        "menu" => Part { what: Some((Control::MenuButton, json!(l.text))), more: More { icon: Some(l.icon.clone()), menu: Some(Box::new(umodo_formats::types::metal::Menulet::File(first))), ..Default::default() } },
        "files" | "file" | "folder" => {
            let n = first.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or(&first).to_string();
            Part { what: Some((Control::Button, json!(n))), more: More { icon: Some(first.clone()), does: Some(kit::does_of("umodo:open", [("path".to_string(), json!(first))].into_iter().collect())), ..Default::default() } }
        }
        _ => return false,
    };
    put_part(m, path, &p)
}

// ----- the app ------------------------------------------------------------------------------------------------

/// The contexts of the hotkeys that open a menu, and how they are written.
pub fn opened_by(name: &str) -> Vec<bindcore::Bound> {
    let t = core().keys.all();
    core().uses_of(&format!("{name}.umenu")).into_iter().filter(|u| u.app == "hotkeys").filter_map(|u| t.get(&u.id).cloned()).collect()
}

pub(crate) fn items(pics: &mut Pics) -> Vec<Item> {
    let c = core();
    let l: Vec<MenuFile> = c.menus.all.read().unwrap().clone();
    l.iter().map(|m| {
        let keys = opened_by(&m.name);
        let n: u64 = keys.iter().map(|k| c.counts.of(&format!("hotkey/{}", k.id)).0).sum();
        let tag = |k: &str| m.doc.head.infos.0.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let mut i = Item::new("menu", m.name.clone(), m.title.clone(), &m.icon)
            .at(tag("folder"))
            .info("type", json!(type_of(&m.doc).0))
            .info("opens", keys.iter().filter_map(|k| k.hotkey.hotkey.clone()).map(|k| kit::say_keys(&k)).collect::<Vec<_>>().join(", "))
            .info("items", json!(slots(&m.doc).iter().filter(|p| !is_empty(&p.1)).count()))
            .info("contexts", json!(keys.iter().flat_map(|k| kit::places(&k.when)).collect::<Vec<_>>()))
            .info("used", json!(n))
            .info("of", if m.from.is_empty() { "Yours".to_string() } else { kit::who(&m.from).0 })
            .info("tags", json!(m.doc.head.tags))
            .info("about", m.doc.head.about.clone().unwrap_or_default());
        if let Some(p) = pics.get(m) {
            i = i.picture(p.to_string_lossy());
        }
        if let Some(e) = &m.trouble {
            i = i.hue(5.0).info("trouble", e.clone());
        }
        i
    }).collect()
}

pub(crate) fn infos() -> Vec<InfoKind> {
    vec![
        InfoKind::text("opens", "Opens with", "keyboard").wide(130.0),
        InfoKind::choice("type", "Type", "shapes", &[("standard", "Standard", "square-menu", 220.0), ("wings", "Radial-wings", "align-center-horizontal", 160.0), ("shine", "Radial-shine", "sun", 45.0), ("rings", "Radial-rings", "loader-pinwheel", 280.0)]).wide(110.0),
        InfoKind::new("items", "Items", "hash", Shown::Number(String::new())).wide(70.0),
        InfoKind::new("used", "Used", "mouse-pointer-click", Shown::Number(String::new())).wide(70.0).about("How often its hotkeys were pressed"),
        InfoKind::text("of", "From", "package").filter().wide(100.0),
        InfoKind { edit: false, ..InfoKind::new("contexts", "Contexts", "crosshair", Shown::Tags) },
        InfoKind::text("about", "Description", "align-left").unseen(),
        InfoKind::text("trouble", "Trouble", "circle-alert").unseen(),
        InfoKind::tags().unseen(),
    ]
}

impl Default for Menus {
    fn default() -> Self {
        let list: Shared = Rc::new(RefCell::new(Listed::new(vec![Kind::new("menu", "Menus", "square-menu", "")], infos(), &[Tree::Folders, Tree::Tags, Tree::Contexts])));
        let from = list.clone();
        let ex = Explores::new(&["explore"], move |_, shelf, pics| {
            let mut e = Explorer::new(Box::new(from.clone()), shelf, pics);
            e.new = Some(("New menu".into(), "A standard one. Its type can be changed in the editor".into()));
            e.actions = vec![Action::new("try", "play", "Try it", "Ctrl+Enter"), Action::new("show", "folder-search", "Show on disk", "")];
            e.folders = true;
            e.nothing = ("No menus".into(), "A menu shows what you need often, at the mouse, with one hotkey.".into());
            e
        });
        Menus { list, ex, marks: Default::default(), pics: Default::default(), eds: BTreeMap::new(), last: None, clip: None, icons: Default::default(), find: String::new(), find_menu: String::new(), folds: BTreeMap::new(), go: "" }
    }
}

impl Menus {
    fn list(&mut self) {
        self.pics.take();
        let c = core();
        if self.marks.new(&[c.menus.mark(), c.keys.mark(), c.settings.mark(), self.pics.mark.load(Ordering::Relaxed)]) {
            let l = items(&mut self.pics);
            self.list.borrow_mut().set(l);
        }
    }

    /// The editor that a panel is about.
    fn about(&self, area: Area) -> Option<Area> {
        Some(area).filter(|a| self.eds.contains_key(a)).or(self.last.filter(|a| self.eds.contains_key(a))).or(self.eds.keys().next().copied())
    }

    /// The menu of an editor, as it is now, with its name and the chosen slot.
    fn now(&self, area: Area) -> Option<(MenuFile, Menu, String)> {
        let e = self.eds.get(&self.about(area)?)?;
        let f = core().menus.get(&e.menu)?;
        let m = e.draft.clone().unwrap_or((*f.doc).clone());
        Some((f, m, e.slot.clone()))
    }

    /// Writes a menu. What comes with Umodo is copied first.
    fn keep(&mut self, cx: &mut Cx, f: &MenuFile, mut m: Menu) -> bool {
        tidy(&mut m);
        if *f.doc == m {
            return false;
        }
        let c = core();
        let p = if f.from.is_empty() { f.path.clone() } else { c.home.assets("menus").join(format!("{}.umenu", f.name)) };
        c.step(&format!("\"{}\" is as before", f.title), &[p]);
        if let Err(e) = c.menus.save(c, &f.name, &m) {
            cx.toast("circle-alert", e);
            return false;
        }
        true
    }

    fn choose(&mut self, cx: &mut Cx, area: Area, name: &str) {
        let Some(area) = self.about(area) else {
            cx.open("editor", How::Here, None, json!({"menu": name}));
            return;
        };
        let Some(e) = self.eds.get_mut(&area) else { return };
        if e.menu != name {
            *e = Ed { menu: name.into(), mode: e.mode, under: std::mem::take(&mut e.under), hand: e.hand.free(), ..Default::default() };
            let first = core().menus.get(name).and_then(|f| slots(&f.doc).into_iter().find(|p| p.0 != "/center").map(|p| p.0));
            e.slot = first.unwrap_or_default();
            e.on = e.slot.clone();
        }
        self.last = Some(area);
        cx.changed(area);
        cx.say(Say::Title { area, title: core().menus.title(name), icon: core().menus.get(name).map_or("square-menu".into(), |m| m.icon) });
    }

    /// A new menu of a type, or a copy of one.
    fn new_one(&mut self, cx: &mut Cx, area: Area, kind: MenuType, of: Option<MenuFile>) {
        let c = core();
        let title = of.as_ref().map_or("New menu".to_string(), |o| o.title.clone());
        let p = umodo_core::uses::free_name(&c.home.assets("menus"), &umodo_core::uses::clean(&title), ".umenu");
        // Also not the name of one that comes with Umodo, which it would replace.
        let mut name = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        if c.menus.get(&name).is_some() {
            name = (2..).map(|n| format!("{title} ({n})")).find(|n| c.menus.get(n).is_none()).unwrap();
        }
        let mut m = match (of, kind) {
            (Some(o), _) => (*o.doc).clone(),
            (None, MenuType::Standard) => {
                let one = |w: Part| column(vec![w, Part::default(), Part::default(), Part::default()]);
                Menu { layout: Some(one(Part { what: Some((Control::Category, json!("Category"))), more: More { icon: Some("bookmark".into()), ..Default::default() } })), ..Default::default() }
            }
            (None, k) => round::fresh(k),
        };
        m.head = Head { title: Some(name.clone()), icon: m.head.icon.clone().or(Some(TYPES.iter().find(|t| t.0 == kind).unwrap().2.into())), about: m.head.about.clone(), tags: m.head.tags.clone(), ..Head::new("menu", 1) };
        c.step("The new menu is gone", &[c.home.assets("menus").join(format!("{name}.umenu"))]);
        if let Err(e) = c.menus.save(c, &name, &m) {
            cx.toast("circle-alert", e);
            return;
        }
        self.list();
        self.choose(cx, area, &name);
        cx.toast("square-menu", "Drop something on its slots, or click one and type");
    }

    fn try_it(&self, name: &str) {
        core().menus.ask(Ask::Show { name: name.into(), with: Map::new() });
    }

    /// Changes the chosen slots.
    fn alter(&mut self, cx: &mut Cx, area: Area, all: bool, f: impl Fn(&mut Part)) {
        let Some((file, mut m, slot)) = self.now(area) else { return };
        let more = self.about(area).and_then(|a| self.eds.get(&a)).map_or(vec![], |e| e.more.clone());
        for p in std::iter::once(slot).chain(more.into_iter().filter(|_| all)) {
            if let Some(mut x) = part_at(&m, &p) {
                f(&mut x);
                put_part(&mut m, &p, &x);
            }
        }
        self.keep(cx, &file, m);
    }

    /// Puts something into the chosen slot, and goes to the next empty one.
    fn add(&mut self, cx: &mut Cx, area: Area, l: &Load) {
        let Some((file, mut m, slot)) = self.now(area) else { return };
        if slot.is_empty() || !fill(&mut m, &slot, l) {
            cx.toast("mouse-pointer-click", "Click a slot of the menu first");
            return;
        }
        let all = slots(&m);
        let at = all.iter().position(|s| s.0 == slot).unwrap_or(0);
        let next = all[at + 1..].iter().chain(&all[..at]).find(|s| is_empty(&s.1) && s.0 != "/center").map(|s| s.0.clone());
        self.keep(cx, &file, m);
        if let Some(e) = self.about(area).and_then(|a| self.eds.get_mut(&a)) {
            e.slot = next.unwrap_or(slot);
            e.more.clear();
        }
    }

    // ----- the preview --------------------------------------------------------------------------------------

    fn editor(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let (area, c, t) = (v.area, core(), th(ui));
        if v.focus {
            self.last = Some(area);
        }
        let all = ui.available_rect_before_wrap();
        let resp = ui.allocate_rect(all, Sense::click_and_drag());
        ui.painter().rect_filled(all, 0.0, t.c.main);
        let Some(file) = self.eds.get(&area).and_then(|e| c.menus.get(&e.menu)) else {
            ui.scope_builder(UiBuilder::new().max_rect(all.shrink(12.0)), |ui| self.none(ui, cx, area));
            return;
        };
        if let Some(e) = &file.trouble {
            ui.scope_builder(UiBuilder::new().max_rect(all.shrink(12.0)), |ui| show::nothing(ui, "circle-alert", "It can't be read", e));
            return;
        }
        let Some(mut e) = self.eds.remove(&area) else { return };
        let mut m = e.draft.clone().unwrap_or((*file.doc).clone());
        let standard = type_of(&m).0 == MenuType::Standard;
        // The menu is drawn somewhere far off, where no mouse reaches it, and then moved to where it is seen.
        let layer = LayerId::new(ui.layer_id().order, ui.scope_id().with("menu"));
        ui.ctx().set_sublayer(ui.layer_id(), layer);
        let far = pos2(20000.0, 20000.0);
        let mut show = Show { menu: &m, icons: &mut self.icons, slot: "" };
        let mut lay = None;
        // From the anchor (left top corner, or the middle) to each side.
        let mut reach = [6.0f32; 4];
        if standard {
            let wide = draw::width(ui, &m);
            if e.draft.is_none() && e.tower.as_ref().is_none_or(|x| !Arc::ptr_eq(&x.0, &file.doc)) {
                let usual = column(vec![Part::default()]);
                match Tower::read(m.layout.as_ref().unwrap_or(&usual), wide, t.row()) {
                    Ok(x) => e.tower = Some((file.doc.clone(), x)),
                    Err(s) => {
                        ui.scope_builder(UiBuilder::new().max_rect(all.shrink(12.0)), |ui| show::nothing(ui, "circle-alert", "It can't be laid out", &s));
                        self.eds.insert(area, e);
                        return;
                    }
                }
            }
            let w = &mut e.tower.as_mut().unwrap().1;
            if e.hand.held.is_none() && (w.s.w - wide).abs() > 0.5 {
                let h = w.s.h;
                w.s.set_size(wide, h);
            }
            reach = [6.0, 6.0, w.s.w + 6.0, w.s.h + 6.0];
        } else {
            let l = draw::lay(ui, &m, &mut show);
            reach = l.reach.map(|r| r.max(reach[0]));
            lay = Some(l);
        }
        let size = vec2(reach[0] + reach[2], reach[1] + reach[3]);
        // How large, and where.
        let scr = c.sys.screen(c.sys.mouse());
        let mon = vec2((scr.whole[2] - scr.whole[0]) as f32, (scr.whole[3] - scr.whole[1]) as f32) / scr.scale.max(0.5);
        let mon = if mon.x < 100.0 { vec2(1920.0, 1080.0) } else { mon };
        let room = all.shrink(22.0);
        let k = match e.mode {
            Mode::Real => 1.0,
            Mode::Fit => (room.width() / size.x).min(room.height() / size.y).clamp(0.2, 2.5),
            Mode::Screen => (room.width() / mon.x).min(room.height() / mon.y).max(0.02),
        };
        let p = m.place.clone().unwrap_or_default();
        let place = move |frame: Rect, k: f32| -> Pos2 {
            let by = p.by.as_deref().unwrap_or(if standard { "top-left" } else { "center" });
            let share = |a: &str, b: &str| if by.contains(a) { 0.0 } else if by.contains(b) { 1.0 } else { 0.5 };
            let (sx, sy) = (share("left", "right"), share("top", "bottom"));
            let spot = p.spot.unwrap_or([0.5, 0.5]);
            let at = if matches!(p.at, Some(umodo_formats::types::menu::At::Monitor)) { frame.min + vec2(frame.width() * spot[0] as f32, frame.height() * spot[1] as f32) } else { frame.center() };
            let at = at + p.offset.map_or(Vec2::ZERO, |o| vec2(o[0] as f32, o[1] as f32) * k);
            let corner = if standard || by != "center" { at - vec2(size.x * sx, size.y * sy) * k } else { at - vec2(reach[0], reach[1]) * k };
            corner.clamp(frame.min, (frame.max - size * k).max(frame.min))
        };
        let (corner, frame) = if e.mode == Mode::Screen {
            let f = Rect::from_center_size(room.center(), mon * k);
            (place(f, k), Some(f))
        } else {
            (all.center() - size * k / 2.0, None)
        };
        if let Some(f) = frame {
            ui.painter().rect(f, 4.0, theme::mix(t.c.main, t.c.raised, 0.6), Stroke::new(1.0, t.c.border_strong), StrokeKind::Outside);
            put(ui.painter(), Rect::from_min_size(f.left_bottom() + vec2(0.0, 2.0), vec2(200.0, 16.0)), widgets::draw::line(ui, &format!("{} x {}", (mon.x * scr.scale) as i32, (mon.y * scr.scale) as i32), t.small(), t.c.muted, 200.0), t.c.muted);
        }
        // The anchor on the screen of this area.
        let at = corner + vec2(reach[0], reach[1]) * k;
        let to = TSTransform::new(at.to_vec2() - far.to_vec2() * k, k);
        let mut lu = ui.new_child(UiBuilder::new().layer_id(layer).id_salt("menu").max_rect(Rect::from_min_size(far, Vec2::splat(4000.0))));
        lu.set_clip_rect(Rect::from_min_max(to.inverse() * all.min, to.inverse() * all.max));
        // Another menu under it.
        if let Some(o) = Some(&e.under).filter(|u| !u.is_empty() && **u != e.menu).and_then(|u| c.menus.get(u)) {
            let mut b = Show { menu: &o.doc, icons: &mut self.icons, slot: "" };
            lu.scope(|ui| {
                ui.multiply_opacity(0.32);
                if type_of(&o.doc).0 == MenuType::Standard {
                    let w = draw::width(ui, &o.doc);
                    ui.scope_builder(UiBuilder::new().max_rect(Rect::from_min_size(far, vec2(w, 4000.0))), |ui| draw::standard(ui, &o.doc, &mut b));
                } else {
                    let l = draw::lay(ui, &o.doc, &mut b);
                    draw::radial(ui, &l, far, o.doc.upright, &mut b);
                }
            });
        }
        let mut b = Show { menu: &m, icons: &mut self.icons, slot: "" };
        let mut placed = tmec::Placed::default();
        let mut paths = vec![];
        if standard {
            let w = &mut e.tower.as_mut().unwrap().1;
            let whole = Rect::from_min_size(far - vec2(6.0, 6.0), vec2(w.s.w + 12.0, w.s.h + 12.0));
            lu.painter().add(egui::epaint::Shadow { offset: [0, 4], blur: 14, spread: 0, color: t.c.shade }.as_shape(whole, t.round()));
            lu.painter().rect(whole, t.round(), t.c.panel, Stroke::new(1.0, t.c.border), StrokeKind::Inside);
            paths = w.write().1;
            placed = w.place();
            let mut sizes = vec![];
            for (id, r) in &placed.slots {
                let p = w.part(*id);
                let r = Rect::from_min_size(far + vec2(r.x, r.y), vec2(r.w, r.h));
                if w.key(*id).is_none() {
                    lu.painter().rect_filled(r, t.round_small(), t.c.inset);
                    continue;
                }
                let path = paths.iter().find(|x| x.0 == *id).map_or("", |x| x.1.as_str());
                let one = lu.scope_builder(UiBuilder::new().id_salt(("slot", *id)).max_rect(Rect::from_min_size(r.min, vec2(r.width(), 4000.0))).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
                    ui.set_width(r.width());
                    files::slot(ui, &p, path, &mut b, &Map::new());
                });
                sizes.push((w.key(*id).unwrap().to_string(), draw::natural(ui, &p), one.response.rect.height()));
            }
            if w.measured(&sizes) {
                ui.ctx().request_discard("a slot is higher");
            }
        } else if let Some(l) = &lay {
            draw::radial(&mut lu, l, far, m.upright, &mut b);
        }
        ui.ctx().transform_layer_shapes(layer, to);
        let top = Painter::new(ui.ctx().clone(), layer, all);
        // What the mouse does.
        let (mouse, left, right, mods, time, grave) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down(), i.pointer.secondary_down(), i.modifiers, i.time, false));
        let grave = grave || metalcore::vkc0(ui.ctx());
        metalcore::pan::mine(ui, all);
        let holds = e.hand.held.is_some() || e.taken.is_some();
        let over = resp.contains_pointer() || holds;
        let p = mouse.filter(|_| over).map(|p| ((p - at) / k).to_pos2());
        let mut done: Option<Menu> = None;
        let mut on_slot: Option<String> = None;
        let mut hot = false;
        if standard {
            let was = e.hand.before_drag().cloned();
            let held = matches!(e.hand.held, Some(tmec::Held::Line { .. } | tmec::Held::Border { .. }));
            let w = &mut e.tower.as_mut().unwrap().1;
            let (x, y) = p.map_or((-9999.0, -9999.0), |p| (p.x, p.y));
            let see = Rect::from_min_max(((all.min - at) / k).to_pos2(), ((all.max - at) / k).to_pos2());
            e.hand.room = Some(tmec::Rect::new(see.min.x, see.min.y, see.width(), see.height()));
            let mo = Mouse { x, y, left: left && over, right: right && over, ctrl: mods.ctrl, vkc0: grave, k, time };
            let op = e.hand.step(&w.s, mo);
            let released = held && e.hand.held.is_none();
            let mut new = None;
            match op {
                Some(op @ (Op::Move { .. } | Op::Resize { .. })) => {
                    if let Some(mut from) = was && from.apply(&op).is_ok() {
                        if let Op::Resize { .. } = op {
                            m.width = Some(from.w.round() as f64);
                        }
                        w.s = from;
                        e.draft = Some(m.clone());
                        ui.ctx().request_repaint();
                    }
                }
                Some(Op::Fill { slot, with }) => {
                    let path = paths.iter().find(|x| x.0 == slot).map(|x| x.1.clone()).unwrap_or_default();
                    e.slot = path;
                    e.more.clear();
                    match with.as_deref() {
                        Some("category") => { fill(&mut m, &e.slot, &Load { kind: "category".into(), text: "Category".into(), icon: "bookmark".into(), ..Default::default() }); done = Some(m.clone()); }
                        Some("automenu") => { fill(&mut m, &e.slot, &Load { kind: "automenu".into(), items: vec!["umodo:apps".into()], ..Default::default() }); done = Some(m.clone()); }
                        Some("hotkey") => { fill(&mut m, &e.slot, &Load { kind: "hotkey".into(), ..Default::default() }); done = Some(m.clone()); }
                        Some(_) => cx.say(Say::Section { area, name: "add".into(), show: Some(true) }),
                        None => {}
                    }
                }
                Some(op) => match w.apply(&op) {
                    Ok(n) => {
                        new = n;
                        let (layout, ids) = w.write();
                        m.layout = Some(layout);
                        if m.width.is_some() {
                            m.width = Some(w.s.w.round() as f64);
                        }
                        if let Some(p) = n.and_then(|n| ids.iter().find(|x| x.0 == n)) {
                            e.slot = p.1.clone();
                            e.more.clear();
                        }
                        done = Some(m.clone());
                    }
                    Err(s) => cx.toast("circle-alert", s),
                },
                None => {}
            }
            if released {
                m.layout = Some(w.write().0);
                done = Some(m.clone());
            }
            if new.is_some() {
                e.hand.near = None;
            }
            hot = e.hand.over(&w.s, &placed, &mo).is_some() || e.hand.menu.is_some();
            on_slot = placed.slot_at(x, y).and_then(|id| paths.iter().find(|x| x.0 == id)).map(|x| x.1.clone());
            // What is chosen, what is under the mouse, and the bullets.
            let v = tiles::View { at, k };
            for (n, s) in std::iter::once(&e.slot).chain(&e.more).enumerate() {
                if let Some((id, _)) = paths.iter().find(|x| x.1 == *s) {
                    let r = v.r(placed.slot(*id));
                    top.rect_stroke(r, t.round_small(), Stroke::new(if n == 0 { 2.0 } else { 1.5 }, if n == 0 { t.c.accent } else { t.c.accent.gamma_multiply(0.6) }), StrokeKind::Outside);
                }
            }
            tiles::doing(&top, &t, v, &w.s, &placed, &e.hand, (x, y), mods.ctrl);
            if let Some(tmec::Grip::Line(l)) = e.hand.over(&w.s, &placed, &mo).map(|h| h.grip) {
                ui.ctx().set_cursor_icon(if l.axis == tmec::Axis::Vertical { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::ResizeVertical });
            }
        } else if let Some(l) = &lay {
            let pressed = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.secondary_pressed()));
            if let Some(tk) = &e.taken {
                if let Some(p) = p {
                    m = round::drag(&tk.menu, &tk.lay, tk.edge, tk.from, p);
                }
                if left || right {
                    e.draft = Some(m.clone());
                    ui.ctx().request_repaint();
                } else {
                    done = Some(m.clone());
                    e.taken = None;
                }
                hot = true;
            } else if let Some(p) = p {
                let under = l.slots.iter().find(|s| s.shape.has(p)).map(|s| draw::slot_of(&s.path).to_string());
                let mut dots = if e.hand.bullets { round::dots(&m, l, &e.on) } else { vec![] };
                let near = |d: &round::Dot| d.at.distance(p) * k;
                let mut best = dots.iter().enumerate().filter(|(_, d)| near(d) < 12.0).min_by(|a, b| near(a.1).total_cmp(&near(b.1))).map(|x| x.0);
                if e.hand.bullets && best.is_none() && under.as_ref().is_some_and(|u| *u != e.on && u != "/center") {
                    e.on = under.clone().unwrap();
                    dots = round::dots(&m, l, &e.on);
                    best = None;
                }
                let edge = if best.is_none() { round::rim(&m, l, p, right || !mods.ctrl && e.hand.bullets) } else { None };
                if let Some(n) = best {
                    hot = true;
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    let d = dots[n];
                    ui.interact(Rect::from_center_size(at + d.at.to_vec2() * k, Vec2::splat(22.0)), ui.scope_id().with("dot"), Sense::hover()).tip(d.tip);
                    if ui.input(|i| i.pointer.primary_released()) && resp.clicked() {
                        if let Some(s) = round::act(&mut m, d.act) {
                            e.slot = round::path(&m, s);
                            e.on = e.slot.clone();
                            e.more.clear();
                        }
                        done = Some(m.clone());
                    }
                } else if let Some(x) = edge {
                    hot = true;
                    let d = p.to_vec2();
                    let across = matches!(x, Rim::Center | Rim::Ring(_));
                    let dir = if across { d } else { d.rot90() };
                    ui.ctx().set_cursor_icon(match x { Rim::Face { .. } => egui::CursorIcon::ResizeVertical, _ if dir.x.abs() > 2.4 * dir.y.abs() => egui::CursorIcon::ResizeHorizontal, _ if dir.y.abs() > 2.4 * dir.x.abs() => egui::CursorIcon::ResizeVertical, _ if dir.x * dir.y > 0.0 => egui::CursorIcon::ResizeNwSe, _ => egui::CursorIcon::ResizeNeSw });
                    if pressed.0 || pressed.1 {
                        e.taken = Some(Taken { edge: x, from: p, menu: m.clone(), lay: l.clone() });
                    }
                }
                // The wheel goes on to what an automenu has no room for.
                if let Some(s) = under.as_ref().and_then(|u| l.scrolls.iter().find(|s| s.path == *u)) && !ui.input(|i| i.key_down(Key::R)) {
                    let by = ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta));
                    if by != Vec2::ZERO {
                        s.wheel(ui.ctx(), by.x + by.y);
                    }
                }
                on_slot = under;
                // Bright near the mouse only, as the edges of all that is tiled.
                if e.taken.is_none() && let Some(x) = edge {
                    edge_line(&top, &t, l, x, at, k);
                }
                for (n, d) in dots.iter().enumerate() {
                    let level = [Level::Slot, Level::Pane, Level::Box][d.level as usize];
                    tiles::turned_bullet(&top, &t, at + d.at.to_vec2() * k, level, (d.level > 0).then_some(Vec2::angled(d.out)), best == Some(n));
                }
            } else if e.hand.bullets {
                for d in round::dots(&m, l, &e.on) {
                    tiles::turned_bullet(&top, &t, at + d.at.to_vec2() * k, [Level::Slot, Level::Pane, Level::Box][d.level as usize], (d.level > 0).then_some(Vec2::angled(d.out)), false);
                }
            }
            for (n, s) in std::iter::once(&e.slot).chain(&e.more).enumerate() {
                for x in l.slots.iter().filter(|x| draw::slot_of(&x.path) == s) {
                    let mut o: Vec<Pos2> = x.shape.outline(0.0).into_iter().map(|q| at + q.to_vec2() * k).collect();
                    o.push(o[0]);
                    top.add(egui::Shape::line(o, Stroke::new(if n == 0 { 2.0 } else { 1.5 }, if n == 0 { t.c.accent } else { t.c.accent.gamma_multiply(0.6) })));
                }
            }
        }
        // Something is carried over it.
        let load = cx.over(&resp, LOADS).cloned();
        if let (Some(l), Some(s)) = (&load, &on_slot) {
            if let Some(r) = slot_shape(standard, s, &placed, &paths, lay.as_ref(), at, k) {
                let mut r = r;
                r.push(r[0]);
                top.add(egui::Shape::line(r, Stroke::new(3.0, t.c.accent_light)));
            }
            if cx.dropped(&resp, LOADS).is_some() {
                e.slot = s.clone();
                if fill(&mut m, s, l) {
                    done = Some(m.clone());
                }
            }
        }
        // A click chooses a slot.
        if resp.clicked() && !hot && done.is_none() {
            let p = p.unwrap_or_default();
            let s = on_slot.clone().or_else(|| (!standard && p.to_vec2().length() < lay.as_ref().map_or(0.0, |l| l.center)).then(|| "/center".to_string()));
            if s.as_deref() == Some("/center") && m.center.is_none() {
                m.center = Some(Part::default());
                done = Some(m.clone());
            }
            match s {
                Some(s) if mods.ctrl && s != e.slot => if e.more.contains(&s) { e.more.retain(|x| *x != s) } else { e.more.push(std::mem::replace(&mut e.slot, s)) },
                Some(s) if mods.shift && !e.slot.is_empty() => {
                    let all: Vec<String> = slots(&m).into_iter().map(|x| x.0).collect();
                    if let (Some(a), Some(b)) = (all.iter().position(|x| *x == e.slot), all.iter().position(|x| *x == s)) {
                        e.more = all[a.min(b)..=a.max(b)].iter().filter(|x| **x != e.slot).cloned().collect();
                    }
                }
                Some(s) => { e.slot = s; e.more.clear() }
                None => e.more.clear(),
            }
        }
        if resp.double_clicked() && !hot && on_slot.is_some() {
            cx.say(Say::Section { area, name: "item".into(), show: Some(true) });
            self.go = "title";
        }
        // R and the wheel turn a radial menu.
        if !standard && over && ui.input(|i| i.key_down(Key::R)) {
            let d = ui.input(|i| i.smooth_scroll_delta().y);
            if d != 0.0 {
                e.turned += d;
                let steps = (e.turned / 30.0).trunc();
                if steps != 0.0 {
                    e.turned -= steps * 30.0;
                    m.turn = Some((m.turn.unwrap_or(0.0) + steps as f64 * 5.0).rem_euclid(360.0)).filter(|a| *a != 0.0);
                    done = Some(m.clone());
                }
            }
        }
        // How it lies on the screen, small, in a corner.
        if e.mode != Mode::Screen && all.width() > 380.0 && all.height() > 260.0 {
            let w = 132.0;
            let f = Rect::from_min_size(all.max - vec2(w + 12.0, w * mon.y / mon.x + 12.0), vec2(w, w * mon.y / mon.x));
            let q = w / mon.x;
            let r = Rect::from_min_size(place(f, q), size * q);
            top.rect(f, 3.0, t.c.panel, Stroke::new(1.0, t.c.border_strong), StrokeKind::Outside);
            let c = theme::mix(t.c.panel, t.c.accent, 0.45);
            if standard { top.rect_filled(r, 1.0, c); } else { top.circle_filled(r.center(), r.width().max(r.height()) / 2.0, c); }
            if ui.interact(f, ui.scope_id().with("mini"), Sense::click()).tip("How large it is on your screen, and where it opens. A click shows it larger").clicked() {
                e.mode = Mode::Screen;
            }
        }
        e.at = Some((at, k));
        let tiling = e.hand.bullets;
        let name = e.menu.clone();
        self.eds.insert(area, e);
        // Written, and then the same surface goes on, so that nothing loses its place.
        if let Some(m) = done {
            self.keep(cx, &file, m);
            let new = c.menus.get(&name);
            if let Some(e) = self.eds.get_mut(&area) {
                e.draft = None;
                if let (Some((doc, w)), Some(n)) = (&mut e.tower, new) {
                    if n.doc.layout.as_ref() == Some(&w.write().0) {
                        *doc = n.doc;
                    }
                }
            }
            ui.ctx().request_repaint();
        }
        if !tiling {
            pop::context_menu(&resp, |ui| self.slot_menu(ui, cx, area, on_slot.as_deref()));
        } else if !standard && resp.secondary_clicked() {
            pop::context_menu(&resp, |ui| self.slot_menu(ui, cx, area, on_slot.as_deref()));
        }
        if resp.contains_pointer() {
            cx.context(&format!("menus:over:{}", if on_slot.as_deref() == Some("/center") { "center" } else if on_slot.is_some() { "slot" } else { "nothing" }));
        }
        cx.context(&format!("menus:type:{}", json!(type_of(&file.doc).0).as_str().unwrap_or("")));
        if v.focus && tiling {
            cx.context("menus:tiling");
        }
    }

    fn slot_menu(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area, on: Option<&str>) {
        // The slot under the mouse when it was opened is the one that is meant.
        if ui.input(|i| i.pointer.secondary_released()) && let (Some(s), Some(e)) = (on, self.eds.get_mut(&area)) && s != e.slot && !e.more.iter().any(|x| x == s) {
            e.slot = s.into();
            e.more.clear();
        }
        let radial = self.now(area).is_some_and(|n| type_of(&n.1).0 != MenuType::Standard);
        let line = self.now(area).and_then(|n| match round::spot(&n.2) { Some(Spot::Slot(l, _)) => Some(l), _ => None });
        let mut go = |ui: &mut Ui, icon: &str, text: &str, hot: &str, what: &str| {
            if pop::menu_item(ui, icon, text, hot).clicked() {
                cx.run(crate::menus::NAME, what, Value::Null);
            }
        };
        go(ui, "plus", "Add something…", "Shift+A", "add");
        go(ui, "eraser", "Empty it", "X", "empty");
        pop::menu_line(ui);
        go(ui, "copy", "Copy", "Ctrl+C", "copy");
        go(ui, "scissors", "Cut", "Ctrl+X", "cut");
        go(ui, "clipboard-paste", "Paste", "Ctrl+V", "paste");
        pop::menu_line(ui);
        go(ui, "trash-2", "Take the slot out", "Delete", "take-out");
        if radial && let Some(l) = line {
            let (band, group) = match l { round::Line::Step { .. } => ("step", "face"), round::Line::Head { .. } => ("head", "pie"), round::Line::Ray { .. } => ("ray", "pie"), round::Line::Curve { .. } => ("curve", "slice") };
            go(ui, "trash-2", &format!("Take the {band} out"), "", "take-out-band");
            go(ui, "trash-2", &format!("Take the {group} out"), "", "take-out-group");
            if band == "curve" {
                go(ui, "chart-pie", "Make it a slice", "", "slice");
            }
        }
        pop::menu_line(ui);
        go(ui, "equal", "All slots of this band alike", "E", "even");
        go(ui, "fold-horizontal", "Each slot as large as its item", "F", "fit");
    }

    /// While no menu is chosen: all of them, to choose one.
    fn none(&mut self, ui: &mut Ui, cx: &mut Cx, area: Area) {
        let t = th(ui);
        let l: Vec<MenuFile> = core().menus.all.read().unwrap().clone();
        ui.strong_text("Which menu?");
        ui.add_space(6.0);
        flow::scroll_y(ui, "none", |ui| {
            let mut chosen = None;
            Flow::new(170.0, 130.0).show(ui, l.len(), |ui, n| {
                let m = &l[n];
                let r = ui.available_rect_before_wrap().shrink(3.0);
                let resp = ui.interact(r, ui.scope_id().with(("menu", &m.name)), Sense::click()).tip(m.doc.head.about.clone().unwrap_or_default());
                ui.painter().rect(r, t.round(), if resp.hovered() { t.c.hover } else { t.c.raised }, Stroke::new(1.0, t.c.border), StrokeKind::Inside);
                if let Some(p) = self.pics.get(m) && let Some(tx) = kit::texture(ui, &p.to_string_lossy(), 160.0) {
                    let q = Rect::from_min_max(r.min + vec2(6.0, 6.0), r.max - vec2(6.0, 24.0));
                    let s = tx.size_vec2();
                    let s = s * (q.width() / s.x).min(q.height() / s.y).min(1.0);
                    ui.painter().image(tx.id(), Rect::from_center_size(q.center(), s), Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), egui::Color32::WHITE);
                }
                let line = Rect::from_min_max(pos2(r.min.x + 6.0, r.max.y - 22.0), r.max - vec2(6.0, 4.0));
                icons::paint(ui.painter(), pos2(line.min.x + 7.0, line.center().y), &m.icon, 14.0, t.c.text_2);
                put(ui.painter(), line.with_min_x(line.min.x + 19.0), widgets::draw::line(ui, &m.title, t.font(), t.c.text, line.width() - 20.0), t.c.text);
                if resp.clicked() {
                    chosen = Some(m.name.clone());
                }
            });
            if let Some(n) = chosen {
                self.choose(cx, area, &n);
            }
        });
    }

    // ----- the shelf ----------------------------------------------------------------------------------------

    fn shelf(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let area = v.area;
        let c = core();
        let name = self.eds.get(&area).map_or(String::new(), |e| e.menu.clone());
        let wide = ui.available_width();
        let tight = wide < 860.0;
        let narrow = wide < 700.0;
        v.first_row(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let all = || c.menus.all.read().unwrap().iter().map(|m| (format!("{}.umenu", m.name), m.title.clone(), m.icon.clone(), if m.from.is_empty() { "Yours".to_string() } else { kit::who(&m.from).0 })).collect::<Vec<_>>();
            let now = if name.is_empty() { String::new() } else { format!("{name}.umenu") };
            if let Some(n) = kit::picker(ui, "menu", &now, "Choose a menu", if narrow { 126.0 } else { 170.0 }, all) {
                self.choose(cx, area, n.trim_end_matches(".umenu"));
            }
            if !name.is_empty() && ui.add(Btn::new(if tight { "" } else { "Try it" }).icon("play").main().tip("Opens it as its hotkey would").hot("Ctrl+Enter")).clicked() {
                self.try_it(&name);
            }
            if let Some((_, m, slot)) = self.now(area).filter(|_| !name.is_empty()) {
                let l = slots(&m);
                let at = l.iter().position(|s| s.0 == slot);
                let (text, icon) = at.map_or(("No item".into(), "square-dashed".into()), |n| say_part(&l[n].1));
                let b = ui.add(Btn::new(text).icon(icon).left().wide(if narrow { 106.0 } else { 150.0 }).arrow().tip("The chosen item"));
                pop::menu(&b, |ui| {
                    egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                        let mut group = String::new();
                        for (p, s) in &l {
                            let g = band_title(p);
                            if g != group {
                                pop::menu_title(ui, &g);
                                group = g;
                            }
                            let (text, icon) = say_part(s);
                            if pop::menu_item(ui, &icon, &text, "").clicked() && let Some(e) = self.eds.get_mut(&area) {
                                e.slot = p.clone();
                                e.more.clear();
                            }
                        }
                    });
                });
            }
            let b = ui.add(Btn::new(if tight { "" } else { "New menu" }).icon("plus").tip("Another menu").hot("Ctrl+Alt+N"));
            pop::menu(&b, |ui| {
                for (k, title, icon, tip) in TYPES {
                    if pop::menu_item(ui, icon, title, "").tip(*tip).clicked() {
                        self.new_one(cx, area, *k, None);
                    }
                }
                if let Some(f) = c.menus.get(&name) {
                    pop::menu_line(ui);
                    if pop::menu_item(ui, "copy", "A copy of this one", "").clicked() {
                        self.new_one(cx, area, type_of(&f.doc).0, Some(f));
                    }
                }
            });
            if name.is_empty() {
                return;
            }
            let Some(e) = self.eds.get_mut(&area) else { return };
            ui.div();
            toggle::segments(ui, &mut e.mode, &[(Mode::Screen, "monitor", if tight { "" } else { "Screen" }, "Where it opens on the screen `F3`"), (Mode::Real, "scan", if tight { "" } else { "Real" }, "In its real size `F4`"), (Mode::Fit, "maximize", if tight { "" } else { "Fit" }, "As large as fits here `F5`")]);
            ui.div();
            ui.lit(&mut e.hand.bullets, "layout-dashboard", if tight { "" } else { "Tiling mode" }, "Bullets add and split slots, panes and groups `Shift`");
            let on = !e.slot.is_empty();
            ui.only_if(on, |ui| {
                if ui.ico("equal", "All slots of this band alike `E`").clicked() {
                    cx.run(NAME, "even", Value::Null);
                }
                if ui.ico("fold-horizontal", "Each slot as large as its item `F`").clicked() {
                    cx.run(NAME, "fit", Value::Null);
                }
            });
            ui.div();
            let under = e.under.clone();
            let b = ui.add(Btn::new("").icon("layers").on(!under.is_empty()).tip("Shows another menu under this one, to line them up"));
            let mut to = None;
            pop::menu(&b, |ui| {
                if pop::menu_check(ui, under.is_empty(), "None", "").clicked() {
                    to = Some(String::new());
                }
                for m in c.menus.all.read().unwrap().iter().filter(|m| m.name != name) {
                    if pop::menu_check(ui, under == m.name, &m.title, "").clicked() {
                        to = Some(m.name.clone());
                    }
                }
            });
            if let Some(u) = to && let Some(e) = self.eds.get_mut(&area) {
                e.under = u;
            }
        });
    }
}

/// Which band a slot is in, for the list of items.
fn band_title(path: &str) -> String {
    match round::spot(path) {
        Some(Spot::Center) => "Center".into(),
        Some(Spot::Slot(l, _)) => match l {
            round::Line::Step { left, face, step } => format!("{}, face {}, step {}", if left { "Left" } else { "Right" }, face + 1, step + 1),
            round::Line::Head { pie, head } => format!("Pie {}, head {}", pie + 1, head + 1),
            round::Line::Ray { pie, ray } => format!("Pie {}, ray {}", pie + 1, ray + 1),
            round::Line::Curve { ring, curve } => format!("Ring {}, curve {}", ring + 1, curve + 1),
        },
        None => String::new(),
    }
}

/// The outline of a slot on the screen.
fn slot_shape(standard: bool, path: &str, placed: &tmec::Placed, paths: &[(tmec::Id, String)], l: Option<&Radial>, at: Pos2, k: f32) -> Option<Vec<Pos2>> {
    if standard {
        let id = paths.iter().find(|x| x.1 == path)?.0;
        let r = tiles::View { at, k }.r(placed.slot(id));
        return Some(vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()]);
    }
    l?.slots.iter().find(|s| s.path == path).map(|s| s.shape.outline(0.0).into_iter().map(|q| at + q.to_vec2() * k).collect())
}

/// The edge of a radial menu under the mouse.
fn edge_line(p: &Painter, t: &Theme, l: &Radial, e: Rim, at: Pos2, k: f32) {
    use umodo_core::menus::draw::Shape;
    let (c, _) = tiles::color(t, if matches!(e, Rim::Slots(..)) { Level::Slot } else { Level::Pane });
    let pen = Stroke::new(2.0, c);
    let of = |line: round::Line, n: usize| l.slots.iter().find(|s| round::spot(&s.path) == Some(Spot::Slot(line, n))).map(|s| &s.shape);
    let go = |q: Pos2| at + q.to_vec2() * k;
    let radial = |r: [f32; 2], a: f32| p.line_segment([go(draw::polar(Pos2::ZERO, r[0], a)), go(draw::polar(Pos2::ZERO, r[1], a))], pen);
    match e {
        Rim::Center => { p.circle_stroke(at, l.center * k, pen); }
        Rim::Ring(ring) => {
            for s in &l.slots {
                if let (Some(Spot::Slot(round::Line::Curve { ring: r, .. }, _)), Shape::Sector { r: q, a, .. }) = (round::spot(&s.path), &s.shape) && r == ring {
                    let n = 24;
                    p.add(egui::Shape::line((0..=n).map(|i| go(draw::polar(Pos2::ZERO, q[1], a[0] + (a[1] - a[0]) * i as f32 / n as f32))).collect(), pen));
                }
            }
        }
        Rim::Slots(line, n) => match of(line, n) {
            Some(Shape::Sector { r, a, .. }) => { radial(*r, a[1]); }
            Some(Shape::Strip { a, r, side, .. }) => {
                let (u, v) = (vec2(a.cos(), a.sin()), vec2(-a.sin(), a.cos()));
                p.line_segment([go(Pos2::ZERO + u * r[1] + v * side[0]), go(Pos2::ZERO + u * r[1] + v * side[1])], pen);
            }
            Some(Shape::Step { r, left, .. }) => {
                let x = if *left { r.min.x } else { r.max.x };
                p.line_segment([go(pos2(x, r.min.y)), go(pos2(x, r.max.y))], pen);
            }
            _ => {}
        },
        Rim::Curves { ring, a, .. } => {
            let last = l.slots.iter().filter_map(|s| match (round::spot(&s.path), &s.shape) { (Some(Spot::Slot(round::Line::Curve { ring: r, curve }, _)), Shape::Sector { r: q, a: g, .. }) if r == ring && curve == a => Some((*q, g[1])), _ => None }).next_back();
            if let Some((r, a)) = last {
                radial(r, a);
            }
        }
        Rim::Face { left, face } => {
            let r = l.slots.iter().filter_map(|s| match (round::spot(&s.path), &s.shape) { (Some(Spot::Slot(round::Line::Step { left: x, face: f, .. }, _)), Shape::Step { r, .. }) if x == left && f == face => Some(*r), _ => None }).reduce(|a, b| a.union(b));
            if let Some(r) = r {
                p.line_segment([go(pos2(r.min.x, r.max.y + 5.0)), go(pos2(r.max.x, r.max.y + 5.0))], pen);
            }
        }
    }
}

pub const NAME: &str = "menus";

impl App for Menus {
    fn manifest(&self) -> Manifest {
        let mut sections = vec![
            Section::new("shelf", "Menu Shelf", "wrench", "Which menu, and how it is shown").bare(),
            Section::new("add", "Add", "plus", "What can go into a slot. Two clicks put it there, and go to the next empty one").fills(),
            Section::new("item", "Menu Item", "square", "What the chosen slot holds").fills(),
            Section::new("automenu", "Automenu Settings", "wand-sparkles", "What an automenu of the menu finds, and which category each thing belongs to").fills(),
            Section::new("options", "Menu Options", "sliders-horizontal", "The menu as a whole, and all chosen items").fills(),
            Section::new("by-context", "Contexts", "crosshair", "Menus by where their hotkeys work").fills(),
            Section::new("by-folder", "Folders", "folder-tree", "Menus by folder").fills(),
            Section::new("by-tag", "Tags", "tag", "Menus by tag").fills(),
        ];
        sections.extend(umodo_explore::sections());
        let one = |n: &str, t: &str, i: &str, k: &[&str]| Command::new(n, t, i, k).area("editor");
        let mut commands = vec![
            one("up", "Slot above", "arrow-up", &["W", "Up"]).group("Slots"),
            one("left", "Slot at the left", "arrow-left", &["A", "Left"]).group("Slots"),
            one("down", "Slot below", "arrow-down", &["S", "Down"]).group("Slots"),
            one("right", "Slot at the right", "arrow-right", &["D", "Right"]).group("Slots"),
            one("title", "Title of the item", "text-cursor", &["F2", "Enter"]).group("Slots"),
            one("add", "Add something to the slot", "plus", &["Shift+A"]).group("Slots"),
            one("empty", "Empty the slot", "eraser", &["X"]).group("Slots"),
            one("take-out", "Take the slot out", "trash-2", &["Delete"]).group("Slots"),
            one("take-out-band", "Take the band out", "trash-2", &[]).group("Slots").about("The step, ray, head or curve of the chosen slot"),
            one("take-out-group", "Take the group out", "trash-2", &[]).group("Slots").about("The face, pie or slice of the chosen slot"),
            one("slice", "Make a slice", "chart-pie", &[]).group("Slots").about("What is added outside of the chosen curves stays within their edges"),
            one("copy", "Copy", "copy", &["Ctrl+C"]).group("Slots"),
            one("cut", "Cut", "scissors", &["Ctrl+X"]).group("Slots"),
            one("paste", "Paste", "clipboard-paste", &["Ctrl+V"]).group("Slots"),
            one("automenu", "Automenu settings", "wand-sparkles", &["Shift+S"]).group("Slots").about("Shows them: what it finds, its categories, and hotkeys over its items"),
            one("previous", "Previous menu", "chevron-up", &["Alt+W"]).group("Menus"),
            one("next", "Next menu", "chevron-down", &["Alt+S"]).group("Menus"),
            Command::new("new", "New menu", "plus", &["Ctrl+Alt+N"]).group("Menus"),
            one("screen", "Where it opens", "monitor", &["F3"]).group("View"),
            one("real", "Real size", "scan", &["F4"]).group("View"),
            one("as-large", "As large as fits", "maximize", &["F5", "Shift+Z"]).group("View"),
            one("tiling", "Tiling mode", "layout-dashboard", &["T"]).group("View").about("Shows the bullets that add and split. Also with a tap on Shift"),
            one("stop", "Out of tiling mode", "x", &["Esc"]).when("menus:tiling").quiet(),
            one("even", "Slots alike", "equal", &["E"]).group("Tiling"),
            one("fit", "Slots as large as their items", "fold-horizontal", &["F"]).group("Tiling"),
            Command::new("try", "Try it", "play", &["Ctrl+Enter"]).group("Menus").about("Opens the menu as its hotkey would"),
            Command::new("undo", "Take the last change back", "undo-2", &["Ctrl+Z"]).group("Edit"),
            Command::new("redo", "Make it again", "redo-2", &["Ctrl+Y"]).group("Edit"),
        ];
        commands.extend(umodo_explore::commands(&["explore"]));
        let mut contexts = umodo_explore::contexts();
        contexts.extend([
            Context::new("menus:over", "Over a part of a menu", "What the mouse is over in the editor: slot, center or nothing"),
            Context::new("menus:type", "Type of the menu", "The type of the active menu, such as rings"),
            Context::new("menus:tiling", "Tiling a menu", "The bullets of the editor show"),
        ]);
        Manifest {
            kind: AppKind::Core,
            areas: vec![
                AreaKind::new("editor", "Menu Editor", "square-menu", "Builds a menu").panel(Panel::at(Edge::Top).with(Division::bar("shelf"))).up().bare().tiles(),
                umodo_explore::area("explore", "Explore", "layout-grid", "All menus, with their pictures", &[Tree::Folders, Tree::Tags, Tree::Contexts], &[]).up(),
            ],
            panels: vec![
                Panel::at(Edge::Left).with(Division::new(248.0, &["add", "item"]).inactive(&["automenu", "options"])),
                Panel::at(Edge::Right).with(Division::new(196.0, &["by-context"]).inactive(&["by-folder", "by-tag"])),
            ],
            sections,
            commands,
            contexts,
            start: "editor".into(),
            tips: vec!["A tap on Shift shows the bullets: purple for slots, mint for panes and bands, blue for groups.".into(), "Two clicks in Add fill the chosen slot and go to the next empty one.".into(), "R and the wheel turn a radial menu.".into()],
            ..Manifest::new(NAME, "Menus", "square-menu", 160.0, "Builds the menus that hotkeys open")
        }
    }

    fn start(&mut self, cx: &mut Cx) {
        self.pics.wake = Some(cx.waker.clone());
        self.ex.shelve(Some(&core().home.assets("seeks").join("menus")), vec![
            Saved::new("Cards", "gallery-thumbnails", ViewKind::Cards, "", "opens;type").size(190.0).about("A picture of each menu"),
            Saved::new("Table", "table-2", ViewKind::Table, "", "").about("All menus"),
            Saved::new("Without a hotkey", "circle-help", ViewKind::Table, "opens:\"\"", "type;items;of").about("Nothing opens these"),
            Saved::new("Yours", "user", ViewKind::Cards, "of:=Yours", "opens;type").size(190.0).about("Those that you made or changed"),
        ]);
    }

    fn open(&mut self, cx: &mut Cx, a: Area, kind: &str, s: &Value) {
        self.list();
        if kind != "editor" {
            return self.ex.open(a, kind, s);
        }
        let text = |k: &str| s[k].as_str().unwrap_or("").to_string();
        let name = text("menu");
        let mut e = Ed { under: text("under"), slot: text("slot"), mode: match s["mode"].as_str() { Some("screen") => Mode::Screen, Some("fit") => Mode::Fit, _ => Mode::Real }, ..Default::default() };
        e.hand.bullets = s["tiling"] == true;
        let slot = e.slot.clone();
        self.eds.insert(a, e);
        if !name.is_empty() {
            self.choose(cx, a, name.trim_end_matches(".umenu"));
            if let Some(e) = self.eds.get_mut(&a) && !slot.is_empty() {
                e.slot = slot.clone();
                e.on = slot;
            }
        }
        self.last = Some(a);
    }

    fn close(&mut self, _: &mut Cx, a: Area) {
        self.eds.remove(&a);
        self.ex.close(a);
        if self.last == Some(a) {
            self.last = None;
        }
    }

    fn save(&self, a: Area) -> Value {
        match self.eds.get(&a) {
            Some(e) => json!({"menu": e.menu, "slot": e.slot, "under": e.under, "mode": match e.mode { Mode::Screen => "screen", Mode::Real => "real", Mode::Fit => "fit" }}),
            None => self.ex.save(a),
        }
    }

    fn tick(&mut self, cx: &mut Cx) {
        self.list();
        for (area, d) in self.ex.did(cx) {
            self.did(cx, area, d);
        }
    }

    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        match v.section() {
            "" if v.kind == "editor" => self.editor(ui, cx, v),
            "shelf" => self.shelf(ui, cx, v),
            "add" => self.adds(ui, cx, v.area),
            "item" => self.item(ui, cx, v.area),
            "automenu" => self.automenu(ui, cx, v.area),
            "options" => self.options(ui, cx, v.area),
            s @ ("by-context" | "by-folder" | "by-tag") => self.tree(ui, cx, v.area, s),
            _ => { self.ex.view(ui, cx, v); }
        }
    }

    fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        let at = r.area.filter(|a| self.eds.contains_key(a)).or(if r.area.is_some_and(|a| self.ex.get(a).is_some()) { None } else { self.last });
        let c = core();
        match r.command.as_str() {
            "undo" | "redo" => {
                match c.go_back(r.command == "redo") {
                    Some(s) => cx.toast("undo-2", s),
                    None => cx.toast("undo-2", "Nothing to take back"),
                }
                return true;
            }
            "new" if r.args.0["type"].is_string() || at.is_some() => {
                let k = serde_json::from_value(r.args.0["type"].clone()).unwrap_or(MenuType::Standard);
                self.new_one(cx, at.or(r.area).unwrap_or_default(), k, None);
                return true;
            }
            _ => {}
        }
        let Some(area) = at else {
            if r.command == "try" && let Some(i) = self.ex.active(r.area) {
                self.try_it(&i.id);
                return true;
            }
            return self.ex.run(cx, r);
        };
        self.edit(cx, area, &r.command)
    }
}

impl Menus {
    /// Commands of the editor.
    fn edit(&mut self, cx: &mut Cx, area: Area, what: &str) -> bool {
        let Some((file, mut m, slot)) = self.now(area) else { return false };
        let standard = type_of(&m).0 == MenuType::Standard;
        let line = match round::spot(&slot) { Some(Spot::Slot(l, n)) => Some((l, n)), _ => None };
        match what {
            "up" | "down" | "left" | "right" => {
                let to = match what { "up" => vec2(0.0, -1.0), "down" => vec2(0.0, 1.0), "left" => vec2(-1.0, 0.0), _ => vec2(1.0, 0.0) };
                let Some(e) = self.eds.get_mut(&area) else { return false };
                let next = if let Some((_, w)) = e.tower.as_ref().filter(|_| standard) {
                    let (p, l) = (w.place(), w.write().1);
                    let mid = |id| { let r = p.slot(id); pos2(r.center().0, r.center().1) };
                    l.iter().find(|x| x.1 == slot).map(|x| (mid(x.0), p.slot(x.0))).and_then(|(at, from)| {
                        l.iter().filter(|x| x.1 != slot).filter_map(|x| {
                            let (d, r) = (mid(x.0) - at, p.slot(x.0));
                            // Beside it, as far as they overlap; otherwise only by a detour.
                            let lies = if to.x != 0.0 { r.y < from.bottom() - 1.0 && from.y < r.bottom() - 1.0 } else { r.x < from.right() - 1.0 && from.x < r.right() - 1.0 };
                            let along = d.dot(to);
                            (along > 2.0).then(|| (along + if lies { 0.0 } else { 4000.0 } + (d - to * along).length() * 0.3, x.1.clone()))
                        }).min_by(|a, b| a.0.total_cmp(&b.0))
                    }).map(|x| x.1)
                } else {
                    self.radial_lay(cx, area).and_then(|l| round::beside(&l, &slot, to))
                };
                if let (Some(n), Some(e)) = (next, self.eds.get_mut(&area)) {
                    e.slot = n;
                    e.on = e.slot.clone();
                    e.more.clear();
                }
            }
            "title" => {
                cx.say(Say::Section { area, name: "item".into(), show: Some(true) });
                self.go = "title";
            }
            "automenu" => cx.say(Say::Section { area, name: "automenu".into(), show: Some(true) }),
            "add" => {
                cx.say(Say::Section { area, name: "add".into(), show: Some(true) });
                self.go = "add";
            }
            "empty" => self.alter(cx, area, true, |p| *p = Part::default()),
            "take-out" | "take-out-band" | "take-out-group" | "cut" => {
                if what == "cut" {
                    self.copy(area);
                }
                if standard {
                    let Some((_, w)) = self.eds.get_mut(&area).and_then(|e| e.tower.as_mut()) else { return false };
                    let Some(id) = w.write().1.into_iter().find(|x| x.1 == slot).map(|x| x.0) else { return false };
                    let of = if what == "take-out-band" { w.s.pane_of(id).map(Target::Pane) } else { Some(Target::Slot(id)) };
                    let Some(of) = of else { return false };
                    match w.apply(&Op::TakeOut { of }) {
                        Ok(_) => m.layout = Some(w.write().0),
                        Err(e) => { cx.toast("circle-alert", e); return true }
                    }
                } else if slot == "/center" {
                    m.center = None;
                } else if let Some((l, n)) = line {
                    round::take_out(&mut m, match what { "take-out-band" => What::Band(l), "take-out-group" => What::Group(l), _ => What::Slot(l, n) });
                }
                self.keep(cx, &file, m.clone());
                // The one that is there now, or the last one.
                let l = slots(&m);
                if let Some(e) = self.eds.get_mut(&area) {
                    if !l.iter().any(|x| x.0 == e.slot) {
                        let same = l.iter().filter(|x| x.0.starts_with(&e.slot) || e.slot.starts_with(&x.0)).next_back();
                        e.slot = same.or(l.last()).map_or(String::new(), |x| x.0.clone());
                    }
                    e.more.clear();
                    e.on = e.slot.clone();
                }
            }
            "slice" => {
                let more = self.eds.get(&area).map_or(vec![], |e| e.more.clone());
                let l: Vec<(usize, usize)> = std::iter::once(slot).chain(more).filter_map(|p| match round::spot(&p) { Some(Spot::Slot(round::Line::Curve { ring, curve }, _)) => Some((ring, curve)), _ => None }).collect();
                let Some(ring) = l.first().map(|x| x.0) else { cx.toast("chart-pie", "Only the curves of a Radial-rings menu can be a slice"); return true };
                let mut c: Vec<usize> = l.iter().filter(|x| x.0 == ring).map(|x| x.1).collect();
                c.sort();
                c.dedup();
                match round::slice(&mut m, ring, &c) {
                    Ok(()) => { self.keep(cx, &file, m); cx.toast("chart-pie", "What you add outside of it stays within its edges"); }
                    Err(e) => cx.toast("circle-alert", e),
                }
            }
            "copy" => { self.copy(area); cx.toast("copy", "Copied"); }
            "paste" => self.paste(cx, area),
            "previous" | "next" => {
                let l: Vec<String> = core().menus.all.read().unwrap().iter().map(|m| m.name.clone()).collect();
                let n = l.iter().position(|x| *x == file.name).unwrap_or(0);
                let to = if what == "next" { (n + 1) % l.len() } else { (n + l.len() - 1) % l.len() };
                self.choose(cx, area, &l[to].clone());
            }
            "screen" | "real" | "as-large" | "tiling" | "stop" => {
                let Some(e) = self.eds.get_mut(&area) else { return false };
                match what {
                    "screen" => e.mode = Mode::Screen,
                    "real" => e.mode = Mode::Real,
                    "as-large" => e.mode = Mode::Fit,
                    "tiling" => { e.hand.bullets = !e.hand.bullets; e.on = e.slot.clone(); }
                    _ => e.hand.bullets = false,
                }
            }
            "even" | "fit" => {
                let fit = what == "fit";
                if let Some((l, _)) = line {
                    let mut s = round::get(&m, l).unwrap_or_default();
                    s.widths.clear();
                    s.fit = fit;
                    round::put(&mut m, l, s);
                } else if standard {
                    let Some((_, w)) = self.eds.get_mut(&area).and_then(|e| e.tower.as_mut()) else { return false };
                    let Some(pane) = w.write().1.into_iter().find(|x| x.1 == slot).and_then(|x| w.s.pane_of(x.0)) else { return false };
                    if let Err(e) = w.apply(&Op::Size { pane, sizing: if fit { tmec::Sizing::Fit } else { tmec::Sizing::Even } }) {
                        cx.toast("circle-alert", e);
                        return true;
                    }
                    m.layout = Some(w.write().0);
                }
                self.keep(cx, &file, m);
            }
            "try" => self.try_it(&file.name),
            _ => return false,
        }
        true
    }

    /// The layout of the menu as it was drawn last.
    fn radial_lay(&mut self, _: &mut Cx, area: Area) -> Option<Radial> {
        let (_, m, _) = self.now(area)?;
        // Without a window to ask, the sizes of letters come from a small one of its own.
        let ctx = egui::Context::default();
        th_of().apply(&ctx);
        let mut out = None;
        let _ = ctx.run_ui(Default::default(), |ui| {
            let mut b = Show { menu: &m, icons: &mut self.icons, slot: "" };
            out = Some(draw::lay(ui, &m, &mut b));
        });
        out
    }

    fn copy(&mut self, area: Area) {
        let Some((_, m, slot)) = self.now(area) else { return };
        let Some(e) = self.eds.get(&area) else { return };
        if let Some((_, w)) = e.tower.as_ref().filter(|_| type_of(&m).0 == MenuType::Standard) && let Some((id, _)) = w.write().1.into_iter().find(|x| x.1 == slot) {
            self.clip = Some(Clip::Tower(Arc::new(tmec::Clip { of: Target::Slot(id), from: w.s.clone(), cut: false }), w.parts.clone()));
            return;
        }
        self.clip = Some(Clip::Slots(std::iter::once(&slot).chain(&e.more).filter_map(|p| part_at(&m, p)).collect()));
    }

    fn paste(&mut self, cx: &mut Cx, area: Area) {
        let Some((file, mut m, slot)) = self.now(area) else { return };
        let standard = type_of(&m).0 == MenuType::Standard;
        match self.clip.clone() {
            None => return cx.toast("clipboard", "Nothing was copied in here yet"),
            Some(Clip::Tower(clip, parts)) if standard => {
                let Some((_, w)) = self.eds.get_mut(&area).and_then(|e| e.tower.as_mut()) else { return };
                let Some((id, _)) = w.write().1.into_iter().find(|x| x.1 == slot) else { return };
                let clip = Arc::new(w.lend(&parts, &clip));
                if let Err(e) = w.apply(&Op::Paste { into: Target::Slot(id), clip }) {
                    return cx.toast("circle-alert", e);
                }
                m.layout = Some(w.write().0);
            }
            Some(c) => {
                let l = match c {
                    Clip::Slots(l) => l,
                    Clip::Tower(c, parts) => match c.of {
                        Target::Slot(id) => c.from.slot.get(&id).and_then(|s| match &s.holds { tmec::Holds::Content(k) => parts.get(k).cloned(), _ => None }).into_iter().collect(),
                        _ => vec![],
                    },
                };
                let all: Vec<String> = slots(&m).into_iter().map(|x| x.0).collect();
                let at = all.iter().position(|x| *x == slot).unwrap_or(0);
                for (p, s) in all[at..].iter().zip(&l) {
                    put_part(&mut m, p, s);
                }
            }
        }
        self.keep(cx, &file, m);
    }

    fn did(&mut self, cx: &mut Cx, area: Area, d: Did) {
        let c = core();
        match d {
            Did::Open(i, _) => cx.open("editor", How::Best, Some(area), json!({"menu": i.id})),
            Did::Set(ids, info, v) => for id in ids {
                let Some(f) = c.menus.get(&id) else { continue };
                let mut m = (*f.doc).clone();
                match info.as_str() {
                    "title" => m.head.title = v.as_str().map(str::to_string),
                    "about" => m.head.about = v.as_str().map(str::to_string).filter(|s| !s.is_empty()),
                    "tags" => m.head.tags = serde_json::from_value(v.clone()).unwrap_or_default(),
                    k => m.head.infos.put(k, v.clone()),
                }
                self.keep(cx, &f, m);
            },
            Did::Move(ids, tree, to, _) => for id in ids {
                let Some(f) = c.menus.get(&id) else { continue };
                let mut m = (*f.doc).clone();
                match tree {
                    Tree::Folders => m.head.infos.put("folder", to.clone()),
                    _ => if !m.head.tags.contains(&to) { m.head.tags.push(to.clone()) },
                }
                self.keep(cx, &f, m);
            },
            Did::NewFolder(Tree::Folders, p) => self.list.borrow_mut().folders.push(umodo_explore::Fold { path: p, ..Default::default() }),
            Did::Act(n, l) => {
                let l: Vec<MenuFile> = l.iter().filter_map(|i| c.menus.get(&i.id)).collect();
                match n.as_str() {
                    "new" => self.new_one(cx, area, MenuType::Standard, None),
                    "try" => if let Some(f) = l.first() { self.try_it(&f.name) },
                    "show" => if let Some(f) = l.first() { let _ = c.sys.show(&f.path); },
                    "duplicate" => for f in l { self.new_one(cx, area, type_of(&f.doc).0, Some(f)) },
                    "delete" => {
                        let l: Vec<MenuFile> = l.into_iter().filter(|f| f.from.is_empty()).collect();
                        if l.is_empty() {
                            return cx.toast("circle-alert", "What comes with Umodo can't be deleted, only changed");
                        }
                        c.step("The menus are back", &l.iter().map(|f| f.path.clone()).collect::<Vec<_>>());
                        for f in &l {
                            if let Err(e) = c.throw_away(&f.path) {
                                cx.toast("circle-alert", e);
                            }
                        }
                        c.reload();
                        cx.undo_toast("trash-2", format!("{} deleted", l.len()), "undo", Value::Null);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

/// The theme as the core has it, for what is laid out without a window.
fn th_of() -> Arc<Theme> {
    Arc::new(umodo_host::host::theme(&umodo_core::services::look(core())))
}

/// Slots as large as their items, or alike: what the file says of the band of a slot.
pub fn sizes_of(m: &Menu, path: &str) -> Option<Sizes> {
    match round::spot(path) {
        Some(Spot::Slot(l, _)) => round::get(m, l).and_then(|s| s.fit.then_some(Sizes::Fit)),
        _ => None,
    }
}
