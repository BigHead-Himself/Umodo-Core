//! Choosing one of many: dropdowns, colors, and hotkeys.

use super::draw::{encase, line, look, put, wheel};
use super::field::Field;
use super::number::{Num, Slide};
use super::pop;
use super::tip::Tips;
use super::{Btn, Metal, Tabs};
use crate::theme::{self, hsv, mix, to_hsv};
use crate::{icons, th};
use egui::{Color32, Key, Rect, Response, Sense, Stroke, StrokeKind, Ui, WidgetInfo, Role, pos2, vec2};
use std::borrow::Cow;

/// One of the rows of a dropdown.
#[derive(Clone, Default)]
pub struct Choice<'a> {
    pub icon: Cow<'a, str>,
    pub text: Cow<'a, str>,
    pub tip: Cow<'a, str>,
    /// It only stands between other rows, with or without a title.
    pub line: bool,
    /// It stands below the others, whatever is typed and however far they are scrolled.
    pub stays: bool,
}

impl<'a> Choice<'a> {
    pub fn new(icon: impl Into<Cow<'a, str>>, text: impl Into<Cow<'a, str>>) -> Choice<'a> {
        Choice { icon: icon.into(), text: text.into(), ..Default::default() }
    }
    pub fn tip(mut self, s: impl Into<Cow<'a, str>>) -> Self {
        self.tip = s.into();
        self
    }
    pub fn stays(mut self) -> Self {
        self.stays = true;
        self
    }
    pub fn line(text: impl Into<Cow<'a, str>>) -> Choice<'a> {
        Choice { text: text.into(), line: true, ..Default::default() }
    }
}

impl<'a> From<&'a str> for Choice<'a> {
    fn from(s: &'a str) -> Self {
        Choice::new("", s)
    }
}

impl From<String> for Choice<'_> {
    fn from(s: String) -> Self {
        Choice::new("", s)
    }
}

/// A dropdown. Typing filters its rows, and the wheel goes through them without opening it.
pub struct Drop<'a> {
    all: Vec<Choice<'a>>,
    faint: &'a str,
    tip: &'a str,
    wide: Option<f32>,
    icon: &'a str,
    bare: bool,
}

impl<'a> Drop<'a> {
    pub fn new<C: Into<Choice<'a>>>(all: impl IntoIterator<Item = C>) -> Drop<'a> {
        Drop { all: all.into_iter().map(Into::into).collect(), faint: "Choose…", tip: "", wide: None, icon: "", bare: false }
    }
    /// What it says while nothing is chosen.
    pub fn faint(mut self, s: &'a str) -> Self {
        self.faint = s;
        self
    }
    pub fn tip(mut self, s: &'a str) -> Self {
        self.tip = s;
        self
    }
    pub fn wide(mut self, w: f32) -> Self {
        self.wide = Some(w);
        self
    }
    /// An icon that it always has, whatever is chosen.
    pub fn icon(mut self, s: &'a str) -> Self {
        self.icon = s;
        self
    }
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    /// `n` is the row that is chosen; the response says whether it changed.
    pub fn show(self, ui: &mut Ui, n: &mut Option<usize>) -> Response {
        let t = th(ui);
        let chosen = n.and_then(|n| self.all.get(n));
        let icon = if self.icon.is_empty() { chosen.map_or("", |c| c.icon.as_ref()) } else { self.icon }.to_string();
        let text = chosen.map_or(self.faint, |c| c.text.as_ref()).to_string();
        let extra = 8.0 + 18.0 + if icon.is_empty() { 0.0 } else { 20.0 };
        let longest = self.all.iter().filter(|c| !c.line).map(|c| c.text.chars().count()).max().unwrap_or(4).max(self.faint.len()) as f32;
        let wide = self.wide.unwrap_or((longest * t.size.text * 0.56 + extra + 8.0).clamp(60.0, 220.0)).min(ui.available_width().max(40.0));
        let (r, mut resp) = ui.allocate_exact_size(vec2(wide, t.row()), Sense::click());
        let steps = wheel(ui, &resp);
        if steps != 0.0 {
            let mut at = n.map_or(-1, |n| n as i64);
            let d = if steps > 0.0 { -1 } else { 1 };
            loop {
                at += d;
                match self.all.get(at.max(-1) as usize) {
                    Some(c) if c.line => continue,
                    Some(_) if at >= 0 => {
                        *n = Some(at as usize);
                        resp.mark_changed();
                        break;
                    }
                    _ => break,
                }
            }
        }
        let open = pop::is_open(&resp);
        if ui.is_rect_visible(r) {
            let mut l = look(&t, "dropdown", &resp, false);
            if open {
                l.line = t.c.accent;
            }
            if !self.bare || resp.hovered() || open {
                encase(ui.painter(), &t, r, t.round_of("dropdown"), &l);
            }
            let k = t.size.zoom;
            let mut x = r.min.x + 8.0 * k;
            if !icon.is_empty() {
                icons::paint(ui.painter(), pos2(x + 7.0 * k, r.center().y), &icon, t.size.text * 1.15, l.icon);
                x += 20.0 * k;
            }
            let c = if chosen.is_some() { l.text } else { t.c.faint };
            let g = line(ui, &text, t.font(), c, r.max.x - 20.0 * k - x);
            put(ui.painter(), Rect::from_min_max(pos2(x, r.min.y), r.max), g, c);
            icons::paint(ui.painter(), pos2(r.max.x - 11.0 * k, r.center().y), "chevron-down", 13.0 * k, t.c.muted);
        }
        resp.widget_info(|| WidgetInfo::labeled(Role::ComboBox, resp.enabled(), &text));
        let pick = choose(&resp, &self.all, *n, wide - 10.0);
        if let Some(i) = pick.filter(|i| *n != Some(*i)) {
            *n = Some(i);
            resp.mark_changed();
        }
        if self.tip.is_empty() { resp } else { resp.tip(self.tip) }
    }

