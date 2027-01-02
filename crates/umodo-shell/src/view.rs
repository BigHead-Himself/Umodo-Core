//! How a window looks: its header, tab bars, panels, the icons in the corners, and what the apps have drawn.

use crate::commands::Level;
use crate::keys;
use crate::layout::*;
use crate::menus;
use crate::model::*;
use crate::shell::{Added, Ask, BESIDE_SAVED, Carry, Shell, Toast};
use egui::{Align2, Area as Layer, Color32, CornerRadius, CursorIcon, Id as Eid, LayerId, Order, Painter, PointerButton, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use metalcore::theme::mix;
use metalcore::widgets::{draw, nest, pop};
use metalcore::{Btn, Theme, Tips, icons, tiles};
use tmec::Id;
use umodo_host::{Args, Edge, How, Shown, Win};

/// The colors of a level: its details, its bars, and the surface behind the tabs of its panels.
#[derive(Clone, Copy)]
pub struct Hue {
    pub main: Color32,
    pub line: Color32,
    pub bar: Color32,
    pub back: Color32,
}

pub fn hue(t: &Theme, app: bool) -> Hue {
    if app { Hue { main: t.c.app, line: t.c.app_line, bar: t.c.app_bar, back: t.c.app_panel } } else { Hue { main: t.c.inner, line: t.c.inner_line, bar: t.c.inner_bar, back: t.c.inner_panel } }
}

pub(crate) fn id(what: impl std::hash::Hash + std::fmt::Debug) -> Eid {
    Eid::unique(("shell", what))
}

/// An icon that lights up under the mouse.
pub(crate) fn ico(ui: &Ui, r: Rect, id: Eid, icon: &str, c: Color32, on: bool, tip: &str) -> Response {
    let resp = ui.interact(r, id, Sense::click());
    let over = resp.hovered();
    let p = ui.painter();
    if over || on {
        p.rect_filled(r.shrink(1.0), 4.0, c.gamma_multiply(if over { 0.26 } else { 0.16 }));
    }
    let t = Theme::of(ui.ctx());
    icons::paint(p, r.center(), icon, 14.0, if over || on { mix(c, t.c.text_strong, 0.35) } else { mix(t.c.muted, c, 0.35) });
    resp.tip(tip)
}

/// What a tab shows.
struct TabView<'a> {
    icon: &'a str,
    title: &'a str,
    /// The hue of the app, behind the icon and the title.
    hue: f32,
    look: &'a TabLook,
    active: bool,
    /// Mint, purple, or neither for the tabs of the window.
    level: Option<bool>,
    upright: bool,
}

/// Draws a tab. Says whether its X was clicked.
fn tab(ui: &Ui, t: &Theme, r: Rect, resp: &Response, v: &TabView) -> bool {
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    // Also when it is over the X, which lies on it.
    let over = resp.hovered() || resp.contains_pointer();
    let base = match v.level {
        Some(app) => {
            let h = hue(t, app);
            mix(h.bar, h.main, if v.active { 0.36 } else if over { 0.2 } else { 0.1 })
        }
        None => if v.active { t.c.raised_2 } else if over { t.c.raised } else { t.c.panel },
    };
    let round = CornerRadius::same(4);
    p.rect_filled(r, round, base);
    if v.active {
        p.rect_stroke(r, round, Stroke::new(1.0, v.level.map_or(t.c.border_strong, |a| hue(t, a).main.gamma_multiply(0.8))), StrokeKind::Inside);
    }
    let sub = t.hue(v.hue);
    let inner = mix(t.tinted(t.c.raised_2, v.hue), sub, if v.active { 0.3 } else { 0.08 });
    let ink = if v.active { t.c.text_strong } else { mix(t.c.text, base, 0.22) };
    let badge = v.look.badge.map_or(mix(sub, Color32::WHITE, 0.15), |h| t.hue(h));
    // The badge and what is behind the icon and the title are one rounded shape, which a line divides. The border keeps the
    // badge in sight if it has the color of the tab.
    let marked = !v.look.no_badge && v.level.is_some();
    let edge = Stroke::new(1.5, mix(badge, t.c.text_strong, if v.active { 0.7 } else { 0.5 }));
    const ROUND: u8 = 4;
    if v.upright {
        // Upwards, as the tabs beside a panel are.
        let mut y = r.max.y - GAP;
        let body = Rect::from_min_max(pos2(r.min.x + GAP, r.min.y + 17.0), pos2(r.max.x - GAP, y - if marked { BADGE } else { 0.0 }));
        p.rect_filled(body, if marked { CornerRadius { nw: ROUND, ne: ROUND, sw: 0, se: 0 } } else { CornerRadius::same(ROUND) }, inner);
        if marked {
            let b = Rect::from_min_max(body.left_bottom(), pos2(body.max.x, y));
            p.rect(b, CornerRadius { sw: ROUND, se: ROUND, nw: 0, ne: 0 }, badge, edge, StrokeKind::Inside);
            y -= BADGE;
        }
        if !v.look.no_icon {
            icons::paint(&p, pos2(r.center().x, y - 10.0), v.icon, 13.0, ink);
            y -= 18.0;
        }
        if !v.look.no_title {
            let room = (y - body.min.y - 4.0).max(8.0);
            let long = wide(ui, t.font(), v.title).min(room);
            nest::upwards(ui, pos2(r.center().x, y - long / 2.0 - 1.0), v.title, t.font(), ink, room);
        }
    } else {
        let mut x = r.min.x + GAP + if marked { BADGE } else { 0.0 };
        let end = if v.look.pinned && v.look.no_title { r.max.x - 4.0 } else { r.max.x - 18.0 };
        let body = Rect::from_min_max(pos2(x, r.min.y + GAP), pos2(end, r.max.y - GAP));
        if v.level.is_some() {
            p.rect_filled(body, if marked { CornerRadius { ne: ROUND, se: ROUND, nw: 0, sw: 0 } } else { CornerRadius::same(ROUND) }, inner);
        }
        if marked {
            let b = Rect::from_min_max(pos2(r.min.x + GAP, body.min.y), body.left_bottom());
            p.rect(b, CornerRadius { nw: ROUND, sw: ROUND, ne: 0, se: 0 }, badge, edge, StrokeKind::Inside);
        }
        if !v.look.no_icon {
            icons::paint(&p, pos2(x + 10.0, r.center().y), v.icon, 13.0, ink);
            x += 18.0;
        }
        if !v.look.no_title {
            let from = x + if v.look.no_icon { 4.0 } else { 1.0 };
            let g = draw::line(ui, v.title, t.font(), ink, (end - from - 3.0).max(6.0));
            p.galley(pos2(from, r.center().y - g.size().y / 2.0), g, ink);
        }
    }
    let close = if v.upright { Rect::from_center_size(pos2(r.center().x, r.min.y + 9.0), vec2(14.0, 14.0)) } else { Rect::from_center_size(pos2(r.max.x - 9.0, r.center().y), vec2(14.0, 14.0)) };
    if v.look.pinned {
        icons::paint(&p, close.center(), "pin", 10.0, t.c.muted);
        return false;
    }
    if !(over || v.active) {
        return false;
    }
    let x = ui.interact(close, resp.id.with("x"), Sense::click());
    if x.hovered() {
        p.rect_filled(close, 3.0, t.c.danger.gamma_multiply(0.55));
    }
    icons::paint(&p, close.center(), "x", 11.0, if x.hovered() { t.c.text_strong } else { ink.gamma_multiply(0.75) });
    x.clicked()
}

/// What a click with a mouse button that has no own meaning does on tabs.
fn middle(r: &Response) -> bool {
    r.clicked_by(PointerButton::Middle)
}

/// What is under a place, that could take the whole window.
pub fn under(geo: &Geo, at: Pos2) -> Option<Full> {
    for g in &geo.groups {
        for s in &g.sides {
            if let Some(d) = s.divisions.iter().find(|d| d.rect.contains(at)) {
                return Some(Full::Division { group: g.id, slot: None, edge: s.edge, n: d.n });
            }
        }
        if g.bar.as_ref().is_some_and(|b| b.rect.contains(at)) || g.tips.is_some_and(|r| r.contains(at)) {
            return Some(Full::App(g.id));
        }
    }
    for i in &geo.inner {
        for s in &i.sides {
            if let Some(d) = s.divisions.iter().find(|d| d.rect.contains(at)) {
                return Some(Full::Division { group: i.group, slot: Some(i.slot), edge: s.edge, n: d.n });
            }
        }
        if i.rect.contains(at) {
            return Some(Full::Inner(i.slot));
        }
    }
    None
}

/// Draws the whole window.
pub fn window(s: &mut Shell, ui: &mut Ui, geo: &Geo) {
    let t = Theme::of(ui.ctx());
    let win = geo.win;
    let mut covers: Vec<Rect> = vec![];
    let over_screen = s.over.contains_key(&win);
    if !over_screen {
        ui.painter().rect_filled(*geo.all, 0.0, t.c.bg);
        header(s, ui, &t, geo);
    }
    for g in &geo.groups {
        if let Some(b) = &g.bar {
            app_bar(s, ui, &t, geo, g, b);
        }
        sides(s, ui, &t, geo, &g.sides, g.id, None);
        if let Some(r) = g.tips {
            tips(s, ui, &t, geo, g, r);
        }
    }
    for i in &geo.inner {
        if !over_screen {
            ui.painter().rect_filled(i.rect, 0.0, t.c.main);
        }
        if let Some(b) = &i.bar {
            inner_bar(s, ui, &t, geo, i, b);
        }
        sides(s, ui, &t, geo, &i.sides, i.group, Some(i.slot));
        if i.kind.is_empty() {
            areas(s, ui, &t, geo, i);
        } else if s.apps.gone.contains_key(&i.app) || !s.apps.known.contains_key(&i.app) {
            stopped(s, ui, &t, i);
        }
    }
    // What the apps have drawn goes over the surfaces, and under what the shell has on top.
    for (name, r) in &s.apps.running {
        if let Some(p) = r.pictures.get(&win) {
            let guests = |n: usize, last: bool| {
                for g in s.guests_before(win, name, n, last).filter(|g| !g.base.is_empty()) {
                    // What its host has there until it comes is under it. What lies on a canvas leaves that to be seen.
                    if g.eye.is_none() {
                        ui.painter().rect_filled(g.rect.intersect(g.clip), 0.0, t.c.main);
                    }
                    for (clip, mesh) in &g.base {
                        ui.painter().with_clip_rect(*clip).add(Shape::Mesh(mesh.clone()));
                    }
                }
            };
            for (n, (clip, mesh)) in p.base.iter().enumerate() {
                guests(n, false);
                ui.painter().with_clip_rect(*clip).add(Shape::Mesh(mesh.clone()));
            }
            guests(p.base.len(), true);
        }
    }
    let quiet = s.live.get(&win).is_some_and(|l| l.palette.is_some());
    let sheets = crate::sheet::places(s, geo);
    for p in &sheets {
        covers.push(p.clip);
        crate::sheet::show(s, ui, win, p);
    }
    for g in &geo.groups {
        for x in &g.sides {
            covers.extend(over_panel(s, ui, &t, geo, x, g.id, None));
        }
    }
    for i in &geo.inner {
        // A panel that took the place of the area on a phone: a tap beside it puts it away.
        if s.touch && i.sides.iter().any(|x| x.open && x.edge.upright() && x.divisions.iter().any(|d| d.lies)) {
            ui.painter().rect_filled(i.clear, 0.0, t.c.backdrop.gamma_multiply(0.45));
            if ui.interact(i.clear, id(("beside", win, i.slot)), Sense::click_and_drag()).clicked() {
                let (group, slot) = (i.group, i.slot);
                s.later(move |s| {
                    if let Some(p) = s.panels(win, group, Some(slot)) {
                        [Edge::Left, Edge::Right].into_iter().filter(|e| p.side(*e).open).collect::<Vec<_>>().into_iter().for_each(|e| p.side_mut(e).turn(false));
                    }
                    s.changed();
                });
            }
            covers.push(i.clear);
        }
        for x in &i.sides {
            covers.extend(over_panel(s, ui, &t, geo, x, i.group, Some(i.slot)));
        }
    }
    if !over_screen {
        covers.extend(corners(s, ui, &t, geo));
        tiling(s, ui, &t, geo);
    }
    carried(s, ui, &t, geo);
    if let Some(f) = s.fly.as_ref().filter(|f| f.win == win) {
        f.paint(s, ui, &t);
    }
    // What pops up from the apps is over all that, and under what pops up from the shell.
    let over = ui.ctx().layer_painter(LayerId::new(Order::Middle, id("what apps pop up")));
    for r in s.apps.running.values() {
        if let Some(p) = r.pictures.get(&win) {
            for (clip, mesh) in &p.over {
                over.with_clip_rect(*clip).add(Shape::Mesh(mesh.clone()));
            }
        }
    }
    for (clip, mesh) in s.guests.iter().filter(|(k, g)| k.0 == win && g.here).flat_map(|(_, g)| &g.over) {
        over.with_clip_rect(*clip).add(Shape::Mesh(mesh.clone()));
    }
    // Whatever the shell itself has under them doesn't get the mouse, except for what is being carried somewhere.
    if s.carry.is_none() {
        let own = s.apps.running.values().filter_map(|r| r.pictures.get(&win)).flat_map(|p| p.over_at.iter().copied());
        let of = |g: &crate::guests::Guest| -> Vec<Rect> { s.apps.running.get(&g.app).and_then(|r| r.pictures.get(&g.win)).map_or(vec![], |p| p.over_at.iter().map(|r| g.outside(*r)).collect()) };
        let inside = s.guests.iter().filter(|(k, g)| k.0 == win && g.here).flat_map(|(_, g)| of(g));
        for (n, r) in own.chain(inside).filter(|r| r.is_finite() && r.is_positive()).enumerate() {
            Layer::new(id(("popped up", win, n))).order(Order::Middle).fixed_pos(r.min).constrain(false).fade_in(false).sense(Sense::click_and_drag()).show(ui.ctx(), |ui| ui.allocate_space(r.size()));
        }
    }
    if quiet {
        ui.ctx().layer_painter(LayerId::new(Order::Middle, id("shade"))).rect_filled(*geo.all, 0.0, t.c.backdrop.gamma_multiply(0.45));
    }
    crate::palette::show(s, ui, win, *geo.all);
    toasts(s, ui, &t, geo);
    pass_on(s, ui, geo);
    let l = s.live.get_mut(&win).unwrap();
    l.covers = covers;
    l.sheets.retain(|at, _| sheets.iter().any(|p| p.at == *at));
    l.types_in = crate::sheet::typed_in(ui.ctx(), win, &l.sheets);
}

