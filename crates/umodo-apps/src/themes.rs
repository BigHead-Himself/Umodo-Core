//! Themes: gets them, tries them, uses them, and builds new ones on a sample that has everything in it.

use crate::catalog::{Entry, Goods, Shop};
use crate::menus::Pics;
use egui::{Align2, Color32, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use metalcore::widgets::draw::{self, PARTS, STATES};
use metalcore::*;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use umodo_core::core;
use umodo_core::packages::Offer;
use umodo_core::services;
use umodo_formats::doc::File;
use umodo_formats::types::common::{Color, Head};
use umodo_formats::types::look::{COLORS, Scheme, Theme as Doc};
use umodo_host::*;

pub const NAME: &str = "themes";

const KINDS: [&str; 3] = ["Umodo Themes", "Menu Themes", "Backgrounds of Menus"];

/// What the files of themes say. All cards ask for it in every frame, and going through the folders for each of them would
/// take far longer than all that is drawn.
#[derive(Default)]
struct Seen {
    since: Option<Instant>,
    all: Vec<(String, String, PathBuf)>,
    /// By the name and the title of an entry.
    of: BTreeMap<(String, String), Option<(String, String)>>,
}

thread_local! {
    static SEEN: RefCell<Seen> = Default::default();
}

/// Files of themes were written, or may have been.
fn look_again() {
    SEEN.set(Seen::default());
}

/// The text of a theme's file, also of one that isn't here yet, and the name of the file.
fn text_of(e: &Entry) -> Option<(String, String)> {
    SEEN.with_borrow_mut(|s| {
        // Somebody else can change them too.
        if s.since.is_none_or(|t| t.elapsed() > Duration::from_millis(500)) {
            *s = Seen { since: Some(Instant::now()), all: services::themes(core()), of: Default::default() };
        }
        let Seen { all, of, .. } = s;
        of.entry((e.name().into(), e.offer.title.clone())).or_insert_with(|| find(e, all)).clone()
    })
}

fn find(e: &Entry, all: &[(String, String, PathBuf)]) -> Option<(String, String)> {
    let c = core();
    if let Some(t) = all.iter().find(|t| t.0 == e.name() || t.0 == e.offer.title) {
        return Some((t.0.clone(), t.1.clone()));
    }
    let below = format!("themes/{}/assets/themes", e.name());
    let stem = |p: &str| p.rsplit('/').next().unwrap_or("").trim_end_matches(".ulook").to_string();
    if let Some((p, d)) = umodo_core::home::shipped(&format!("offers/{below}")).next() {
        return Some((stem(p), String::from_utf8_lossy(d).into_owned()));
    }
    let p = umodo_core::home::files(&c.home.local("cache").join("offers").join(below), &["ulook"], &[]).into_iter().next()?;
    Some((p.file_stem()?.to_string_lossy().into_owned(), std::fs::read_to_string(&p).ok()?))
}

fn is_own(name: &str) -> bool {
    services::own_themes(core()).join(format!("{name}.ulook")).exists()
}

/// What a file is for: "menus", or everything.
fn is_for(text: &str) -> &'static str {
    let v: Value = serde_json::from_str(text).unwrap_or_default();
    if v["infos"]["for"] == "menus" { KINDS[1] } else { KINDS[0] }
}

struct Looks {
    /// The theme of an entry, by its name: worked out once for the same file.
    made: BTreeMap<String, (String, Arc<Theme>)>,
    /// The one under the mouse.
    over: Option<String>,
    pics: Pics,
}

impl Looks {
    fn theme(&mut self, e: &Entry) -> Arc<Theme> {
        let light = services::is_light(core());
        if e.name() == "Umodo" {
            return self.made.entry(format!("umodo {light}")).or_insert_with(|| (String::new(), Arc::new(if light { Theme::light() } else { Theme::dark() }))).1.clone();
        }
        let Some((_, text)) = text_of(e) else { return Arc::new(Theme::dark()) };
        let key = format!("{} {light}", e.name());
        match self.made.get(&key) {
            Some((s, t)) if *s == text => t.clone(),
            _ => {
                let t = Arc::new(umodo_host::host::theme(&Look { files: vec![text.clone()], light, ..Default::default() }));
                self.made.insert(key, (text, t.clone()));
                t
            }
        }
    }
}

/// What is used now: the theme of everything, of menus, and the picture behind menus.
fn used(e: &Entry) -> bool {
    let s = &core().settings;
    match e.offer.category.as_str() {
        "Backgrounds of Menus" => s.text("umodo", "menu-background") == e.offer.text,
        "Menu Themes" => s.text("umodo", "menu-theme") == e.name(),
        _ => s.text("umodo", "theme") == text_of(e).map_or(e.name().to_string(), |t| t.0),
    }
}

fn use_it(cx: &mut Cx, e: &Entry, app: Option<&str>) {
    let c = core();
    let name = text_of(e).map_or(e.name().to_string(), |t| t.0);
    let r = match (e.offer.category.as_str(), app) {
        ("Backgrounds of Menus", _) => c.settings.set("umodo", "menu-background", Some(json!(if used(e) { "" } else { &e.offer.text }))),
        ("Menu Themes", _) => c.settings.set("umodo", "menu-theme", Some(json!(if used(e) { "" } else { e.name() }))),
        (_, Some(a)) => {
            let mut m = c.settings.get("umodo", "themes-for").as_object().cloned().unwrap_or_default();
            if m.get(a) == Some(&json!(name)) { m.remove(a); } else { m.insert(a.into(), json!(name)); }
            c.settings.set("umodo", "themes-for", Some(json!(m)).filter(|_| !m.is_empty()))
        }
        _ => c.settings.set("umodo", "theme", Some(json!(name))),
    };
    match r {
        Ok(()) => c.look_again(),
        Err(x) => cx.toast("circle-alert", x),
    }
}