    /// For values rather than numbers of rows. True if it changed.
    pub fn of<T: PartialEq + Clone>(self, ui: &mut Ui, value: &mut T, values: &[T]) -> bool {
        let rows: Vec<usize> = self.all.iter().enumerate().filter(|c| !c.1.line).map(|c| c.0).collect();
        let mut n = values.iter().position(|v| v == value).and_then(|i| rows.get(i).copied());
        let before = n;
        self.show(ui, &mut n);
        if n != before {
            if let Some(v) = n.and_then(|n| rows.iter().position(|r| *r == n)).and_then(|i| values.get(i)) {
                *value = v.clone();
                return true;
            }
        }
        false
    }
}

/// The rows of a dropdown below any button. If there are many, typing filters them. It gives the one that was chosen.
pub fn choose(button: &Response, all: &[Choice], now: Option<usize>, wide: f32) -> Option<usize> {
    let open = pop::is_open(button);
    let mut pick = None;
    let find = all.iter().filter(|c| !c.line).count() > 7;
    pop::panel(button, |ui| {
        let t = th(ui);
        // As wide as its longest row, and at least as wide as the button.
        let wide = all.iter().map(|c| line(ui, &c.text, t.font(), t.c.text, 420.0).size().x + if find { 46.0 } else { 36.0 }).fold(wide, f32::max);
        ui.set_width(wide);
        let key = button.id.with("find");
        let mut s: String = ui.data(|d| d.get_temp(key)).unwrap_or_default();
        let mut at: usize = ui.data(|d| d.get_temp(key.with("at"))).unwrap_or(0);
        let mut entered = false;
        if find {
            let f = Field::new(&mut s).icon("search").faint("Search").id(key.with("field")).wide(wide).show(ui);
            if !open {
                f.response.request_focus();
                s.clear();
            }
            if f.response.changed() {
                at = 0;
            }
            entered = f.entered || f.response.has_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        }
        let want: Vec<String> = s.to_lowercase().split_whitespace().map(String::from).collect();
        let seen: Vec<usize> = (0..all.len()).filter(|i| { let c = &all[*i]; if c.stays { false } else if want.is_empty() { true } else { !c.line && want.iter().all(|w| c.text.to_lowercase().contains(w)) } }).collect();
        let rows: Vec<usize> = seen.iter().copied().filter(|i| !all[*i].line).collect();
        let (down, up) = ui.input_mut(|i| (i.count_and_consume_key(egui::Modifiers::NONE, Key::ArrowDown), i.count_and_consume_key(egui::Modifiers::NONE, Key::ArrowUp)));
        at = (at + down).saturating_sub(up).min(rows.len().saturating_sub(1));
        egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
            for i in &seen {
                let c = &all[*i];
                if c.line {
                    if c.text.is_empty() { pop::menu_line(ui) } else { pop::menu_title(ui, &c.text) }
                    continue;
                }
                let on = now == Some(*i);
                let r = pop::menu_item(ui, if on { "check" } else { &c.icon }, &c.text, "");
                if find && !want.is_empty() && rows.get(at) == Some(i) {
                    ui.painter().rect_stroke(r.rect, t.round_small(), Stroke::new(1.0, t.c.accent), StrokeKind::Inside);
                }
                if on && !open {
                    r.scroll_to_me(Some(egui::Align::Center));
                }
                if r.tip(&c.tip).clicked() {
                    pick = Some(*i);
                }
            }
            if rows.is_empty() {
                ui.faint("Nothing found");
            }
        });
        if all.iter().any(|c| c.stays) {
            pop::menu_line(ui);
        }
        for (i, c) in all.iter().enumerate().filter(|c| c.1.stays) {
            if pop::menu_item(ui, &c.icon, &c.text, "").tip(&c.tip).clicked() {
                pick = Some(i);
            }
        }
        if entered {
            pick = rows.get(at).copied();
        }
        ui.data_mut(|d| {
            d.insert_temp(key, s);
            d.insert_temp(key.with("at"), at);
        });
    });
    if pick.is_some() {
        pop::shut(button);
    }
    pick
}