/// The mouse pointer and the place for typing that the apps want.
fn pass_on(s: &Shell, ui: &Ui, geo: &Geo) {
    let ctx = ui.ctx();
    let Some(w) = s.window(geo.win) else { return };
    let l = &s.live[&geo.win];
    s.drags.set(metalcore::fingers::drags(ctx));
    // Whoever the mouse is over says how it looks.
    if let Some(at) = l.at.filter(|p| !l.covers.iter().any(|c| c.contains(*p)) && !ctx.layer_id_at(*p).is_some_and(|l| l.order > Order::Middle)) {
        let app = geo.sections().find(|(_, _, x, _, _)| x.clip.contains(at)).and_then(|(_, _, x, slot, g)| s.about_section(geo, slot, g, &x.name)).map(|a| a.0).or_else(|| geo.inner.iter().find(|i| i.main.contains(at)).map(|i| i.app.clone()));
        let over = s.apps.running.iter().find(|(_, r)| r.pictures.get(&geo.win).is_some_and(|p| p.over_at.iter().any(|o| o.contains(at)))).map(|x| x.0.clone());
        let app = over.or(app).unwrap_or_default();
        let (app, win) = s.guest_at(geo.win, &app, at).map_or((app, geo.win), |k| (s.guests[&k].app.clone(), s.guests[&k].win));
        if let Some(p) = s.apps.running.get(&app).and_then(|r| r.pictures.get(&win)) {
            if p.cursor != CursorIcon::Default && s.carry.is_none() {
                ctx.set_cursor_icon(p.cursor);
            }
            s.drags.set(p.drags);
        }
    }
    let k = w.now();
    if let Some(p) = k.focus.and_then(|f| k.inner.get(&f)).and_then(|i| s.apps.running.get(&i.now().app)).and_then(|r| r.pictures.get(&geo.win)) {
        if let Some((rect, cursor_rect)) = p.ime.filter(|_| !ctx.text_edit_focused()) {
            ctx.output_mut(|o| o.ime = Some(egui::output::IMEOutput { purpose: Default::default(), rect, cursor_rect, should_interrupt_composition: false }));
        }
    }
}

// ----- the header of the window ------------------------------------------------------------------------------

fn header(s: &Shell, ui: &mut Ui, t: &Theme, geo: &Geo) {
    let (win, r) = (geo.win, *geo.head);
    let Some(w) = s.window(win) else { return };
    let p = ui.painter().clone();
    p.rect_filled(r, 0.0, t.c.panel);
    p.hline(r.x_range(), r.max.y - 0.5, Stroke::new(1.0, t.c.border));
    // All of it moves the window, except for what is on it.
    let grab = ui.interact(r, id(("head", win)), Sense::click_and_drag());
    if grab.drag_started_by(PointerButton::Primary) {
        s.later(move |s| s.asks.push(Ask::Drag(win)));
    }
    if grab.double_clicked() {
        s.later(move |s| s.asks.push(Ask::Maximize(win)));
    }
    let cell = |x: f32, w: f32| Rect::from_min_max(pos2(x, r.min.y + 4.0), pos2(x + w, r.max.y - 5.0));
    let mut right = r.max.x - 4.0;
    for (icon, tip, ask) in [("x", "Close", None), (if w.maximized { "minimize-2" } else { "square" }, if w.maximized { "Smaller" } else { "As large as the screen" }, Some(Ask::Maximize(win))), ("minus", "Put away", Some(Ask::Minimize(win)))] {
        if s.touch {
            break;
        }
        let b = cell(right - 28.0, 28.0);
        if ico(ui, b, id(("control", win, icon)), icon, if icon == "x" { t.c.danger } else { t.c.text_2 }, false, tip).clicked() {
            s.later(move |s| match ask { None => s.close_window(win), Some(a) => s.asks.push(a) });
        }
        right -= 30.0;
    }
    if !w.popup && (s.touch || r.width() < 600.0) {
        // What is rarely wanted is behind the logo.
        let b = Rect::from_min_max(r.min, pos2(r.min.x + 36.0, r.max.y));
        let logo = ui.interact(b, id(("logo", win)), Sense::click());
        if logo.is_pointer_button_down_on() || logo.hovered() && !s.touch {
            p.rect_filled(b.shrink(3.0), t.round_small(), t.c.hover);
        }
        metalcore::show::logo(ui, b.center(), 20.0);
        pop::menu(&logo, |ui| {
            for (icon, title, command) in [("settings", "Settings", "settings"), ("copy-plus", "New window", "new-window"), ("bug", "Report a bug", "report-bug"), ("heart", "Support the creators of Umodo", "support")] {
                // The page of a phone is the only window there is.
                if (command != "new-window" || !s.touch) && pop::menu_item(ui, icon, title, "").clicked() {
                    s.later(move |s| match command {
                        "settings" => {
                            s.open("settings", "", How::PopUp, None, serde_json::Value::Null);
                        }
                        _ => s.run("", command, Args::default(), None),
                    });
                }
            }
            let added = s.desk.added(BESIDE_SAVED);
            if !added.is_empty() {
                ui.separator();
            }
            for a in added {
                if pop::menu_item(ui, &a.icon, &a.title, "").clicked() {
                    run_added(s, a);
                }
            }
            if !s.touch {
                ui.separator();
                alone(s, ui);
            }
            ui.separator();
            menus::saved(s, ui, win, Level::Window);
        });
        return works(s, ui, t, geo, b.max.x + 2.0, right);
    }
    if w.popup {
        let i = w.now().inner.values().next().map(|i| i.now());
        // One that shows nothing but a section is called as that.
        let one = crate::sheet::flown(w).and_then(|(t, x)| s.apps.known.get(&t.app)?.manifest.section(&x.name).map(|a| (a.icon.clone(), a.title_of(&x.name))));
        let docks = if one.is_some() { "Put it into the panel" } else { "Put it into the main window, as a tab" };
        let (icon, title) = one.or(i.map(|i| (i.icon.clone(), i.title.clone()))).unwrap_or(("app-window".into(), "Umodo".into()));
        if s.touch {
            // Back to the page that it was opened from.
            if ico(ui, Rect::from_min_max(r.min, pos2(r.min.x + 40.0, r.max.y)), id(("back", win)), "arrow-left", t.c.text_2, false, "Back").clicked() {
                s.later(move |s| s.close_window(win));
            }
        } else {
            for n in 0..3 {
                p.circle_filled(pos2(r.min.x + 10.0, r.center().y - 5.0 + n as f32 * 5.0), 1.3, t.c.faint);
            }
        }
        let r = if s.touch { r.with_min_x(r.min.x + 28.0) } else { r };
        icons::paint(&p, pos2(r.min.x + 26.0, r.center().y), &icon, 15.0, t.c.accent_light);
        // In a narrow window, the title makes way for the buttons.
        let at = Rect::from_min_max(pos2(r.min.x + 40.0, r.min.y), pos2(if s.touch { right - 30.0 } else { right - 58.0 }, r.max.y));
        if at.width() > 14.0 {
            draw::put(&p, at, draw::line(ui, &title, t.strong(), t.c.text_strong, at.width()), t.c.text_strong);
        }
        let b = cell(right - 26.0, 26.0);
        if ico(ui, b, id(("dock", win)), "panel-top-close", t.c.accent, false, docks).clicked() {
            s.later(move |s| dock(s, win));
        }
        if s.touch {
            return;
        }
        let b = cell(right - 54.0, 26.0);
        if ico(ui, b, id(("top", win)), if w.top { "pin-off" } else { "pin" }, if w.top { t.c.accent } else { t.c.text_2 }, w.top, if w.top { "Other windows can cover it again" } else { "Stay above the windows of all programs" }).clicked() {
            let on = !w.top;
            s.later(move |s| if let Some(w) = s.window_mut(win) { w.top = on });
        }
        return;
    }
    let logo = pos2(r.min.x + 17.0, r.center().y);
    metalcore::show::logo(ui, logo, 18.0);
    p.text(pos2(r.min.x + 31.0, r.center().y), Align2::LEFT_CENTER, "Umodo", t.title(), t.c.text_strong);
    let mut x = r.min.x + 31.0 + wide(ui, t.title(), "Umodo") + 10.0;
    let saved = ico(ui, cell(x, 24.0), id(("top", win, "bookmark")), "bookmark", t.c.text_2, false, "Saved workspaces");
    pop::panel(&saved, |ui| menus::saved(s, ui, win, Level::Window));
    x += 25.0;
    for a in s.desk.added(BESIDE_SAVED) {
        let tip = if a.about.is_empty() { a.title.clone() } else { format!("**{}**\n\n{}", a.title, a.about) };
        if ico(ui, cell(x, 24.0), id(("added", win, &a.id)), &a.icon, t.c.accent, false, &tip).clicked() {
            run_added(s, a);
        }
        x += 25.0;
    }
    let mut next = |ui: &Ui, icon: &str, c: Color32, tip: &str| {
        let b = cell(x, 24.0);
        x += 25.0;
        ico(ui, b, id(("top", win, icon)), icon, c, false, tip)
    };
    if next(ui, "copy-plus", t.c.text_2, "New window").clicked() {
        s.later(|s| s.run("", "new-window", Args::default(), None));
    }
    if next(ui, "bug", t.c.text_2, "Report a bug").clicked() {
        s.later(|s| s.run("", "report-bug", Args::default(), None));
    }
    if next(ui, "heart", t.c.support, "Support the creators of Umodo").clicked() {
        s.later(|s| s.run("", "support", Args::default(), None));
    }
    if next(ui, "settings", t.c.text_2, "Settings").clicked() {
        s.later(|s| {
            s.open("settings", "", How::PopUp, None, serde_json::Value::Null);
        });
    }
    let star = next(ui, "star", t.c.star, "Open something in a window of its own");
    pop::menu(&star, |ui| alone(s, ui));
    works(s, ui, t, geo, x + 8.0, right);
}

/// Runs what a package has added.
fn run_added(s: &Shell, a: Added) {
    s.later(move |s| if let Err(e) = s.desk.run("does", &serde_json::json!({"does": a.does}), None) { s.toast("circle-alert", e, None) });
}

/// Apps that are opened in a window of their own.
fn alone(s: &Shell, ui: &mut Ui) {
    for name in ["launcher", "moapps", "plugins", "bridges", "themes", "hotkeys"] {
        if let Some(k) = s.apps.known.get(name) {
            if pop::menu_item(ui, &k.manifest.icon, &k.manifest.title, "").clicked() {
                let name = name.to_string();
                s.later(move |s| {
                    s.open(&name, "", How::PopUp, None, serde_json::Value::Null);
                });
            }
        }
    }
}

/// The workspaces: one row, as long as their titles, or narrower if there are many.
fn works(s: &Shell, ui: &mut Ui, t: &Theme, geo: &Geo, from: f32, right: f32) {
    let (win, r) = (geo.win, *geo.head);
    let Some(w) = s.window(win) else { return };
    let known = |n: &str| s.apps.manifest(n);
    let says: Vec<(String, String)> = w.works.iter().map(|k| k.says(&known)).collect();
    let sizes: Vec<f32> = says.iter().map(|(_, title)| 18.0 + wide(ui, t.font(), title).min(190.0) + 30.0).collect();
    let several = s.desk.versions("").several() && !s.touch;
    let fit = ((right - 30.0 - if several { 26.0 } else { 0.0 } - from) / sizes.iter().sum::<f32>()).min(1.0);
    let mut x = from;
    for (n, ((icon, title), size)) in says.iter().zip(&sizes).enumerate() {
        let k = &w.works[n];
        let b = Rect::from_min_max(pos2(x, r.min.y + 3.0), pos2(x + size * fit - 2.0, r.max.y - 4.0));
        x += size * fit;
        let resp = ui.interact(b, id(("work", win, n)), Sense::click_and_drag());
        metalcore::fingers::held_first(&resp);
        let look = TabLook { pinned: k.pinned, ..Default::default() };
        let close = tab(ui, t, b, &resp, &TabView { icon, title, hue: 220.0, look: &look, active: n == w.active, level: None, upright: false });
        if close || middle(&resp) {
            s.later(move |s| s.close_work(win, Some(n)));
        } else if resp.clicked() {
            s.later(move |s| {
                if let Some(w) = s.window_mut(win) {
                    w.active = n;
                }
                s.changed();
            });
        }
        if let Some(at) = resp.interact_pointer_pos().filter(|_| resp.dragged_by(PointerButton::Primary)) {
            // Past the middle of a neighbour, they change places.
            let to = if at.x < b.min.x - 6.0 && n > 0 { Some(n - 1) } else if at.x > b.max.x + 6.0 && n + 1 < w.works.len() { Some(n + 1) } else { None };
            if let Some(to) = to.filter(|_| resp.drag_delta().x != 0.0) {
                s.later(move |s| {
                    if let Some(w) = s.window_mut(win) {
                        w.works.swap(n, to);
                        w.active = to;
                    }
                });
            }
        }
        let title = title.clone();
        pop::context_menu(&resp, |ui| menus::work(s, ui, win, n, &title));
    }
    let plus = Rect::from_min_size(pos2(x + 2.0, r.min.y + 5.0), vec2(20.0, r.height() - 11.0));
    if ico(ui, plus, id(("new work", win)), "plus", t.c.accent, false, "New workspace").clicked() {
        s.later(move |s| s.new_work(win));
    }
    if several {
        let c = if s.desk.versions("").newer().is_some() { t.c.accent } else { t.c.text_2 };
        version(s, ui, plus.translate(vec2(26.0, 0.0)), ("version", win, 0), c, "", "Umodo");
    }
}

