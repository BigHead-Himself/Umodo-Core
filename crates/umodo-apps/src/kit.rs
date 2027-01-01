//! What several of the core apps use.

use egui::{Color32, Rect, Response, Sense, Ui, Vec2, pos2, vec2};
use metalcore::widgets::draw::{line, put};
use metalcore::*;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::time::{Duration, Instant};
use umodo_core::core;
use umodo_core::pictures::Icons;
use umodo_formats::types::run::{Call, Does, Holds, Input};
use umodo_formats::types::run::Context as When;
use umodo_formats::value::Kind;
use umodo_host::SetBy;

thread_local! {
    static ICONS: RefCell<Icons> = RefCell::default();
    static OPEN: RefCell<Option<(Instant, Vec<String>)>> = RefCell::default();
}

/// The programs that have a window, in the order of their names. Looked up once a second at most: lists of contexts want to
/// know it in every frame.
pub fn open_programs() -> Vec<String> {
    OPEN.with_borrow_mut(|o| {
        if o.as_ref().is_none_or(|o| o.0.elapsed() > Duration::from_secs(1)) {
            let mut l: Vec<String> = core().sys.windows().into_iter().map(|w| w.app).filter(|a| !a.is_empty()).collect();
            l.sort();
            l.dedup();
            *o = Some((Instant::now(), l));
        }
        o.as_ref().unwrap().1.clone()
    })
}

/// An icon by its name, or what the system or a picture shows for a path.
pub fn icon(ui: &Ui, r: Rect, name: &str, c: Color32) {
    if name.contains(['/', '\\']) || name.contains('.') {
        let t = ICONS.with(|i| i.borrow_mut().get(ui.ctx(), &core().sys, name, r.height()));
        if let Some(t) = t {
            let s = t.size_vec2();
            let k = (r.width() / s.x).min(r.height() / s.y);
            ui.painter().image(t.id(), Rect::from_center_size(r.center(), s * k), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            return;
        }
        icons::paint(ui.painter(), r.center(), "file", r.height() * 0.9, th(ui).c.faint);
        return;
    }
    icons::paint(ui.painter(), r.center(), name, r.height(), c);
}

pub fn texture(ui: &Ui, path: &str, size: f32) -> Option<egui::TextureHandle> {
    texture_in(ui.ctx(), path, size)
}

pub fn texture_in(ctx: &egui::Context, path: &str, size: f32) -> Option<egui::TextureHandle> {
    ICONS.with(|i| i.borrow_mut().get(ctx, &core().sys, path, size))
}

/// A page of text and controls: scrolled, not wider than people can read, in the middle.
pub fn page<R>(ui: &mut Ui, id: &str, wide: f32, f: impl FnOnce(&mut Ui) -> R) -> R {
    flow::scroll_y(ui, id, |ui| {
        let all = ui.available_width();
        let w = wide.min(all - 8.0);
        let side = ((all - w) / 2.0).max(4.0);
        let top = ui.cursor().min;
        let r = Rect::from_min_size(pos2(top.x + side, top.y + 6.0), vec2(w, f32::INFINITY));
        let o = ui.scope_builder(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
            ui.set_width(w);
            f(ui)
        });
        ui.advance_cursor_after_rect(Rect::from_min_max(top, pos2(top.x + all, o.response.rect.max.y + 24.0)));
        o.inner
    })
}

/// A row of a page: what it is and what it is for at the left, its control at the right.
pub fn row(ui: &mut Ui, title: &str, about: &str, changed: bool, control: impl FnOnce(&mut Ui)) -> Response {
    let t = th(ui);
    let w = ui.available_width();
    let narrow = w < 420.0;
    let right = if narrow { w } else { (w * 0.42).clamp(170.0, 300.0) };
    let left = if narrow { w } else { w - right - 16.0 };
    let top = ui.cursor().min + vec2(0.0, 3.0);
    let mut job = egui::text::LayoutJob::simple(about.to_string(), t.small(), t.c.muted, left);
    job.wrap.max_rows = 4;
    let g = ui.ctx().fonts_mut(|f| f.layout_job(job));
    let g0 = line(ui, title, t.font(), t.c.text, left - 12.0);
    let h = g0.size().y + if about.is_empty() { 0.0 } else { g.size().y + 1.0 };
    let r = Rect::from_min_size(top, vec2(left, h));
    let resp = ui.interact(r, ui.scope_id().with(("row", title)), Sense::click());
    ui.painter().galley(top, g0.clone(), t.c.text);
    if changed {
        ui.painter().circle_filled(top + vec2(g0.size().x + 8.0, g0.size().y / 2.0), 2.5, t.c.accent);
    }
    if !about.is_empty() {
        ui.painter().galley(top + vec2(0.0, g0.size().y + 1.0), g, t.c.muted);
    }
    let at = if narrow { Rect::from_min_size(pos2(top.x, r.max.y + 3.0), vec2(w, 400.0)) } else { Rect::from_min_size(pos2(top.x + w - right, top.y), vec2(right, 400.0)) };
    let c = ui.scope_builder(egui::UiBuilder::new().id_salt(("control", title)).max_rect(at).layout(if narrow { egui::Layout::left_to_right(egui::Align::Min) } else { egui::Layout::right_to_left(egui::Align::Min) }), control);
    let low = r.max.y.max(c.response.rect.max.y);
    ui.advance_cursor_after_rect(Rect::from_min_max(top, pos2(top.x + w, low + 5.0)));
    resp
}