/// A field with a color. A click opens the picker, small or full.
pub fn color_button(ui: &mut Ui, c: &mut Color32, full: bool, tip: &str) -> Response {
    let t = th(ui);
    let (r, mut resp) = ui.allocate_exact_size(vec2(34.0 * t.size.zoom, t.row()), Sense::click());
    swatch(ui, r, *c, resp.hovered());
    resp.widget_info(|| WidgetInfo::labeled(Role::ColorWell, resp.enabled(), theme::write(*c)));
    let first = !pop::is_open(&resp);
    let key = resp.id.with("before");
    let changed = pop::panel(&resp, |ui| {
        if first {
            ui.data_mut(|d| d.insert_temp(key, *c));
        }
        let before = ui.data(|d| d.get_temp(key)).unwrap_or(*c);
        if full {
            picker(ui, c, before)
        } else {
            ui.set_width(230.0);
            sliders(ui, c, false)
        }
    });
    if changed == Some(true) {
        resp.mark_changed();
    }
    let s = theme::write(*c);
    resp.tip(if tip.is_empty() { s } else { format!("{tip}\n`{s}`") })
}

fn swatch(ui: &Ui, r: Rect, c: Color32, hot: bool) {
    let t = th(ui);
    let p = ui.painter();
    if c.a() < 255 {
        // What is behind it can be seen through it.
        for (i, x) in [r.min.x, r.center().x].into_iter().enumerate() {
            for (j, y) in [r.min.y, r.center().y].into_iter().enumerate() {
                let g = if (i + j) % 2 == 0 { 170 } else { 90 };
                p.rect_filled(Rect::from_min_size(pos2(x, y), r.size() / 2.0), 0.0, Color32::from_gray(g));
            }
        }
    }
    p.rect(r, t.round_small(), c, Stroke::new(1.0, if hot { t.c.text_strong } else { t.c.border_strong }), StrokeKind::Inside);
}

/// Hue, saturation and value, which a gray color would forget.
fn remember(ui: &Ui, c: Color32) -> (f32, f32, f32) {
    let id = ui.scope_id().with("hsv");
    let new = to_hsv(c);
    match ui.data(|d| d.get_temp::<(f32, f32, f32)>(id)) {
        Some(old) if hsv(old.0, old.1, old.2) == Color32::from_rgb(c.r(), c.g(), c.b()) => old,
        _ => new,
    }
}

