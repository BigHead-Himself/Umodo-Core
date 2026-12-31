//! The menu of a Launcher: as large as there is room for, and what can be done with its buttons besides clicking them.

use super::*;
use egui::{Key, Rect, Response, ScrollArea, Sense, Stroke, StrokeKind, UiBuilder, Vec2, pos2};
use metalcore::files::{self, Behind, TILES};
use umodo_core::menus::{Ask, draw, front};
use umodo_formats::types::menu::Thing;
use umodo_formats::types::metal::{Control, Menulet, Part, Tiles};
use umodo_formats::types::run::Does;

pub use metalcore::widgets::show::nothing;

/// What it takes to be put in order, or into a folder.
const LOADS: &[&str] = &["app", "area", LOAD];

/// A button, the name of a group, or the place of a group that nothing is in.
#[derive(Clone)]
pub struct Slot {
    path: String,
    rect: Rect,
    /// The entry that it opens.
    pub id: Option<String>,
    /// The group that it is in, or that it names.
    pub group: Option<String>,
    head: bool,
    usable: bool,
}

/// What stands behind the menu.
struct Show<'a> {
    menu: &'a Menu,
    icons: &'a mut Icons,
    values: &'a mut BTreeMap<String, Value>,
    on: Option<String>,
    /// How high large buttons are, unless the menu says it.
    high: f64,
    slots: Vec<(Slot, Response)>,
    over: Option<String>,
    /// What was clicked. True: a slot that has nothing to click on of its own.
    run: Vec<(Does, Map<String, Value>, bool)>,
    menus: Vec<(Menulet, Rect, bool)>,
}

impl Show<'_> {
    /// Whether the last slot is one that a radial menu draws itself.
    fn plain(&self) -> bool {
        self.slots.last().is_some_and(|s| s.0.usable)
    }
}

impl Behind for Show<'_> {
    fn value(&self, name: &str) -> Option<Value> {
        self.values.get(name).cloned()
    }
    fn set(&mut self, name: &str, v: Value) {
        self.values.insert(name.into(), v);
    }
    fn things(&mut self, name: &str) -> Vec<Thing> {
        front::things_lately(core(), self.menu, name)
    }
    fn auto_slot(&self, name: &str) -> (Option<Part>, Option<Does>) {
        let (mut p, d) = front::auto_slot(core(), self.menu, name);
        if let Some(p) = p.as_mut().filter(|p| p.more.r#as.as_deref() == Some("tile")) {
            p.more.height.get_or_insert(self.high);
        }
        (p, d)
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
    fn is(&self, f: &str) -> bool {
        core().formula(f, &Map::new()).is_ok_and(|v| !matches!(v, Value::Null | Value::Bool(false)))
    }
    fn run(&mut self, does: &Does, with: Map<String, Value>, _: Rect) {
        self.run.push((does.clone(), with, self.plain()));
    }
    fn menu(&mut self, m: &Menulet, at: Rect) {
        self.menus.push((m.clone(), at, self.plain()));
    }
    fn slot(&mut self, path: &str, part: &Part, with: &Map<String, Value>, r: &Response) {
        let what = part.what.as_ref().map(|w| w.0);
        let said = |k: &str| with.get(k).and_then(Value::as_str).map(str::to_string);
        let head = what == Some(Control::Category) && path.contains("/category/");
        let group = if head { part.is(Control::Category).and_then(Value::as_str).map(str::to_string) } else { said("category") };
        let usable = matches!(what, Some(Control::Button | Control::MenuButton | Control::Plus | Control::Delete | Control::AskAi | Control::Checkbox | Control::Switch | Control::Toggle));
        self.slots.push((Slot { path: path.into(), rect: r.rect, id: said("id"), group, head, usable }, r.clone()));
    }
    fn over(&mut self, path: &str) {
        self.over = Some(path.into());
    }
    fn marked(&self, path: &str) -> bool {
        self.on.as_deref() == Some(path)
    }
}