/// The control for a setting or an input. True: it was changed.
pub fn control(ui: &mut Ui, by: &SetBy, v: &mut Value, wide: f32) -> bool {
    sized(ui, by, v, wide, false)
}

/// The same, as large as there is room: `wide` is all of it.
pub fn large_control(ui: &mut Ui, by: &SetBy, v: &mut Value, wide: f32) -> bool {
    sized(ui, by, v, wide, true)
}

fn sized(ui: &mut Ui, by: &SetBy, v: &mut Value, wide: f32, large: bool) -> bool {
    let was = v.clone();
    let most = |w: f32| if large { wide.min(420.0) } else { wide.min(w) };
    match by {
        SetBy::Switch => {
            let mut on = v.as_bool().unwrap_or(false);
            let word = if !large { "" } else if on { "On" } else { "Off" };
            toggle::switch(ui, &mut on, word);
            *v = json!(on);
        }
        SetBy::Number { min, max, step, unit } => {
            let mut n = v.as_f64().unwrap_or(*min);
            ui.add(Num::new(&mut n).range(*min, *max).step(*step).unit(unit).wide(most(130.0)));
            if Some(n) != v.as_f64() {
                *v = json!(n);
            }
        }
        SetBy::Choice(l) => {
            let words: Vec<String> = l.iter().map(|s| theme::pretty(s)).collect();
            let total: f32 = words.iter().map(|w| w.len() as f32 * 7.0 + 22.0).sum();
            if total < wide {
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let more = if large { ((most(0.0) - total) / l.len() as f32 - 2.0).max(0.0) } else { 0.0 };
                    for (k, w) in l.iter().zip(&words) {
                        let b = Btn::new(w.as_str()).on(v.as_str() == Some(k));
                        let b = if large { let need = b.needs(ui); b.wide(need + more) } else { b };
                        if ui.add(b).clicked() {
                            *v = json!(k);
                        }
                    }
                });
            } else {
                let mut n = l.iter().position(|k| v.as_str() == Some(k));
                Drop::new(words.iter().map(|w| Choice::new("", w.as_str()))).wide(most(200.0)).show(ui, &mut n);
                if let Some(n) = n {
                    *v = json!(l[n]);
                }
            }
        }
        SetBy::Text => text_control(ui, v, 1, wide),
        SetBy::Color => {
            let mut c = v.as_str().and_then(theme::parse).unwrap_or(th(ui).c.accent);
            let b = c;
            color_button(ui, &mut c, false, "");
            if b != c {
                *v = json!(theme::write(c));
            }
        }
        SetBy::Hotkey => {
            let mut s = v.as_str().unwrap_or("").to_string();
            if hotk(ui, "keys", &mut s, "Press keys", wide.min(180.0)) {
                *v = json!(s);
            }
        }
    }
    *v != was
}

fn text_control(ui: &mut Ui, v: &mut Value, lines: usize, wide: f32) {
    let mut s = v.as_str().map_or_else(|| if v.is_null() { String::new() } else { v.to_string() }, str::to_string);
    if typed(ui, "text", &mut s, "", lines, wide) {
        *v = json!(s);
    }
}

/// The control of an input. True: changed.
pub fn input_control(ui: &mut Ui, i: &Input, v: &mut Value, wide: f32) -> bool {
    let was = v.clone();
    match (set_by(i), i.value.lines) {
        (SetBy::Text, Some(n)) => text_control(ui, v, n as usize, wide),
        (by, _) => _ = control(ui, &by, v, wide),
    }
    was != *v
}

/// The name of an input and its control: beside it, or below it if it takes several lines. `inset`: so far in is the name. True: changed.
pub fn input_row(ui: &mut Ui, i: &Input, v: &mut Value, inset: f32) -> bool {
    let t = th(ui);
    let w = ui.available_width();
    let name = |ui: &mut Ui, wide: f32| {
        let (r, l) = ui.allocate_exact_size(vec2(wide, t.row()), Sense::hover());
        let title = i.value.title.clone().unwrap_or(theme::pretty(&i.input));
        put(ui.painter(), r.with_min_x(r.min.x + inset), line(ui, &title, t.font(), t.c.text_2, wide - inset), t.c.text_2);
        if let Some(a) = &i.value.about {
            l.tip(a);
        }
    };
    ui.push_id(("input", &i.input), |ui| {
        if i.value.lines.is_some_and(|n| n > 1) {
            name(ui, w);
            return input_control(ui, i, v, w);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            name(ui, (w * 0.36).min(if inset > 0.0 { 110.0 } else { 130.0 }));
            let left = ui.available_width();
            input_control(ui, i, v, left)
        }).inner
    }).inner
}