fn set(ui: &Ui, c: &mut Color32, v: (f32, f32, f32)) {
    ui.data_mut(|d| d.insert_temp(ui.scope_id().with("hsv"), v));
    let [r, g, b, _] = hsv(v.0, v.1, v.2).to_array();
    *c = Color32::from_rgba_unmultiplied(r, g, b, c.a());
}

fn one(ui: &mut Ui, name: &str, v: &mut f32, to: f32, colors: Vec<Color32>) -> bool {
    let mut changed = false;
    super::fill_row(
        ui,
        |ui| {
            ui.ent("", name);
        },
        |ui, w| changed |= ui.add(Slide::new(v, 0.0, to as f64).colors(colors).long(w).name(name)).changed(),
        |_| (),
    );
    changed
}

/// The sliders of a color, each with its number: hue 0 to 360, saturation and value 0 to 100.
pub fn sliders(ui: &mut Ui, c: &mut Color32, alpha: bool) -> bool {
    let (mut h, mut s, mut v) = remember(ui, *c);
    let mut changed = false;
    let mut slider = |ui: &mut Ui, name: &str, v: &mut f32, to: f32, colors: Vec<Color32>| {
        ui.horizontal(|ui| {
            let w = ui.available_width() - 56.0;
            ui.scope(|ui| {
                ui.set_width(w);
                changed |= one(ui, name, v, to, colors);
            });
            changed |= ui.add(Num::new(v).step(1.0).range(0.0, to as f64).wide(50.0).name(name)).changed();
        });
    };
    slider(ui, "H", &mut h, 360.0, (0..=12).map(|i| hsv(i as f32 * 30.0, 100.0, 100.0)).collect());
    slider(ui, "S", &mut s, 100.0, vec![hsv(h, 0.0, v), hsv(h, 100.0, v)]);
    slider(ui, "V", &mut v, 100.0, vec![Color32::BLACK, hsv(h, s, 100.0)]);
    let mut a = c.a() as f32 / 2.55;
    let was = a;
    if alpha {
        slider(ui, "A", &mut a, 100.0, vec![mix(*c, th(ui).c.inset, 1.0), hsv(h, s, v)]);
    }
    if changed {
        if a != was {
            let [r, g, b, _] = c.to_srgba_unmultiplied();
            *c = Color32::from_rgba_unmultiplied(r, g, b, (a * 2.55).round() as u8);
        }
        let alpha = c.a();
        set(ui, c, (h, s, v));
        let [r, g, b, _] = c.to_srgba_unmultiplied();
        *c = Color32::from_rgba_unmultiplied(r, g, b, alpha);
    }
    changed
}

