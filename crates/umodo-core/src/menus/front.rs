//! Menus in front of all programs. They never take the keyboard from the program below: the keys that belong to a menu
//! are caught before they get there. Each menu is a picture of its own, drawn without the GPU, so it is there at once.

use super::draw::{self, Radial};
use super::{Ask, Holds, MenuFile, MenuKeys, Slot as Over};
use crate::core::Core;
use crate::lasts::Lasts;
use crate::pictures::Icons;
use bindcore::{Code, Fire, Phase};
use egui::{Color32, ColorImage, Context, Event, PointerButton, Pos2, RawInput, Rect, TextureHandle, Ui, Vec2, pos2, vec2};
use metalcore::files::{Behind, part_for, thing_map};
use metalcore::render::Raster;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use umodo_formats::types::common::Things;
use umodo_formats::types::doo::Keys as KeySet;
use umodo_formats::types::menu::{At, Category, Menu, MenuType, Thing};
use umodo_formats::types::metal::{Control, Menulet, More, Part, Tiles};
use umodo_formats::types::run::{Call, Does, Hotkey};

/// A picture in front of everything.
pub trait Overlay {
    /// Premultiplied, with its left top corner at a pixel of the screen.
    fn show(&mut self, img: &ColorImage, at: (i32, i32));
    fn hide(&mut self);
    fn id(&self) -> isize;
}

/// What the system does for menus.
pub trait Stand {
    fn overlay(&mut self) -> Result<Box<dyn Overlay>, String>;
    /// What is on the screen there.
    fn behind(&mut self, _rect: [i32; 4]) -> Option<ColorImage> {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Happened {
    /// In pixels of the overlay.
    Move(f32, f32),
    Leave,
    Button(PointerButton, bool),
    Wheel(f32),
}

/// A slot of a menu that is open.
#[derive(Clone)]
struct Drawn {
    path: String,
    rect: Rect,
    part: Part,
    /// What the thing that it was made of says about itself.
    with: Map<String, Value>,
}

/// So long a menu looks again whether something has changed, after something in it was done that left it open.
const WATCH: Duration = Duration::from_millis(1500);

/// A menu that is open.
struct Open {
    file: MenuFile,
    with: Map<String, Value>,
    window: Box<dyn Overlay>,
    ctx: Context,
    raster: Raster,
    icons: Icons,
    scale: f32,
    /// Where its left top corner is, in pixels.
    at: (i32, i32),
    size: Vec2,
    /// For radial menus: how far its center is from its corner.
    center: Vec2,
    events: Vec<Event>,
    mouse: Option<Pos2>,
    marked: Option<String>,
    slots: Vec<Drawn>,
    /// Its automenus that have more than there is room for.
    scrolls: Vec<draw::Scroll>,
    /// The slot that the mouse is over.
    over: Option<String>,
    /// It is drawn anew again and again until then.
    watch: Option<Instant>,
    back: Option<TextureHandle>,
    /// The menu that opened it, and the slot.
    parent: Option<(isize, Rect)>,
    again: Option<Instant>,
    /// Attached to its parent, and gone with the mouse.
    hover: bool,
}

pub struct Front {
    core: Arc<Core>,
    stand: Box<dyn Stand>,
    open: Vec<Open>,
    /// Closed ones, to be used again: a new one takes some milliseconds longer.
    spare: Vec<(Box<dyn Overlay>, Context, Raster, Icons)>,
    values: BTreeMap<String, Value>,
    /// The hotkeys that the menus have now.
    keys: Vec<(Hotkey, Holds)>,
    lasts: Lasts,
    since: Instant,
    /// How long the last menu took from being asked for until it was there.
    pub took: Duration,
}

/// What came of drawing a menu once.
#[derive(Default)]
struct Done {
    run: Vec<(Does, Map<String, Value>, bool)>,
    menu: Vec<(Menulet, Rect)>,
    slots: Vec<Drawn>,
    over: Option<String>,
}

struct Of<'a> {
    core: &'a Arc<Core>,
    file: &'a MenuFile,
    with: &'a Map<String, Value>,
    values: &'a mut BTreeMap<String, Value>,
    icons: &'a mut Icons,
    marked: Option<&'a str>,
    done: Done,
}

impl Of<'_> {
    fn key(&self, name: &str) -> String {
        format!("{}/{name}", self.file.name)
    }
}

/// An automenu of a menu by its name there, or by its own name.
fn auto_of(m: &Menu, name: &str) -> (String, Map<String, Value>, Option<umodo_formats::types::menu::Auto>) {
    match m.autos.good().find(|a| a.auto == name) {
        Some(a) => {
            let (n, w) = match &a.runs {
                Does::Doo(n) => (n.clone(), Map::new()),
                Does::With(c) => match (&c.doo, &c.seek) { (Some(d), _) => (d.clone(), c.with.clone()), (None, Some(s)) => ("umodo:seek".into(), [("seek".to_string(), json!(s))].into_iter().collect()), _ => (String::new(), Map::new()) },
                Does::Several(_) => (String::new(), Map::new()),
            };
            (n, w, Some(a.clone()))
        }
        None => (name.into(), Map::new(), None),
    }
}

/// What an automenu of a menu finds, in the order that the menu asks for.
pub fn things(core: &Arc<Core>, m: &Menu, name: &str) -> Vec<Thing> {
    let (n, with, auto) = auto_of(m, name);
    let c = core.clone();
    in_order(core.autos.ask(core, &n, &with, move || c.menus.ask(Ask::Again)), auto)
}

/// The same for an editor, which draws the menu with every move of the mouse: see [`crate::autos::Autos::lately`].
pub fn things_lately(core: &Arc<Core>, m: &Menu, name: &str) -> Vec<Thing> {
    let (n, with, auto) = auto_of(m, name);
    let c = core.clone();
    in_order(core.autos.lately(core, &n, &with, move || c.menus.ask(Ask::Again)), auto)
}

fn in_order(mut l: Vec<Thing>, auto: Option<umodo_formats::types::menu::Auto>) -> Vec<Thing> {
    if let Some(a) = auto {
        for s in a.sort.iter().rev() {
            let (k, down) = s.split_once(' ').map_or((s.as_str(), false), |(k, d)| (k, d == "desc"));
            l.sort_by(|a, b| {
                let v = |t: &Thing| thing_map(t).get(k).map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_string)).unwrap_or_default();
                let o = umodo_formats::query::natural(&v(a), &v(b));
                if down { o.reverse() } else { o }
            });
        }
        if let Some(n) = a.most {
            l.truncate(n as usize);
        }
        if !a.categories.is_empty() {
            l = in_categories(l, &a.categories, a.empty);
        }
    }
    l
}

/// The names by which a thing can be an entry of a category: that by which its automenu knows it, its program, its file, or what
/// people see.
pub fn names_of(t: &Thing) -> Vec<String> {
    let said = |k: &str| t.with.get(k).and_then(Value::as_str).map(str::to_string);
    let file = t.file.as_deref().map(|f| f.rsplit(['/', '\\']).next().unwrap_or(f).to_string());
    said("id").into_iter().chain(said("app")).chain(file).chain(t.title.clone()).collect()
}

/// Without the ending that programs and links have, in small letters.
pub fn plain_name(s: &str) -> String {
    let s = s.trim().to_lowercase();
    [".exe", ".lnk", ".url", ".desktop", ".app"].iter().find_map(|e| s.strip_suffix(e)).map(str::to_string).unwrap_or(s)
}