/// A small window as it looks in a theme.
pub fn mini(ui: &Ui, r: Rect, t: &Theme) {
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    let k = (r.width() / 190.0).clamp(0.6, 2.2);
    let round = |x: f32| (t.shape.round * x * k).min(9.0 * k);
    p.rect_filled(r, 4.0, t.c.bg);
    let bar = Rect::from_min_size(r.min, vec2(r.width(), 15.0 * k));
    p.rect_filled(bar, 0.0, t.c.app_bar);
    let tab = Rect::from_min_size(bar.min + vec2(6.0 * k, 3.0 * k), vec2(44.0 * k, 12.0 * k));
    p.rect_filled(tab, round(0.5), t.c.panel);
    let text = |at: egui::Pos2, s: &str, size: f32, c: Color32| {
        p.text(at, Align2::LEFT_CENTER, s, egui::FontId::proportional(size * k), c);
    };
    text(tab.left_center() + vec2(5.0 * k, 0.0), "Notes", 7.5, t.c.text_strong);
    text(pos2(tab.max.x + 8.0 * k, tab.center().y), "Tasks", 7.5, t.c.text_2);
    let side = Rect::from_min_max(pos2(r.min.x, bar.max.y), pos2(r.min.x + 52.0 * k, r.max.y));
    p.rect_filled(side, 0.0, t.c.inner_panel);
    for (n, s) in ["Harbor", "Field guide", "Kiln"].iter().enumerate() {
        let y = side.min.y + (10.0 + 12.0 * n as f32) * k;
        if n == 1 {
            p.rect_filled(Rect::from_min_size(pos2(side.min.x + 3.0 * k, y - 6.0 * k), vec2(46.0 * k, 12.0 * k)), round(0.5), theme::mix(t.c.inner_panel, t.c.accent, 0.3));
        }
        p.circle_filled(pos2(side.min.x + 9.0 * k, y), 2.2 * k, if n == 1 { t.c.accent } else { t.c.folder });
        text(pos2(side.min.x + 14.0 * k, y), s, 7.0, if n == 1 { t.c.text_strong } else { t.c.text_2 });
    }
    let main = Rect::from_min_max(pos2(side.max.x, bar.max.y), r.max);
    p.rect_filled(main, 0.0, t.c.panel);
    let nest = Rect::from_min_max(main.min + vec2(6.0, 6.0) * k, pos2(main.max.x - 6.0 * k, main.min.y + 50.0 * k));
    if t.shape.shadow > 0.0 {
        p.add(egui::epaint::Shadow { offset: [0, 2], blur: (6.0 * k) as u8, spread: 0, color: Color32::from_black_alpha((t.shape.shadow * 160.0) as u8) }.as_shape(nest, round(1.0)));
    }
    p.rect(nest, round(1.0), t.c.raised, Stroke::new(t.shape.border, t.c.border), StrokeKind::Inside);
    text(nest.min + vec2(6.0, 9.0) * k, "A quiet place", 9.0, t.c.text_strong);
    text(nest.min + vec2(6.0, 20.0) * k, "Ferns grow where the", 7.0, t.c.text);
    text(nest.min + vec2(6.0, 28.0) * k, "sun comes late.", 7.0, t.c.muted);
    let on = Rect::from_min_size(nest.min + vec2(6.0, 34.0) * k, vec2(30.0, 11.0) * k);
    if t.shape.glow > 0.0 {
        draw::glow(&p, on, egui::CornerRadius::same(round(0.8) as u8), t.c.glow_color.gamma_multiply(t.shape.glow * 0.5), (5.0 * k) as u8);
    }
    p.rect_filled(on, round(0.8), t.c.accent);
    p.text(on.center(), Align2::CENTER_CENTER, "Save", egui::FontId::proportional(7.0 * k), t.c.on_accent);
    let no = on.translate(vec2(34.0 * k, 0.0));
    p.rect(no, round(0.8), t.c.raised_2, Stroke::new(t.shape.border, t.c.border), StrokeKind::Inside);
    p.text(no.center(), Align2::CENTER_CENTER, "Later", egui::FontId::proportional(7.0 * k), t.c.text);
    let y = nest.max.y + 8.0 * k;
    if y + 6.0 * k < r.max.y {
        let g = Rect::from_min_size(pos2(nest.min.x, y - 2.0 * k), vec2(nest.width() * 0.62, 5.0 * k));
        p.rect_filled(g, 3.0, t.c.inset);
        p.rect_filled(Rect::from_min_size(g.min, vec2(g.width() * 0.6, g.height())), 3.0, t.c.progress);
        let tag = Rect::from_min_size(pos2(g.max.x + 6.0 * k, y - 4.0 * k), vec2(26.0, 9.0) * k);
        p.rect_filled(tag, round(0.5), theme::mix(t.c.raised_2, t.c.accent_2, 0.4));
        p.text(tag.center(), Align2::CENTER_CENTER, "plants", egui::FontId::proportional(6.5 * k), t.c.chip_ink);
    }
    p.rect_stroke(r, 4.0, Stroke::new(1.0, t.c.border), StrokeKind::Inside);
}

impl Looks {
    fn draw(&mut self, ui: &mut Ui, r: Rect, e: &Entry) {
        match e.offer.category.as_str() {
            "Backgrounds of Menus" => { crate::kit::picture_over(ui, r, &e.offer.text); }
            "Menu Themes" => {
                // One menu of each type, in this theme.
                let c = core();
                let t = self.theme(e);
                ui.painter().rect_filled(r, 4.0, theme::mix(t.c.bg, t.c.minor, 0.12));
                let l: Vec<_> = ["Colors", "Go", "Umodo", "Text"].iter().filter_map(|n| c.menus.get(n)).take(if r.width() > 230.0 { 3 } else { 2 }).collect();
                let w = r.width() / l.len().max(1) as f32;
                for (n, f) in l.into_iter().enumerate() {
                    let mut f = f.clone();
                    let mut doc = (*f.doc).clone();
                    doc.look = Some(umodo_formats::types::menu::Look::File(e.name().into()));
                    f.doc = doc.into();
                    f.name = format!("{} in {}", f.name, e.name());
                    if let Some(p) = self.pics.get(&f) {
                        crate::kit::picture_in(ui, Rect::from_min_size(r.min + vec2(n as f32 * w, 0.0), vec2(w, r.height())).shrink(4.0), &p.to_string_lossy());
                    }
                }
            }
            _ => { let t = self.theme(e); mini(ui, r, &t) }
        }
    }
}

impl Goods for Looks {
    fn more(&self) -> Vec<Entry> {
        let c = core();
        let e = |name: &str, title: String, about: String, by: &str, category: &str, text: String| Entry { offer: Offer { name: name.into(), kind: "theme".into(), title, icon: "palette".into(), hue: 280.0, about, by: by.into(), category: category.into(), text, ..Default::default() }, have: None, newer: false, part: true };
        let mut l = vec![e("Umodo", "Umodo".into(), "Green and violet on dark gray, or on white.".into(), "Umodo", KINDS[0], String::new())];
        let mine = services::own_themes(c);
        let shipped = c.home.shipped_folder();
        for (name, text, path) in services::themes(c) {
            let by = if path.starts_with(&mine) { "You" } else if path.starts_with(&shipped) { "Umodo" } else { continue };
            let v: Value = serde_json::from_str(&text).unwrap_or_default();
            l.push(e(&name, v["title"].as_str().unwrap_or(&name).into(), v["about"].as_str().unwrap_or("").into(), by, is_for(&text), String::new()));
        }
        for (root, from) in c.home.all("backgrounds") {
            for p in umodo_core::home::files(&root, &["png", "jpg", "jpeg", "webp"], &[]) {
                let n = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                l.push(e(&format!("background/{n}"), n, "A picture behind menus.".into(), if from.is_empty() { "You" } else { "Umodo" }, KINDS[2], p.to_string_lossy().into_owned()));
            }
        }
        l
    }
    fn categories(&self, e: &Entry) -> Vec<(String, String)> {
        let c = if e.offer.category.is_empty() { KINDS[0] } else { &e.offer.category };
        let icon = match KINDS.iter().position(|k| *k == c) { Some(1) => "square-menu", Some(2) => "image", _ => "palette" };
        vec![(c.into(), icon.into())]
    }
    fn first(&self) -> &'static [&'static str] {
        &KINDS
    }
    fn high(&self) -> f32 {
        110.0
    }
    fn picture(&mut self, ui: &mut Ui, r: Rect, e: &Entry) {
        self.draw(ui, r, e);
    }
    fn page(&mut self, ui: &mut Ui, _: &mut Cx, e: &Entry, _: Area) {
        let w = ui.available_width().min(520.0);
        let (r, _) = ui.allocate_exact_size(vec2(w, w * 0.56), Sense::hover());
        self.draw(ui, r, e);
    }
    fn button(&mut self, ui: &mut Ui, e: &Entry, big: bool) -> bool {
        if !e.is_here() || e.newer {
            return false;
        }
        let on = used(e);
        if ui.add(Btn::new(if on { "In use" } else { "Use" }).icon("check").small_if(!big).on(on)).clicked() {
            let c = core();
            let menus = e.offer.category != KINDS[0] && !e.offer.category.is_empty();
            if !on || menus {
                let mut cx = Cx::new(NAME, Arc::new(NoServices), Waker(Arc::new(|| ())));
                use_it(&mut cx, e, None);
                c.wake_apps();
            }
        }
        true
    }
    fn switches(&self) -> bool {
        false
    }
    fn over(&mut self, e: Option<&Entry>) {
        self.over = e.map(|e| e.offer.name.clone());
    }
}