/// The whole color picker: before and after, a square of saturation and value, sliders, and the color as text.
pub fn picker(ui: &mut Ui, c: &mut Color32, before: Color32) -> bool {
    let t = th(ui);
    ui.set_width(300.0);
    let mut changed = false;
    let (mut h, mut s, mut v) = remember(ui, *c);
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(34.0, 150.0), Sense::hover());
        let (a, b) = r.split_top_bottom_at_fraction(0.5);
        swatch(ui, a, before, false);
        swatch(ui, b, *c, false);
        let old = ui.interact(a, ui.scope_id().with("old"), Sense::click()).tip("Before. A click brings it back");
        pop::tip_at(ui, b, "new", "Now");
        if old.clicked() {
            *c = before;
            changed = true;
        }
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 150.0), Sense::click_and_drag());
        if let Some(p) = resp.interact_pointer_pos() {
            s = ((p.x - r.min.x) / r.width()).clamp(0.0, 1.0) * 100.0;
            v = (1.0 - (p.y - r.min.y) / r.height()).clamp(0.0, 1.0) * 100.0;
            set(ui, c, (h, s, v));
            changed = true;
        }
        // Colors between corners go through more than a mesh of two triangles shows.
        const N: u32 = 16;
        let mut m = egui::Mesh::default();
        for y in 0..=N {
            for x in 0..=N {
                let (fx, fy) = (x as f32 / N as f32, y as f32 / N as f32);
                m.colored_vertex(r.min + vec2(fx, fy) * r.size(), hsv(h, fx * 100.0, (1.0 - fy) * 100.0));
                if x < N && y < N {
                    let k = y * (N + 1) + x;
                    m.add_triangle(k, k + 1, k + N + 1);
                    m.add_triangle(k + 1, k + N + 1, k + N + 2);
                }
            }
        }
        ui.painter().add(egui::Shape::mesh(m));
        let at = r.min + vec2(s / 100.0, 1.0 - v / 100.0) * r.size();
        ui.painter().with_clip_rect(r).circle(at, 6.0, *c, Stroke::new(2.0, if v > 55.0 { Color32::BLACK } else { Color32::WHITE }));
    });
    let mut tab: usize = ui.data(|d| d.get_temp(ui.scope_id().with("tab"))).unwrap_or(0);
    Tabs::new(&[("", "HSV"), ("", "RGB")]).show(ui, &mut tab);
    ui.data_mut(|d| d.insert_temp(ui.scope_id().with("tab"), tab));
    if tab == 0 {
        changed |= sliders(ui, c, false);
    } else {
        let mut rgb = [c.r() as f32, c.g() as f32, c.b() as f32];
        for i in 0..3 {
            let at = |x: f32| { let mut q = rgb; q[i] = x; Color32::from_rgb(q[0] as u8, q[1] as u8, q[2] as u8) };
            let colors = vec![at(0.0), at(255.0)];
            let name = ["R", "G", "B"][i];
            ui.horizontal(|ui| {
                let w = ui.available_width() - 56.0;
                let mut new = false;
                ui.scope(|ui| {
                    ui.set_width(w);
                    new |= one(ui, name, &mut rgb[i], 255.0, colors);
                });
                new |= ui.add(Num::new(&mut rgb[i]).step(1.0).range(0.0, 255.0).wide(50.0).name(name)).changed();
                if new {
                    *c = Color32::from_rgba_unmultiplied(rgb[0].round() as u8, rgb[1].round() as u8, rgb[2].round() as u8, c.a());
                    changed = true;
                }
            });
        }
    }
    let _ = &mut h;
    ui.horizontal(|ui| {
        ui.ent("", "HEX");
        let key = ui.scope_id().with("hex");
        let mut text: String = ui.data(|d| d.get_temp(key)).unwrap_or_else(|| theme::write(*c));
        let f = Field::new(&mut text).wide(96.0).font(t.mono()).wrong(theme::parse(&text_fix(&ui.data(|d| d.get_temp::<String>(key)).unwrap_or_else(|| theme::write(*c)))).is_none()).show(ui);
        if f.response.changed() {
            if let Some(n) = theme::parse(&text_fix(&text)) {
                *c = n;
                changed = true;
            }
        }
        if f.response.has_focus() {
            ui.data_mut(|d| d.insert_temp(key, text));
        } else {
            ui.data_mut(|d| d.remove::<String>(key));
        }
    });
    changed
}

fn text_fix(s: &str) -> String {
    let s = s.trim();
    if s.starts_with('#') { s.into() } else { format!("#{s}") }
}

/// A key as it is shown on a keyboard.
pub fn key_cap(ui: &mut Ui, text: &str) -> Response {
    let t = th(ui);
    let g = line(ui, text, t.small(), t.c.text, 200.0);
    let h = (t.size.small * 1.65).round();
    let (r, resp) = ui.allocate_exact_size(vec2((g.size().x + 10.0).max(h), h), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, t.round_small(), t.c.border_strong);
    p.rect(Rect::from_min_max(r.min, r.max - vec2(0.0, 2.0)), t.round_small(), t.c.raised_2, Stroke::new(1.0, t.c.border_strong), StrokeKind::Inside);
    put(p, Rect::from_min_size(pos2(r.center().x - g.size().x / 2.0, r.min.y - 1.0), r.size()), g, t.c.text);
    resp
}