/// How high large buttons are and how wide they lie, so that all of them are in sight: as large as they can be, and about as
/// wide for their height as the room is.
fn block(t: &Theme, m: &Menu, room: Vec2) -> (f64, f32) {
    let usual = (82.0, m.width.map_or(860.0, |w| w as f32).min(room.x).max(60.0));
    let Some(Tiles::Slot(p)) = &m.layout else { return usual };
    let Some(auto) = p.text(Control::Auto).filter(|_| m.width.is_none()) else { return usual };
    if front::auto_slot(core(), m, auto).0.is_none_or(|p| files::tile_size(&p).is_none() || p.more.height.is_some()) {
        return usual;
    }
    // How many there are in each group.
    let (mut groups, mut now): (Vec<usize>, Option<Option<String>>) = (vec![], None);
    let mut l = front::things_lately(core(), m, auto);
    files::of_categories(&mut l, &p.more.shows);
    for x in &l {
        if groups.is_empty() || p.more.category_first && now.as_ref() != Some(&x.category) {
            groups.push(0);
            now = Some(x.category.clone());
        }
        *groups.last_mut().unwrap() += !files::is_empty(x) as usize;
    }
    let head = if p.more.category_first && l.iter().any(|x| x.category.is_some()) { t.row() + 12.0 } else { 0.0 };
    let most = groups.iter().copied().max().unwrap_or(0).max(1);
    [132.0f32, 120.0, 108.0, 95.0, 82.0].into_iter().find_map(|h| {
        let one = vec2((h * 1.12).round(), h) + TILES;
        let fit = ((room.x + TILES.x) / one.x) as usize;
        let of = |c: usize| {
            let high: f32 = groups.iter().map(|n| head + if *n == 0 { t.row() * 1.6 } else { n.div_ceil(c) as f32 * one.y }).sum();
            (vec2(c as f32 * one.x - TILES.x, high), c)
        };
        // Rows are about as long as each other, so not every number of columns comes about.
        let real = |c: &usize| groups.iter().any(|n| *n > 0 && n.div_ceil(n.div_ceil(*c)) == *c);
        let l = (1..=fit.min(most)).filter(real).map(of).filter(|x| x.0.y <= room.y);
        let far = |s: Vec2| ((s.x / s.y) / (room.x / room.y).clamp(0.8, 2.4)).ln().abs();
        l.min_by(|a, b| far(a.0).total_cmp(&far(b.0))).map(|x| (h as f64, x.0.x))
    }).unwrap_or(usual)
}

/// Around a radial menu.
const EDGE: f32 = 10.0;
/// How large one is drawn, next to how large it is where it opens at the mouse.
const LEAST: f32 = 0.625;
const MOST: f32 = 1.5;

/// A theme whose texts and rows are so much larger or smaller.
fn sized(t: &Theme, k: f32) -> Arc<Theme> {
    let mut n = t.clone();
    let s = &mut n.size;
    (s.text, s.title, s.mono, s.small) = (s.text * k, s.title * k, s.mono * k, s.small * k);
    Arc::new(n)
}

/// The room that it takes if its circle is in the middle.
fn needs(l: &draw::Radial) -> Vec2 {
    vec2(l.reach[0].max(l.reach[2]), l.reach[1].max(l.reach[3])) * 2.0
}