// ----- building ------------------------------------------------------------------------------------------------------

/// What the controls of the sample are set to.
#[derive(Clone, Debug)]
struct Sample {
    text: String,
    number: f64,
    slide: f64,
    on: [bool; 4],
    pick: Option<usize>,
    tab: usize,
    way: usize,
    tags: Vec<String>,
}

impl Default for Sample {
    fn default() -> Self {
        Sample { text: "Quiet places".into(), number: 12.0, slide: 40.0, on: [true, false, true, true], pick: Some(1), tab: 0, way: 0, tags: vec!["plants".into(), "book".into()] }
    }
}

/// A theme that is being built.
struct Work {
    name: String,
    doc: Doc,
    /// As it was read last.
    seen: String,
    part: String,
    state: String,
    light: bool,
    sample: Sample,
    find: String,
}

impl Work {
    fn path(name: &str) -> PathBuf {
        services::own_themes(core()).join(format!("{name}.ulook"))
    }

    fn open(name: &str) -> Option<Work> {
        let text = std::fs::read_to_string(Work::path(name)).ok()?;
        let doc = File::<Doc>::read(&text).ok()?.data;
        Some(Work { name: name.into(), light: doc.scheme.map_or(services::is_light(core()), |s| s == Scheme::Light), doc, seen: text, part: String::new(), state: String::new(), sample: Sample::default(), find: String::new() })
    }

    /// What it starts from, without its own changes.
    fn below(&self) -> Theme {
        umodo_host::host::theme(&services::look_in(core(), self.doc.base.as_deref().unwrap_or(""), self.light))
    }

    fn theme(&self) -> Theme {
        let mut d = self.doc.clone();
        let below = self.below();
        d.base = Some("below".into());
        d.scheme = None;
        Theme::from_file(&d, &move |_| Some(below.clone()))
    }

    /// The one that goes with it, for the other kind of room. It is made if there is none.
    fn other(&mut self) -> Result<String, String> {
        if let Some(n) = self.doc.head.infos.0.get("goes-with").and_then(Value::as_str) && is_own(n) {
            return Ok(n.to_string());
        }
        let (word, scheme) = if self.light { ("light", Scheme::Light) } else { ("dark", Scheme::Dark) };
        let name = format!("{} {word}", self.name);
        let c = core();
        // Colors don't fit there. Corners, borders and fonts do.
        let base = self.doc.base.as_ref().map(|b| services::themes(c).iter().find(|t| t.0 == *b).and_then(|t| serde_json::from_str::<Value>(&t.1).ok()?["infos"]["goes-with"].as_str().map(str::to_string)).unwrap_or(b.clone()));
        let mut d = Doc { head: Head::new("look", 1), look: self.doc.look.clone(), base, scheme: Some(scheme) };
        d.look.colors.clear();
        d.look.parts.clear();
        d.head.title = Some(name.clone());
        d.head.infos.0.insert("goes-with".into(), json!(self.name));
        c.step("The themes are as they were", &[Work::path(&name), Work::path(&self.name)]);
        File::new(d).save(&Work::path(&name))?;
        self.doc.head.infos.0.insert("goes-with".into(), json!(name));
        self.save()?;
        Ok(name)
    }

    fn save(&mut self) -> Result<(), String> {
        let c = core();
        let p = Work::path(&self.name);
        c.step("The theme is as it was", &[p.clone()]);
        let mut f = File::<Doc>::load(&p).unwrap_or_else(|_| File::new(self.doc.clone()));
        f.data = self.doc.clone();
        f.save(&p)?;
        self.seen = std::fs::read_to_string(&p).unwrap_or_default();
        look_again();
        c.look_again();
        Ok(())
    }
}

/// Texts and what they lie on: names of colors, where that is, and the least contrast.
const PAIRS: &[(&str, &str, &str, f32)] = &[
    ("text", "panel", "Text on panels", 4.5),
    ("text", "raised", "Text in nests", 4.5),
    ("text", "raised-2", "Text on buttons", 4.5),
    ("text-strong", "hover", "Text under the cursor", 4.5),
    ("text-2", "raised", "Less important text", 4.5),
    ("muted", "panel", "Hints", 3.0),
    ("faint", "inset", "Hints in empty fields", 2.5),
    ("on-accent", "accent", "Text on main buttons", 4.5),
    ("accent-light", "raised", "The main color as text", 4.5),
    ("danger-text", "raised-2", "Text of what deletes", 4.5),
    ("text-strong", "app-bar", "Tabs of apps", 4.5),
    ("text-strong", "inner-bar", "Tabs of areas", 4.5),
    ("chip-ink", "raised-2", "Tags", 4.5),
];

fn part_of(pair: &str) -> &'static str {
    match pair {
        "Text on buttons" | "Text under the cursor" => "button",
        "Text on main buttons" => "main-button",
        "Hints in empty fields" => "field",
        "Text of what deletes" => "danger-button",
        "Tabs of areas" | "Tabs of apps" => "tab",
        "Tags" => "tag",
        "Text in nests" => "nest",
        _ => "",
    }
}

/// What is hard to read: the part, and why.
fn checks(t: &Theme) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = PAIRS.iter().filter_map(|(a, b, what, least)| {
        let k = theme::contrast(t.c.get(a)?, t.c.get(b)?);
        (k < *least).then(|| (part_of(what).to_string(), format!("{what}: contrast {k:.1}, at least {least} is needed")))
    }).collect();
    for (name, title, _) in PARTS.iter().filter(|p| t.parts.contains_key(p.0) && !["progress", "slider", "tooltip"].contains(&p.0)) {
        for (s, state) in STATES.iter().filter(|s| s.0 != "dimmed") {
            let l = draw::at(t, name, s);
            let fill = if l.fill.a() == 0 { t.c.panel } else { l.fill };
            let k = theme::contrast(l.text, fill);
            if k < 4.5 {
                out.push((name.to_string(), format!("{title}, {}: contrast {k:.1}, at least 4.5 is needed", state.to_lowercase())));
            }
        }
    }
    out
}

/// Parts whose states are shown side by side.
const IN_STATES: [(&str, &str); 7] = [("button", "Button"), ("main-button", "Main"), ("danger-button", "Delete"), ("tab", "Tab"), ("field", "Field"), ("tag", "Tag"), ("dropdown", "Dropdown")];