/// The keys of a hotkey, each as a cap: "Ctrl+Shift+P".
pub fn key_caps(ui: &mut Ui, keys: &str) -> Response {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        let mut rest = keys;
        while !rest.is_empty() {
            // The key + itself comes last: "Ctrl++".
            let n = rest.char_indices().skip(1).find(|c| c.1 == '+').map_or(rest.len(), |c| c.0);
            key_cap(ui, rest[..n].trim());
            rest = rest.get(n + 1..).unwrap_or("");
        }
    })
    .response
}

/// A button with an icon that lets one choose another one: a list of all icons that can be searched, with `first` in front
/// of them. `now` empty: none is chosen.
pub fn icon_button(ui: &mut Ui, id: impl egui::AsIdSalt, now: &str, title: &str, first: &[String]) -> Option<String> {
    let t = th(ui);
    let key = ui.scope_id().with(("icon-button", ui.make_persistent_id(id)));
    let b = ui.add(Btn::new(title).icon(if now.is_empty() { "smile-plus" } else { now }).arrow().tip("Another icon"));
    let mut out = None;
    super::pop::panel(&b, |ui| {
        ui.set_width(292.0);
        let mut find: String = ui.data(|d| d.get_temp(key)).unwrap_or_default();
        Field::new(&mut find).icon("search").faint("Search icons").wide(ui.available_width()).focus(true).show(ui);
        let words: Vec<String> = find.to_lowercase().split_whitespace().map(str::to_string).collect();
        let mut l: Vec<String> = first.iter().filter(|n| crate::icons::find(n).is_some()).cloned().collect();
        l.extend(crate::icons::names().into_iter().map(String::from).filter(|n| !first.contains(n)));
        l.retain(|n| words.iter().all(|w| n.contains(w.as_str())));
        const N: usize = 9;
        let side = 31.0;
        egui::ScrollArea::vertical().max_height(270.0).auto_shrink([false, true]).show_rows(ui, side - ui.spacing().item_spacing.y, l.len().div_ceil(N), |ui, range| {
            for row in range {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for n in l.iter().skip(row * N).take(N) {
                        let (r, resp) = ui.allocate_exact_size(egui::Vec2::splat(side), Sense::click());
                        if resp.hovered() || *n == now {
                            ui.painter().rect_filled(r.shrink(1.0), t.round_small(), if *n == now { t.c.accent } else { t.c.hover });
                        }
                        crate::icons::paint(ui.painter(), r.center(), n, 18.0, t.c.text);
                        if resp.tip(theme::pretty(n)).clicked() {
                            out = Some(n.clone());
                        }
                    }
                });
            }
        });
        if l.is_empty() {
            ui.faint("No icon is called that");
        }
        ui.data_mut(|d| if out.is_some() { d.remove::<String>(key); } else { d.insert_temp(key, find); });
        if out.is_some() {
            super::pop::close(ui);
        }
    });
    out
}

/// Keys that can be held for a hotkey: as they are written, and as they are said.
const HELD: [(&str, &str); 11] = [
    ("", "None"),
    ("Ctrl", "Ctrl"),
    ("Shift", "Shift"),
    ("Alt", "Alt"),
    ("Win", "Win"),
    ("Ctrl+Shift", "Ctrl + Shift"),
    ("Ctrl+Alt", "Ctrl + Alt"),
    ("Alt+Shift", "Alt + Shift"),
    ("Esc", "Esc"),
    ("[Backquote]", "The key left of 1"),
    ("RMouse", "The right mouse button"),
];

/// Those that can be pressed.
fn pressed() -> Vec<String> {
    let mut l: Vec<String> = ('A'..='Z').chain('0'..='9').map(String::from).collect();
    l.extend((1..=12).map(|n| format!("F{n}")));
    l.extend(["Space", "Enter", "Tab", "Backspace", "Delete", "Insert", "Home", "End", "PageUp", "PageDown", "Up", "Down", "Left", "Right", "Plus", "-", "=", ",", ".", "/", ";", "'", "[", "]", "\\"].map(String::from));
    l
}