/// Things in the order of the categories that they belong to. Those that belong to none come first, without one. A category can
/// have all things of a kind, too, which it names as the automenu does. A thing that is named itself goes before that.
pub fn in_categories(l: Vec<Thing>, all: &[Category], empty: bool) -> Vec<Thing> {
    let entries: Vec<Vec<String>> = all.iter().map(|c| c.entries.iter().map(|e| plain_name(e)).collect()).collect();
    let rest = all.iter().position(|c| c.rest);
    let mut none = vec![];
    let mut of: Vec<Vec<Thing>> = vec![vec![]; all.len()];
    for mut t in l {
        // What only says that something is wrong belongs nowhere.
        let names: Vec<String> = names_of(&t).iter().map(|n| plain_name(n)).collect();
        let kind = t.with.get("kind").and_then(Value::as_str).map(plain_name);
        let at = if t.off && t.with.is_empty() && t.file.is_none() { None } else { entries.iter().position(|e| names.iter().any(|n| e.contains(n))).or_else(|| entries.iter().position(|e| kind.as_ref().is_some_and(|k| e.contains(k)))).or(rest) };
        match at {
            Some(n) => {
                t.category = Some(all[n].category.clone());
                t.keys.extend(all[n].keys.iter().cloned());
                of[n].push(t);
            }
            None => {
                t.category = None;
                none.push(t);
            }
        }
    }
    for (l, c) in of.into_iter().zip(all) {
        if l.is_empty() && empty {
            none.push(Thing { category: Some(c.category.clone()), ..Default::default() });
        }
        none.extend(l);
    }
    none
}

/// The slot before the things of a category.
pub fn category(m: &Menu, auto: &str, name: &str) -> Part {
    let mut p = Part::new(Control::Category, name);
    if let Some(c) = m.autos.good().find(|a| a.auto == auto).and_then(|a| a.categories.iter().find(|c| c.category == name)) {
        (p.more.icon, p.more.tint) = (c.icon.clone(), c.tint.clone());
    }
    p
}

/// The slot that says what an automenu of a menu finds.
pub fn head(core: &Core, m: &Menu, auto: &str) -> Part {
    let a = core.autos.get(&auto_of(m, auto).0);
    let mut p = Part::new(Control::Category, a.as_ref().map_or_else(|| metalcore::theme::pretty(auto), |a| a.title.clone()));
    p.more.icon = a.map(|a| a.icon);
    p
}

pub fn auto_slot(core: &Core, m: &Menu, name: &str) -> (Option<Part>, Option<Does>) {
    let (n, _, a) = auto_of(m, name);
    let mut own = a.as_ref().and_then(|a| a.slot.clone()).unwrap_or_else(|| core.autos.slot(&n));
    own.more.keys.extend(a.iter().flat_map(|a| a.keys.iter().cloned()));
    (Some(own), a.and_then(|a| a.does))
}

/// The controls of a doo in a slot: its inputs, and a button that runs it.
pub fn doo_parts(core: &Core, name: &str, shows: &[String]) -> Vec<Part> {
    let (title, icon) = core.say_doo(name);
    let about = core.doos.get(name).map(|d| d.about);
    let mut l: Vec<Part> = core.inputs(name).iter().filter(|i| shows.is_empty() || shows.contains(&i.input)).map(|i| {
        let mut p = part_for(i);
        p.more.name = Some(format!("{name}/{}", i.input));
        p
    }).collect();
    let run = Part { what: Some((Control::Button, json!(title))), more: More { icon: Some(icon), tip: about.filter(|a| !a.is_empty()), does: Some(Does::Doo(name.into())), ..Default::default() } };
    if shows.is_empty() || shows.iter().any(|s| s == "run") || l.is_empty() {
        l.insert(0, run);
    }
    l
}

impl Behind for Of<'_> {
    fn value(&self, name: &str) -> Option<Value> {
        self.values.get(&self.key(name)).cloned()
    }
    fn set(&mut self, name: &str, v: Value) {
        self.values.insert(self.key(name), v);
    }
    fn things(&mut self, name: &str) -> Vec<Thing> {
        things(self.core, &self.file.doc, name)
    }
    fn auto_slot(&self, name: &str) -> (Option<Part>, Option<Does>) {
        auto_slot(self.core, &self.file.doc, name)
    }
    fn category(&self, auto: &str, name: &str) -> Part {
        category(&self.file.doc, auto, name)
    }
    fn head(&self, auto: &str) -> Part {
        head(self.core, &self.file.doc, auto)
    }
    fn doo(&mut self, name: &str, shows: &[String]) -> Vec<Part> {
        doo_parts(self.core, name, shows)
    }
    fn picture(&mut self, ctx: &Context, path: &str, size: f32) -> Option<TextureHandle> {
        self.icons.get(ctx, &self.core.sys, path, size)
    }
    fn is(&self, f: &str) -> bool {
        self.core.formula(f, self.with).is_ok_and(|v| !matches!(v, Value::Null | Value::Bool(false)))
    }
    fn run(&mut self, does: &Does, with: Map<String, Value>, _at: Rect) {
        // What was set in the menu for a doo goes along.
        let mut all = self.with.clone();
        all.extend(with);
        let name = match does { Does::Doo(n) => n.as_str(), Does::With(c) => c.doo.as_deref().unwrap_or(""), _ => "" };
        let head = format!("{}/{name}/", self.file.name);
        for (k, v) in self.values.iter().filter(|(k, _)| !name.is_empty() && k.starts_with(&head)) {
            all.entry(k[head.len()..].to_string()).or_insert(v.clone());
        }
        self.done.run.push((does.clone(), all, false));
    }
    fn menu(&mut self, m: &Menulet, at: Rect) {
        self.done.menu.push((m.clone(), at));
    }
    fn slot(&mut self, path: &str, part: &Part, with: &Map<String, Value>, r: &egui::Response) {
        self.done.slots.push(Drawn { path: path.into(), rect: r.rect, part: part.clone(), with: with.clone() });
    }
    fn over(&mut self, path: &str) {
        self.done.over = Some(path.into());
    }
    fn marked(&self, path: &str) -> bool {
        self.marked == Some(path)
    }
}

/// A window that is nowhere.
struct Nowhere;
impl Overlay for Nowhere {
    fn show(&mut self, _: &ColorImage, _: (i32, i32)) {}
    fn hide(&mut self) {}
    fn id(&self) -> isize {
        0
    }
}
impl Stand for Nowhere {
    fn overlay(&mut self) -> Result<Box<dyn Overlay>, String> {
        Ok(Box::new(Nowhere))
    }
    fn behind(&mut self, _: [i32; 4]) -> Option<ColorImage> {
        None
    }
}

/// A picture of a menu as it would open now, `scale` pixels per point.
pub fn picture(core: &Arc<Core>, file: MenuFile, scale: f32) -> ColorImage {
    let mut f = Front::new(core.clone(), Box::new(Nowhere));
    let mut o = Open { file, with: Map::new(), window: Box::new(Nowhere), ctx: Context::default(), raster: Raster::default(), icons: Icons::default(), scale, at: (0, 0), size: Vec2::ZERO, center: Vec2::ZERO, events: vec![], mouse: None, marked: None, slots: vec![], scrolls: vec![], over: None, watch: None, back: None, parent: None, again: None, hover: false };
    f.theme(&o.ctx, &o.file.doc);
    let mut size = f.measure(&mut o);
    for round in 0.. {
        o.size = size;
        let (_, now, mut out) = f.run_once(&mut o, size, vec![]);
        o.raster.update(&out.textures_delta);
        // Icons of programs are read meanwhile.
        let last = round >= 40 || !o.icons.waits() && (now - size).abs().max_elem() < 0.5;
        let img = last.then(|| {
            let prims = o.ctx.tessellate(std::mem::take(&mut out.shapes), out.pixels_per_point);
            o.raster.paint([(size.x * scale).ceil().max(1.0) as usize, (size.y * scale).ceil().max(1.0) as usize], scale, Color32::TRANSPARENT, &prims)
        });
        o.raster.free(&out.textures_delta);
        out.textures_delta.clear();
        if let Some(i) = img {
            return i;
        }
        if o.icons.waits() {
            std::thread::sleep(Duration::from_millis(8));
        }
        size = now;
    }
    unreachable!()
}