/// Every kind of button and box in each of its states. What the mouse is on.
fn states(ui: &mut Ui) -> Option<(String, String)> {
    let t = th(ui);
    let name = 58.0;
    let w = ((ui.available_width() - name) / STATES.len() as f32).floor();
    let mut over = None;
    let high = t.row() + 3.0;
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0 + IN_STATES.len() as f32 * high), Sense::hover());
    let p = ui.painter().clone();
    for (n, (_, text)) in STATES.iter().enumerate() {
        let c = pos2(r.min.x + name + (n as f32 + 0.5) * w, r.min.y + 6.0);
        let g = draw::line(ui, text, t.small(), t.c.muted, w - 2.0);
        draw::put(&p, Rect::from_center_size(c, g.size()), g, t.c.muted);
    }
    for (i, (part, title)) in IN_STATES.iter().filter(|p| PARTS.iter().any(|x| x.0 == p.0)).enumerate() {
        let y = r.min.y + 16.0 + (i as f32 + 0.5) * high;
        p.text(pos2(r.min.x, y), Align2::LEFT_CENTER, title, t.small(), t.c.text_2);
        for (n, (state, _)) in STATES.iter().enumerate() {
            let q = Rect::from_center_size(pos2(r.min.x + name + (n as f32 + 0.5) * w, y), vec2(w - 5.0, t.row() - 2.0));
            let l = draw::at(&t, part, state);
            p.rect(q, t.round_of(part), l.fill, Stroke::new(t.shape.border, l.line), StrokeKind::Inside);
            p.text(q.center(), Align2::CENTER_CENTER, "Text", t.small(), l.text);
            draw::note(ui.ctx(), part, q);
            if ui.input(|i| i.pointer.hover_pos()).is_some_and(|m| q.contains(m)) {
                over = Some((part.to_string(), state.to_string()));
            }
        }
    }
    over
}

/// Everything that a theme changes. The state that the mouse is on, among those that are side by side.
fn sample(ui: &mut Ui, s: &mut Sample) -> Option<(String, String)> {
    let mut over = None;
    let w = ui.available_width();
    let n = ((w / 260.0).floor() as usize).clamp(1, 4);
    ui.columns(n, |c| {
        let mut k = 0;
        let mut next = || { k += 1; (k - 1) % n };
        let u = &mut c[next()];
        nest("square-mouse-pointer", "Buttons").id("s buttons").show(u, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.btn("save", "Button", "A button. Its tooltip looks like this one");
                ui.add(Btn::new("Main").icon("check").main());
                ui.add(Btn::new("Delete").icon("trash-2").danger());
                ui.add(Btn::new("Flat").flat());
                ui.lit(&mut s.on[2], "eye", "Lit", "On and off");
                ui.add_enabled(false, Btn::new("Dimmed").icon("lock"));
            });
            toggle::segments(ui, &mut s.way, &[(0, "align-left", "Left", ""), (1, "align-center", "Middle", ""), (2, "align-right", "Right", "")]);
        });
        let u = &mut c[next()];
        nest("text-cursor-input", "Fields").id("s fields").show(u, |ui| {
            let w = ui.available_width();
            Field::new(&mut s.text).icon("pencil").faint("Type here").wide(w).show(ui);
            let mut empty = String::new();
            Field::new(&mut empty).icon("search").faint("Search").wide(w).id(ui.scope_id().with("s empty")).show(ui);
            Drop::new([Choice::new("leaf", "Ferns"), Choice::new("tree-pine", "Pines"), Choice::new("flower", "Flowers")]).wide(w).show(ui, &mut s.pick);
            Tags { faint: "Tags", known: &["plants".to_string(), "sea".to_string()], hue: Some(150.0) }.show(ui, &mut s.tags);
        });
        let u = &mut c[next()];
        nest("sliders-horizontal", "Values").id("s values").show(u, |ui| {
            Setv::new("ruler", "Slider").slide(ui, &mut s.slide, 0.0, 100.0, 1.0, "%", 50.0);
            Setv::new("hash", "Number").number(ui, &mut s.number, 0.0..=99.0, 1.0, "px");
            toggle::check(ui, &mut s.on[0], "Checkbox");
            toggle::switch(ui, &mut s.on[3], "Switch");
            ui.horizontal(|ui| {
                for (i, x) in ["One", "Two", "Three"].iter().enumerate() {
                    if toggle::radio(ui, s.way == i, x).clicked() {
                        s.way = i;
                    }
                }
            });
            show::progress(ui, 0.62, ui.available_width(), "62 %", None);
        });
        let u = &mut c[next()];
        nest("layers", "A nest").info("3").id("s nest").show(u, |ui| {
            ui.md("Text in a nest, with a word in **bold**.");
            nest("folder", "Inside of it").id("s inside").show(ui, |ui| {
                ui.faint("Less important text");
                nest("file", "And once more").id("s deep").closed().show(ui, |ui| { ui.faint("Deep down"); });
            });
        });
        let u = &mut c[next()];
        let all = [("file-text", "Notes"), ("list-checks", "Tasks"), ("image", "Pictures")];
        Tabs::new(&all).show(u, &mut s.tab);
        nest::seg().show(u, |ui| {
            ui.set_width(ui.available_width());
            ui.md("# A title\n\nText with a [link](#), `code` and **strong** words.\n\n- a list\n- with two rows");
        });
        let u = &mut c[next()];
        nest("table", "Rows").id("s rows").show(u, |ui| {
            for (i, (a, b, h)) in [("Harbor Lights", "film", 200.0), ("Field Guide", "book", 110.0), ("Kiln & Co", "shop", 20.0)].into_iter().enumerate() {
                nest::region(ui, ("s row", i), i == 1, |ui| {
                    flow::ends(ui, |ui| { ui.ent("folder", a); }, |ui| { show::chip(ui, "", b, Some(h)); });
                });
            }
        });
        let u = &mut c[next()];
        u.scope(|ui| {
            let t = th(ui);
            pop::frame(&t).show(ui, |ui| {
                draw::note(ui.ctx(), "menu", ui.max_rect());
                pop::menu_title(ui, "A menu");
                pop::menu_item(ui, "copy", "Copy", "Ctrl+C");
                pop::menu_check(ui, true, "Always on top", "");
                pop::menu_line(ui);
                pop::menu_danger(ui, "trash-2", "Delete", "Del");
            });
        });
        let u = &mut c[next()];
        let r = u.vertical(|ui| metalcore::tip::framed(ui, |ui| { ui.md("**A tooltip**\nIt comes at once, and says what something does."); })).response.rect;
        draw::note(u.ctx(), "tooltip", r);
        let u = &mut c[next()];
        nest("chart-line", "Numbers").id("s numbers").show(u, |ui| {
            let t = th(ui);
            show::bars(ui, &[3.0, 5.0, 4.0, 8.0, 6.0, 9.0, 7.0, 4.0, 6.0, 8.0], vec2(ui.available_width(), 38.0), t.c.accent);
            ui.horizontal(|ui| {
                show::ring(ui, 0.7, 34.0, "flag");
                show::spark(ui, &[2.0, 4.0, 3.0, 6.0, 5.0, 8.0, 7.0, 9.0], vec2(ui.available_width(), 34.0), t.c.accent_2);
            });
        });
        let u = &mut c[next()];
        nest("mouse-pointer-click", "Each state").id("s states").show(u, |ui| over = states(ui));
    });
    over
}

pub struct Themes {
    shop: Shop,
    looks: Looks,
    work: Option<Work>,
    /// Which app "Use" is for.
    app: Option<String>,
    /// The whole area is shown in the picked theme.
    whole: bool,
    fonts: Option<Vec<String>>,
}