/// The controls that make a hotkey: a key to hold, the key to press, and whether it is pressed once or twice. `keys` is as
/// hotkeys are written, "Ctrl+G", and ends with "+" while the second key is missing. True if something changed.
pub fn hotkey(ui: &mut Ui, keys: &mut String, twice: &mut bool, across: bool) -> bool {
    let before = (keys.clone(), *twice);
    super::nest::seg().badge("keyboard", "Hotkey").beside().show(ui, |ui| {
        let all = pressed();
        let (held, key) = keys.rsplit_once('+').map_or((String::new(), keys.clone()), |x| (x.0.to_string(), x.1.to_string()));
        // What was pressed can be more than what is in the list.
        let mut first: Vec<(String, String)> = HELD.iter().map(|h| (h.0.to_string(), h.1.to_string())).collect();
        if !first.iter().any(|h| h.0 == held) {
            first.push((held.clone(), held.replace('+', " + ")));
        }
        let mut second = all;
        if !key.is_empty() && !second.contains(&key) {
            second.push(key.clone());
        }
        let mut a = first.iter().position(|h| h.0 == held).filter(|_| !held.is_empty());
        let mut b = second.iter().position(|k| *k == key);
        let mut f = |ui: &mut Ui, wide: f32| {
            Drop::new(first.iter().map(|h| h.1.clone())).faint("First Key").tip("The key that is held").wide(wide).show(ui, &mut a);
            Drop::new(second.clone()).faint("Second Key").tip("The key that is pressed").wide(wide).show(ui, &mut b);
            let (text, tip) = if *twice { ("Press Twice", "Press twice quickly to activate") } else { ("Press Once", "Press once to activate") };
            if ui.add(Btn::new(text).icon(if *twice { "copy" } else { "square" }).wide(wide).tip(tip)).clicked() {
                *twice = !*twice;
            }
        };
        if across {
            ui.horizontal(|ui| {
                let w = ((ui.available_width() - ui.spacing().item_spacing.x * 2.0) / 3.0).floor();
                f(ui, w);
            });
        } else {
            let w = ui.available_width();
            f(ui, w);
        }
        let held = a.map_or("", |n| first[n].0.as_str());
        let key = b.map_or("", |n| second[n].as_str());
        *keys = if held.is_empty() { key.to_string() } else { format!("{held}+{key}") };
    });
    before != (keys.clone(), *twice)
}

/// A button that takes the next keys that are pressed. While it listens it says so; Esc stops it. True if it changed.
pub fn hotkey_button(ui: &mut Ui, keys: &mut String, faint: &str) -> bool {
    let t = th(ui);
    let id = ui.next_auto_id().with("listens");
    let mut listens: bool = ui.data(|d| d.get_temp(id)).unwrap_or(false);
    let text = if listens { "Press the keys…".to_string() } else if keys.is_empty() { faint.to_string() } else { keys.clone() };
    let b = ui.add(Btn::new(text).icon("keyboard").on(listens).ink(if keys.is_empty() { t.c.muted } else { t.c.text_2 }).tip(if listens { "Esc stops" } else { "Click, then press the keys" }));
    if b.clicked() {
        listens = !listens;
    }
    let mut changed = false;
    if listens {
        b.request_focus();
        let got = ui.input_mut(|i| {
            let mut got = None;
            i.events.retain(|e| match e {
                egui::Event::Key { key, pressed: true, modifiers, repeat: false, .. } => {
                    got = Some((*key, *modifiers));
                    false
                }
                egui::Event::Text(_) => false,
                _ => true,
            });
            got
        });
        if let Some((key, m)) = got {
            if key == Key::Escape && m.is_none() {
                listens = false;
            } else {
                let mut s = String::new();
                for (on, name) in [(m.ctrl, "Ctrl"), (m.alt, "Alt"), (m.shift, "Shift"), (m.mac_cmd, "Cmd")] {
                    if on {
                        s.push_str(name);
                        s.push('+');
                    }
                }
                s.push_str(key.symbol_or_name());
                changed = *keys != s;
                *keys = s;
                listens = false;
            }
        }
        if b.clicked_elsewhere() {
            listens = false;
        }
    }
    ui.data_mut(|d| d.insert_temp(id, listens));
    changed
}