/// So much around a menu for its shadow.
const PAD: f32 = 16.0;

/// The theme that a menu is drawn with: that of everything, unless it brings its own.
pub fn theme_for(core: &Core, m: &Menu) -> metalcore::Theme {
    use umodo_formats::types::menu::Look;
    match &m.look {
        Some(Look::File(n)) => umodo_host::host::theme(&crate::services::look_of(core, n.trim_end_matches(".ulook"))),
        Some(Look::Own(l)) => umodo_host::host::theme(&crate::services::look(core)).with(l),
        None => match core.settings.text("umodo", "menu-theme").as_str() {
            "" => umodo_host::host::theme(&crate::services::look(core)),
            n => {
                // On top of what everything has, as most of them only say a few things.
                let mut l = crate::services::look(core);
                l.files.extend(crate::services::look_of(core, n).files);
                umodo_host::host::theme(&l)
            }
        },
    }
}

/// What a menu, its theme or the settings say of its background.
pub fn background(core: &Core, m: &Menu) -> Option<umodo_formats::types::look::Background> {
    use umodo_formats::types::{look, menu::Look};
    let of = |n: &str| crate::services::look_of(core, n).files.iter().rev().find_map(|f| umodo_formats::doc::File::<look::Theme>::read(f).ok()?.data.look.background);
    match &m.look {
        Some(Look::Own(l)) => l.background.clone(),
        Some(Look::File(n)) => of(n.trim_end_matches(".ulook")),
        None => {
            let b = core.settings.text("umodo", "menu-background");
            if !b.is_empty() {
                return Some(look::Background { picture: Some(b), blur: Some(0.0), dark: Some(0.45), ..Default::default() });
            }
            Some(core.settings.text("umodo", "menu-theme")).filter(|n| !n.is_empty()).and_then(|n| of(&n))
        }
    }
}

/// The middle of a picture, in the shape of what it is to fill.
fn fitted(img: &ColorImage, to: Vec2) -> ColorImage {
    let [w, h] = img.size;
    let k = (w as f32 / to.x).min(h as f32 / to.y);
    let (nw, nh) = (((to.x * k) as usize).clamp(1, w), ((to.y * k) as usize).clamp(1, h));
    let (x, y) = ((w - nw) / 2, (h - nh) / 2);
    ColorImage::new([nw, nh], (y..y + nh).flat_map(|r| img.pixels[r * w + x..r * w + x + nw].iter().copied()).collect())
}