/// The button for the versions of an app, or of Umodo itself (""): it goes on with the newest, or is the list of all of them.
fn version(s: &Shell, ui: &mut Ui, r: Rect, of: (&str, Win, Id), c: Color32, app: &str, title: &str) {
    let v = s.desk.versions(app);
    match v.newer() {
        Some(new) => {
            let b = ico(ui, r, id(of), "circle-arrow-up", c, true, &format!("**{title} {new}** is here, {} runs. Click: start {title} again in the new version. Right click: all versions", v.now));
            if b.clicked() {
                s.desk.switch(app, new);
            }
            pop::context_menu(&b, |ui| menus::versions(s, ui, app, &v));
        }
        None => {
            let b = ico(ui, r, id(of), "history", c, false, &format!("**{title} {}** runs, the newest that is here. Go back to another version", v.now));
            pop::menu(&b, |ui| menus::versions(s, ui, app, &v));
        }
    }
}

/// A pop-up goes into the main window: a section into the panel that it belongs to, and an area becomes a tab.
fn dock(s: &mut Shell, win: Win) {
    if s.dock_section(win) {
        return;
    }
    let Some(tab) = s.window(win).and_then(|w| w.now().inner.values().next().map(|i| i.now().clone())) else { return };
    let Some(to) = s.windows.iter().find(|w| !w.popup).map(|w| w.id) else {
        if let Some(w) = s.window_mut(win) {
            w.popup = false;
        }
        return;
    };
    s.windows.retain(|w| w.id != win);
    s.live.remove(&win);
    s.apps.forget(win);
    s.front = to;
    if let Some(a) = s.open(&tab.app, &tab.kind, How::Tab, None, tab.state.clone()) {
        // The very same area goes on there.
        if let Some(t) = s.tab_mut(a) {
            *t = tab;
        }
    }
}

// ----- tab bars ----------------------------------------------------------------------------------------------

fn bar_back(ui: &Ui, t: &Theme, b: &Bar_, app: bool) {
    let h = hue(t, app);
    ui.painter().rect_filled(b.rect, 0.0, h.bar);
    let p = ui.painter();
    let line = Stroke::new(1.0, h.line.gamma_multiply(0.45));
    match b.edge {
        Edge::Top => p.hline(b.rect.x_range(), b.rect.max.y - 0.5, line),
        Edge::Bottom => p.hline(b.rect.x_range(), b.rect.min.y + 0.5, line),
        Edge::Left => p.vline(b.rect.max.x - 0.5, b.rect.y_range(), line),
        Edge::Right => p.vline(b.rect.min.x + 0.5, b.rect.y_range(), line),
    };
}

/// The two buttons of a tab bar's control zone.
fn zone(s: &Shell, ui: &mut Ui, t: &Theme, geo: &Geo, b: &Bar_, group: Id, slot: Option<Id>) {
    let h = hue(t, slot.is_none());
    let win = geo.win;
    let z = b.zone;
    let [one, two] = [0.5, 1.5].map(|n| Rect::from_center_size(if b.edge.upright() { pos2(z.center().x, z.min.y + n * CELL.y) } else { pos2(z.min.x + n * CELL.x, z.center().y) }, CELL));
    let key = (win, group, slot);
    // Fingers have only the menu, which has the edges too.
    let touch = metalcore::fingers::are_used(ui.ctx());
    let two = if touch { one } else { two };
    if !touch {
        let mv = ui.interact(one, id(("move bar", key)), Sense::click_and_drag());
        icons::paint(ui.painter(), one.center(), "move", 13.0, if mv.hovered() || mv.dragged() { h.main } else { mix(t.c.muted, h.main, 0.3) });
        if mv.dragged() {
            // It goes to the edge that the mouse is nearest to.
            let r = slot.and_then(|x| geo.slot(x)).map(|i| i.rect).or_else(|| geo.group(group).map(|g| g.rect)).unwrap_or(b.rect);
            if let Some(at) = ui.ctx().input(|i| i.pointer.latest_pos()) {
                let e = nearest(r, at);
                if e != b.edge {
                    s.later(move |s| {
                        let Some(k) = s.work(win) else { return };
                        let bar = match slot { Some(x) => k.inner.get_mut(&x).map(|i| &mut i.bar), None => k.apps.get_mut(&group).map(|a| &mut a.bar) };
                        if let Some(b) = bar {
                            b.edge = e;
                        }
                        s.changed();
                    });
                }
            }
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        }
        mv.tip("Drag it to put the tabs on another edge");
    }
    let gear = ico(ui, two, id(("bar menu", key)), "settings-2", h.main, false, "How the tabs are");
    pop::panel(&gear, |ui| menus::bar(s, ui, geo, group, slot));
    if b.rows.0 > b.rows.1 {
        // There is more than fits: the wheel shows it, row by row.
        let r = ui.interact(b.rect, id(("bar wheel", key)), Sense::hover());
        let pull = metalcore::pan::take(ui, b.rect);
        let so_far = id(("bar pulled", key));
        let mut by = draw::wheel(ui, &r);
        if pull != egui::Vec2::ZERO {
            // As far as the mouse goes, but only by whole rows.
            let far = ui.data(|d| d.get_temp::<f32>(so_far)).unwrap_or(0.0) + pull.y;
            let row = b.rect.height() / b.rows.1.max(1) as f32;
            by = (far / row).trunc();
            ui.data_mut(|d| d.insert_temp(so_far, far - by * row));
        }
        if by != 0.0 {
            let most = (b.rows.0 - b.rows.1) as f32;
            s.later(move |s| {
                let Some(k) = s.work(win) else { return };
                let bar = match slot { Some(x) => k.inner.get_mut(&x).map(|i| &mut i.bar), None => k.apps.get_mut(&group).map(|a| &mut a.bar) };
                if let Some(b) = bar {
                    b.scroll = (b.scroll - if pull == egui::Vec2::ZERO { by.signum() } else { by }).clamp(0.0, most);
                }
            });
        }
        let p = ui.painter();
        if !touch {
            p.text(pos2(z.min.x - 4.0, b.rect.max.y - 7.0), Align2::RIGHT_CENTER, format!("{} rows", b.rows.0), t.small(), t.c.muted);
        }
    }
}

pub fn nearest(r: Rect, at: Pos2) -> Edge {
    let far = [at.x - r.min.x, r.max.x - at.x, at.y - r.min.y, r.max.y - at.y];
    // As a part of the size, so that a wide area can be cut at its top just as well.
    let part = [far[0] / r.width(), far[1] / r.width(), far[2] / r.height(), far[3] / r.height()];
    Edge::ALL[(0..4).min_by(|a, b| part[*a].total_cmp(&part[*b])).unwrap()]
}

fn app_bar(s: &Shell, ui: &mut Ui, t: &Theme, geo: &Geo, g: &GroupGeo, b: &Bar_) {
    let (win, group) = (geo.win, g.id);
    bar_back(ui, t, b, true);
    let Some(w) = s.window(win) else { return };
    let a = &w.now().apps[&group];
    for (n, r) in &b.tabs {
        let (n, r) = (*n, *r);
        let x = &a.tabs[n];
        let m = s.apps.known.get(&x.app).map(|k| &k.manifest);
        let resp = ui.interact(r, id(("app tab", win, group, n)), Sense::click_and_drag());
        metalcore::fingers::held_first(&resp);
        let v = TabView { icon: m.map_or("circle-help", |m| &m.icon), title: m.map_or(&x.app, |m| &m.title), hue: m.map_or(0.0, |m| m.hue), look: &x.look, active: n == a.active, level: Some(true), upright: b.edge.upright() };
        let close = tab(ui, t, r, &resp, &v);
        if close || middle(&resp) {
            s.later(move |s| s.close_app(win, group, n));
        } else if resp.clicked() {
            s.later(move |s| {
                if let Some(k) = s.work(win) {
                    k.switch(group, n);
                }
                s.changed();
            });
        }
        if resp.drag_started_by(PointerButton::Primary) {
            let work = w.active;
            s.later(move |s| s.carry = Some(Carry::App { win, work, group, n }));
        }
        pop::context_menu(&resp, |ui| menus::tab(s, ui, win, group, None, n));
        if let Some(m) = m {
            resp.tip_head(&m.icon, &m.title, &m.about);
        }
    }
    if ico(ui, b.plus, id(("app plus", win, group)), "plus", t.c.app, false, "Another app in this area (Ctrl+N)").clicked() {
        s.later(move |s| s.new_app_tab(win, group));
    }
    zone(s, ui, t, geo, b, group, None);
}

fn inner_bar(s: &Shell, ui: &mut Ui, t: &Theme, geo: &Geo, g: &InnerGeo, b: &Bar_) {
    let (win, slot) = (geo.win, g.slot);
    bar_back(ui, t, b, false);
    let Some(w) = s.window(win) else { return };
    let i = &w.now().inner[&slot];
    for (n, r) in &b.tabs {
        let (n, r) = (*n, *r);
        let x = &i.tabs[n];
        let m = s.apps.known.get(&x.app).map(|k| &k.manifest);
        let own = m.and_then(|m| m.area(&x.kind)).and_then(|a| a.hue).or(m.map(|m| m.hue)).unwrap_or(0.0);
        let resp = ui.interact(r, id(("inner tab", win, slot, n)), Sense::click_and_drag());
        metalcore::fingers::held_first(&resp);
        let v = TabView { icon: &x.icon, title: &x.title, hue: own, look: &x.look, active: n == i.active, level: Some(false), upright: b.edge.upright() };
        let close = tab(ui, t, r, &resp, &v);
        if close || middle(&resp) {
            s.later(move |s| s.close_inner(win, slot, n));
        } else if resp.clicked() {
            s.later(move |s| {
                if let Some(i) = s.work(win).and_then(|k| k.inner.get_mut(&slot)) {
                    i.active = n;
                }
                s.used(win, slot);
                s.changed();
            });
        }
        if resp.drag_started_by(PointerButton::Primary) {
            let work = w.active;
            s.later(move |s| s.carry = Some(Carry::Inner { win, work, slot, n }));
        }
        let group = g.group;
        pop::context_menu(&resp, |ui| menus::tab(s, ui, win, group, Some(slot), n));
        resp.tip(&x.title);
    }
    if ico(ui, b.plus, id(("inner plus", win, slot)), "plus", t.c.inner, false, "Another area here (right mouse button + N)").clicked() {
        s.later(move |s| s.new_inner_tab(win, slot));
    }
    zone(s, ui, t, geo, b, g.group, Some(slot));
}

// ----- panels ------------------------------------------------------------------------------------------------

/// The surfaces of the panels, their buttons and the headers of their sections.
fn sides(s: &Shell, ui: &mut Ui, t: &Theme, geo: &Geo, all: &[SideGeo], group: Id, slot: Option<Id>) {
    let win = geo.win;
    let h = hue(t, slot.is_none());
    let Some((app, area)) = s.about(geo, slot, group) else { return };
    let Some(m) = s.apps.known.get(&app).map(|k| k.manifest.clone()) else { return };
    let Some(w) = s.window(win) else { return };
    let k = w.now();
    let panels = match slot { Some(x) => &k.inner[&x].now().panels, None => &k.apps[&group].now().panels };
    for side in all {
        for d in &side.divisions {
            let model = &panels.side(side.edge).divisions[d.n];
            let key = (win, group, slot, side.edge as u8, d.n);
            let p = ui.painter().clone();
            p.rect_filled(d.rect, 0.0, if d.n % 2 == 0 { t.c.panel } else { mix(t.c.panel, t.c.raised, 0.5) });
            if d.lies {
                p.add(egui::Shadow { offset: [0, 0], blur: 10, spread: 0, color: Color32::from_black_alpha(90) }.as_shape(d.rect, 0));
                p.rect_filled(d.rect, 0.0, t.c.raised);
            }
            // The line to what is beside it.
            let line = Stroke::new(1.0, t.c.border);
            let at = side_of(d.rect, side.edge.other());
            if side.edge.upright() { p.vline(at - if side.edge == Edge::Left { 0.5 } else { -0.5 }, d.rect.y_range(), line) } else { p.hline(d.rect.x_range(), at - if side.edge == Edge::Top { 0.5 } else { -0.5 }, line) };
            let back = ui.interact(d.rect, id(("division", key)), Sense::click());
            pop::context_menu(&back, |ui| menus::division(s, ui, geo, group, slot, side.edge, d.n));
            // What is in a section has menus of its own.
            for x in d.sections.iter().filter(|x| !x.folded) {
                ui.interact(x.body.intersect(x.clip), id(("in a section", key, &x.name)), Sense::click());
            }
            if let Some(strip) = &d.strip {
                let edge = side.edge;
                let n = d.n;
                let tabs = d.shown == Shown::Tabs;
                if tabs {
                    p.rect_filled(strip.rect, 0.0, h.back);
                }
                // Its own two buttons, on a surface a little brighter than what is around them.
                let [one, two] = strip.zone;
                p.rect_filled(one.union(two), 4.0, mix(if tabs { h.back } else { t.c.panel }, t.c.text, 0.07));
                let gear = ico(ui, one, id(("gear", key)), "settings-2", h.main, false, "How this part of the panel is");
                pop::panel(&gear, |ui| menus::division(s, ui, geo, group, slot, edge, n));
                let x = ico(ui, two, id(("close", key)), "x", t.c.danger, false, "Close this part of the panel");
                pop::menu(&x, |ui| menus::close(s, ui, geo, group, slot, edge, n));
                strip_of(s, ui, t, StripOf { strip, tabs, h, model, panels, m: &m, key: (win, group, slot, edge, n), area, geo });
            }
            for x in &d.sections {
                let Some(about) = s.section_of(geo, slot, group, &x.name) else { continue };
                if let Some(r) = x.head {
                    section_head(s, ui, t, SectionOf { r, d, x, about, h, group, slot, edge: side.edge, geo });
                }
            }
        }
    }
}