impl Default for Themes {
    fn default() -> Self {
        Themes { shop: Shop::new(&["theme"], "theme", "palette"), looks: Looks { made: Default::default(), over: None, pics: Pics::default() }, work: None, app: None, whole: false, fonts: None }
    }
}

/// A new theme that starts from another one.
fn copy_of(e: Option<&Entry>) -> Result<String, String> {
    let (title, base) = match e {
        Some(e) if e.name() != "Umodo" => (e.offer.title.clone(), text_of(e).map(|t| t.0)),
        _ => ("Umodo".into(), None),
    };
    let dir = services::own_themes(core());
    let name = (1..).map(|n| if n == 1 { format!("My {title}") } else { format!("My {title} {n}") }).find(|n| !dir.join(format!("{n}.ulook")).exists()).unwrap();
    let mut d = Doc { head: Head::new("look", 1), look: Default::default(), base: base.clone(), scheme: None };
    d.head.title = Some(name.clone());
    if let Some(Ok(f)) = e.and_then(text_of).map(|t| File::<Doc>::read(&t.1)) {
        d.scheme = f.data.scheme;
        d.head.infos = f.data.head.infos.clone();
        d.look.background = f.data.look.background.clone();
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    look_again();
    File::new(d).save(&Work::path(&name)).map(|_| name).map_err(|e| e.to_string())
}

impl Themes {
    fn change(&mut self, cx: &mut Cx, from: Option<Area>) {
        let Some(e) = self.shop.picked().cloned() else { return };
        let name = if is_own(e.name()) { Ok(e.name().to_string()) } else { copy_of(Some(&e)) };
        match name {
            Ok(n) => cx.open("build", How::Best, from, json!({"theme": n})),
            Err(x) => cx.toast("circle-alert", x),
        }
    }

    fn side(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let e = self.looks.over.clone().and_then(|n| self.shop.entry(&n).cloned()).or(self.shop.picked().cloned()).or_else(|| {
            let now = core().settings.text("umodo", "theme");
            self.shop.entry(&now).cloned()
        });
        let Some(e) = e else {
            ui.faint("Move over a theme to see everything in it.");
            return;
        };
        let w = ui.available_width();
        ui.horizontal(|ui| {
            ui.strong_text(&e.offer.title);
            if used(&e) {
                show::chip(ui, "check", "In use", Some(150.0));
            }
        });
        let (r, _) = ui.allocate_exact_size(vec2(w, w * 0.66), Sense::hover());
        self.looks.draw(ui, r, &e);
        ui.faint(&e.offer.about);
        let whole = e.offer.category.is_empty() || e.offer.category == KINDS[0];
        if whole {
            ui.faint("Use it for");
            let c = core();
            let l: Vec<std::sync::Arc<Manifest>> = c.apps.read().unwrap().clone();
            let mut n = Some(self.app.as_ref().and_then(|a| l.iter().position(|m| m.name == *a)).map_or(0, |n| n + 1));
            let all: Vec<Choice> = std::iter::once(Choice::new("layout-grid", "Everything")).chain(l.iter().map(|m| Choice::new(m.icon.as_str(), m.title.as_str()))).collect();
            if Drop::new(all).wide(w).show(ui, &mut n).changed() {
                self.app = n.filter(|n| *n > 0).map(|n| l[n - 1].name.clone());
            }
            ui.faint("Light or dark");
            let mut mode = c.settings.text("umodo", "mode");
            if toggle::segments(ui, &mut mode, &[("system".to_string(), "monitor", "", "As the system does"), ("light".into(), "sun", "", "Light"), ("dark".into(), "moon", "", "Dark"), ("time".into(), "clock", "", "By the time of the day")]) {
                let _ = c.settings.set("umodo", "mode", Some(json!(mode)));
                c.look_again();
            }
        }
        ui.horizontal(|ui| {
            if e.is_here() {
                let on = match &self.app { Some(a) => core().settings.get("umodo", "themes-for")[a] == json!(text_of(&e).map_or(e.offer.name.clone(), |t| t.0)), None => used(&e) };
                if ui.add(Btn::new(if on { "In use" } else { "Use" }).icon("check").main().hot("Enter")).clicked() {
                    use_it(cx, &e, self.app.as_deref());
                }
            } else if ui.add(Btn::new("Get").icon("download").main()).clicked() {
                self.shop.go(e.name());
            }
            if e.offer.category != KINDS[2] && ui.btn("pencil", "Change", if is_own(e.name()) { "Opens it in Build" } else { "Makes a copy of your own, and opens it in Build" }).clicked() {
                if let Some(at) = self.shop.last.and_then(|a| self.shop.at.get_mut(&a)) {
                    at.pick = e.offer.name.clone();
                }
                self.change(cx, Some(v.area));
            }
        });
    }

    fn build(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        cx.context("themes:building");
        let Some(w) = &mut self.work else {
            show::nothing(ui, "paintbrush", "No theme is being built", "Choose one above, or make a new one.");
            ui.vertical_centered(|ui| {
                if ui.add(Btn::new("New theme").icon("plus").main()).clicked() {
                    match copy_of(None) {
                        Ok(n) => self.work = Work::open(&n),
                        Err(e) => cx.toast("circle-alert", e),
                    }
                }
            });
            return;
        };
        let t = Arc::new(w.theme());
        let area = ui.max_rect();
        ui.painter().rect_filled(area, 0.0, t.c.panel);
        let ctx = ui.ctx().clone();
        let work = ui.input(|i| i.modifiers.command);
        draw::watch(&ctx, true);
        let s = &mut w.sample;
        let mut state = None;
        t.within(ui, |ui| {
            flow::scroll_y(ui, "sample", |ui| {
                ui.add_space(6.0);
                state = sample(ui, s);
            });
        });
        let hits = draw::watch(&ctx, false);
        let over = ui.input(|i| i.pointer.hover_pos()).filter(|p| area.contains(*p));
        let at = over.and_then(|p| hits.iter().filter(|h| h.1.contains(p)).min_by(|a, b| (a.1.area() * 100.0).total_cmp(&(b.1.area() * 100.0))));
        let p = ui.painter().clone();
        for (_, r) in hits.iter().filter(|h| h.0 == w.part) {
            p.rect_stroke(r.expand(2.0).intersect(area), 4.0, Stroke::new(1.0, t.c.accent_2.gamma_multiply(0.7)), StrokeKind::Outside);
        }
        if !work {
            // It takes the clicks of what is below, unless Ctrl is held.
            let r = ui.interact(area, ui.scope_id().with("choose"), Sense::click());
            if let Some((part, q)) = at {
                p.rect_stroke(q.expand(2.0), 4.0, Stroke::new(1.5, t.c.accent), StrokeKind::Outside);
                let title = PARTS.iter().find(|x| x.0 == part).map_or(part.as_str(), |x| x.1);
                pop::tip_at(ui, *q, ("part", q.min.x as i32, q.min.y as i32), &format!("**{title}**\nA click chooses it, Ctrl+click works it"));
                if r.clicked() {
                    w.state = state.filter(|s| s.0 == *part).map_or(String::new(), |s| s.1);
                    w.part = part.clone();
                    cx.say(Say::Section { area: v.area, name: "look".into(), show: Some(true) });
                }
            } else if r.clicked() {
                w.part.clear();
            }
        }
    }

    fn shelf(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        let c = core();
        let own: Vec<String> = umodo_core::home::files(&services::own_themes(c), &["ulook"], &[]).iter().filter_map(|p| Some(p.file_stem()?.to_string_lossy().into_owned())).collect();
        v.first_row(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let mut n = self.work.as_ref().and_then(|w| own.iter().position(|o| *o == w.name));
            let l: Vec<Choice> = own.iter().map(|o| Choice::new("palette", o.as_str())).chain([Choice::new("plus", "New theme")]).collect();
            if Drop::new(l).faint("Theme").wide(170.0).show(ui, &mut n).changed() && let Some(n) = n {
                match own.get(n).cloned().map_or_else(|| copy_of(None), Ok) {
                    Ok(name) => self.work = Work::open(&name),
                    Err(e) => cx.toast("circle-alert", e),
                }
                cx.changed(v.area);
            }
            let Some(w) = &mut self.work else { return };
            for (light, text) in [(true, "Light"), (false, "Dark")] {
                if ui.hbtn(w.light == light, if light { "sun" } else { "moon" }, text, "").clicked() {
                    w.light = light;
                }
            }
            // It is only for one kind of room: the other one gets a theme of its own.
            if w.doc.scheme.is_some_and(|s| (s == Scheme::Light) != w.light) {
                let to = if w.light { "light" } else { "dark" };
                if ui.btn("sun-moon", &format!("Make one for {to} rooms"), "This theme is only for the other ones. The new one goes with it: Umodo changes between them").clicked() {
                    match w.other() {
                        Ok(n) => self.work = Work::open(&n),
                        Err(e) => cx.toast("circle-alert", e),
                    }
                    return;
                }
            }
            let mut all = c.trying.read().unwrap().as_ref() == Some(&w.name);
            if ui.lit(&mut all, "eye", "On all of Umodo", "Try it on every window while building").clicked() {
                *c.trying.write().unwrap() = all.then(|| w.name.clone());
                c.look_again();
            }
            if ui.btn("check", "Use", "Umodo looks like this from now on").clicked() {
                let _ = c.settings.set("umodo", "theme", Some(json!(w.name)));
                c.look_again();
            }
            if ui.btn("upload", "Publish", "Sends it to the catalogue, once there is a server").clicked() {
                let _ = c.publish("theme", &json!({"name": w.name}));
                cx.toast("upload", format!("{} can be published once Umodo's website is there", w.name));
            }
            if ui.ico("folder-open", "Show its file").clicked() {
                let _ = c.sys.show(&Work::path(&w.name));
            }
        });
    }

    fn parts(&mut self, ui: &mut Ui) {
        let Some(w) = &mut self.work else { return };
        let t = th(ui);
        ui.spacing_mut().item_spacing.y = 1.0;
        for (name, title, icon) in std::iter::once(&("", "Everything", "layout-grid")).chain(PARTS) {
            let r = ui.add(Btn::new(*title).icon(*icon).flat().left().fill().on(w.part == *name));
            let own = if name.is_empty() { w.doc.look.shape != Default::default() } else { w.doc.look.parts.contains_key(*name) };
            if own {
                ui.painter().circle_filled(r.rect.right_center() - vec2(8.0, 0.0), 2.5, t.c.accent);
            }
            if r.clicked() {
                w.part = name.to_string();
            }
        }
    }

    fn look(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let Some(w) = &mut self.work else { return };
        let now = w.theme();
        let below = w.below();
        let before = w.doc.clone();
        if w.part.is_empty() {
            let (s, d) = (&now.shape, &below.shape);
            let l: [(&str, &str, &str, f32, f32, f64, f64, f64, fn(&mut umodo_formats::types::look::Shape) -> &mut Option<f64>); 8] = [
                ("square-round-corner", "Corners", "How round they are", s.round, d.round, 0.0, 20.0, 1.0, |s| &mut s.round),
                ("square", "Borders", "How thick they are", s.border, d.border, 0.0, 4.0, 0.5, |s| &mut s.border),
                ("sun-medium", "Light on edges", "As if buttons stood out", s.bevel, d.bevel, 0.0, 1.0, 0.05, |s| &mut s.bevel),
                ("sparkles", "Glow", "How strongly lit things glow", s.glow, d.glow, 0.0, 1.0, 0.05, |s| &mut s.glow),
                ("cloud", "Shadows", "How dark they are", s.shadow, d.shadow, 0.0, 1.0, 0.05, |s| &mut s.shadow),
                ("blend", "See-through", "1 is not at all. For menus", s.solid, d.solid, 0.0, 1.0, 0.05, |s| &mut s.solid),
                ("move-vertical", "Room", "How much there is around things", s.room, d.room, 0.7, 1.8, 0.05, |s| &mut s.room),
                ("paint-bucket", "Tint", "How strongly tags and groups are colored", s.tint, d.tint, 0.0, 1.0, 0.05, |s| &mut s.tint),
            ];
            for (icon, title, tip, v, usual, from, to, step, set) in l {
                let round = |v: f32| (v as f64 * 1000.0).round() / 1000.0;
                let mut x = round(v);
                if Setv::new(icon, title).tip(tip).slide(ui, &mut x, from, to, step, "", round(usual)).changed {
                    *set(&mut w.doc.look.shape) = Some(x).filter(|x| *x != round(usual));
                }
            }
        } else {
            let Some((name, title, _)) = PARTS.iter().find(|p| p.0 == w.part) else { return };
            ui.strong_text(title);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (s, text) in STATES {
                    let mark = w.doc.look.parts.get(*name).is_some_and(|m| m.keys().any(|k| if s.is_empty() { !k.contains('-') } else { k.ends_with(&format!("-{s}")) }));
                    if ui.add(Btn::new(*text).small().on(w.state == *s).badge(if mark { "•" } else { "" })).clicked() {
                        w.state = s.to_string();
                    }
                }
            });
            let l = draw::at(&now, name, &w.state);
            for (key, text, icon, c) in [("fill", "Fill", "paint-bucket", l.fill), ("border", "Border", "square", l.line), ("text", "Text", "type", l.text), ("icon", "Icon", "smile", l.icon)] {
                let k = if w.state.is_empty() { key.to_string() } else { format!("{key}-{}", w.state) };
                let said = w.doc.look.parts.get(*name).and_then(|m| m.get(&k)).and_then(Value::as_str).map(str::to_string);
                if let Some(new) = color_row(ui, icon, text, &now, said.as_deref(), c) {
                    let m = w.doc.look.parts.entry(name.to_string()).or_default();
                    match new {
                        Some(s) => { m.insert(k, json!(s)); }
                        None => { m.shift_remove(&k); }
                    }
                }
            }
            let m = w.doc.look.parts.entry(name.to_string()).or_default();
            let usual = now.shape.round as f64;
            let mut x = m.get("round").and_then(Value::as_f64).unwrap_or(usual);
            if Setv::new("square-round-corner", "Corners").slide(ui, &mut x, 0.0, 24.0, 1.0, "", usual).changed {
                if x == usual { m.shift_remove("round"); } else { m.insert("round".into(), json!(x)); }
            }
            if *name == "menu" {
                let usual = now.shape.shadow as f64;
                let mut x = m.get("shadow").and_then(Value::as_f64).unwrap_or(usual);
                if Setv::new("cloud", "Shadow").slide(ui, &mut x, 0.0, 1.0, 0.05, "", usual).changed {
                    m.insert("shadow".into(), json!(x));
                }
            }
            if m.is_empty() {
                w.doc.look.parts.remove(*name);
            } else if ui.btn("undo-2", "As everything else", "Takes back all that is different for this part").clicked() {
                w.doc.look.parts.remove(*name);
            }
        }
        if w.doc != before && let Err(e) = w.save() {
            cx.toast("circle-alert", e);
        }
    }

    fn palette(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let Some(w) = &mut self.work else { return };
        let (now, before) = (w.theme(), w.doc.clone());
        Field::new(&mut w.find).icon("search").faint("Search colors").clear().wide(ui.available_width()).show(ui);
        let find = w.find.to_lowercase();
        flow::scroll_y(ui, "palette", |ui| {
            let own: Vec<(String, String)> = w.doc.look.colors.keys().filter(|k| k.contains(':')).map(|k| (k.clone(), "a color of your own".to_string())).collect();
            for (name, about) in own.into_iter().chain(COLORS.iter().map(|c| (c.0.to_string(), c.1.to_string()))) {
                if !find.is_empty() && !format!("{name} {about}").to_lowercase().contains(&find) {
                    continue;
                }
                // What it would be without being set: it follows from others.
                let usual = if w.doc.look.colors.contains_key(&name) && !name.contains(':') {
                    let mut d = w.doc.clone();
                    d.look.colors.remove(&name);
                    let below = w.below();
                    d.base = Some("below".into());
                    Theme::from_file(&d, &move |_| Some(below.clone())).color(&name)
                } else { None };
                let Some(mut c) = now.color(&name) else { continue };
                let title = theme::pretty(name.trim_start_matches("my:"));
                let did = Setv::new("", &title).tip(&about).color(ui, &mut c, usual);
                if did.changed {
                    if Some(c) == usual { w.doc.look.colors.remove(&name); } else { w.doc.look.colors.insert(name.clone(), Color(theme::write(c))); }
                }
            }
            if ui.btn("plus", "Color", "A color of your own, for parts that need one more").clicked() {
                let n = (1..).map(|n| format!("my:color-{n}")).find(|n| !w.doc.look.colors.contains_key(n)).unwrap();
                w.doc.look.colors.insert(n, Color(theme::write(now.c.minor)));
            }
        });
        if w.doc != before && let Err(e) = w.save() {
            cx.toast("circle-alert", e);
        }
    }

    fn type_faces(&mut self, ui: &mut Ui, cx: &mut Cx) {
        let all = self.fonts.get_or_insert_with(metalcore::fonts::families).clone();
        let Some(w) = &mut self.work else { return };
        let (now, before) = (w.theme(), w.doc.clone());
        let f = &mut w.doc.look.fonts;
        for (title, usual, size, set) in [("Umodo itself", "Inter", now.size.text, &mut f.text), ("Small text", "Inter", now.size.small, &mut f.small), ("Titles", "Inter", now.size.title, &mut f.title), ("Code", "JetBrains Mono", now.size.mono, &mut f.mono)] {
            ui.faint(title);
            let said = metalcore::fonts::Wanted::read(set.as_deref().unwrap_or(""));
            let name = said.names.first().map_or(usual.to_string(), |n| n.0.clone());
            ui.horizontal(|ui| {
                let wide = ui.available_width() - 78.0;
                let picked = crate::kit::picker(ui, title, &name, "Font", wide, || all.iter().map(|n| (n.clone(), n.clone(), "type".to_string(), String::new())).collect());
                // Files count in points of print.
                let mut n = (size as f64 * 0.75 * 2.0).round() / 2.0;
                let sized = ui.add(Num::new(&mut n).range(5.0, 30.0).step(0.5).unit("pt").wide(70.0)).changed();
                if picked.is_some() || sized {
                    let name = picked.unwrap_or(name.clone());
                    *set = Some(format!("{name} {n}")).filter(|_| name != usual || sized || said.size.is_some());
                }
            });
        }
        ui.faint("The sample shows other fonts once the theme is used, or tried on all of Umodo.");
        if w.doc != before && let Err(e) = w.save() {
            cx.toast("circle-alert", e);
        }
    }

    fn checks(&mut self, ui: &mut Ui) {
        let Some(w) = &mut self.work else { return };
        let l = checks(&w.theme());
        if l.is_empty() {
            ui.ent("circle-check", "Every text can be read well.");
            return;
        }
        for (part, text) in l {
            if ui.add(Btn::new(text).icon("triangle-alert").ink(th(ui).c.star).flat().left().fill()).clicked() {
                w.part = part;
            }
        }
    }
}