impl Front {
    pub fn new(core: Arc<Core>, stand: Box<dyn Stand>) -> Front {
        let values = std::fs::read_to_string(core.home.local("settings").join("menu-values.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let mut f = Front { lasts: Lasts::new(&core), core, stand, open: vec![], spare: vec![], values, keys: vec![], since: Instant::now(), took: Duration::ZERO };
        // The first one is ready before it is needed.
        if let Ok(w) = f.stand.overlay() {
            let (ctx, mut raster) = (Context::default(), Raster::default());
            f.theme(&ctx, &Menu::default());
            let raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(300.0, 300.0))), ..Default::default() };
            let mut o = ctx.run_ui(raw, |ui| { ui.label("Umodo 0123456789"); });
            raster.update(&o.textures_delta);
            o.textures_delta.clear();
            f.spare.push((w, ctx, raster, Icons::default()));
        }
        f
    }

    pub fn is_open(&self) -> bool {
        !self.open.is_empty()
    }

    fn theme(&self, ctx: &Context, m: &Menu) {
        Arc::new(theme_for(&self.core, m)).apply(ctx);
        metalcore::theme::keep_still(ctx, self.core.is_still());
    }

    pub fn ask(&mut self, a: Ask) {
        match a {
            Ask::Show { name, with } => {
                if let Some(n) = self.open.iter().position(|o| o.file.name == name.trim_end_matches(".umenu") && o.parent.is_none()) {
                    // The same hotkey again closes it.
                    return self.close(n);
                }
                self.close_all();
                match self.core.menus.get(&name) {
                    Some(m) if m.trouble.is_none() => self.show(m, with, None, false),
                    Some(m) => self.core.toast("circle-alert", format!("{}: {}", m.title, m.trouble.unwrap_or_default())),
                    None => self.core.toast("circle-alert", format!("There is no menu \"{name}\"")),
                }
            }
            Ask::Close => {
                if let Some(n) = self.open.len().checked_sub(1) {
                    self.close(n);
                }
            }
            Ask::Outside => {
                if self.open.iter().any(|o| !o.file.doc.stays) {
                    self.close_all();
                }
            }
            Ask::Key(c) => self.key(c),
            Ask::Hotkey { keys, fire, over } => self.hotkey(&keys, fire, over),
            Ask::Again => {
                for o in &mut self.open {
                    o.again = Some(Instant::now());
                }
            }
            Ask::End => {
                self.close_all();
                self.spare.clear();
            }
        }
    }

    fn close(&mut self, n: usize) {
        if n >= self.open.len() {
            return;
        }
        let mut o = self.open.remove(n);
        o.window.hide();
        let id = o.window.id();
        o.back = None;
        self.dimmed(&o);
        self.spare.push((o.window, o.ctx, o.raster, o.icons));
        while let Some(n) = self.open.iter().position(|c| c.parent.is_some_and(|p| p.0 == id)) {
            self.close(n);
        }
        self.tell();
        if self.open.is_empty() {
            let _ = std::fs::write(self.core.home.local("settings").join("menu-values.json"), serde_json::to_string(&self.values).unwrap_or_default());
        }
    }

    /// The menu that has opened this one is painted anew, if this one dims it.
    fn dimmed(&mut self, o: &Open) {
        if let Some((id, _)) = o.parent.filter(|_| o.file.doc.place.as_ref().is_some_and(|p| p.dim.is_some())) {
            self.open.iter_mut().filter(|x| x.window.id() == id).for_each(|x| x.again = Some(Instant::now()));
        }
    }

    fn close_all(&mut self) {
        while !self.open.is_empty() {
            self.close(self.open.len() - 1);
        }
    }

    /// Which menus are open and which keys they take.
    fn tell(&mut self) {
        let m = &self.core.menus;
        let l = if self.open.is_empty() { vec![] } else { ["Esc", "Enter", "Up", "Down", "Left", "Right"].iter().filter_map(|k| Code::named(k)).collect() };
        *m.taken.write().unwrap() = l;
        let keys = self.hotkeys();
        if keys != self.keys {
            let set = bindcore::Set { name: "menu".into(), keys: KeySet { keys: Things::from(keys.iter().map(|k| k.0.clone()).collect::<Vec<_>>()), ..Default::default() }, ..Default::default() };
            let table = Arc::new(bindcore::Table::new(vec![set], &|c| self.core.sys.layout(c)));
            *m.keys.write().unwrap() = Arc::new(MenuKeys { table, at: keys.iter().map(|k| k.1.clone()).collect() });
            m.keys_mark.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            self.keys = keys;
        }
        self.hovered();
        // Last: from now on the keys belong to them.
        *m.open.write().unwrap() = self.open.iter().map(|o| o.file.name.clone()).collect();
    }

    /// The hotkeys of the menus that are open, each with the slots that it holds over.
    fn hotkeys(&self) -> Vec<(Hotkey, Holds)> {
        let mut l: Vec<(Hotkey, Holds)> = vec![];
        for o in &self.open {
            let id = o.window.id();
            l.extend(o.file.doc.keys.iter().map(|k| (k.clone(), Holds::Anywhere)));
            let mut over = |k: &Hotkey, at: Vec<Over>| match l.iter_mut().find(|x| x.0 == *k) {
                Some((_, Holds::Over(a))) => a.extend(at.into_iter().filter(|x| !a.contains(x)).collect::<Vec<_>>()),
                Some(_) => {}
                None => l.push((k.clone(), Holds::Over(at))),
            };
            for (n, s) in o.slots.iter().enumerate().filter(|s| !s.1.part.more.keys.is_empty()) {
                // Those of a category hold over what comes after it, up to the next one.
                let pane = |p: &str| p.rsplit_once('/').map_or(String::new(), |x| x.0.to_string());
                let head = s.part.is(Control::Category).is_some();
                let after = o.slots[n + 1..].iter().take_while(|x| head && pane(&x.path) == pane(&s.path) && x.part.is(Control::Category).is_none());
                let at: Vec<Over> = std::iter::once(s).chain(after).map(|x| (id, x.path.clone())).collect();
                s.part.more.keys.iter().for_each(|k| over(k, at.clone()));
            }
        }
        l
    }

    /// The slot that the mouse is over.
    fn hovered(&self) {
        let now = self.open.iter().rev().find_map(|o| Some((o.window.id(), o.over.clone()?)));
        let was = &self.core.menus.over;
        if *was.read().unwrap() != now {
            *was.write().unwrap() = now;
        }
    }

    /// One of their hotkeys was pressed. It gets all that is known of the slot that the mouse was over.
    fn hotkey(&mut self, keys: &MenuKeys, fire: Fire, over: Option<Over>) {
        if fire.phase == Phase::End {
            return self.lasts.end(&fire.of, fire.n);
        }
        if !keys.holds(fire.n, over.as_ref()) {
            return;
        }
        let h = fire.bound().hotkey.clone();
        let does = if fire.phase == Phase::Twice { h.does_twice } else { h.does };
        let Some(d) = does else { return };
        let slot = over.and_then(|(id, p)| self.open.iter().find(|o| o.window.id() == id).map(|o| (o, p)));
        let mut with = slot.as_ref().map(|s| s.0).or(self.open.first()).map(|o| o.with.clone()).unwrap_or_default();
        if let Some(s) = slot.and_then(|(o, p)| o.slots.iter().find(|s| s.path == p)) {
            with.extend(s.with.clone());
            with.extend(s.part.more.with.clone());
        }
        if h.stays { self.watch() } else { self.close_all() }
        if fire.phase == Phase::Start { self.lasts.begin(&fire.of, fire.n, with) } else { self.go(&d, with) }
    }

    /// Something was done that can change what automenus find, and the menus stay open.
    fn watch(&mut self) {
        let now = Instant::now();
        self.open.iter_mut().for_each(|o| (o.watch, o.again) = (Some(now + WATCH), Some(now + Duration::from_millis(40))));
    }

    fn show(&mut self, file: MenuFile, with: Map<String, Value>, parent: Option<(isize, Rect)>, hover: bool) {
        let start = Instant::now();
        let (window, ctx, raster, icons) = match self.spare.pop() {
            Some(s) => s,
            None => match self.stand.overlay() {
                Ok(w) => (w, Context::default(), Raster::default(), Icons::default()),
                Err(e) => return self.core.toast("circle-alert", e),
            },
        };
        self.theme(&ctx, &file.doc);
        draw::unrolled(&ctx);
        let mouse = self.core.sys.mouse();
        let s = self.core.sys.screen(mouse);
        let mut o = Open { file, with, window, ctx, raster, icons, scale: s.scale, at: mouse, size: Vec2::ZERO, center: Vec2::ZERO, events: vec![Event::PointerGone], mouse: None, marked: None, slots: vec![], scrolls: vec![], over: None, watch: None, back: None, parent, again: None, hover };
        // Once to measure it, then where it belongs.
        let size = self.measure(&mut o);
        let (at, moved) = self.place(&o, size, mouse, &s);
        (o.at, o.size) = (at, size);
        if moved && self.core.settings.is_on("umodo", "menu-moves-mouse") && !o.file.doc.place.as_ref().is_some_and(|p| p.leave_mouse) && o.parent.is_none() {
            let k = o.scale;
            let to = if o.center != Vec2::ZERO { ((at.0 as f32 + o.center.x * k) as i32, (at.1 as f32 + o.center.y * k) as i32) } else { (mouse.0.clamp(at.0 + (PAD * k) as i32 + 4, at.0 + (size.x * k) as i32 - (PAD * k) as i32 - 4), mouse.1.clamp(at.1 + (PAD * k) as i32 + 4, at.1 + (size.y * k) as i32 - (PAD * k) as i32 - 4)) };
            self.core.sys.move_mouse(to.0, to.1);
        }
        // What is behind it: what the screen shows there, or a picture of its own.
        let own = background(&self.core, &o.file.doc);
        let from = own.as_ref().and_then(|b| b.picture.clone()).unwrap_or(if self.core.settings.is_on("umodo", "menu-screenshot") && own.is_none() { "screen".into() } else { String::new() });
        let blur = own.as_ref().and_then(|b| b.blur).map_or(12, |b| (b as f32 * o.scale) as usize);
        if from == "screen" {
            let k = o.scale;
            let r = [at.0, at.1, at.0 + (size.x * k) as i32, at.1 + (size.y * k) as i32];
            if let Some(img) = self.stand.behind(r) {
                o.back = Some(o.ctx.load_texture("behind", blurred(&img, blur), egui::TextureOptions::LINEAR));
            }
        } else if !from.is_empty() {
            let p = std::path::Path::new(&from);
            let p = if p.is_absolute() { p.to_path_buf() } else { o.file.path.parent().unwrap_or(p).join(p) };
            if let Some(img) = crate::pictures::thumb(&p, 900) {
                let img = if own.as_ref().is_some_and(|b| b.blur.is_some()) { blurred(&img, blur) } else { img };
                o.back = Some(o.ctx.load_texture("behind", fitted(&img, size), egui::TextureOptions::LINEAR));
            }
        }
        self.dimmed(&o);
        self.open.push(o);
        let n = self.open.len() - 1;
        self.draw(n);
        self.took = start.elapsed();
        self.joined(n);
        self.tell();
    }

    /// Menus that are attached to it and always there.
    fn joined(&mut self, n: usize) {
        let Some(o) = self.open.get(n) else { return };
        let id = o.window.id();
        let whole = Rect::from_min_size(Pos2::ZERO, o.size).shrink(PAD);
        let l: Vec<(MenuFile, Rect)> = o.file.doc.joined.iter().filter(|j| !j.on_hover).filter_map(|j| {
            let f = self.core.menus.get(&j.menu)?;
            let r = j.slot.as_ref().and_then(|s| o.slots.iter().find(|x| x.part.more.name.as_ref() == Some(s) || x.path == *s)).map_or(whole, |x| x.rect);
            Some((f, r))
        }).collect();
        for (f, r) in l {
            self.show(f, Map::new(), Some((id, r)), false);
        }
    }

    fn body(&mut self, o: &mut Open, ui: &mut Ui) -> (Done, Vec2, Vec2) {
        let doc = o.file.doc.clone();
        let mut b = Of { core: &self.core, file: &o.file, with: &o.with, values: &mut self.values, icons: &mut o.icons, marked: o.marked.as_deref(), done: Done::default() };
        let t = metalcore::th(ui);
        let radial = !matches!(doc.r#type, None | Some(MenuType::Standard));
        let (size, center);
        if radial {
            let l: Radial = draw::lay(ui, &doc, &mut b);
            center = vec2(l.reach[0], l.reach[1]) + Vec2::splat(PAD);
            size = vec2(l.reach[0] + l.reach[2], l.reach[1] + l.reach[3]) + Vec2::splat(PAD * 2.0);
            draw::radial(ui, &l, center.to_pos2(), doc.upright, &mut b);
            o.scrolls = l.scrolls;
        } else {
            let w = draw::width(ui, &doc);
            let r = Rect::from_min_size(pos2(PAD, PAD), vec2(w + 12.0, 0.0));
            let at = ui.painter().add(egui::Shape::Noop);
            let inner = ui.scope_builder(egui::UiBuilder::new().max_rect(Rect::from_min_size(r.min + vec2(6.0, 6.0), vec2(w, 4000.0))).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
                ui.set_width(w);
                draw::standard(ui, &doc, &mut b);
            });
            let whole = Rect::from_min_max(r.min, pos2(r.max.x, inner.response.rect.max.y + 6.0));
            size = whole.max.to_vec2() + Vec2::splat(PAD);
            center = Vec2::ZERO;
            let round = t.round();
            let own = background(&self.core, &doc);
            let panel = own.as_ref().and_then(|b| b.color.as_ref()).and_then(|c| metalcore::theme::parse(&c.0)).unwrap_or(t.c.panel);
            let dark = own.as_ref().and_then(|b| b.dark).unwrap_or(0.78) as f32;
            let mut l = vec![egui::epaint::Shadow { offset: [0, 4], blur: 14, spread: 0, color: t.c.shade }.as_shape(whole, round).into()];
            match &o.back {
                Some(tx) if o.size != Vec2::ZERO => {
                    let uv = Rect::from_min_max((whole.min.to_vec2() / o.size).to_pos2(), (whole.max.to_vec2() / o.size).to_pos2());
                    l.push(egui::Shape::Rect(egui::epaint::RectShape::filled(whole, round, Color32::WHITE).with_texture(tx.id(), uv)));
                    l.push(egui::Shape::rect_filled(whole, round, panel.gamma_multiply(dark)));
                }
                _ => l.push(egui::Shape::rect_filled(whole, round, panel)),
            }
            l.push(egui::Shape::rect_stroke(whole, round, egui::Stroke::new(1.0, t.c.border), egui::StrokeKind::Inside));
            ui.painter().set(at, egui::Shape::Vec(l));
        }
        (b.done, size, center)
    }

    fn run_once(&mut self, o: &mut Open, size: Vec2, events: Vec<Event>) -> (Done, Vec2, egui::FullOutput) {
        let mut raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(self.since.elapsed().as_secs_f64()), events, focused: true, ..Default::default() };
        raw.viewports.entry(raw.viewport_id).or_default().native_pixels_per_point = Some(o.scale);
        let ctx = o.ctx.clone();
        let mut got = (Done::default(), Vec2::ZERO, Vec2::ZERO);
        let out = ctx.run_ui(raw, |ui| {
            // Several passes: only what happened in one of them counts.
            let g = self.body(o, ui);
            let (mut run, mut menu) = (std::mem::take(&mut got.0.run), std::mem::take(&mut got.0.menu));
            got = g;
            if !run.is_empty() {
                std::mem::swap(&mut got.0.run, &mut run);
            }
            if !menu.is_empty() {
                std::mem::swap(&mut got.0.menu, &mut menu);
            }
        });
        o.center = got.2;
        (got.0, got.1, out)
    }

    fn measure(&mut self, o: &mut Open) -> Vec2 {
        let (_, size, mut out) = self.run_once(o, vec2(4000.0, 4000.0), vec![Event::PointerGone]);
        o.raster.update(&out.textures_delta);
        o.raster.free(&out.textures_delta);
        out.textures_delta.clear();
        size
    }

    /// Where a menu of this size goes, in pixels, and whether that isn't where it should be.
    fn place(&self, o: &Open, size: Vec2, mouse: (i32, i32), s: &crate::sys::Screen) -> ((i32, i32), bool) {
        let k = o.scale;
        let p = o.file.doc.place.clone().unwrap_or_default();
        let px = |v: f32| (v * k).round() as i32;
        let (w, h) = (px(size.x), px(size.y));
        let radial = o.center != Vec2::ZERO;
        let pad = px(PAD);
        // Which of its points goes where.
        let by = p.by.as_deref().unwrap_or(if radial { "center" } else { "top-left" });
        let mut of = if by == "center" && radial { (px(o.center.x), px(o.center.y)) } else { (if by.contains("left") { pad } else if by.contains("right") { w - pad } else { w / 2 }, if by.contains("top") { pad } else if by.contains("bottom") { h - pad } else { h / 2 }) };
        let spot = p.spot.unwrap_or([0.5, 0.5]);
        let on = |r: [i32; 4]| (r[0] + ((r[2] - r[0]) as f64 * spot[0]) as i32, r[1] + ((r[3] - r[1]) as f64 * spot[1]) as i32);
        let caller = o.parent.and_then(|(id, r)| self.open.iter().find(|x| x.window.id() == id).map(|x| (x, r)));
        let kind = p.at.unwrap_or(if caller.is_some() { At::Item } else { At::Mouse });
        let mut at = match (kind, caller) {
            (At::Item, Some((c, r))) => {
                // Beside the item, on the side where there is room.
                let l = |v: f32| (v * c.scale) as i32;
                let right = c.at.0 + l(c.size.x - PAD);
                let left = c.at.0 + l(PAD);
                of = (pad, pad);
                let y = c.at.1 + l(r.min.y) - px(6.0);
                if right + w - 2 * pad <= s.work[2] { (right + px(3.0), y) } else { (left - px(3.0) - (w - 2 * pad), y) }
            }
            (At::Caller, Some((c, _))) => {
                of = (0, 0);
                (c.at.0, c.at.1)
            }
            (At::Opposite, Some((c, _))) => {
                let m = (c.at.0 + (c.size.x * c.scale / 2.0) as i32, c.at.1 + (c.size.y * c.scale / 2.0) as i32);
                (2 * m.0 - mouse.0, 2 * m.1 - mouse.1)
            }
            (At::Monitor, _) => on(s.work),
            (At::Window | At::Region, _) => self.core.sys.front().map_or(mouse, |w| on(w.rect)),
            _ => mouse,
        };
        if let Some([x, y]) = p.offset {
            at = (at.0 + px(x as f32), at.1 + px(y as f32));
        }
        let want = (at.0 - of.0, at.1 - of.1);
        let fit = |v: i32, len: i32, lo: i32, hi: i32| v.min(hi - len + pad).max(lo - pad);
        let got = (fit(want.0, w, s.work[0], s.work[2]), fit(want.1, h, s.work[1], s.work[3]));
        (got, got != want)
    }

    fn draw(&mut self, n: usize) {
        if n >= self.open.len() {
            return;
        }
        let mut o = self.open.remove(n);
        let mut events = std::mem::take(&mut o.events);
        o.again = None;
        let mut done = Done::default();
        for round in 0..3 {
            let was = o.size;
            let (d, size, mut out) = self.run_once(&mut o, was, std::mem::take(&mut events));
            done.run.extend(d.run);
            done.menu.extend(d.menu);
            (done.slots, done.over) = (d.slots, d.over);
            o.raster.update(&out.textures_delta);
            let grown = (size - o.size).abs().max_elem() > 0.5;
            if grown && round < 2 {
                // An automenu found more, or something was folded: the corner or the center stays where it is.
                o.raster.free(&out.textures_delta);
                out.textures_delta.clear();
                let s = self.core.sys.screen(o.at);
                let k = o.scale;
                o.size = size;
                o.at = (o.at.0.min(s.work[2] - ((size.x - PAD) * k) as i32).max(s.work[0] - (PAD * k) as i32), o.at.1.min(s.work[3] - ((size.y - PAD) * k) as i32).max(s.work[1] - (PAD * k) as i32));
                continue;
            }
            let prims = o.ctx.tessellate(std::mem::take(&mut out.shapes), out.pixels_per_point);
            let px = [(o.size.x * o.scale).ceil().max(1.0) as usize, (o.size.y * o.scale).ceil().max(1.0) as usize];
            let mut img = o.raster.paint(px, o.scale, Color32::TRANSPARENT, &prims);
            o.raster.free(&out.textures_delta);
            out.textures_delta.clear();
            // Menus that it has opened can want it dimmer.
            let id = o.window.id();
            let dim = self.open.iter().filter(|c| c.parent.is_some_and(|p| p.0 == id)).filter_map(|c| c.file.doc.place.as_ref()?.dim).fold(0.0, f64::max).clamp(0.0, 1.0);
            if dim > 0.0 {
                img.pixels.iter_mut().for_each(|p| *p = p.gamma_multiply(1.0 - dim as f32));
            }
            o.window.show(&img, o.at);
            let wait = out.viewport_output.values().map(|v| v.repaint_delay).min().unwrap_or(Duration::MAX);
            if o.icons.waits() {
                // Icons are read meanwhile.
                o.again = Some(Instant::now() + Duration::from_millis(12));
            } else if wait < Duration::from_secs(5) {
                o.again = Some(Instant::now() + wait.max(Duration::from_millis(16)));
            }
            let soon = Instant::now() + Duration::from_millis(120);
            match o.watch {
                Some(w) if soon < w => o.again = Some(o.again.map_or(soon, |a| a.min(soon))),
                _ => o.watch = None,
            }
            break;
        }
        (o.slots, o.over) = (done.slots, done.over);
        let (id, stays, scale) = (o.window.id(), o.file.doc.stays, o.scale);
        let _ = scale;
        self.open.insert(n, o);
        self.tell();
        let ran = !done.run.is_empty();
        for (d, w, keep) in done.run {
            self.go(&d, w);
            if keep {
                continue;
            }
        }
        for (m, r) in done.menu {
            // Its own submenus go first.
            while let Some(c) = self.open.iter().position(|c| c.parent.is_some_and(|p| p.0 == id)) {
                self.close(c);
            }
            let f = match m {
                Menulet::File(f) => self.core.menus.get(&f),
                Menulet::Layout(l) => Some(MenuFile { name: format!("{id}/sub"), title: String::new(), icon: String::new(), path: Default::default(), at: String::new(), from: "umodo".into(), doc: Arc::new(Menu { layout: Some(l), ..Default::default() }), trouble: None }),
            };
            if let Some(f) = f {
                self.show(f, Map::new(), Some((id, r)), false);
            }
        }
        if ran && !stays && !egui_shift(&self.core) {
            self.close_all();
        } else if ran {
            self.watch();
        }
    }

    fn go(&mut self, d: &Does, with: Map<String, Value>) {
        match d {
            Does::Doo(n) if n == "umodo:close" => {}
            Does::With(c) if c.menu.is_some() => self.core.menus.ask(Ask::Show { name: c.menu.clone().unwrap(), with }),
            d => self.core.run(d, with),
        }
    }

    pub fn happened(&mut self, id: isize, h: Happened) {
        let Some(n) = self.open.iter().position(|o| o.window.id() == id) else { return };
        let o = &mut self.open[n];
        let k = o.scale;
        match h {
            Happened::Move(x, y) => {
                let p = pos2(x / k, y / k);
                o.mouse = Some(p);
                o.marked = None;
                o.events.push(Event::PointerMoved(p));
            }
            Happened::Leave => {
                o.mouse = None;
                o.events.push(Event::PointerGone);
            }
            Happened::Button(b, down) => {
                let Some(p) = o.mouse else { return };
                o.events.push(Event::PointerButton { pos: p, button: b, pressed: down, modifiers: Default::default() });
                // Where buttons of the mouse aren't caught before they get here, those that are hotkeys arrive like this.
                let c = match b { PointerButton::Secondary => 2, PointerButton::Middle => 4, _ => 0 };
                if !down && c != 0 {
                    let (keys, over) = (self.core.menus.keys.read().unwrap().clone(), self.core.menus.over.read().unwrap().clone());
                    if let Some(n) = keys.table.all.iter().position(|k| k.key == Some(Code(c)) && k.held.is_empty() && !k.off && keys.holds(k.n, over.as_ref())) {
                        let fire = Fire { n, of: keys.table.clone(), phase: Phase::Once, erase: 0, after: None };
                        return self.hotkey(&keys, fire, over);
                    }
                }
            }
            Happened::Wheel(d) => {
                // What the keys are on no longer has to stay in sight.
                o.marked = None;
                o.events.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: vec2(0.0, d), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Default::default() });
            }
        }
        o.again = Some(Instant::now());
        self.hovers(n);
        // Hotkeys with the mouse over a slot: Ctrl+click selects.
        if let Happened::Button(_, true) = h {
            self.draw_due();
        }
    }

    /// Opens and closes menus that are there while the mouse is over their slot.
    fn hovers(&mut self, n: usize) {
        let o = &self.open[n];
        let Some(p) = o.mouse else { return };
        let id = o.window.id();
        let want: Vec<(MenuFile, Rect)> = o.file.doc.joined.iter().filter(|j| j.on_hover).filter_map(|j| {
            let r = o.slots.iter().find(|x| x.part.more.name.is_some() && x.part.more.name == j.slot)?.rect;
            r.contains(p).then(|| self.core.menus.get(&j.menu).map(|f| (f, r))).flatten()
        }).collect();
        let over_any = o.slots.iter().any(|s| s.rect.contains(p));
        let gone: Vec<isize> = self.open.iter().filter(|c| c.hover && over_any && c.parent.is_some_and(|x| x.0 == id) && !want.iter().any(|w| w.0.name == c.file.name)).map(|c| c.window.id()).collect();
        for g in gone {
            if let Some(n) = self.open.iter().position(|o| o.window.id() == g) {
                self.close(n);
            }
        }
        for (f, r) in want {
            if !self.open.iter().any(|c| c.file.name == f.name) {
                self.show(f, Map::new(), Some((id, r)), true);
            }
        }
    }

    /// A key while a menu is open.
    fn key(&mut self, c: Code) {
        let is = |n: &str| Code::named(n) == Some(c);
        if is("Esc") {
            return self.close(self.open.len().wrapping_sub(1));
        }
        let Some(top) = self.open.last_mut() else { return };
        let usable: Vec<Drawn> = top.slots.iter().filter(|s| !matches!(s.part.what.as_ref().map(|w| w.0), None | Some(Control::Label | Control::Category | Control::Divider | Control::Gap))).cloned().collect();
        if is("Enter") {
            let id = top.window.id();
            if let Some(s) = usable.iter().find(|s| Some(&s.path) == top.marked.as_ref()) {
                return self.press(id, s);
            }
            return;
        }
        let dir = if is("Up") { vec2(0.0, -1.0) } else if is("Down") { vec2(0.0, 1.0) } else if is("Left") { vec2(-1.0, 0.0) } else if is("Right") { vec2(1.0, 0.0) } else { return };
        let from = usable.iter().find(|s| Some(&s.path) == top.marked.as_ref()).map(|s| s.rect);
        // At the end of what is in sight of an automenu, it goes on with what isn't yet.
        let hidden = top.marked.as_ref().and_then(|m| {
            let s = top.scrolls.iter().find(|s| draw::slot_of(m) == s.path)?;
            let l: Vec<&Drawn> = usable.iter().filter(|x| draw::slot_of(&x.path) == s.path).collect();
            let n = l.iter().position(|x| x.path == *m)?;
            let way = |from: usize| if l.len() > 1 { l[n].rect.center() - l[from].rect.center() } else { vec2(1.0, 1.0) };
            let along = |d: Vec2| d.dot(dir) > d.length() * 0.6;
            if n + 1 == l.len() && s.after.is_some() && along(way(n.saturating_sub(1))) { s.after.clone() } else if n == 0 && s.before.is_some() && along(if l.len() > 1 { way(1) } else { vec2(-1.0, -1.0) }) { s.before.clone() } else { None }
        });
        if hidden.is_some() {
            top.marked = hidden;
            top.again = Some(Instant::now());
            return;
        }
        if let Some(n) = beside(from, dir, usable.iter().map(|s| s.rect)) {
            top.marked = Some(usable[n].path.clone());
            top.again = Some(Instant::now());
        }
    }

    /// As if the slot was clicked.
    fn press(&mut self, id: isize, s: &Drawn) {
        let p = &s.part;
        if let Some(d) = p.more.does.clone().filter(|_| p.more.menu.is_none()) {
            let stays = self.open.iter().find(|o| o.window.id() == id).is_some_and(|o| o.file.doc.stays);
            let mut with = s.with.clone();
            with.extend(p.more.with.clone());
            self.go(&d, with);
            if !stays {
                self.close_all();
            }
            return;
        }
        let Some(o) = self.open.iter_mut().find(|o| o.window.id() == id) else { return };
        let at = s.rect.center();
        for down in [true, false] {
            o.events.extend([Event::PointerMoved(at), Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: down, modifiers: Default::default() }]);
            o.again = Some(Instant::now());
        }
    }

    /// Draws the menus that need it. When the next one does.
    pub fn draw_due(&mut self) -> Option<Duration> {
        let now = Instant::now();
        let mut i = 0;
        while i < self.open.len() {
            if self.open[i].again.is_some_and(|a| a <= now) {
                self.draw(i);
            }
            i += 1;
        }
        self.open.iter().filter_map(|o| o.again).min().map(|a| a.saturating_duration_since(Instant::now()))
    }
}