struct StripOf<'a> {
    strip: &'a StripGeo,
    tabs: bool,
    h: Hue,
    model: &'a Div,
    panels: &'a Panels,
    m: &'a umodo_host::Manifest,
    key: (Win, Id, Option<Id>, Edge, usize),
    area: umodo_host::Area,
    geo: &'a Geo,
}

/// The buttons or tabs that say which sections a division has.
fn strip_of(s: &Shell, ui: &mut Ui, t: &Theme, v: StripOf) {
    let (win, group, slot, edge, n) = v.key;
    let upright = edge.upright();
    let shown: Vec<&Sec> = v.model.sections.iter().filter(|x| x.state != State::Hidden).collect();
    // Tabs are as long as their titles, one after the other behind the zone.
    let end = v.strip.zone[1];
    let mut at = if upright { pos2(v.strip.rect.min.x, end.max.y + GAP) } else { pos2(end.max.x + GAP, v.strip.rect.min.y) };
    let mut cell = |ui: &Ui, n: usize, title: &str| -> Rect {
        if !v.tabs {
            return v.strip.cells.get(n).copied().unwrap_or(Rect::NOTHING);
        }
        let long = wide(ui, t.font(), title) + 32.0;
        let r = Rect::from_min_size(at, if upright { vec2(BAR, long) } else { vec2(long, BAR) });
        if upright { at.y += long + GAP } else { at.x += long + GAP }
        r
    };
    for (i, sec) in shown.into_iter().enumerate() {
        let Some(about) = s.section_of(v.geo, slot, group, &sec.name) else { continue };
        let title = about.title_of(&sec.name);
        let on = sec.state == State::Active;
        let r = cell(ui, i, &title);
        let resp = ui.interact(r, id(("strip", win, group, slot, edge as u8, n, &sec.name)), Sense::click_and_drag());
        let p = ui.painter();
        let lit = mix(t.c.raised_2, v.h.main, if on { 0.3 } else { 0.0 });
        let ink = if on { t.c.text_strong } else if resp.hovered() { t.c.text } else { t.c.muted };
        if v.tabs {
            let fill = if on { lit } else if resp.hovered() { mix(v.h.back, v.h.main, 0.18) } else { mix(v.h.back, v.h.main, 0.06) };
            p.rect_filled(r.shrink2(if upright { vec2(GAP, 0.0) } else { vec2(0.0, GAP) }), 4.0, fill);
            if upright {
                icons::paint(p, pos2(r.center().x, r.max.y - 11.0), &about.icon, 13.0, ink);
                let long = r.height() - 32.0;
                nest::upwards(ui, pos2(r.center().x, r.max.y - 21.0 - long / 2.0), &title, t.font(), ink, long + 6.0);
            } else {
                icons::beside(p, r.left_center() + vec2(7.0, 0.0), Align2::LEFT_CENTER, &about.icon, &title, t.size.text, ink);
            }
        } else {
            p.rect(r, t.round(), if on { lit } else if resp.hovered() { t.c.hover } else { t.c.raised }, Stroke::new(1.0, if on { v.h.main.gamma_multiply(0.7) } else { t.c.border }), StrokeKind::Inside);
            icons::paint(p, r.center(), &about.icon, 14.0, ink);
        }
        let name = sec.name.clone();
        if resp.clicked() {
            let alt = ui.ctx().input(|i| i.modifiers.alt);
            let area = v.area;
            s.later(move |s| {
                if let Some(d) = s.division(win, group, slot, edge, n) {
                    match (alt, on) {
                        (true, true) => d.set(&name, State::Inactive),
                        (true, false) => d.set(&name, State::Hidden),
                        (false, false) => d.show(&name),
                        (false, true) => s.scroll_to(win, group, slot, edge, n, &name),
                    }
                }
                s.flash(win, area, &name);
                s.changed();
            });
        } else if resp.drag_started_by(PointerButton::Primary) {
            s.later(move |s| s.carry = Some(Carry::Section { win, group, slot, name }));
        }
        let says = s.lender(&sec.name).map_or(title.clone(), |a| format!("{title} ({a})"));
        resp.tip_head(&about.icon, &says, format!("{}{}Alt+click {}", about.about, if about.about.is_empty() { "" } else { "\n\n" }, if on { "puts it away" } else { "hides its button" }));
    }
    let more = if v.tabs { v.panels.hidden().next().map(|_| Rect::from_min_size(at, vec2(BAR, BAR))) } else { v.strip.plus };
    if let Some(r) = more {
        let plus = ico(ui, r, id(("more", win, group, slot, edge as u8, n)), "plus", v.h.main, false, "Sections that are hidden");
        pop::menu(&plus, |ui| menus::hidden(s, ui, v.geo, v.panels, v.m, group, slot, edge, n));
    }
}

struct SectionOf<'a> {
    r: Rect,
    d: &'a DivGeo,
    x: &'a SecGeo,
    about: &'a umodo_host::Section,
    h: Hue,
    group: Id,
    slot: Option<Id>,
    edge: Edge,
    geo: &'a Geo,
}

fn section_head(s: &Shell, ui: &mut Ui, t: &Theme, v: SectionOf) {
    let (win, group, slot, edge, n) = (v.geo.win, v.group, v.slot, v.edge, v.d.n);
    let clip = v.r.intersect(v.d.body);
    if !clip.is_positive() {
        return;
    }
    let name = &v.x.name;
    let title = v.about.title_of(name);
    let resp = ui.interact(clip, id(("section", win, group, slot, name)), Sense::click_and_drag());
    metalcore::fingers::held_first(&resp);
    let lit = s.lit(ui, win, name);
    let base = mix(t.c.raised, v.h.main, 0.1 + lit * 0.5);
    let fill = if resp.hovered() { mix(base, v.h.main, 0.12) } else { base };
    let p = ui.painter().with_clip_rect(clip);
    p.rect_filled(v.r, 0.0, fill);
    let ink = t.c.text_strong;
    if v.x.upright {
        p.vline(v.r.max.x - 0.5, v.r.y_range(), Stroke::new(1.0, t.c.border));
        p.vline(v.r.min.x + 0.5, v.r.y_range(), Stroke::new(1.0, t.c.bg));
        icons::paint(&p, pos2(v.r.center().x, v.r.max.y - 11.0), if v.x.folded { "chevron-right" } else { "chevron-down" }, 12.0, t.c.muted);
        icons::paint(&p, pos2(v.r.center().x, v.r.max.y - 27.0), &v.about.icon, 13.0, v.h.main);
        let room = (v.r.height() - 44.0).max(10.0);
        let long = wide(ui, t.strong(), &title).min(room);
        nest::upwards(ui, pos2(v.r.center().x, v.r.max.y - 38.0 - long / 2.0), &title, t.strong(), ink, room);
    } else {
        p.hline(v.r.x_range(), v.r.max.y - 0.5, Stroke::new(1.0, t.c.border));
        p.hline(v.r.x_range(), v.r.min.y + 0.5, Stroke::new(1.0, mix(fill, Color32::WHITE, 0.06)));
        let y = v.r.center().y;
        icons::paint(&p, pos2(v.r.min.x + 11.0, y), if v.x.folded { "chevron-right" } else { "chevron-down" }, 13.0, t.c.muted);
        icons::paint(&p, pos2(v.r.min.x + 28.0, y), &v.about.icon, 14.0, v.h.main);
        let g = draw::line(ui, &title, t.strong(), ink, (v.r.width() - 66.0 - v.about.head).max(10.0));
        let end = v.r.min.x + 39.0 + g.size().x;
        p.galley(pos2(v.r.min.x + 39.0, y - g.size().y / 2.0), g, ink);
        // Whose it is, if it isn't the area's own.
        if let Some(app) = s.lender(name) {
            let left = v.r.max.x - v.about.head - 26.0 - end - 8.0;
            if left > 24.0 {
                let g = draw::line(ui, app, t.small(), t.c.muted, left);
                p.galley(pos2(end + 8.0, y - g.size().y / 2.0 + 0.5), g, t.c.muted);
            }
        }
    }
    let gear = if v.x.upright { Rect::from_center_size(pos2(v.r.center().x, v.r.min.y + 12.0), vec2(18.0, 18.0)) } else { Rect::from_center_size(pos2(v.r.max.x - 12.0, v.r.center().y), vec2(18.0, 18.0)) };
    let over = ui.rect_contains_pointer(clip);
    let gid = id(("section menu", win, group, slot, name));
    let more = ui.interact(gear, gid, Sense::click());
    if over || pop::is_open(&more) {
        if more.hovered() {
            p.rect_filled(gear, 4.0, v.h.main.gamma_multiply(0.25));
        }
        icons::paint(&p, gear.center(), "settings-2", 12.0, if more.hovered() { t.c.text_strong } else { t.c.muted });
    }
    pop::menu(&more, |ui| menus::section(s, ui, v.geo, group, slot, edge, n, name));
    pop::context_menu(&resp, |ui| menus::section(s, ui, v.geo, group, slot, edge, n, name));
    let name = name.clone();
    // What the app has put into the header, such as a padlock, takes its clicks for itself.
    let apps = |p: egui::Pos2| !v.x.upright && v.about.head > 0.0 && (v.r.max.x - v.about.head - 24.0..v.r.max.x - 24.0).contains(&p.x);
    if resp.clicked() && !resp.interact_pointer_pos().is_some_and(apps) {
        let alt = ui.ctx().input(|i| i.modifiers.alt);
        s.later(move |s| {
            if let Some(d) = s.division(win, group, slot, edge, n) {
                if alt {
                    d.set(&name, State::Inactive);
                } else if let Some(x) = d.sections.iter_mut().find(|x| x.name == name) {
                    x.folded = !x.folded;
                }
            }
            s.changed();
        });
    } else if resp.drag_started_by(PointerButton::Primary) {
        s.later(move |s| s.carry = Some(Carry::Section { win, group, slot, name }));
    }
    if !v.about.about.is_empty() {
        resp.tip(&v.about.about);
    }
}

/// What was taken hold of when a line of a panel began to be dragged: how far from the line the mouse is, and what the
/// divisions measured.
#[derive(Clone, Default)]
struct Hold {
    off: f32,
    were: Vec<(usize, f32)>,
}