/// A color of a part: one of the palette, or one of its own. `Some(None)`: as it was.
fn color_row(ui: &mut Ui, icon: &str, title: &str, t: &Theme, said: Option<&str>, now: Color32) -> Option<Option<String>> {
    let mut out = None;
    ui.push_id(title, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let (r, _) = ui.allocate_exact_size(vec2(62.0, th(ui).row()), Sense::hover());
            let c = th(ui).c.clone();
            icons::paint(ui.painter(), pos2(r.min.x + 8.0, r.center().y), icon, 14.0, c.muted);
            ui.painter().text(pos2(r.min.x + 20.0, r.center().y), Align2::LEFT_CENTER, title, th(ui).font(), if said.is_some() { c.text_strong } else { c.text });
            let mut x = now;
            if color_button(ui, &mut x, false, "A color of its own").changed() {
                out = Some(Some(theme::write(x)));
            }
            let named = said.filter(|s| !s.starts_with('#'));
            let wide = (ui.available_width() - 26.0).max(60.0);
            let l = crate::kit::picker(ui, "palette", named.unwrap_or(""), if said.is_some() { "Its own color" } else { "As usual" }, wide, || {
                COLORS.iter().map(|c| c.0.to_string()).chain(t.more.keys().cloned()).map(|n| (n.clone(), theme::pretty(n.trim_start_matches("my:")), "circle".to_string(), String::new())).collect()
            });
            if let Some(n) = l {
                out = Some(Some(n));
            }
            if said.is_some() && ui.ico("undo-2", "As usual").clicked() {
                out = Some(None);
            }
        });
    });
    out
}