/// Which of these is next to `from` in a direction. Without a place to go from, it is the first one.
pub fn beside(from: Option<Rect>, dir: Vec2, all: impl Iterator<Item = Rect>) -> Option<usize> {
    let mut all = all.enumerate();
    let Some(f) = from else { return all.next().map(|x| x.0) };
    let score = |r: Rect| {
        let d = r.center() - f.center();
        let along = d.dot(dir);
        (along > 1.0).then_some(along + (d - dir * along).length() * 2.5)
    };
    all.filter_map(|(n, r)| Some((score(r)?, n))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
}

/// Shift keeps a menu open while something in it is clicked.
fn egui_shift(core: &Core) -> bool {
    core.menus.shift.load(std::sync::atomic::Ordering::Relaxed)
}

/// Smaller and soft: what is behind a menu needs no detail.
pub fn blurred(img: &ColorImage, by: usize) -> ColorImage {
    let k = 4;
    let [w, h] = [img.size[0].div_ceil(k), img.size[1].div_ceil(k)];
    let mut a = vec![[0f32; 3]; w * h];
    for y in 0..h {
        for x in 0..w {
            let c = img.pixels[(y * k).min(img.size[1] - 1) * img.size[0] + (x * k).min(img.size[0] - 1)];
            a[y * w + x] = [c.r() as f32, c.g() as f32, c.b() as f32];
        }
    }
    let r = (by / k).max(1) as i32;
    for _ in 0..3 {
        for (n, step, lines, jump) in [(w, 1usize, h, w), (h, w, w, 1usize)] {
            for l in 0..lines {
                let line: Vec<[f32; 3]> = (0..n).map(|i| a[l * jump + i * step]).collect();
                for i in 0..n as i32 {
                    let mut s = [0f32; 3];
                    for d in -r..=r {
                        let c = line[(i + d).clamp(0, n as i32 - 1) as usize];
                        (0..3).for_each(|k| s[k] += c[k]);
                    }
                    a[l * jump + i as usize * step] = s.map(|v| v / (2 * r + 1) as f32);
                }
            }
        }
    }
    ColorImage::new([w, h], a.iter().map(|c| Color32::from_rgb(c[0] as u8, c[1] as u8, c[2] as u8)).collect())
}

/// A menu that only opens one thing, for tests and samples.
pub fn simple(items: &[(&str, &str, &str)]) -> Menu {
    let l = items.iter().map(|(icon, text, does)| Tiles::Slot(Part { what: Some((Control::Button, json!(text))), more: More { icon: Some(icon.to_string()), does: Some(Does::With(Box::new(Call { doo: Some(does.to_string()), ..Default::default() }))), ..Default::default() } })).collect();
    Menu { layout: Some(Tiles::Stacked(umodo_formats::types::metal::Stacked { stacked: l, pane: Default::default() })), ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn thing(app: &str, title: &str) -> Thing {
        Thing { title: Some(title.into()), with: json!({"app": app, "window": "1"}).as_object().cloned().unwrap(), ..Default::default() }
    }

    #[test]
    fn things_go_into_their_categories() {
        let c = |n: &str, e: &[&str]| Category { category: n.into(), entries: e.iter().map(|e| e.to_string()).collect(), rest: e.is_empty(), ..Default::default() };
        let all = [c("Browsers", &["Firefox"]), c("Notes", &["obsidian.exe", "To do.txt - Notepad"]), c("Code", &["code"]), c("General", &[])];
        let l = vec![thing("paint.exe", "Sky"), thing("Obsidian.exe", "Garden"), thing("firefox.exe", "News"), thing("notepad.exe", "To do.txt - Notepad"), thing("firefox.exe", "Mail")];
        let say = |l: Vec<Thing>| l.iter().map(|t| format!("{}: {}", t.category.as_deref().unwrap_or("-"), t.title.as_deref().unwrap_or("-"))).collect::<Vec<_>>().join(", ");
        assert_eq!(say(in_categories(l.clone(), &all, false)), "Browsers: News, Browsers: Mail, Notes: Garden, Notes: To do.txt - Notepad, General: Sky");
        assert_eq!(say(in_categories(l.clone(), &all, true)), "Browsers: News, Browsers: Mail, Notes: Garden, Notes: To do.txt - Notepad, Code: -, General: Sky");
        // Without one for the rest, they come first and belong to none.
        assert_eq!(say(in_categories(l, &all[..1], false)), "-: Sky, -: Garden, -: To do.txt - Notepad, Browsers: News, Browsers: Mail");
    }

    /// Fourteen windows are open.
    struct Many;
    impl crate::sys::Sys for Many {
        fn windows(&self) -> Vec<crate::sys::Window> {
            (1..=14).map(|n| crate::sys::Window { id: n, title: format!("Window {n}"), app: "notepad.exe".into(), path: "C:/Windows/notepad.exe".into(), ..Default::default() }).collect()
        }
        fn screen(&self, _: (i32, i32)) -> crate::sys::Screen {
            crate::sys::Screen { work: [0, 0, 1920, 1040], whole: [0, 0, 1920, 1080], scale: 1.0 }
        }
    }

    #[test]
    fn automenus_fill_a_band_or_all_of_its_group() {
        let home = std::env::temp_dir().join(format!("umodo-menus-test-{}", std::process::id()));
        let core = Core::open(crate::Home::open(&home).unwrap(), Arc::new(Many), vec![]).share();
        let mut f = Front::new(core, Box::new(Nowhere));
        let show = |f: &mut Front, v: Value| {
            let mut v = v;
            (v["umodo"], v["title"], v["center"], v["autos"]) = (json!("menu/1"), json!("Around"), json!({"button": "", "icon": "x"}), json!([{"auto": "windows", "runs": "umodo:windows"}]));
            f.close_all();
            f.show(MenuFile { name: "Around".into(), title: "Around".into(), icon: String::new(), path: Default::default(), at: String::new(), from: "umodo".into(), doc: Arc::new(serde_json::from_value(v).unwrap()), trouble: None }, Map::new(), None, false);
        };
        // What each slot says, without the center, and where it is, seen from there.
        let slots = |f: &Front| -> Vec<(String, Rect)> {
            let o = f.open.last().unwrap();
            o.slots.iter().skip(1).map(|s| (s.part.what.as_ref().and_then(|w| w.1.as_str()).unwrap_or("").to_string(), s.rect.translate(-o.center))).collect()
        };
        let names = |f: &Front| slots(f).into_iter().map(|s| s.0.replace("Window ", "")).collect::<Vec<_>>().join(" ");
        let turn = |f: &mut Front, at: usize, by: f32| {
            let r = f.open.last().unwrap().slots[at + 1].rect.center();
            f.happened(0, Happened::Move(r.x, r.y));
            f.happened(0, Happened::Wheel(by));
            for _ in 0..50 {
                f.draw_due();
                std::thread::sleep(Duration::from_millis(8));
            }
        };
        let key = |f: &mut Front, k: &str| { f.ask(Ask::Key(Code::named(k).unwrap())); f.draw_due(); f.open.last().unwrap().marked.clone().unwrap_or_default() };
        let all = |more: Value| { let mut v = json!({"auto": "windows"}); more.as_object().unwrap().iter().for_each(|(k, x)| v[k] = x.clone()); v };
        let group = || all(json!({"grows": "down", "category-first": true}));

        // Wings: one step below the other, until the face is full. The first one says what they are, and stays.
        show(&mut f, json!({"type": "wings", "right": [{"steps": [group()]}]}));
        assert_eq!(names(&f), "Open windows 1 2 3 4 5 6 7 8");
        let l = slots(&f);
        let near = |a: f32, b: f32| (a - b).abs() < 0.5;
        assert!(l.windows(2).all(|w| near(w[1].1.min.y, w[0].1.max.y) && near(w[0].1.max.x, w[1].1.max.x)), "{l:?}");
        let size = f.open[0].size;
        turn(&mut f, 3, -2.0);
        assert_eq!(names(&f), "Open windows 3 4 5 6 7 8 9 10");
        turn(&mut f, 0, -50.0);
        assert_eq!(names(&f), "Open windows 7 8 9 10 11 12 13 14");
        turn(&mut f, 1, 50.0);
        assert_eq!((names(&f), f.open[0].size), ("Open windows 1 2 3 4 5 6 7 8".into(), size));
        // Keys go on to what isn't in sight.
        let mut last = String::new();
        for _ in 0..20 {
            last = key(&mut f, "Down");
        }
        assert_eq!((names(&f).as_str(), last.as_str()), ("Open windows 7 8 9 10 11 12 13 14", "/right/0/steps/0/auto/13"));
        for _ in 0..20 {
            last = key(&mut f, "Up");
        }
        assert!(names(&f).starts_with("Open windows 1 2") && last.ends_with("/auto/0") || last == "/center", "{last}: {}", names(&f));
        // A limit of its own, or that of the face.
        show(&mut f, json!({"type": "wings", "left": [{"steps": [all(json!({"grows": "down", "lines": 4}))]}], "right": [{"steps": [all(json!({"grows": "down", "max": 2}))]}]}));
        assert_eq!(names(&f), "1 2 3 4 1 2");
        show(&mut f, json!({"type": "wings", "right": [{"steps": [group()], "most": 3}]}));
        assert_eq!(names(&f), "Open windows 1 2");

        // In its band alone, it stays in one step.
        show(&mut f, json!({"type": "wings", "right": [{"steps": [all(json!({}))]}]}));
        let l = slots(&f);
        assert!(l.len() >= 3 && l.len() < 14 && l.iter().all(|s| near(s.1.min.y, l[0].1.min.y)), "{l:?}");
        turn(&mut f, 0, -3.0);
        assert!(names(&f).starts_with("4 5 6"), "{}", names(&f));

        // Shine: ray beside ray above the center, and what they are is a head below them. Or some along each ray.
        show(&mut f, json!({"type": "shine", "pies": [{"rays": [group()]}]}));
        let l = slots(&f);
        assert_eq!(names(&f), "Open windows 1 2 3 4 5 6 7 8 9 10 11 12 13 14");
        assert!(l[1..].iter().all(|s| s.1.max.y <= l[0].1.min.y + 1.0) && l[1..].windows(2).all(|w| near(w[1].1.min.x, w[0].1.max.x)), "{l:?}");
        show(&mut f, json!({"type": "shine", "pies": [{"rays": [group()], "most": 3}, {"heads": [{"category": "Below"}]}]}));
        let l = slots(&f);
        let ray = |n: usize| l[1 + n].1.center().x;
        assert!(near(ray(0), ray(2)) && ray(3) > ray(2) && l[1].1.center().y > l[3].1.center().y, "{l:?}");
        // Heads: one around the other, with so many in each.
        show(&mut f, json!({"type": "shine", "pies": [{"heads": [all(json!({"grows": "down", "lines": 2}))], "most": 3}, {"rays": [{"button": "One"}]}]}));
        assert_eq!(names(&f), "1 2 3 4 5 6 One");
        turn(&mut f, 1, -1.0);
        assert_eq!(names(&f), "4 5 6 7 8 9 One");
        turn(&mut f, 1, -9.0);
        assert_eq!(names(&f), "10 11 12 13 14 One");

        // Rings: from the first one outwards, three of them if nothing else is said. The last one is scrolled.
        show(&mut f, json!({"type": "rings", "rings": [{"curves": [group()]}]}));
        let l = slots(&f);
        let far = |r: &Rect| r.center().to_vec2().length();
        assert!(names(&f).starts_with("Open windows 1 2 3") && l.len() == 15 && far(&l[14].1) > far(&l[0].1) + 40.0, "{l:?}");
        show(&mut f, json!({"type": "rings", "rings": [{"curves": [group(), {"button": "Else"}]}], "slices": [{"arc": [0, 0.5], "ring": 0, "most": 2}]}));
        let (l, n) = (slots(&f), names(&f));
        assert!(l.len() < 14 && l[..l.len() - 1].iter().all(|s| s.1.max.x > 0.0) && l[l.len() - 1].0 == "Else", "{n}");
        turn(&mut f, l.len() - 2, -20.0);
        assert!(names(&f).ends_with("13 14 Else") && names(&f).starts_with(&n[..14]), "{} was {n}", names(&f));
        f.ask(Ask::End);
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn keys_of_items_are_never_typed_behind_a_menu() {
        let keys = json!([{"hotkey": "Q", "does": "x"}, {"hotkey": "MMouse", "does": "x"}, {"hotkey": "RMouse", "does": "x"}]);
        let set = bindcore::Set { name: "menu".into(), keys: KeySet { keys: serde_json::from_value(keys).unwrap(), ..Default::default() }, ..Default::default() };
        let over = |p: &str| (1isize, p.to_string());
        let k = MenuKeys { table: Arc::new(bindcore::Table::new(vec![set], &|c| Some(Code(c.to_ascii_uppercase() as u16)))), at: vec![Holds::Over(vec![over("/a")]), Holds::Over(vec![over("/a")]), Holds::Anywhere] };
        let on = |n: usize| (k.takes(n, Some(&over("/a"))), k.takes(n, Some(&over("/b"))), k.takes(n, None));
        assert_eq!((on(0), on(1), on(2)), ((true, true, true), (true, false, false), (true, true, true)));
        assert!(!k.holds(0, None) && k.holds(0, Some(&over("/a"))));
    }
}