/// What lies over a panel: its scroll bar, the lines between its parts, and its handle. Returns where the mouse belongs to
/// these and not to the app.
fn over_panel(s: &Shell, ui: &mut Ui, t: &Theme, geo: &Geo, side: &SideGeo, group: Id, slot: Option<Id>) -> Vec<Rect> {
    let win = geo.win;
    let h = hue(t, slot.is_none());
    let mut covers = vec![];
    let tiling = s.window(win).is_some_and(|w| w.now().hand.bullets);
    let upright = side.edge.upright();
    for d in &side.divisions {
        let key = (win, group, slot, side.edge as u8, d.n);
        let (edge, n) = (side.edge, d.n);
        let room = if upright { d.body.height() } else { d.body.width() };
        if d.long > room + 1.0 {
            let track = if upright { Rect::from_min_max(pos2(d.body.max.x - 7.0, d.body.min.y), d.body.max) } else { Rect::from_min_max(pos2(d.body.min.x, d.body.max.y - 7.0), d.body.max) };
            let (size, from) = ((room * room / d.long).max(24.0), d.scroll / (d.long - room));
            let start = from * (room - size);
            let thumb = if upright { Rect::from_min_size(track.min + vec2(1.0, start), vec2(5.0, size)) } else { Rect::from_min_size(track.min + vec2(start, 1.0), vec2(size, 5.0)) };
            let resp = ui.interact(track, id(("scroll", key)), Sense::click_and_drag());
            ui.painter().rect_filled(thumb, 3.0, if resp.hovered() || resp.dragged() { t.c.scroll_thumb_hover } else { t.c.scroll_thumb });
            if resp.dragged() {
                let by = if upright { resp.drag_delta().y } else { resp.drag_delta().x } * (d.long - room) / (room - size).max(1.0);
                let most = d.long - room;
                s.later(move |s| {
                    if let Some(d) = s.division(win, group, slot, edge, n) {
                        d.scroll = (d.scroll + by).clamp(0.0, most);
                    }
                });
            }
            covers.push(track);
        }
        // The hidden lines between sections: dragging one gives the section before it another height.
        for pair in d.sections.windows(2) {
            let Some(next) = pair[1].head else { continue };
            let r = if pair[0].upright { Rect::from_min_max(pos2(next.min.x - 3.0, next.min.y), pos2(next.min.x + 2.0, next.max.y)) } else { Rect::from_min_max(pos2(next.min.x, next.min.y - 3.0), pos2(next.max.x, next.min.y + 2.0)) }.intersect(d.body);
            if !r.is_positive() || pair[0].folded {
                continue;
            }
            let name = pair[0].name.clone();
            let resp = ui.interact(r, id(("between", key, &name)), Sense::click_and_drag());
            if resp.hovered() || resp.dragged() {
                let c = r.center();
                if upright { ui.painter().hline(r.x_range(), c.y, Stroke::new(2.0, h.main)) } else { ui.painter().vline(c.x, r.y_range(), Stroke::new(2.0, h.main)) };
                ui.ctx().set_cursor_icon(if upright { CursorIcon::ResizeVertical } else { CursorIcon::ResizeHorizontal });
            }
            let was = if upright { pair[0].body.height() + 12.0 } else { pair[0].body.width() + 12.0 };
            let by = if upright { resp.drag_delta().y } else { resp.drag_delta().x };
            if resp.dragged() && by != 0.0 {
                s.later(move |s| {
                    if let Some(x) = s.division(win, group, slot, edge, n).and_then(|d| d.sections.iter_mut().find(|x| x.name == name)) {
                        x.high = Some((was + by).max(30.0));
                    }
                    s.sized();
                });
            } else if resp.double_clicked() {
                s.later(move |s| {
                    if let Some(x) = s.division(win, group, slot, edge, n).and_then(|d| d.sections.iter_mut().find(|x| x.name == name)) {
                        x.high = None;
                    }
                });
            }
            covers.push(r);
        }
    }
    let across = |r: Rect| if upright { r.width() } else { r.height() };
    let along = |p: Pos2| if upright { p.x } else { p.y };
    let inward = if side.edge.first() { 1.0 } else { -1.0 };
    let edge = side.edge;
    // A line that can be dragged lights up over its whole length.
    let shine = |ui: &Ui, r: Rect, resp: &Response| {
        if resp.hovered() || resp.dragged() {
            let (c, line) = (r.center(), Stroke::new(2.0, h.line));
            if upright { ui.painter().vline(c.x, r.y_range(), line) } else { ui.painter().hline(r.x_range(), c.y, line) };
            ui.ctx().set_cursor_icon(if upright { CursorIcon::ResizeHorizontal } else { CursorIcon::ResizeVertical });
        }
    };
    // Between two divisions: one gets what the other loses.
    for pair in side.divisions.windows(2) {
        let Some(r) = pair[0].line.filter(|_| !tiling) else { continue };
        let me = id(("size", win, group, slot, edge as u8, pair[0].n));
        let resp = ui.interact(r, me, Sense::click_and_drag());
        shine(ui, r, &resp);
        let sizes = [(pair[0].n, across(pair[0].rect)), (pair[1].n, across(pair[1].rect))];
        if resp.drag_started() {
            ui.data_mut(|d| d.insert_temp(me, sizes));
        }
        if let (true, Some([(a, x), (b, y)]), Some(by)) = (resp.dragged(), ui.data(|d| d.get_temp::<[(usize, f32); 2]>(me)), resp.total_drag_delta()) {
            let x2 = (x + along(by.to_pos2()) * inward).clamp(least(edge), (x + y - least(edge)).max(least(edge)));
            if (x2 - sizes[0].1).abs() > 0.5 {
                s.later(move |s| s.share(win, group, slot, edge, [(a, x2), (b, x + y - x2)]));
            }
        }
        covers.push(r);
    }
    // The handle, and the inner edge that it is on, scale all of them that aren't fixed.
    let k = s.window(win).map(|w| w.now());
    let model = k.map(|k| match slot { Some(x) => k.inner[&x].now().panels.side(edge), None => k.apps[&group].now().panels.side(edge) });
    let (open, loose) = (side.open, model.map_or(0, |m| m.loose()));
    let pulled = |ui: &Ui, me: Eid, resp: &Response| {
        let Some(at) = ui.ctx().input(|i| i.pointer.latest_pos()) else { return };
        if resp.drag_started() {
            let end = side.divisions.last().map_or(side.from, |d| side_of(d.rect, edge.other()));
            let at = ui.ctx().input(|i| i.pointer.press_origin()).unwrap_or(at);
            let mut were: Vec<(usize, f32)> = side.divisions.iter().filter(|d| d.n >= loose).map(|d| (d.n, across(d.rect))).collect();
            if !open {
                // As it was when it was closed.
                let all = model.into_iter().flat_map(|m| m.divisions.iter().enumerate().skip(loose));
                were = all.filter(|(_, d)| !d.stays && !d.is_gone()).map(|(n, d)| (n, if d.size > 0.0 { d.size } else { least(edge).max(if upright { 240.0 } else { 0.0 }) })).collect();
            }
            ui.data_mut(|d| d.insert_temp(me, Hold { off: (end - along(at)) * inward, were }));
        }
        if resp.dragged() {
            let hold = ui.data(|d| d.get_temp::<Hold>(me)).unwrap_or_default();
            let to = (along(at) - side.from) * inward + hold.off;
            s.later(move |s| s.pull(win, group, slot, edge, &hold.were, to));
        }
    };
    if let Some(r) = side.line.filter(|_| open && !tiling) {
        let me = id(("edge", win, group, slot, edge as u8));
        let resp = ui.interact(r, me, Sense::drag());
        shine(ui, r, &resp);
        pulled(ui, me, &resp);
        covers.push(r);
    }
    // Over the screen, the handle of a closed panel is only there while the mouse is near that edge, and reaches to the edge itself.
    let bare = s.over.contains_key(&win) && !open;
    let near = |r: Rect| s.live.get(&win).and_then(|l| l.at).is_some_and(|p| (along(p) - along(r.center())).abs() < NEAR);
    let me = id(("handle", win, group, slot, edge as u8));
    if let Some(r) = side.handle.filter(|r| !bare || near(*r) || ui.ctx().is_being_dragged(me)) {
        let hit = match edge {
            _ if !bare => r,
            Edge::Left => r.with_min_x(side.from),
            Edge::Right => r.with_max_x(side.from),
            Edge::Top => r.with_min_y(side.from),
            Edge::Bottom => r.with_max_y(side.from),
        };
        let resp = ui.interact(hit, me, Sense::click_and_drag());
        let on = (resp.hovered() || resp.dragged()) && !tiling;
        if bare {
            // It is seen on whatever is behind it.
            ui.painter().rect_filled(r.expand(2.0), 4.0, Color32::from_black_alpha(140));
        }
        ui.painter().rect_filled(if on { r.expand(1.0) } else { r }, 3.0, h.main.gamma_multiply(if tiling { 0.12 } else if on { 0.95 } else if bare { 0.7 } else { 0.38 }));
        if !tiling {
            covers.push(hit);
            if on {
                ui.ctx().set_cursor_icon(if resp.dragged() { if upright { CursorIcon::ResizeHorizontal } else { CursorIcon::ResizeVertical } } else { CursorIcon::PointingHand });
            }
            if resp.clicked() {
                s.later(move |s| {
                    let touch = s.touch;
                    if let Some(p) = s.panels(win, group, slot) {
                        p.side_mut(edge).turn(!open);
                        if touch && upright && !open {
                            p.side_mut(edge.other()).turn(false);
                        }
                    }
                    s.changed();
                });
            }
            pulled(ui, me, &resp);
            resp.tip(if open { "Click: closes the panel. Drag: its size" } else { "Click: opens the panel" });
        }
    }
    covers
}

/// How near to an edge of the screen the mouse brings up the handle of its panel.
const NEAR: f32 = 28.0;

// ----- the icons in the corners ------------------------------------------------------------------------------

/// Draws the icons in the corners of all areas, and says where they are.
fn corners(s: &Shell, ui: &mut Ui, t: &Theme, geo: &Geo) -> Vec<Rect> {
    let win = geo.win;
    let mut covers = vec![];
    let Some(w) = s.window(win).filter(|w| !w.popup) else { return covers };
    let k = w.now();
    if matches!(k.full, Some(Full::Division { .. })) {
        // Only the way back.
        let r = Rect::from_min_size(pos2(geo.work.max.x - CELL.x - 2.0 * GAP, geo.work.min.y + GAP), CELL);
        plate(ui, t, r.expand(1.0), t.c.inner);
        if ico(ui, r, id(("back", win)), "minimize-2", t.c.inner, true, "Back to the window (F11)").clicked() {
            s.later(move |s| {
                if let Some(k) = s.work(win) {
                    k.full = None;
                }
            });
        }
        return vec![r.expand(1.0)];
    }
    for g in &geo.groups {
        let Some(a) = k.apps.get(&g.id) else { continue };
        let group = g.id;
        let m = s.apps.known.get(&a.now().app).map(|k| &k.manifest);
        let y = g.rect.min.y + GAP;
        let c = t.c.app;
        let n = g.icons();
        let left = Rect::from_min_size(pos2(g.rect.min.x + GAP, y), vec2(n[0] as f32 * CELL.x, CELL.y));
        plate(ui, t, left, c);
        let cell = |r: Rect, n: usize| Rect::from_min_size(r.min + vec2(n as f32 * CELL.x, 0.0), CELL);
        let swi = ico(ui, cell(left, 0), id(("aswi", win, group)), m.map_or("circle-help", |m| &m.icon), c, false, &format!("**{}**. Another app in its place", m.map_or("App", |m| &m.title)));
        pop::menu(&swi, |ui| menus::apps(s, ui, win, group));
        if n[0] > 1 {
            let r = ico(ui, cell(left, 1), id(("asvw", win, group)), "bookmark", c, false, "Saved workspaces of this app");
            pop::panel(&r, |ui| menus::saved(s, ui, win, Level::App(group)));
        }
        if n[0] > 2 {
            version(s, ui, cell(left, 2), ("aver", win, group), c, &a.now().app, m.map_or("The app", |m| &m.title));
        }
        let right = Rect::from_min_size(pos2(g.rect.max.x - GAP - n[1] as f32 * CELL.x, y), vec2(n[1] as f32 * CELL.x, CELL.y));
        plate(ui, t, right, c);
        if n[1] > 1 {
            let jump = ico(ui, cell(right, 0), id(("ajp", win, group)), "waypoints", c, false, "Jump with this app to a page or a canvas");
            pop::menu(&jump, |ui| menus::jump(s, ui, geo, group, None));
            let full = k.full == Some(Full::App(group));
            if ico(ui, cell(right, 1), id(("afull", win, group)), if full { "minimize-2" } else { "maximize-2" }, c, full, "This app takes the whole window").clicked() {
                s.later(move |s| {
                    if let Some(k) = s.work(win) {
                        k.full = (k.full != Some(Full::App(group))).then_some(Full::App(group));
                    }
                });
            }
        }
        let on = a.bar.shows(a.tabs.len());
        if ico(ui, cell(right, n[1] - 1), id(("aeye", win, group)), if on { "eye" } else { "eye-closed" }, c, on, if on { "Hide the app tabs" } else { "Show the app tabs" }).clicked() {
            s.later(move |s| {
                if let Some(a) = s.work(win).and_then(|k| k.apps.get_mut(&group)) {
                    a.bar.shown = Some(!on);
                }
                s.changed();
            });
        }
        covers.extend([left, right]);
    }
    let net = s.net(geo);
    for g in &geo.inner {
        let Some(i) = k.inner.get(&g.slot) else { continue };
        let (slot, group) = (g.slot, g.group);
        let now = i.now();
        let y = g.rect.min.y + GAP;
        let c = t.c.inner;
        let n = g.icons();
        let outer = g.outer;
        // Nearer to the middle than those of the app, if they share a corner.
        let shift = |at: usize| if g.corner[at] { outer[at] as f32 * CELL.x + 2.0 * GAP } else { 0.0 };
        let left = Rect::from_min_size(pos2(g.rect.min.x + GAP + shift(0), y), vec2(n[0] as f32 * CELL.x, CELL.y));
        let right = Rect::from_min_size(pos2(g.rect.max.x - GAP - shift(1) - n[1] as f32 * CELL.x, y), vec2(n[1] as f32 * CELL.x, CELL.y));
        plate(ui, t, left, c);
        plate(ui, t, right, c);
        let cell = |r: Rect, n: usize| Rect::from_min_size(r.min + vec2(n as f32 * CELL.x, 0.0), CELL);
        let swi = ico(ui, cell(left, 0), id(("iswi", win, slot)), if now.icon.is_empty() { "layout-grid" } else { &now.icon }, c, false, &format!("**{}**. Another area in its place", now.title));
        pop::menu(&swi, |ui| menus::areas(s, ui, win, slot));
        if n[0] > 1 {
            let r = ico(ui, cell(left, 1), id(("isvw", win, slot)), "bookmark", c, false, "Saved workspaces of this area");
            pop::panel(&r, |ui| menus::saved(s, ui, win, Level::Inner(slot)));
            if ico(ui, cell(left, 2), id(("ifly", win, slot)), "external-link", c, false, "Send flying: the area gets a window of its own").clicked() {
                s.later(move |s| s.fly(win, slot));
            }
        }
        if g.spiral {
            crate::links::spiral(s, ui, t, geo, g, cell(right, 0), &net);
        }
        if !g.few {
            let first = usize::from(g.spiral);
            let jump = ico(ui, cell(right, first), id(("ijp", win, slot)), "waypoints", c, false, "Jump with this area to a page or a canvas");
            pop::menu(&jump, |ui| menus::jump(s, ui, geo, group, Some(slot)));
            let full = k.full == Some(Full::Inner(slot));
            if ico(ui, cell(right, first + 1), id(("ifull", win, slot)), if full { "minimize-2" } else { "maximize-2" }, c, full, "This area takes the whole window").clicked() {
                s.later(move |s| {
                    if let Some(k) = s.work(win) {
                        k.full = (k.full != Some(Full::Inner(slot))).then_some(Full::Inner(slot));
                    }
                });
            }
        }
        let on = i.bar.shows(i.tabs.len());
        if ico(ui, cell(right, n[1] - 1), id(("ieye", win, slot)), if on { "eye" } else { "eye-closed" }, c, on, if on { "Hide the inner tabs" } else { "Show the inner tabs" }).clicked() {
            s.later(move |s| {
                if let Some(i) = s.work(win).and_then(|k| k.inner.get_mut(&slot)) {
                    i.bar.shown = Some(!on);
                }
                s.changed();
            });
        }
        covers.extend([left, right]);
    }
    covers
}