/// How an input of a doo is set.
pub fn set_by(i: &Input) -> SetBy {
    let s = &i.value;
    if !s.choices.is_empty() {
        return SetBy::Choice(s.choices.iter().map(|c| { let c = files::pick(c); c.0.as_str().map_or(c.1, str::to_string) }).collect());
    }
    match s.r#type {
        Some(Kind::Number | Kind::Size) => SetBy::Number { min: s.min.unwrap_or(f64::MIN), max: s.max.unwrap_or(f64::MAX), step: s.step.unwrap_or(0.0), unit: s.unit.clone().unwrap_or_default() },
        Some(Kind::YesNo) => SetBy::Switch,
        Some(Kind::Color) => SetBy::Color,
        _ => SetBy::Text,
    }
}

/// Something that can be picked in a long list: value, title, icon, and a word for its group.
pub type Pick = (String, String, String, String);

/// A button that shows what is chosen, and a list with a search when it is clicked.
pub fn picker(ui: &mut Ui, id: &str, chosen: &str, faint: &str, wide: f32, all: impl FnOnce() -> Vec<Pick>) -> Option<String> {
    let t = th(ui);
    let (title, ic) = if chosen.is_empty() { (faint.to_string(), "plus".to_string()) } else { let (a, b) = core().say_doo(chosen); if b == "circle-help" { (theme::pretty(chosen.trim_end_matches(".umenu")), "square-menu".into()) } else { (a, b) } };
    let r = ui.add(Btn::new(title).icon(ic).left().wide(wide).arrow().tip(chosen));
    let key = ui.scope_id().with(("picker", id));
    let mut out = None;
    pop::panel(&r, |ui| {
        ui.set_width(300.0f32.max(wide));
        let mut find: String = ui.data(|d| d.get_temp(key)).unwrap_or_default();
        let f = Field::new(&mut find).icon("search").faint("Search").wide(ui.available_width()).focus(true).show(ui);
        let l = all();
        let words: Vec<String> = find.to_lowercase().split_whitespace().map(str::to_string).collect();
        let l: Vec<&Pick> = l.iter().filter(|p| { let s = format!("{} {} {}", p.0, p.1, p.3).to_lowercase(); words.iter().all(|w| s.contains(w)) }).take(200).collect();
        egui::ScrollArea::vertical().max_height(320.0).auto_shrink([false, true]).show(ui, |ui| {
            let mut group = "";
            for p in &l {
                if p.3 != group {
                    group = &p.3;
                    pop::menu_title(ui, group);
                }
                if pop::menu_item(ui, &p.2, &p.1, "").clicked() {
                    out = Some(p.0.clone());
                }
            }
            if l.is_empty() {
                ui.faint("Nothing is called that");
            }
        });
        if f.entered && let Some(p) = l.first() {
            out = Some(p.0.clone());
        }
        ui.data_mut(|d| {
            if out.is_some() {
                d.remove::<String>(key);
            } else {
                d.insert_temp(key, find);
            }
        });
        if out.is_some() {
            pop::close(ui);
        }
    });
    let _ = t;
    out
}

/// Every doo that there is: built in, of apps and bridges, and files.
pub fn all_doos(hotkeys: bool) -> Vec<Pick> {
    let c = core();
    let mut l: Vec<Pick> = c.doos.all.read().unwrap().iter().filter(|d| !d.twice).map(|d| (d.name.clone(), d.title.clone(), d.icon.clone(), "Doos".to_string())).collect();
    l.extend(c.menus.all.read().unwrap().iter().map(|m| (format!("{}.umenu", m.name), m.title.clone(), m.icon.clone(), "Menus".to_string())));
    l.extend(umodo_core::BUILT.iter().map(|b| (format!("umodo:{}", b.name), b.title.to_string(), b.icon.to_string(), "Umodo".to_string())));
    for b in c.bridges.all.read().unwrap().iter() {
        l.extend(b.manifest.doos.iter().map(|d| (d.name.clone(), d.title.clone().unwrap_or(d.name.clone()), d.icon.clone().unwrap_or(b.icon.clone()), b.title.clone())));
    }
    if hotkeys {
        for m in c.apps.read().unwrap().iter() {
            l.extend(m.commands.iter().filter(|c| !c.quiet).map(|c| (format!("{}:{}", m.name, c.name), c.title.clone(), if c.icon.is_empty() { m.icon.clone() } else { c.icon.clone() }, m.title.clone())));
        }
    }
    l
}