impl App for Themes {
    fn manifest(&self) -> Manifest {
        let mut commands = Shop::commands("explore", "theme");
        for c in &mut commands {
            if c.name == "open-page" {
                c.keys = vec!["E".into()];
            }
        }
        let c = |n: &str, t: &str, i: &str, k: &[&str]| Command::new(n, t, i, k).group("Themes");
        commands.extend([
            c("use", "Use it", "check", &["Enter"]).area("explore"),
            c("whole", "Show everything here in it", "eye", &["Space"]).area("explore"),
            c("change", "Change it", "pencil", &["R"]).area("explore").about("Makes a copy, if it isn't one of your own"),
            c("light", "Light or dark", "sun-moon", &["L"]).area("build"),
            c("next-part", "Next part", "arrow-down", &["S"]).area("build").quiet(),
            c("part-before", "Part before", "arrow-up", &["W"]).area("build").quiet(),
        ]);
        Manifest {
            kind: AppKind::Core,
            areas: vec![
                AreaKind::new("explore", "Themes", "palette", "Gets themes, and tries them").panel(Panel::at(Edge::Left).with(Division::new(210.0, &["filters"])).closed()).panel(Panel::at(Edge::Right).with(Division::new(240.0, &["theme"]).inactive(&["downloads"]))),
                AreaKind::new("build", "Build", "paintbrush", "Builds a theme on a sample of everything")
                    .panel(Panel::at(Edge::Top).with(Division::bar("shelf")))
                    .panel(Panel::at(Edge::Left).with(Division::new(210.0, &["parts"])))
                    .panel(Panel::at(Edge::Right).with(Division::new(270.0, &["look", "palette"]).inactive(&["fonts"])))
                    .panel(Panel::at(Edge::Bottom).with(Division::new(96.0, &["checks"])))
                    .bare(),
            ],
            sections: vec![
                Section::new("filters", "Filters", "filter", "Which themes are shown"),
                Section::new("downloads", "Downloads", "download", "What is being got"),
                Section::new("theme", "Theme", "brush", "The theme under the mouse, or the one that is picked"),
                Section::new("shelf", "Theme Shelf", "wrench", "Which theme, and where it is tried").bare(),
                Section::new("parts", "Parts", "list-tree", "What the sample holds, by kind"),
                Section::new("look", "Look", "droplet", "Colors and corners of the part that is chosen"),
                Section::new("palette", "Palette", "palette", "Changing a color changes every part that uses it").fills(),
                Section::new("fonts", "Fonts", "type", "For Umodo itself, small text, titles and code"),
                Section::new("checks", "Checks", "circle-check", "Texts that are hard to read"),
            ],
            commands,
            contexts: vec![Context::new("themes:dark", "The dark look is in use", "For doos and menus with pictures of their own"), Context::new("themes:building", "A theme is being built", "Ctrl+click works a part of the sample instead of choosing it")],
            tips: vec!["Move over a theme to see everything here in it, and press Enter to use it.".into(), "In Build, a click chooses a part, and Ctrl+click works it.".into()],
            ..Manifest::new(NAME, "Themes", "palette", 325.0, "Builds, gets and tries the looks of Umodo and its menus")
        }
    }