/// The surface behind the icons of a corner.
fn plate(ui: &Ui, t: &Theme, r: Rect, c: Color32) {
    ui.painter().rect_filled(r, 5.0, mix(t.c.panel, c, 0.12).gamma_multiply(0.8));
}

// ----- areas without an app ----------------------------------------------------------------------------------

/// The list of the areas that an app has.
fn areas(s: &Shell, ui: &mut Ui, t: &Theme, geo: &Geo, g: &InnerGeo) {
    let (win, slot) = (geo.win, g.slot);
    let Some(m) = s.apps.known.get(&g.app).map(|k| k.manifest.clone()) else { return };
    let group = s.window(win).and_then(|w| w.now().apps.get(&g.group)).map(|a| a.now().app.clone()).unwrap_or(g.app.clone());
    let mut all: Vec<(String, umodo_host::AreaKind)> = m.areas.iter().filter(|a| !a.hidden).map(|a| (g.app.clone(), a.clone())).collect();
    // Pages and canvases are at home everywhere.
    if group != "idex" && s.accepts(&group, "idex") {
        if let Some(k) = s.apps.known.get("idex") {
            all.extend(k.manifest.areas.iter().filter(|a| !a.hidden).map(|a| ("idex".to_string(), a.clone())));
        }
    }
    let r = g.main.shrink(14.0);
    let (w, h) = (118.0f32.min(r.width()), 76.0);
    let across = ((r.width() + 10.0) / (w + 10.0)).floor().max(1.0).min(all.len().max(1) as f32) as usize;
    let rows = all.len().div_ceil(across);
    let size = vec2(across as f32 * (w + 10.0) - 10.0, rows as f32 * (h + 10.0) - 10.0);
    let from = pos2(r.center().x - size.x / 2.0, (r.center().y - size.y / 2.0).max(r.min.y + 26.0));
    let p = ui.painter().with_clip_rect(g.main);
    p.text(pos2(r.center().x, from.y - 18.0), Align2::CENTER_CENTER, format!("Areas of {}", m.title), t.strong(), t.c.muted);
    for (n, (app, a)) in all.iter().enumerate() {
        let c = Rect::from_min_size(from + vec2((n % across) as f32 * (w + 10.0), (n / across) as f32 * (h + 10.0)), vec2(w, h));
        let resp = ui.interact(c.intersect(g.main), id(("pick", win, slot, n)), Sense::click());
        let l = draw::look(t, "card", &resp, false);
        draw::encase(&p, t, c, t.round(), &l);
        let hue = a.hue.unwrap_or_else(|| s.apps.known.get(app).map_or(0.0, |k| k.manifest.hue));
        icons::paint(&p, pos2(c.center().x, c.min.y + 28.0), &a.icon, 24.0, t.hue(hue));
        let text = draw::line(ui, &a.title, t.font(), l.text, w - 12.0);
        p.galley(pos2(c.center().x - text.size().x / 2.0, c.max.y - 25.0), text, l.text);
        if resp.clicked() {
            let (app, kind) = (app.clone(), a.name.clone());
            s.later(move |s| s.switch_inner(win, slot, &app, &kind));
        }
        resp.tip_head(&a.icon, &a.title, &a.about);
    }
}

/// An app that stopped, or that isn't here.
fn stopped(s: &Shell, ui: &mut Ui, t: &Theme, g: &InnerGeo) {
    let known = s.apps.known.get(&g.app).map(|k| k.manifest.title.clone());
    let why = s.apps.gone.get(&g.app).cloned().unwrap_or_default();
    let mut one = ui.new_child(egui::UiBuilder::new().max_rect(g.main.shrink(20.0)).layout(egui::Layout::top_down(egui::Align::Center)));
    one.set_clip_rect(g.main);
    one.add_space((g.main.height() / 2.0 - 90.0).max(8.0));
    match known {
        Some(title) => {
            metalcore::show::nothing(&mut one, "bug", &format!("{title} stopped"), if why.is_empty() { "It ended by itself. What you had open is still here." } else { &why });
            one.add_space(8.0);
            if one.add(Btn::new("Start it again").icon("rotate-cw").main()).clicked() {
                let app = g.app.clone();
                s.later(move |s| s.apps.again(&app));
            }
        }
        None => metalcore::show::nothing(&mut one, "package-open", &format!("\"{}\" isn't installed", g.app), "Moapps can get it. What was open in it stays here until then."),
    }
    let _ = t;
}

// ----- tips, toasts ------------------------------------------------------------------------------------------

fn tips(s: &Shell, ui: &mut Ui, t: &Theme, geo: &Geo, g: &GroupGeo, r: Rect) {
    let win = geo.win;
    let Some(w) = s.window(win) else { return };
    let k = w.now();
    // Whoever works in a part of another app has the keys of that one.
    let who = k.focus.filter(|f| k.group_of(*f) == Some(g.id)).and_then(|_| s.keeps(win, s.live.get(&win).and_then(|l| l.guest.as_ref())));
    let app = who.as_ref().map_or_else(|| k.apps[&g.id].now().app.clone(), |w| w.app.clone());
    let Some(m) = s.apps.known.get(&app).map(|k| &k.manifest) else { return };
    let p = ui.painter().clone();
    p.rect_filled(r, 0.0, mix(t.c.panel, t.c.app_bar, 0.45));
    p.hline(r.x_range(), r.min.y + 0.5, Stroke::new(1.0, t.c.border));
    let mut right = r.max.x - 4.0;
    let over = s.over.contains_key(&win);
    for (icon, tip) in [("x", if over { "Hide this bar" } else { "Hide this bar in all apps" }), ("heart", "Support the creator of this app"), ("bug", "Report a bug")] {
        let b = Rect::from_min_size(pos2(right - 20.0, r.min.y + 1.0), vec2(20.0, r.height() - 2.0));
        if ico(ui, b, id(("tips", win, g.id, icon)), icon, if icon == "heart" { t.c.support } else { t.c.text_2 }, false, tip).clicked() {
            let app = app.clone();
            s.later(move |s| match icon {
                "x" if over => s.apps.say(&app, umodo_host::ToApp::Event { name: "over-tips".into(), with: false.into() }),
                "x" => {
                    let set = |v: serde_json::Value| Args(serde_json::json!({ "app": "umodo", "name": "tips-bar", "value": v }));
                    s.run("umodo", "setting", set(false.into()), None);
                    s.toast("eye-off", "The bar with the hotkeys is hidden in all apps. A setting brings it back: \"Tips bar\".", Some(("umodo".into(), "setting".into(), set(serde_json::Value::Null))));
                }
                "bug" => s.run("", "report-bug", Args(serde_json::json!({ "app": app })), None),
                _ => s.run("", "support", Args(serde_json::json!({ "app": app })), None),
            });
        }
        right -= 21.0;
    }
    // What the app measures has its place at the right, whatever else there is.
    let told = if over { s.over[&win].tips.as_ref().filter(|t| **t != Default::default()) } else { s.tips.get(&app) };
    for x in told.iter().flat_map(|t| t.read.iter().rev()) {
        let (name, value) = (wide(ui, t.small(), &x.name), wide(ui, t.small(), &x.room).max(wide(ui, t.small(), &x.value)));
        let b = Rect::from_min_max(pos2(right - value - name - if x.color.is_some() { 31.0 } else { 15.0 }, r.min.y), pos2(right, r.max.y));
        p.vline(b.min.x, r.shrink(4.0).y_range(), Stroke::new(1.0, t.c.border));
        let mut from = b.min.x + 7.0;
        if let Some([r, g, bl]) = x.color {
            let field = Rect::from_center_size(pos2(from + 6.0, b.center().y), vec2(12.0, 12.0));
            p.rect(field, 2.0, Color32::from_rgb(r, g, bl), Stroke::new(1.0, t.c.border_strong), StrokeKind::Outside);
            from += 18.0;
        }
        p.text(pos2(from, b.center().y), Align2::LEFT_CENTER, &x.name, t.small(), t.c.muted);
        p.text(pos2(from + name + 5.0, b.center().y), Align2::LEFT_CENTER, &x.value, t.small(), t.c.text);
        if !x.about.is_empty() {
            ui.interact(b, id(("reading", win, g.id, &x.name)), Sense::hover()).tip(&x.about);
        }
        right = b.min.x;
    }
    let room = Rect::from_min_max(r.min, pos2(right - 6.0, r.max.y));
    let b = Rect::from_min_size(r.min + vec2(5.0, 3.0), vec2(wide(ui, t.small(), "HOTKEYS  Esc+Alt") + 12.0, r.height() - 6.0));
    let resp = ui.interact(b, id(("hotkeys", win, g.id)), Sense::click());
    p.rect_filled(b, 3.0, if resp.hovered() { t.c.hover } else { t.c.raised_2 });
    p.text(b.center(), Align2::CENTER_CENTER, "HOTKEYS  Esc+Alt", t.small(), t.c.text);
    if resp.clicked() {
        s.later(move |s| s.run("", "cheat-sheet", Args::default(), None));
    }
    resp.tip("All that the keys do here");
    // The hotkeys that hold where the mouse is, as many as fit, and then what the app says.
    let held = s.contexts(win);
    let kind = who.map(|w| w.kind).unwrap_or_default();
    let tip = if s.tip.is_empty() { m.tips.first().cloned().unwrap_or_default() } else { s.tip.clone() };
    let mut hots: Vec<(&keys::Hot, &umodo_host::Command)> = s.hot.iter().filter(|h| h.app == app).filter_map(|h| m.commands.iter().find(|c| c.name == h.command).map(|c| (h, c))).filter(|(h, c)| !c.quiet && (h.area.is_empty() || h.area == kind) && h.when.iter().all(|w| keys::is_so(w, &app, &held))).collect();
    // The most specific ones are the ones worth telling: those of this place, and of what is under the mouse.
    hots.sort_by_key(|(h, _)| std::cmp::Reverse((!h.anywhere, !h.area.is_empty(), h.when.len())));
    let mut had: Vec<&str> = vec![];
    // A key does one thing: the most specific of those that hold.
    let mut taken: Vec<&umodo_formats::keys::Keys> = vec![];
    hots.retain(|(h, c)| {
        let new = !had.contains(&c.name.as_str()) && !taken.contains(&&h.keys);
        had.push(&c.name);
        taken.push(&h.keys);
        new
    });
    let all: Vec<(String, &str)> = match told.filter(|t| !t.does.is_empty()) {
        Some(t) => t.does.iter().map(|(k, d)| (k.clone(), d.as_str())).collect(),
        None => hots.iter().map(|(h, c)| (keys::shown(&h.keys), c.title.as_str())).collect(),
    };
    // Where there is little room, the hotkeys go first. An app that says what can be done now has nothing else to tell.
    let tip = if told.is_some() || room.width() < 640.0 && !all.is_empty() { String::new() } else { tip };
    let tip_wide = wide(ui, t.small(), &tip).min(room.width() * 0.45);
    let end = room.max.x - tip_wide - 14.0;
    let mut x = b.max.x + 9.0;
    let p = p.with_clip_rect(room);
    for (a, b) in &all {
        let w = wide(ui, t.small(), a) + wide(ui, t.small(), b) + 24.0;
        if x + w > end - 16.0 {
            p.text(pos2(x, room.center().y), Align2::LEFT_CENTER, "…", t.small(), t.c.muted);
            break;
        }
        let q = p.text(pos2(x, room.center().y), Align2::LEFT_CENTER, a, t.small(), t.c.accent_light);
        p.text(pos2(q.max.x + 5.0, room.center().y), Align2::LEFT_CENTER, b, t.small(), t.c.text_2);
        x += w;
    }
    let g = draw::line(ui, &metalcore::widgets::md::plain(&tip), t.small(), t.c.muted, tip_wide + 2.0);
    p.galley(pos2(room.max.x - g.size().x - 4.0, room.center().y - g.size().y / 2.0), g, t.c.muted);
}

/// A line over the windows of all programs, as it looks, and the room that it takes.
pub fn note(ui: &mut Ui, icon: &str, text: &str) -> egui::Vec2 {
    let t = Theme::of(ui.ctx());
    // Around it, its shadow.
    const SHADE: egui::Vec2 = vec2(16.0, 18.0);
    let room = Rect::from_min_size(ui.max_rect().min + SHADE, vec2(440.0, 2000.0));
    let r = ui.scope_builder(egui::UiBuilder::new().max_rect(room), |ui| {
        pop::frame(&t).show(ui, |ui| {
            ui.horizontal_top(|ui| {
                if !icon.is_empty() {
                    let (r, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                    icons::paint(ui.painter(), r.center(), icon, 16.0, t.c.accent_light);
                }
                ui.add(egui::Label::new(egui::RichText::new(text).font(t.font()).color(t.c.text)).selectable(false).wrap());
            });
        })
    });
    r.inner.response.rect.size() + SHADE * 2.0
}

fn toasts(s: &Shell, ui: &mut Ui, t: &Theme, geo: &Geo) {
    let win = geo.win;
    // Over the screen only those that don't ask anything: the others wait.
    let drawing = s.over.contains_key(&win);
    let all: Vec<&Toast> = s.toasts.iter().filter(|x| !drawing || x.buttons.is_empty()).collect();
    if all.is_empty() || s.front != win {
        return;
    }
    let ctx = ui.ctx().clone();
    let from = geo.all.max - vec2(14.0, 34.0);
    Layer::new(id(("toasts", win))).order(Order::Foreground).pivot(Align2::RIGHT_BOTTOM).fixed_pos(from).show(&ctx, |ui| {
        for x in &all {
            let n = x.n;
            let r = pop::frame(t).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                    icons::paint(ui.painter(), r.center(), &x.icon, 16.0, t.c.accent_light);
                    ui.add(egui::Label::new(egui::RichText::new(&x.text).font(t.font()).color(t.c.text)).selectable(false).wrap_mode(egui::TextWrapMode::Extend));
                    if let Some((app, command, args)) = x.undo.clone() {
                        if ui.add(Btn::new("Undo").icon("undo-2").small()).clicked() {
                            s.later(move |s| {
                                s.toasts.retain(|t| t.n != n);
                                s.run(&app, &command, args, None);
                            });
                        }
                    }
                    for (i, (label, app, command, args)) in x.buttons.iter().cloned().enumerate() {
                        let b = Btn::new(label).small();
                        if ui.add(if i == 0 { b.main() } else { b }).clicked() {
                            s.later(move |s| {
                                s.toasts.retain(|t| t.n != n);
                                // One without a command only lets it go.
                                if !command.is_empty() {
                                    s.run(&app, &command, args, None);
                                }
                            });
                        }
                    }
                    if ui.add(Btn::new("").icon("x").flat().small()).clicked() {
                        s.later(move |s| s.toasts.retain(|t| t.n != n));
                    }
                });
            });
            // It waits as long as the mouse is on it.
            if r.response.contains_pointer() {
                let time = ctx.input(|i| i.time);
                s.later(move |s| s.toasts.iter_mut().filter(|t| t.n == n).for_each(|t| t.until = t.until.max(time + 2.0)));
            }
        }
    });
    let next = all.iter().map(|t| t.until).fold(f64::MAX, f64::min) - ctx.input(|i| i.time);
    ctx.request_repaint_after(std::time::Duration::from_secs_f64(next.clamp(0.05, 60.0)));
}