/// The name of what is called, and the values for it.
pub fn call_of(d: &Does) -> (String, serde_json::Map<String, Value>) {
    match d {
        Does::Doo(n) => (n.clone(), Default::default()),
        Does::With(c) => {
            let (n, k): (&str, &str) = if let Some(s) = &c.doo { (s, "") } else if let Some(s) = &c.doos { (s, "") } else if let Some(s) = &c.menu { (s, "menu") } else if let Some(s) = &c.send { (s, "send") } else if let Some(s) = &c.types { (s, "type") } else if let Some(s) = &c.open { (s, "open") } else { ("", "") };
            match k {
                "" => (n.into(), c.with.clone()),
                "menu" => (format!("{}.umenu", n.trim_end_matches(".umenu")), c.with.clone()),
                "send" => ("umodo:send".into(), [("keys".to_string(), json!(n))].into_iter().collect()),
                "type" => ("umodo:type".into(), [("text".to_string(), json!(n))].into_iter().collect()),
                _ => ("umodo:open".into(), [("path".to_string(), json!(n))].into_iter().collect()),
            }
        }
        Does::Several(l) => l.first().map(call_of).unwrap_or_default(),
    }
}

/// As short as it can be written.
pub fn does_of(name: &str, with: serde_json::Map<String, Value>) -> Does {
    let t = |k: &str| with.get(k).and_then(Value::as_str).map(str::to_string);
    let c = match name {
        "umodo:send" => Call { send: Some(t("keys").unwrap_or_default()), ..Default::default() },
        "umodo:type" => Call { types: Some(t("text").unwrap_or_default()), ..Default::default() },
        "umodo:open" if with.len() < 2 => Call { open: Some(t("path").unwrap_or_default()), ..Default::default() },
        n if n.ends_with(".umenu") => Call { menu: Some(n.trim_end_matches(".umenu").into()), with, ..Default::default() },
        n if with.is_empty() => return Does::Doo(n.into()),
        n => Call { doo: Some(n.into()), with, ..Default::default() },
    };
    Does::With(Box::new(c))
}

/// Which doo runs, and with which values. True: something was changed.
pub fn does_editor(ui: &mut Ui, id: &str, d: &mut Option<Does>) -> bool {
    let mut changed = false;
    let mut l: Vec<Does> = match d.clone() { Some(Does::Several(l)) => l, Some(x) => vec![x], None => vec![] };
    let mut gone = None;
    for (n, x) in l.iter_mut().enumerate() {
        let (name, mut with) = call_of(x);
        let w = ui.available_width();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if let Some(p) = picker(ui, &format!("{id}{n}"), &name, "What it runs", w - 30.0, || all_doos(true)) {
                *x = does_of(&p, Default::default());
                changed = true;
            }
            if ui.ico("x", "Take it out").clicked() {
                gone = Some(n);
            }
        });
        let mut new = false;
        for i in core().inputs(&name) {
            let mut v = with.get(&i.input).or(i.value.default.as_ref()).cloned().unwrap_or(Value::Null);
            if ui.push_id((id, n), |ui| input_row(ui, &i, &mut v, 6.0)).inner {
                with.insert(i.input.clone(), v);
                new = true;
            }
        }
        if new {
            *x = does_of(&name, with);
            changed = true;
        }
    }
    if let Some(n) = gone {
        l.remove(n);
        changed = true;
    }
    if let Some(p) = picker(ui, &format!("{id}+"), "", if l.is_empty() { "What it runs" } else { "And then" }, ui.available_width(), || all_doos(true)) {
        l.push(does_of(&p, Default::default()));
        changed = true;
    }
    if changed {
        *d = match l.len() { 0 => None, 1 => l.pop(), _ => Some(Does::Several(l)) };
    }
    changed
}

/// What a context is called: "In Blender", "Over an item", "Not: In Excel".
pub fn say_when(w: &When) -> String {
    match w {
        When::Name(n) => {
            let (not, n) = n.strip_prefix('!').map_or((false, n.as_str()), |n| (true, n));
            let t = core().contexts().into_iter().find(|c| c.0 == n).map_or_else(|| theme::pretty(n.rsplit(':').next().unwrap_or(n)), |c| c.1);
            if not { format!("Not: {t}") } else { t }
        }
        When::Is(h) => {
            let mut l = vec![];
            if let Some(a) = &h.app {
                l.push(format!("In {}", a.all().iter().map(|a| theme::pretty(a.trim_end_matches(".exe"))).collect::<Vec<_>>().join(" or ")));
            }
            if let Some(w) = &h.window {
                l.push(format!("Title has \"{w}\""));
            }
            if let Some(a) = &h.area {
                l.push(match a.split_once('/') { Some((x, y)) => format!("{}: {}", core().of(x, |m| m.title.clone()).unwrap_or_else(|| theme::pretty(x)), core().app(x).and_then(|m| m.area(y).map(|a| a.title.clone())).unwrap_or(theme::pretty(y))), None => format!("In {}", core().of(a, |m| m.title.clone()).unwrap_or_else(|| theme::pretty(a))) });
            }
            if let Some(v) = &h.variable {
                l.push(format!("{v} is {}", h.is.as_ref().map_or("on".into(), |v| v.to_string())));
            }
            if let Some(v) = &h.track {
                l.push(format!("{v} is {}", h.is.as_ref().map_or("on".into(), |v| v.to_string())));
            }
            if let Some([a, b]) = &h.hours {
                l.push(format!("{a} to {b}"));
            }
            if !h.days.is_empty() {
                l.push(h.days.iter().map(|d| format!("{d:?}")).collect::<Vec<_>>().join(", "));
            }
            if let Some(t) = h.text_field {
                l.push(if t { "Typing".into() } else { "Not typing".into() });
            }
            if let Some(f) = &h.r#if {
                l.push(f.clone());
            }
            if let Some(n) = &h.not {
                l.push(format!("Not: {}", say_when(n)));
            }
            l.join(", ")
        }
    }
}