impl Launcher {
    pub fn buttons(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View, enter: bool) {
        let (t, area) = (th(ui), v.area);
        let Some(h) = self.at.get_mut(&area) else { return };
        let (m, all) = h.menu();
        let of = h.of.clone();
        // Whether its groups are those that somebody makes.
        let own = launcher::own(core(), &of);
        let mine = match &own { Some(m) => launcher::auto_in(&m.doc).is_some_and(|a| !a.categories.is_empty()), None => launcher::chosen(core(), &of, "group") == "in-my-folders" };
        let foot = if mine { t.row() + 12.0 } else { 0.0 };
        let room = Rect::from_min_size(ui.cursor().min, (ui.available_size() - vec2(0.0, foot)).max(vec2(40.0, 40.0)));
        // Keys go from button to button. The mouse has the say again as soon as it moves.
        if ui.input(|i| i.pointer.delta() != Vec2::ZERO) {
            h.on = None;
        }
        let keys = v.focus && h.folder.is_none() && !egui::Popup::is_any_open(ui.ctx());
        let dir = [(Key::ArrowUp, vec2(0.0, -1.0)), (Key::ArrowDown, vec2(0.0, 1.0)), (Key::ArrowLeft, vec2(-1.0, 0.0)), (Key::ArrowRight, vec2(1.0, 0.0))].into_iter().find(|d| keys && ui.input(|i| i.key_pressed(d.0)));
        if let Some((_, d)) = dir {
            let from = h.on.as_ref().and_then(|p| h.was.iter().find(|w| w.0 == *p)).map(|w| w.1);
            if let Some(n) = front::beside(from, d, h.was.iter().map(|w| w.1)) {
                h.on = Some(h.was[n].0.clone());
            }
        }
        let mut b = Show { menu: &m, icons: &mut self.icons, values: &mut h.values, on: h.on.clone(), high: 82.0, slots: vec![], over: None, run: vec![], menus: vec![] };
        let radial = m.r#type.is_some_and(|k| k != MenuType::Standard);
        // The outline of the slot that the mouse is over, and all of a radial menu as one thing to click on.
        let (mut round, mut whole): (Vec<Pos2>, Option<Response>) = (vec![], None);
        if radial {
            // As large as it can be with its circle in the middle of the room.
            let l = draw::lay(ui, &m, &mut b);
            let (need, free) = (needs(&l), room.size() - Vec2::splat(2.0 * EDGE));
            let k = ((free / need).min_elem() * 16.0).floor() / 16.0;
            let k = k.clamp(LEAST, MOST);
            let mut l = l.times(k);
            let t = sized(&t, k);
            // What they say about themselves isn't larger than elsewhere.
            let tips: Vec<Option<String>> = l.slots.iter_mut().map(|s| s.part.more.tip.take()).collect();
            let need = need * k + Vec2::splat(2.0 * EDGE);
            let size = need.max(room.size() - Vec2::splat(1.0));
            let mut draw = |ui: &mut Ui| {
                let (r, all) = ui.allocate_exact_size(size, Sense::click_and_drag());
                t.within(ui, |ui| draw::radial(ui, &l, r.center(), m.upright, &mut b));
                (r.center(), all)
            };
            let mut inner = ui.new_child(UiBuilder::new().id_salt("round").max_rect(room));
            let fits = need.x <= room.width() && need.y <= room.height();
            let (c, r) = if fits { draw(&mut inner) } else { ScrollArea::both().id_salt("round").auto_shrink([false, false]).show(&mut inner, draw).inner };
            if let Some(n) = b.over.as_ref().and_then(|o| l.slots.iter().position(|s| s.path == *o)) {
                round = l.slots[n].shape.outline(1.5).into_iter().map(|p| p + c.to_vec2()).collect();
                if let Some(tip) = tips[n].as_deref().filter(|t| !t.is_empty()) {
                    let at = Rect::from_points(&round);
                    ui.interact(at, ui.scope_id().with(("tip", &l.slots[n].path)), Sense::hover()).tip(tip);
                }
            }
            if !r.clicked() {
                b.run.retain(|x| !x.2);
                b.menus.retain(|x| !x.2);
            }
            whole = Some(r);
        } else {
            let (high, wide) = block(&t, &m, room.size() - vec2(16.0, 8.0));
            b.high = high;
            let key = ui.scope_id().with("how high the buttons are");
            let was: f32 = ui.data(|d| d.get_temp(key)).unwrap_or(0.0);
            let mut inner = ui.new_child(UiBuilder::new().id_salt("rows").max_rect(room));
            flow::scroll_y(&mut inner, "rows", |ui| {
                let from = ui.cursor().min;
                let side = vec2((ui.available_width() - wide) / 2.0, (room.height() - was) / 2.0).max(Vec2::ZERO).floor();
                let one = UiBuilder::new().max_rect(Rect::from_min_size(from + side, vec2(wide, f32::INFINITY))).layout(egui::Layout::top_down(egui::Align::Min));
                let r = ui.scope_builder(one, |ui| {
                    ui.set_width(wide);
                    draw::standard(ui, &m, &mut b);
                }).response.rect;
                ui.advance_cursor_after_rect(Rect::from_min_max(from, pos2(from.x + ui.available_width(), r.max.y)));
                if (r.height() - was).abs() > 0.5 {
                    ui.data_mut(|d| d.insert_temp(key, r.height()));
                    ui.ctx().request_discard("the buttons are as high as they are only now");
                }
            });
        }
        ui.advance_cursor_after_rect(room);
        let Show { slots, over, run: mut ran, menus, .. } = b;
        h.was = slots.iter().filter(|s| s.0.usable).map(|s| (s.0.path.clone(), s.0.rect)).collect();
        let hot = over.and_then(|o| slots.iter().find(|s| s.0.path == o)).cloned();
        if ui.input(|i| i.pointer.any_pressed()) {
            h.pressed = hot.as_ref().map(|s| s.0.path.clone());
        }
        let entry = |s: &Slot| s.id.as_ref().and_then(|id| all.iter().find(|e| e.id == *id));
        // What one can do with a button, and with the name of a folder.
        let (mut goes, mut asked, mut name) = (None, None, None);
        let mouse = ui.input(|i| i.pointer.latest_pos());
        for (s, r) in &slots {
            let r = match &whole { None => r, Some(w) if h.pressed.as_ref() == Some(&s.path) => w, _ => continue };
            if let Some(e) = entry(s) {
                cx.drag(r, || load_of(e, area));
                if r.middle_clicked() {
                    goes = Some((e.to.clone(), How::Tab));
                }
                if r.secondary_clicked() {
                    asked = mouse;
                    h.about = Some(e.id.clone());
                }
            } else if mine && s.head && (r.clicked() || r.secondary_clicked()) && s.group.as_deref() != Some(launcher::OTHERS) {
                let at = if whole.is_some() { mouse.unwrap_or(s.rect.center()) } else { pos2(s.rect.center().x - 118.0, s.rect.max.y + 4.0) };
                name = s.group.clone().map(|g| (g, at));
            }
        }
        // Something is carried over it.
        let mut put = None;
        if let Some((s, r)) = &hot && (s.id.is_some() || mine && s.group.is_some()) {
            let r = whole.as_ref().unwrap_or(r);
            if cx.over(r, LOADS).is_some_and(|l| l.with["launcher"] == json!(area)) {
                let line = Stroke::new(1.6, t.c.accent);
                if round.is_empty() {
                    ui.painter().rect_stroke(s.rect, t.round(), line, StrokeKind::Inside);
                } else {
                    round.push(round[0]);
                    ui.painter().add(egui::Shape::line(round, line));
                }
            }
            put = cx.dropped(r, LOADS).filter(|l| l.with["launcher"] == json!(area)).map(|l| (l, s.clone()));
        }
        // The keys press a button as the mouse does.
        if enter && let Some(p) = &h.on && let Some((s, _)) = slots.iter().find(|s| s.0.path == *p) {
            match entry(s) {
                Some(e) => goes = Some((e.to.clone(), How::Here)),
                None => ran.extend(part_does(&m, p).map(|d| (d, Map::new(), true))),
            }
        }
        for (menu, at, _) in menus {
            match menu {
                Menulet::File(f) => core().menus.ask(Ask::Show { name: f, with: Map::new() }),
                Menulet::Layout(l) => h.inner = Some((l, at.left_bottom())),
            }
        }
        if let Some((l, at)) = h.inner.clone() {
            let mut b = Show { menu: &m, icons: &mut self.icons, values: &mut h.values, on: None, high: 82.0, slots: vec![], over: None, run: vec![], menus: vec![] };
            let r = Pop::quick(("a menu in the launcher", area)).at(at).wide(230.0).show(ui.ctx(), |ui| files::tiles(ui, &l, "/inner", &mut b));
            if r.ended.is_some() || !b.run.is_empty() {
                h.inner = None;
            }
            ran.extend(b.run);
        }
        if name.is_some() {
            h.folder = name;
        }
        for (does, with, _) in ran {
            match with.get("id").and_then(Value::as_str).and_then(|id| all.iter().find(|e| e.id == *id)) {
                Some(e) => goes = Some((e.to.clone(), How::Here)),
                None => super::run(&does, with),
            }
        }
        let about = h.about.as_ref().and_then(|a| all.iter().find(|e| e.id == *a)).cloned();
        if let Some(e) = about {
            let at = asked.or(mouse).unwrap_or(room.center());
            pop::menu_at(ui, ui.scope_id().with("about a button"), asked, |ui| self.menu_of(ui, cx, area, &e, at));
        }
        if let Some((l, s)) = put {
            self.put(cx, area, &l, &s);
        }
        if mine {
            ui.add_space(4.0);
            let r = flow::middle(ui, |ui| ui.btn("folder-plus", "New folder", "Drag buttons into it"));
            if r.clicked() {
                self.new_folder(cx, area, None, pos2(r.rect.center().x - 118.0, r.rect.min.y - 150.0));
            }
        }
        self.folder(ui, cx, area);
        if let Some((to, how)) = goes {
            go(cx, &to, how, area);
        }
    }
}

/// What a slot of the file itself does.
fn part_does(m: &Menu, path: &str) -> Option<Does> {
    crate::menus::part_at(m, path)?.more.does
}