// ----- tiling ------------------------------------------------------------------------------------------------

/// The edges between areas, the bullets of tiling mode, and the menu of an edge.
fn tiling(s: &mut Shell, ui: &mut Ui, t: &Theme, geo: &Geo) {
    let win = geo.win;
    let ctx = ui.ctx().clone();
    if geo.groups.is_empty() || s.window(win).is_none_or(|w| w.popup) {
        return;
    }
    let held = s.live[&win].held;
    let busy = s.mouse_is_elsewhere(&ctx, geo);
    let (at, left, right, ctrl, time) = ctx.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down(), i.pointer.secondary_down(), i.modifiers.ctrl, i.time));
    let v = tiles::View { at: geo.work.min, k: 1.0 };
    let away = (-9999.0, -9999.0);
    let (x, y) = at.filter(|_| !busy).map_or(away, |p| v.back(p));
    let k = s.work(win).unwrap();
    // An area that something is in needs no buttons at its middle.
    k.surface.slot.values_mut().filter(|x| x.holds == tmec::Holds::Nothing).for_each(|x| x.holds = tmec::Holds::Content("area".into()));
    k.hand.room = Some(tmec::Rect::new(0.0, 0.0, geo.work.width(), geo.work.height()));
    let m = tmec::Mouse { x, y, left: left && !busy, right: right && !busy, ctrl, vkc0: held.vkc0, k: 1.0, time };
    let was = k.hand.before_drag().cloned();
    let first = k.hand.held.is_none();
    let op = k.hand.step(&k.surface, m);
    match op {
        Some(op @ (tmec::Op::Move { .. } | tmec::Op::Resize { .. })) => {
            if let Some(mut from) = was {
                // A drag always starts from how it was, so that going back gives back.
                if from.apply(&op).is_ok() && from != k.surface {
                    if first {
                        k.note();
                    }
                    k.surface = from;
                    s.sized();
                }
            }
        }
        Some(op) => {
            s.tile(win, &op);
            ctx.request_repaint();
        }
        None => (),
    }
    let k = s.work(win).unwrap();
    // What is active follows the mouse, also while nothing is pressed.
    let over = if busy && k.hand.held.is_none() { None } else { k.hand.over(&k.surface, &geo.placed, &m) };
    // Which area is used now, by a border that is a little lighter, and no more than that.
    let p = ui.painter().with_clip_rect(*geo.work);
    let placed = &geo.placed;
    let on = k.focus.and_then(|f| k.surface.group_of(f));
    for g in &geo.groups {
        p.rect_stroke(g.rect, 0.0, Stroke::new(1.0, tiles::neutral(t, 0.18 + if on == Some(g.id) { tiles::ACTIVE } else { 0.0 })), StrokeKind::Inside);
    }
    tiles::doing(&p, t, v, &k.surface, placed, &k.hand, (x, y), ctrl);
    let sizes = |a: tmec::Axis| if a == tmec::Axis::Vertical { CursorIcon::ResizeHorizontal } else { CursorIcon::ResizeVertical };
    match (&k.hand.held, over.map(|h| h.grip)) {
        (Some(tmec::Held::Line { line, .. }), _) => ctx.set_cursor_icon(sizes(line.axis)),
        (Some(tmec::Held::Bullet { .. }), _) | (None, Some(tmec::Grip::Bullet { .. })) => ctx.set_cursor_icon(CursorIcon::PointingHand),
        (Some(tmec::Held::Cut { axis, .. }), _) => ctx.set_cursor_icon(sizes(*axis)),
        (None, Some(tmec::Grip::Line(l))) if k.hand.menu.is_none() => ctx.set_cursor_icon(sizes(l.axis)),
        _ => (),
    }
}

// ----- what is carried ---------------------------------------------------------------------------------------