/// The contexts that something needs, as chips; more can be added. True: changed.
pub fn when_editor(ui: &mut Ui, id: &str, l: &mut Vec<When>) -> bool {
    let mut gone = None;
    let mut changed = false;
    if !l.is_empty() {
        ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
        for (n, w) in l.iter().enumerate() {
            let holds = core().holds(std::slice::from_ref(w));
            if ui.add(Btn::new(say_when(w)).icon(if holds { "circle-dot" } else { "circle" }).small().tip(if holds { "It holds now. A click takes it out." } else { "It doesn't hold now. A click takes it out." })).clicked() {
                gone = Some(n);
            }
        }
        });
    }
    if let Some(n) = gone {
        l.remove(n);
        changed = true;
    }
    let all = || {
        let c = core();
        let mut l: Vec<Pick> = c.contexts().into_iter().map(|x| { let g = x.0.split(':').next().unwrap_or("").to_string(); (x.0, x.1, "scan-search".to_string(), c.of(&g, |m| m.title.clone()).unwrap_or_else(|| theme::pretty(&g))) }).collect();
        l.extend(open_programs().into_iter().map(|a| (format!("app:{a}"), format!("In {}", theme::pretty(a.trim_end_matches(".exe"))), "app-window".to_string(), "Open programs".to_string())));
        l.push(("core:text-field".into(), "While typing".into(), "text-cursor".into(), "Keyboard".into()));
        l.push(("!core:text-field".into(), "Not while typing".into(), "text-cursor".into(), "Keyboard".into()));
        l.push(("core:playing".into(), "While something plays".into(), "play".into(), "Umodo's windows".into()));
        l
    };
    if let Some(p) = picker(ui, id, "", if l.is_empty() { "Everywhere: add a context" } else { "And in" }, ui.available_width(), all) {
        l.push(match p.strip_prefix("app:") {
            Some(a) => When::Is(Box::new(Holds { app: Some(serde_json::from_value(json!(a)).unwrap()), ..Default::default() })),
            None => When::Name(p),
        });
        changed = true;
    }
    changed
}

/// The addresses of what has these contexts, for trees: "Programs/Blender".
pub fn places(l: &[When]) -> Vec<String> {
    l.iter().map(|w| match w {
        When::Name(n) => { let n = n.trim_start_matches('!'); let (a, b) = n.split_once(':').unwrap_or(("umodo", n)); format!("{}/{}", core().of(a, |m| m.title.clone()).unwrap_or_else(|| theme::pretty(a)), theme::pretty(b)) }
        When::Is(h) => match (&h.app, &h.area) {
            (Some(a), _) => format!("Programs/{}", theme::pretty(a.all().first().map_or("", |a| a.trim_end_matches(".exe")))),
            (_, Some(a)) => {
                let (x, y) = a.split_once('/').unwrap_or((a, ""));
                let of = core().of(x, |m| m.title.clone()).unwrap_or_else(|| theme::pretty(x));
                if y.is_empty() { of } else { format!("{of}/{}", theme::pretty(y)) }
            }
            _ => say_when(w),
        },
    }).collect()
}

/// A big button of an app: its icon, and its name below.
pub fn tile(ui: &mut Ui, ic: &str, text: &str, tip: &str, hue: f32, dot: bool, size: Vec2) -> Response {
    let c = th(ui).hue(hue);
    let r = widgets::button::tile(ui, text, c, dot, size, |ui, r, c| icon(ui, r, ic, c));
    if tip.is_empty() { r } else { r.tip(tip) }
}

/// A text that is only taken once its field is left. True: it is another one now.
pub fn typed(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, text: &mut String, faint: &str, lines: usize, wide: f32) -> bool {
    let id = ui.scope_id().with(("typed", id));
    let kept: Option<(String, String)> = ui.data(|d| d.get_temp(id));
    let mut now = match kept { Some((was, s)) if was == *text => s, _ => text.clone() };
    let f = Field::new(&mut now).id(id).faint(faint).lines(lines).wide(wide).show(ui);
    if f.done || !f.has_focus() {
        ui.data_mut(|d| d.remove::<(String, String)>(id));
        if now != *text && f.done {
            *text = now;
            return true;
        }
    } else {
        ui.data_mut(|d| d.insert_temp(id, (text.clone(), now)));
    }
    false
}