    fn start(&mut self, cx: &mut Cx) {
        self.looks.pics.start(cx.waker.clone());
    }

    fn open(&mut self, _: &mut Cx, a: Area, kind: &str, state: &Value) {
        if kind == "explore" {
            self.shop.open(a, state);
            return;
        }
        // Without a name: the one that was changed last.
        let last = || {
            let l = umodo_core::home::files(&services::own_themes(core()), &["ulook"], &[]);
            let p = l.into_iter().max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok())?;
            Some(p.file_stem()?.to_string_lossy().into_owned())
        };
        let Some(n) = state["theme"].as_str().map(str::to_string).or_else(|| if self.work.is_none() { last() } else { None }) else { return };
        if self.work.as_ref().is_none_or(|w| w.name != n) {
            self.work = Work::open(&n);
        }
        if let Some(w) = &mut self.work {
            w.part = state["part"].as_str().unwrap_or("").into();
        }
    }
    fn close(&mut self, _: &mut Cx, a: Area) {
        self.shop.close(a);
        let c = core();
        if c.trying.write().unwrap().take().is_some() {
            c.look_again();
        }
    }
    fn save(&self, a: Area) -> Value {
        if self.shop.at.contains_key(&a) { self.shop.save(a) } else { json!({"theme": self.work.as_ref().map(|w| &w.name)}) }
    }

    fn tick(&mut self, _: &mut Cx) {
        self.looks.pics.take();
        // Undone, or changed by somebody else.
        if let Some(w) = &mut self.work && let Ok(s) = std::fs::read_to_string(Work::path(&w.name)) && s != w.seen && let Ok(f) = File::<Doc>::read(&s) {
            (w.doc, w.seen) = (f.data, s);
        }
    }

    fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        look_again();
        match r.command.as_str() {
            "use" => {
                if let Some(e) = self.shop.picked().cloned() {
                    if e.is_here() { use_it(cx, &e, self.app.as_deref()) } else { self.shop.go(e.name()) }
                }
            }
            "whole" => self.whole = !self.whole,
            "change" => self.change(cx, r.area),
            "light" => if let Some(w) = &mut self.work { w.light = !w.light },
            d @ ("next-part" | "part-before") => if let Some(w) = &mut self.work {
                let n = PARTS.iter().position(|p| p.0 == w.part).map_or(-1, |n| n as i64) + if d == "next-part" { 1 } else { -1 };
                w.part = usize::try_from(n).ok().and_then(|n| PARTS.get(n)).map_or("", |p| p.0).into();
            },
            "undo" | "redo" => {
                let Some(s) = core().go_back(r.command == "redo") else { return false };
                cx.toast(if r.command == "redo" { "redo-2" } else { "undo-2" }, s);
                core().look_again();
            }
            _ => return self.shop.run(cx, r),
        }
        true
    }

    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        self.shop.entries(&self.looks);
        match v.section() {
            "filters" => self.shop.filters(ui),
            "downloads" => self.shop.downloads(ui),
            "theme" => self.side(ui, cx, v),
            "shelf" => self.shelf(ui, cx, v),
            "parts" => self.parts(ui),
            "look" => self.look(ui, cx),
            "palette" => self.palette(ui, cx),
            "fonts" => self.type_faces(ui, cx),
            "checks" => self.checks(ui),
            _ if v.kind == "build" => self.build(ui, cx, v),
            _ => {
                // While the mouse is on a card, everything here is drawn in its theme.
                let whole = |e: &Entry| e.offer.category.is_empty() || e.offer.category == KINDS[0];
                let e = self.looks.over.clone().and_then(|n| self.shop.entry(&n).cloned()).or(self.shop.picked().filter(|_| self.whole).cloned()).filter(whole);
                match e {
                    Some(e) => {
                        let t = self.looks.theme(&e);
                        ui.painter().rect_filled(ui.max_rect().expand(8.0), 0.0, t.c.panel);
                        t.within(ui, |ui| self.shop.view(ui, cx, v, &mut self.looks));
                    }
                    None => self.shop.view(ui, cx, v, &mut self.looks),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The themes that come with Umodo can be read by everybody.
    #[test]
    fn shipped_themes_are_readable() {
        let (mut n, mut bad) = (0, vec![]);
        for (p, d) in umodo_core::home::shipped("themes").chain(umodo_core::home::shipped("offers")).filter(|f| f.0.ends_with(".ulook")) {
            let s = String::from_utf8_lossy(d).into_owned();
            if is_for(&s) == KINDS[1] {
                continue;
            }
            // Those that are only for dark rooms aren't tried in light ones.
            let only = serde_json::from_str::<Value>(&s).unwrap()["scheme"].as_str().map(|s| s == "light");
            for light in [false, true].into_iter().filter(|l| only.is_none_or(|o| o == *l)) {
                let t = umodo_host::host::theme(&Look { files: vec![s.clone()], light, ..Default::default() });
                bad.extend(checks(&t).into_iter().map(|c| format!("{p}: {}", c.1)));
                n += 1;
            }
        }
        assert!(n >= 9, "{n}");
        for t in [Theme::dark(), Theme::light()] {
            bad.extend(checks(&t).into_iter().map(|c| format!("{}: {}", t.name, c.1)));
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }
}