/// Where something that is carried would go.
#[derive(Clone, Debug, PartialEq)]
pub enum Drop {
    AppBar { group: Id, at: usize },
    InnerBar { slot: Id, at: usize },
    Group { group: Id, side: Edge },
    Slot { slot: Id, side: Edge },
    /// Into an area that nothing is in yet.
    Into(Id),
    Section { group: Id, slot: Option<Id>, edge: Edge, n: usize, at: usize },
    Out,
    /// It is linked with this area.
    Link(umodo_host::Area),
    /// It can't go here, and why.
    No(&'static str),
}

/// Which tab of a bar comes after a place.
fn into_bar(b: &Bar_, at: Pos2) -> usize {
    b.tabs.iter().filter(|(_, r)| if b.edge.upright() { r.center().y < at.y } else { r.max.y < at.y || (r.min.y <= at.y && r.center().x < at.x) }).map(|(n, _)| n + 1).max().unwrap_or(b.tabs.first().map_or(0, |t| t.0))
}

fn target(s: &Shell, geo: &Geo, c: &Carry, at: Pos2) -> Option<Drop> {
    if !geo.all.contains(at) {
        return matches!(c, Carry::App { .. } | Carry::Inner { .. }).then_some(Drop::Out);
    }
    let k = s.window(geo.win)?.now();
    match c {
        // Over the Launcher that it is from, it gets another place there.
        Carry::Load(l) if l.with["launcher"].as_u64().is_some_and(|a| geo.inner.iter().any(|i| i.area == a && i.rect.contains(at))) => None,
        // An area of an app, or an app, from a list of them.
        Carry::Load(l) if l.kind == "area" => {
            let app = l.items.first()?.split(':').next()?;
            let i = geo.inner.iter().find(|i| i.rect.contains(at))?;
            if !s.accepts(&k.apps[&i.group].now().app, app) {
                return Some(Drop::No("This app doesn't take areas of the other one"));
            }
            if let Some(b) = i.bar.as_ref().filter(|b| b.rect.contains(at)) {
                return Some(Drop::InnerBar { slot: i.slot, at: into_bar(b, at) });
            }
            if s.is_empty(k.inner[&i.slot].now()) && i.rect.shrink2(i.rect.size() * 0.22).contains(at) {
                return Some(Drop::Into(i.slot));
            }
            Some(Drop::Slot { slot: i.slot, side: nearest(i.rect, at) })
        }
        Carry::Load(l) if l.kind == "app" => {
            let g = geo.groups.iter().find(|g| g.rect.contains(at))?;
            // There, they are put in another order.
            if k.apps[&g.id].now().app == LAUNCHER {
                return None;
            }
            if let Some(b) = g.bar.as_ref().filter(|b| b.rect.contains(at)) {
                return Some(Drop::AppBar { group: g.id, at: into_bar(b, at) });
            }
            Some(Drop::Group { group: g.id, side: nearest(g.rect, at) })
        }
        Carry::Load(_) => None,
        Carry::App { group: from, .. } => {
            let g = geo.groups.iter().find(|g| g.rect.contains(at))?;
            if let Some(b) = g.bar.as_ref().filter(|b| b.rect.contains(at)) {
                return Some(Drop::AppBar { group: g.id, at: into_bar(b, at) });
            }
            if g.id == *from && k.apps[from].tabs.len() == 1 {
                return None;
            }
            Some(Drop::Group { group: g.id, side: nearest(g.rect, at) })
        }
        Carry::Inner { slot: from, n, .. } => {
            let app = k.inner.get(from)?.tabs.get(*n)?.of().to_string();
            let i = geo.inner.iter().find(|i| i.rect.contains(at))?;
            let host = &k.apps[&i.group].now().app;
            if !s.accepts(host, &app) {
                return Some(Drop::No("This app doesn't take areas of the other one"));
            }
            if let Some(b) = i.bar.as_ref().filter(|b| b.rect.contains(at)) {
                return Some(Drop::InnerBar { slot: i.slot, at: into_bar(b, at) });
            }
            if i.slot == *from && k.inner[from].tabs.len() == 1 {
                return None;
            }
            Some(Drop::Slot { slot: i.slot, side: nearest(i.rect, at) })
        }
        Carry::Link { area, .. } => {
            let i = geo.inner.iter().find(|i| i.rect.contains(at)).filter(|i| i.area != *area)?;
            Some(if s.fit(*area, i.area) { Drop::Link(i.area) } else { Drop::No("These two can't be linked") })
        }
        Carry::Section { group, slot, .. } => {
            // Only within the panels that it is from.
            let sides: &[SideGeo] = match slot { Some(x) => &geo.slot(*x)?.sides, None => &geo.group(*group)?.sides };
            let d = sides.iter().flat_map(|s| &s.divisions).find(|d| d.rect.contains(at))?;
            if k_stays(k, *group, *slot, d) {
                return Some(Drop::No("This bar keeps what it has"));
            }
            let n = d.sections.iter().filter(|x| { let r = x.head.unwrap_or(x.clip).union(x.clip); if x.upright { r.center().x < at.x } else { r.center().y < at.y } }).count();
            Some(Drop::Section { group: *group, slot: *slot, edge: d.edge, n: d.n, at: n })
        }
    }
}

fn k_stays(k: &Work, group: Id, slot: Option<Id>, d: &DivGeo) -> bool {
    let p = match slot { Some(x) => &k.inner[&x].now().panels, None => &k.apps[&group].now().panels };
    p.side(d.edge).divisions.get(d.n).is_some_and(|d| d.stays)
}

fn half(r: Rect, side: Edge) -> Rect {
    match side {
        Edge::Left => r.split_left_right_at_fraction(0.5).0,
        Edge::Right => r.split_left_right_at_fraction(0.5).1,
        Edge::Top => r.split_top_bottom_at_fraction(0.5).0,
        Edge::Bottom => r.split_top_bottom_at_fraction(0.5).1,
    }
}

fn bar_mark(p: &Painter, b: &Bar_, at: usize, c: Color32) {
    let line = |a: Pos2, z: Pos2| p.line_segment([a, z], Stroke::new(3.0, c));
    let r = b.tabs.iter().find(|x| x.0 == at).map(|x| (x.1, true)).or(b.tabs.last().map(|x| (x.1, false)));
    if let Some((r, before)) = r {
        if b.edge.upright() {
            let y = if before { r.min.y } else { r.max.y };
            line(pos2(r.min.x, y), pos2(r.max.x, y));
        } else {
            let x = if before { r.min.x - 1.0 } else { r.max.x + 1.0 };
            line(pos2(x, r.min.y), pos2(x, r.max.y));
        }
    }
}

/// What the mouse carries, beside it, and where it would go.
fn carried(s: &Shell, ui: &mut Ui, t: &Theme, geo: &Geo) {
    let ctx = ui.ctx().clone();
    let Some(c) = s.carry.as_ref().filter(|_| !s.from_outside()) else { return };
    let Some(at) = ctx.input(|i| i.pointer.latest_pos()) else { return };
    let p = ctx.layer_painter(LayerId::new(Order::Tooltip, id("what is carried")));
    let Some(w) = s.window(geo.win) else { return };
    let k = w.now();
    let known = |a: &str| s.apps.known.get(a).map(|k| (k.manifest.icon.clone(), k.manifest.title.clone())).unwrap_or(("app-window".into(), a.into()));
    let (icon, text) = match c {
        Carry::Load(l) => (l.icon.clone(), l.text.clone()),
        Carry::App { group, n, .. } => k.apps.get(group).and_then(|a| a.tabs.get(*n)).map(|x| known(&x.app)).unwrap_or_default(),
        Carry::Inner { slot, n, .. } => k.inner.get(slot).and_then(|i| i.tabs.get(*n)).map(|x| (x.icon.clone(), x.title.clone())).unwrap_or_default(),
        Carry::Link { area, .. } => {
            crate::links::dragged(s, ui, t, geo, *area, at);
            ("spline".into(), "Link".into())
        }
        Carry::Section { group, slot, name, .. } => s.section_of(geo, *slot, *group, name).map(|x| (x.icon.clone(), x.title.clone())).unwrap_or_default(),
    };
    let mut says = String::new();
    match target(s, geo, c, at) {
        Some(Drop::AppBar { group, at }) => {
            if let Some(b) = geo.group(group).and_then(|g| g.bar.as_ref()) {
                bar_mark(&p, b, at, t.c.app);
            }
        }
        Some(Drop::InnerBar { slot, at }) => {
            if let Some(b) = geo.slot(slot).and_then(|g| g.bar.as_ref()) {
                bar_mark(&p, b, at, t.c.inner);
            }
        }
        Some(Drop::Group { group, side }) => {
            if let Some(g) = geo.group(group) {
                p.rect(half(g.rect, side), 3.0, t.c.app.gamma_multiply(0.16), Stroke::new(2.0, t.c.app), StrokeKind::Inside);
            }
        }
        Some(Drop::Slot { slot, side }) => {
            if let Some(g) = geo.slot(slot) {
                p.rect(half(g.rect, side), 3.0, t.c.inner.gamma_multiply(0.16), Stroke::new(2.0, t.c.inner), StrokeKind::Inside);
            }
        }
        Some(Drop::Into(slot)) => {
            if let Some(g) = geo.slot(slot) {
                p.rect(g.rect, 3.0, t.c.inner.gamma_multiply(0.16), Stroke::new(2.0, t.c.inner), StrokeKind::Inside);
            }
        }
        Some(Drop::Section { group, slot, edge, n, at }) => {
            let sides = match slot { Some(x) => geo.slot(x).map(|g| &g.sides), None => geo.group(group).map(|g| &g.sides) };
            if let Some(d) = sides.and_then(|s| s.iter().find(|s| s.edge == edge)).and_then(|s| s.divisions.iter().find(|d| d.n == n)) {
                let c = hue(t, slot.is_none()).main;
                let line = d.sections.get(at).and_then(|x| x.head).map(|h| h.min).or(d.sections.last().map(|x| if x.upright { pos2(x.clip.max.x, d.body.min.y) } else { pos2(d.body.min.x, x.clip.max.y) })).unwrap_or(d.body.min);
                if edge.upright() { p.hline(d.body.x_range(), line.y, Stroke::new(3.0, c)) } else { p.vline(line.x, d.body.y_range(), Stroke::new(3.0, c)) };
            }
        }
        Some(Drop::Out) => says = "A window of its own".into(),
        Some(Drop::Link(area)) => {
            if let Some(g) = geo.inner.iter().find(|i| i.area == area) {
                p.rect(g.rect, 3.0, t.c.inner.gamma_multiply(0.1), Stroke::new(2.0, t.c.inner), StrokeKind::Inside);
                let by = match &c { Carry::Link { area, .. } => *area, _ => area };
                says = format!("With {}", s.name_for(area, by));
            }
        }
        Some(Drop::No(why)) => {
            says = why.into();
            ctx.set_cursor_icon(CursorIcon::NoDrop);
        }
        None => (),
    }
    // Beside the mouse, a little to the lower right.
    let g = p.layout_no_wrap(text, t.font(), t.c.text_strong);
    let r = Rect::from_min_size(at + vec2(14.0, 12.0), vec2(g.size().x.min(320.0) + 34.0, 25.0));
    p.rect(r, t.round(), t.c.raised_2, Stroke::new(1.0, t.c.border_strong), StrokeKind::Inside);
    icons::paint(&p, r.left_center() + vec2(14.0, 0.0), if icon.is_empty() { "box" } else { &icon }, 14.0, t.c.accent_light);
    p.with_clip_rect(r).galley(pos2(r.min.x + 26.0, r.center().y - g.size().y / 2.0), g, t.c.text);
    if !says.is_empty() {
        tiles::label(&p, t, pos2(r.center().x, r.max.y + 14.0), &says);
    }
    if !matches!(c, Carry::Load(_)) {
        ctx.set_cursor_icon(CursorIcon::Grabbing);
    }
}

/// What is carried was let go.
pub fn drop_carried(s: &mut Shell, ctx: &egui::Context, win: Win) {
    let Some(c) = s.carry.take() else { return };
    let Some(at) = ctx.input(|i| i.pointer.latest_pos()) else { return };
    let Some(geo) = s.live.get(&win).map(|l| l.geo.clone()) else { return };
    let Some(to) = target(s, &geo, &c, at) else { return };
    // An area that is new where it is now.
    let mut added = None;
    match (c, to) {
        (Carry::Load(l), to) => {
            let Some((app, kind)) = l.items.first().map(|x| x.split_once(':').unwrap_or((x, ""))) else { return };
            let area = |s: &mut Shell| s.make(|m| m.tab(app, kind, serde_json::Value::Null));
            match to {
                Drop::Into(slot) => {
                    let new = area(s);
                    added = Some(new.area);
                    if let Some(i) = s.work(win).and_then(|k| k.inner.get_mut(&slot)) {
                        *i.now_mut() = new;
                    }
                    s.used(win, slot);
                }
                Drop::InnerBar { slot, at } => {
                    let new = area(s);
                    added = Some(new.area);
                    if let Some(i) = s.work(win).and_then(|k| k.inner.get_mut(&slot)) {
                        i.tabs.insert(at.min(i.tabs.len()), new);
                        i.active = at.min(i.tabs.len() - 1);
                    }
                    s.used(win, slot);
                }
                Drop::Slot { slot, side } => {
                    let Some(k) = s.work(win) else { return };
                    let before: Vec<Id> = k.surface.slot.keys().copied().collect();
                    let placed = k.surface.place();
                    let Some((op, _)) = k.surface.cut(&placed, tmec::Target::Slot(slot), edge(side), None) else { return s.toast("circle-alert", "It is too small for another area", None) };
                    if s.tile(win, &op) && let Some(new) = s.work(win).unwrap().surface.slot.keys().copied().find(|x| !before.contains(x)) {
                        let tab = area(s);
                        added = Some(tab.area);
                        s.work(win).unwrap().inner.insert(new, Inner { tabs: vec![tab], ..Default::default() });
                        s.used(win, new);
                    }
                }
                Drop::AppBar { group, at } => {
                    let (tab, inner) = s.make(|m| (m.app(app), Inner { tabs: vec![m.tab(app, "", serde_json::Value::Null)], ..Default::default() }));
                    let Some(k) = s.work(win) else { return };
                    k.add_app(group, tab, inner);
                    let a = k.apps.get_mut(&group).unwrap();
                    let from = a.tabs.len() - 1;
                    shift(&mut a.tabs, &mut a.active, from, at);
                }
                Drop::Group { group, side } => {
                    let Some(k) = s.work(win) else { return };
                    let before: Vec<Id> = k.surface.group.keys().copied().collect();
                    let placed = k.surface.place();
                    let Some((op, _)) = k.surface.cut(&placed, tmec::Target::Group(group), edge(side), None) else { return s.toast("circle-alert", "It is too small for another app", None) };
                    if s.tile(win, &op) && let Some(new) = s.work(win).unwrap().surface.group.keys().copied().find(|g| !before.contains(g)) {
                        let (tab, inner) = s.make(|m| (m.app(app), Inner { tabs: vec![m.tab(app, "", serde_json::Value::Null)], ..Default::default() }));
                        crate::shell::fill(s.work(win).unwrap(), new, tab, inner);
                    }
                }
                _ => return,
            }
            s.changed();
        }
        (Carry::App { group, n, .. }, Drop::AppBar { group: to, at }) if group == to => {
            if let Some(a) = s.work(win).and_then(|k| k.apps.get_mut(&group)) {
                shift(&mut a.tabs, &mut a.active, n, at);
            }
        }
        (Carry::App { group, n, .. }, Drop::AppBar { group: to, at }) => {
            let Some(k) = s.work(win) else { return };
            let last = k.apps[&group].tabs.len() == 1;
            let Some(tab) = take(s, win, group, n, last) else { return };
            let k = s.work(win).unwrap();
            k.put_app(to, tab);
            let a = k.apps.get_mut(&to).unwrap();
            let from = a.tabs.len() - 1;
            shift(&mut a.tabs, &mut a.active, from, at);
        }
        (Carry::App { group, n, .. }, Drop::Group { group: to, side }) => {
            let Some(k) = s.work(win) else { return };
            let before: Vec<Id> = k.surface.group.keys().copied().collect();
            let placed = k.surface.place();
            let Some((op, _)) = k.surface.cut(&placed, tmec::Target::Group(to), edge(side), None) else { return s.toast("circle-alert", "It is too small for another app", None) };
            if !s.tile(win, &op) {
                return;
            }
            let last = s.work(win).unwrap().apps[&group].tabs.len() == 1;
            let new = s.work(win).unwrap().surface.group.keys().copied().find(|g| !before.contains(g));
            if let (Some(new), Some(tab)) = (new, take(s, win, group, n, last)) {
                let k = s.work(win).unwrap();
                k.apps.get_mut(&new).unwrap().tabs.clear();
                k.put_app(new, tab);
            }
        }
        (c @ Carry::App { .. }, Drop::Out) => {
            s.carry = Some(c);
            take_out(s, win);
        }
        (Carry::Inner { slot, n, .. }, Drop::InnerBar { slot: to, at }) if slot == to => {
            if let Some(i) = s.work(win).and_then(|k| k.inner.get_mut(&slot)) {
                shift(&mut i.tabs, &mut i.active, n, at);
            }
        }
        (Carry::Inner { slot, n, .. }, Drop::InnerBar { slot: to, at }) => {
            let from = s.work(win).and_then(|k| k.group_of(slot));
            let Some(tab) = take_inner(s, win, slot, n) else { return };
            added = Some(tab.area).filter(|_| from != s.work(win).and_then(|k| k.group_of(to)));
            if let Some(i) = s.work(win).and_then(|k| k.inner.get_mut(&to)) {
                let at = at.min(i.tabs.len());
                i.tabs.insert(at, tab);
                i.active = at;
            }
            s.used(win, to);
        }
        (Carry::Inner { slot, n, .. }, Drop::Slot { slot: to, side }) => {
            let Some(k) = s.work(win) else { return };
            let before: Vec<Id> = k.surface.slot.keys().copied().collect();
            let placed = k.surface.place();
            let Some((op, _)) = k.surface.cut(&placed, tmec::Target::Slot(to), edge(side), None) else { return s.toast("circle-alert", "It is too small for another area", None) };
            if !s.tile(win, &op) {
                return;
            }
            let new = s.work(win).unwrap().surface.slot.keys().copied().find(|x| !before.contains(x));
            let from = s.work(win).and_then(|k| k.group_of(slot));
            if let (Some(new), Some(tab)) = (new, take_inner(s, win, slot, n)) {
                let k = s.work(win).unwrap();
                added = Some(tab.area).filter(|_| from != k.group_of(new));
                k.inner.insert(new, Inner { tabs: vec![tab], ..Default::default() });
                s.used(win, new);
            }
        }
        (Carry::Inner { slot, n, .. }, Drop::Out) => {
            let Some(k) = s.work(win) else { return };
            if let Some(i) = k.inner.get_mut(&slot) {
                i.active = n;
            }
            s.fly(win, slot);
        }
        (Carry::Section { name, group, slot, .. }, Drop::Section { edge, n, at, .. }) => {
            let Some(p) = s.panels(win, group, slot) else { return };
            let Some((e, from)) = p.find(&name) else { return };
            let d = &mut p.side_mut(e).divisions[from];
            let i = d.sections.iter().position(|x| x.name == name).unwrap();
            let mut x = d.sections.remove(i);
            x.state = State::Active;
            x.folded = false;
            // Its own place doesn't count any more.
            let at = if (e, from) == (edge, n) && i < at { at - 1 } else { at };
            let d = &mut p.side_mut(edge).divisions[n];
            let most = d.sections.iter().filter(|x| x.state == State::Active).count();
            d.sections.insert(at.min(most), x);
        }
        (Carry::Link { area, .. }, Drop::Link(to)) => s.connect(area, Some(to)),
        (_, Drop::No(why)) => s.toast("ban", why, None),
        _ => (),
    }
    s.changed();
    if let Some(a) = added {
        s.offer(a);
    }
}

/// The app tab that is carried gets a window of its own.
pub fn take_out(s: &mut Shell, win: Win) {
    let Some(Carry::App { group, n, .. }) = s.carry.take() else { return };
    let last = s.work(win).is_some_and(|k| k.apps[&group].tabs.len() == 1);
    let Some(tab) = take(s, win, group, n, last) else { return };
    let mut k = s.make(|m| m.work(LAUNCHER, "", serde_json::Value::Null));
    let g = *k.apps.keys().next().unwrap();
    k.apps.get_mut(&g).unwrap().tabs.clear();
    k.put_app(g, tab);
    s.add_window(k, false);
}

pub fn edge(e: Edge) -> tmec::Edge {
    match e {
        Edge::Left => tmec::Edge::Left,
        Edge::Right => tmec::Edge::Right,
        Edge::Top => tmec::Edge::Top,
        Edge::Bottom => tmec::Edge::Bottom,
    }
}

/// Puts one of a row at another place.
fn shift<T>(all: &mut Vec<T>, active: &mut usize, from: usize, to: usize) {
    if from >= all.len() {
        return;
    }
    let x = all.remove(from);
    let to = if from < to { to - 1 } else { to }.min(all.len());
    all.insert(to, x);
    *active = to;
}

/// Takes an app tab out of its area, and the area with it if nothing is left in it.
fn take(s: &mut Shell, win: Win, group: Id, n: usize, last: bool) -> Option<AppTab> {
    let k = s.work(win)?;
    if !last {
        return k.take_app(group, n);
    }
    let tab = k.take_app(group, n)?;
    if k.apps.len() > 1 {
        if let Ok(x) = k.surface.without(tmec::Target::Group(group)) {
            k.surface = x;
        }
        s.tidy(win);
    } else {
        let (t, i) = s.make(|m| (m.app(LAUNCHER), m.tab(LAUNCHER, "", serde_json::Value::Null)));
        crate::shell::fill(s.work(win)?, group, t, Inner { tabs: vec![i], ..Default::default() });
    }
    Some(tab)
}

fn take_inner(s: &mut Shell, win: Win, slot: Id, n: usize) -> Option<InnerTab> {
    let tab = s.work(win)?.inner.get(&slot)?.tabs.get(n)?.clone();
    s.close_inner(win, slot, n);
    s.forget_closed();
    Some(tab)
}