/// Puts the caret into a field made with [`typed`], or makes a field made with [`hotk`] listen.
pub fn go_to(ui: &Ui, word: &'static str, id: impl std::hash::Hash + std::fmt::Debug) {
    let id = ui.scope_id().with((word, id));
    if word == "typed" { ui.memory_mut(|m| m.request_focus(id)) } else { ui.data_mut(|d| { d.insert_temp(id, Some(true)); }) }
}

/// The keys of a hotkey. After a click it takes the next ones that are pressed, whatever they are. True: changed.
pub fn hotk(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, keys: &mut String, faint: &str, wide: f32) -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    let c = core();
    if !c.hooked.load(Relaxed) {
        return hotkey_button(ui, keys, faint);
    }
    let t = th(ui);
    let id = ui.scope_id().with(("hotk", id));
    // Some(true): it is to begin.
    let state: Option<bool> = ui.data(|d| d.get_temp::<Option<bool>>(id)).flatten();
    if state == Some(true) {
        c.recorder.begin();
        ui.data_mut(|d| d.insert_temp(id, Some(false)));
    }
    let mine = state.is_some();
    let on = mine && c.recorder.is_on();
    let text = if on { let s = c.recorder.so_far(); if s.is_empty() { "Press the keys…".into() } else { s } } else if keys.is_empty() { faint.to_string() } else { say_keys(keys) };
    let b = ui.add(Btn::new(text).icon("keyboard").on(on).wide(wide).left().ink(if keys.is_empty() && !on { t.c.muted } else { t.c.text }).tip(if on { "A click elsewhere stops it" } else { "Click, then press the keys. Any key can be held" }));
    if b.clicked() {
        if on { c.recorder.end() } else { ui.data_mut(|d| { d.insert_temp(id, Some(true)); }) }
    } else if on && b.clicked_elsewhere() {
        c.recorder.end();
    }
    if mine {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
        if let Some(s) = c.recorder.take() {
            ui.data_mut(|d| d.remove::<Option<bool>>(id));
            let new = *keys != s;
            *keys = s;
            return new;
        }
        if !on && state == Some(false) {
            ui.data_mut(|d| d.remove::<Option<bool>>(id));
        }
    }
    false
}

/// Keys as people read them.
pub fn say_keys(k: &str) -> String {
    umodo_formats::keys::Keys::read(&umodo_shell::keys::plain(k)).map_or_else(|_| k.to_string(), |k| umodo_shell::keys::shown(&k))
}

/// The name and the icon of an app, a bridge or a file that something came with.
pub fn who(name: &str) -> (String, String) {
    let c = core();
    match name {
        "" | "Mine" => ("Yours".into(), "user".into()),
        "umodo" | "Umodo" => ("Umodo".into(), "layout-grid".into()),
        n => c.of(n, |m| (m.title.clone(), m.icon.clone())).or_else(|| c.bridges.get(n).map(|b| (b.title, b.icon))).unwrap_or_else(|| (theme::pretty(n.rsplit('/').next().unwrap_or(n)), "package".into())),
    }
}

/// The places where something is used, as rows; two clicks open them in their apps.
pub fn used_by(ui: &mut Ui, cx: &mut umodo_host::Cx, area: umodo_host::Area, l: &[umodo_core::uses::Use]) {
    if l.is_empty() {
        ui.faint("Nothing uses it yet.");
    }
    for u in l {
        let of = match u.app { "hotkeys" => "Hotkey", "menus" => "Menu", "triggers" => "Trigger", _ => "Group" };
        let r = ui.add(Btn::new(if u.app == "hotkeys" { say_keys(&u.title) } else { u.title.clone() }).icon(u.icon.as_str()).left().flat().wide(ui.available_width()).tip(format!("{of}. A click opens it")));
        if r.clicked() {
            let (kind, state) = match u.app { "menus" => ("editor", json!({"menu": u.id})), _ => ("explore", json!({"active": u.id})) };
            cx.open_in(u.app, kind, umodo_host::How::Best, Some(area), state);
        }
    }
}

/// Makes a list anew when something that it is made of has changed.
#[derive(Default)]
pub struct Marks(Vec<u64>);

impl Marks {
    pub fn new(&mut self, now: &[u64]) -> bool {
        let yes = self.0 != now;
        if yes {
            self.0 = now.to_vec();
        }
        yes
    }
}

/// A button with an icon, which another one can be chosen for: from the font, or a picture by its path.
pub fn icon_picker(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, now: &str, tip: &str) -> Option<String> {
    let t = th(ui);
    let key = ui.scope_id().with(("icons", id));
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(t.row()), Sense::click());
    ui.painter().rect(r, t.round_small(), if resp.hovered() { t.c.hover } else { t.c.raised }, egui::Stroke::new(1.0, t.c.border), egui::StrokeKind::Inside);
    icon(ui, r.shrink(4.0), if now.is_empty() { "smile-plus" } else { now }, if now.is_empty() { t.c.muted } else { t.c.text });
    let resp = resp.tip(if tip.is_empty() { "Another icon" } else { tip });
    let mut out = None;
    pop::panel(&resp, |ui| {
        ui.set_width(292.0);
        let mut find: String = ui.data(|d| d.get_temp(key)).unwrap_or_default();
        Field::new(&mut find).icon("search").faint("Search, or the path of a picture").wide(ui.available_width()).focus(true).show(ui);
        let words: Vec<String> = find.to_lowercase().split_whitespace().map(str::to_string).collect();
        if find.contains(['/', '\\']) && std::path::Path::new(find.trim()).is_file() {
            if pop::menu_item(ui, find.trim(), "This picture", "").clicked() {
                out = Some(find.trim().to_string());
            }
        }
        let l: Vec<&'static str> = icons::names().into_iter().filter(|n| words.iter().all(|w| n.contains(w.as_str()))).collect();
        const N: usize = 9;
        let side = 31.0;
        egui::ScrollArea::vertical().max_height(270.0).auto_shrink([false, true]).show_rows(ui, side - ui.spacing().item_spacing.y, l.len().div_ceil(N), |ui, range| {
            for row in range {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for n in l.iter().skip(row * N).take(N) {
                        let (r, resp) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
                        if resp.hovered() || *n == now {
                            ui.painter().rect_filled(r.shrink(1.0), t.round_small(), if *n == now { t.c.accent } else { t.c.hover });
                        }
                        icons::paint(ui.painter(), r.center(), n, 18.0, t.c.text);
                        if resp.tip(theme::pretty(n)).clicked() {
                            out = Some(n.to_string());
                        }
                    }
                });
            }
        });
        if l.is_empty() {
            ui.faint("No icon is called that");
        }
        if !now.is_empty() && pop::menu_item(ui, "x", "No icon", "").clicked() {
            out = Some(String::new());
        }
        ui.data_mut(|d| if out.is_some() { d.remove::<String>(key); } else { d.insert_temp(key, find); });
        if out.is_some() {
            pop::close(ui);
        }
    });
    out
}

/// Something at the end of a branch.
#[derive(Clone, Default, Debug)]
pub struct Leaf {
    /// The branches that it is on: "Programs/Blender". Empty: none.
    pub at: String,
    pub id: String,
    pub title: String,
    pub icon: String,
    pub tip: String,
    /// Shown at its right end.
    pub end: String,
    pub on: bool,
    pub dim: bool,
}

pub enum Twig<'a> {
    Leaf(&'a Leaf),
    /// A branch, by its path.
    Branch(&'a str),
}

/// Branches that fold, with leaves. What is searched for opens all branches that have it. `folds` keeps which ones were
/// opened or closed by hand; the others are as `open` says for their path. `bare` are branches that are there without leaves.
pub fn tree(ui: &mut Ui, id: &str, find: &str, all: &[Leaf], bare: &[(String, String)], folds: &mut std::collections::BTreeMap<String, bool>, open: impl Fn(&str) -> bool, mut each: impl FnMut(&mut Ui, Twig, Response)) {
    #[derive(Default)]
    struct Node {
        name: String,
        path: String,
        icon: String,
        below: Vec<Node>,
        leaves: Vec<usize>,
        count: usize,
    }
    fn at<'a>(n: &'a mut Node, path: &str) -> &'a mut Node {
        let mut n = n;
        for p in path.split('/').filter(|p| !p.is_empty()) {
            let i = match n.below.iter().position(|b| b.name == p) {
                Some(i) => i,
                None => {
                    let path = if n.path.is_empty() { p.to_string() } else { format!("{}/{p}", n.path) };
                    n.below.push(Node { name: p.into(), path, ..Default::default() });
                    n.below.len() - 1
                }
            };
            n.count += 1;
            n = &mut n.below[i];
        }
        n.count += 1;
        n
    }
    let t = th(ui);
    let words: Vec<String> = find.to_lowercase().split_whitespace().map(str::to_string).collect();
    let mut root = Node::default();
    for (i, l) in all.iter().enumerate() {
        let s = format!("{} {} {}", l.title, l.at, l.id).to_lowercase();
        if words.iter().all(|w| s.contains(w)) {
            at(&mut root, &l.at).leaves.push(i);
        }
    }
    if words.is_empty() {
        for (p, icon) in bare {
            let had = root.count;
            let n = at(&mut root, p);
            n.count -= 1;
            n.icon = icon.clone();
            root.count = had;
        }
    }
    enum Line<'a> { Branch(&'a Node, usize, bool), Leaf(usize, usize) }
    fn go<'a>(n: &'a Node, depth: usize, is_open: &dyn Fn(&str) -> bool, out: &mut Vec<Line<'a>>) {
        for b in &n.below {
            let o = is_open(&b.path);
            out.push(Line::Branch(b, depth, o));
            if o {
                go(b, depth + 1, is_open, out);
            }
        }
        out.extend(n.leaves.iter().map(|l| Line::Leaf(*l, depth)));
    }
    let mut lines = vec![];
    let known = folds.clone();
    go(&root, 0, &|p| !words.is_empty() || known.get(&format!("{id}:{p}")).copied().unwrap_or_else(|| open(p)), &mut lines);
    if lines.is_empty() {
        ui.faint(if words.is_empty() { "Nothing here yet" } else { "Nothing is called that" });
        return;
    }
    let high = (t.row() * 0.94).round();
    egui::ScrollArea::vertical().id_salt(("leaves", id)).auto_shrink([false, true]).show_rows(ui, high, lines.len(), |ui, range| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for n in range {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), high), Sense::hover());
            match &lines[n] {
                Line::Branch(b, depth, open) => {
                    let r = r.with_min_x(r.min.x + *depth as f32 * 13.0);
                    let resp = ui.interact(r, ui.scope_id().with(("branch", id, &b.path)), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(r, t.round_small(), t.c.row_hover);
                    }
                    let c = if b.count == 0 { t.c.muted } else { t.c.text };
                    if !b.below.is_empty() || !b.leaves.is_empty() {
                        icons::paint(ui.painter(), pos2(r.min.x + 7.0, r.center().y), if *open { "chevron-down" } else { "chevron-right" }, 12.0, t.c.muted);
                    }
                    icons::paint(ui.painter(), pos2(r.min.x + 22.0, r.center().y), if !b.icon.is_empty() { &b.icon } else if *open { "folder-open" } else { "folder" }, 14.0, t.c.folder);
                    let end = if b.count > 0 { line(ui, &b.count.to_string(), t.small(), t.c.muted, 40.0) } else { line(ui, "", t.small(), t.c.muted, 40.0) };
                    let g = line(ui, &b.name, t.font(), c, r.width() - 40.0 - end.size().x);
                    put(ui.painter(), r.with_min_x(r.min.x + 33.0), g, c);
                    let w = end.size().x;
                    put(ui.painter(), r.with_min_x(r.max.x - w - 5.0), end, t.c.muted);
                    if resp.clicked() {
                        folds.insert(format!("{id}:{}", b.path), !*open);
                    }
                    each(ui, Twig::Branch(&b.path), resp);
                }
                Line::Leaf(i, depth) => {
                    let l = &all[*i];
                    let r = r.with_min_x(r.min.x + *depth as f32 * 13.0 + 14.0);
                    let resp = ui.interact(r, ui.scope_id().with(("leaf", id, &l.at, &l.id)), Sense::click_and_drag());
                    metalcore::fingers::held_first(&resp);
                    if l.on {
                        ui.painter().rect_filled(r, t.round_small(), theme::mix(t.c.panel, t.c.accent, 0.42));
                    } else if resp.hovered() {
                        ui.painter().rect_filled(r, t.round_small(), t.c.row_hover);
                    }
                    let c = if l.dim { t.c.muted } else { t.c.text };
                    icon(ui, Rect::from_center_size(pos2(r.min.x + 9.0, r.center().y), Vec2::splat(15.0)), &l.icon, if l.dim { t.c.muted } else { t.c.text_2 });
                    let end = line(ui, &l.end, t.small(), t.c.muted, (r.width() * 0.45).max(20.0));
                    let g = line(ui, &l.title, t.font(), c, r.width() - 26.0 - if l.end.is_empty() { 0.0 } else { end.size().x + 6.0 });
                    put(ui.painter(), r.with_min_x(r.min.x + 20.0), g, c);
                    let w = end.size().x;
                    put(ui.painter(), r.with_min_x(r.max.x - w - 5.0), end, t.c.muted);
                    let resp = if l.tip.is_empty() { resp } else { resp.tip(l.tip.as_str()) };
                    each(ui, Twig::Leaf(l), resp);
                }
            }
        }
    });
}

/// A picture that fits into `r`, in its middle.
/// The same, so that it covers all of the place, and is cut where it is too big.
pub fn picture_over(ui: &Ui, r: Rect, path: &str) -> bool {
    let Some(tx) = texture(ui, path, r.width().max(r.height())) else { return false };
    let s = tx.size_vec2();
    let k = (r.width() / s.x).max(r.height() / s.y);
    let part = egui::vec2(r.width() / (s.x * k), r.height() / (s.y * k)) / 2.0;
    ui.painter().image(tx.id(), r, Rect::from_min_max(pos2(0.5 - part.x, 0.5 - part.y), pos2(0.5 + part.x, 0.5 + part.y)), Color32::WHITE);
    true
}

pub fn picture_in(ui: &Ui, r: Rect, path: &str) -> bool {
    let Some(tx) = texture(ui, path, r.width().max(r.height())) else { return false };
    let s = tx.size_vec2();
    let s = s * (r.width() / s.x).min(r.height() / s.y).min(1.0);
    ui.painter().image(tx.id(), Rect::from_center_size(r.center(), s), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    true
}
