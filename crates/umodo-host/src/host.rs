//! Runs an app: gets the shell's messages, and draws what they ask for.

use crate::app::App;
use crate::pulse::Pulse;
use crate::say::*;
use egui::{Color32, Context, Event, Id, Key, LayerId, Modifiers, Order, RawInput, Rect, Shape, UiBuilder, Vec2, ViewportId};
use metalcore::Theme;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use umodo_formats::doc::File;
use umodo_formats::types::look;
use umodo_sdk::{Area, Cx, Look, Part, Say, Services, Teller, Waker, Win, busy};

pub struct Host {
    app: Box<dyn App>,
    /// Its buttons can show their hotkeys.
    many_keys: bool,
    pub cx: Cx,
    ctx: Context,
    say: Arc<dyn Fn(FromApp) + Send + Sync>,
    busy: Arc<AtomicBool>,
    /// The contexts that held in the last frame.
    held: BTreeMap<Win, BTreeSet<String>>,
    /// Those that the core knows of, whatever is open.
    known: BTreeSet<String>,
    /// Windows in which something had the keyboard after the last frame, and whether it was a text field.
    wrote: BTreeMap<Win, bool>,
    drawn: bool,
    ends: Ends,
    pulse: Option<Arc<Pulse>>,
}

/// What an app is busy with, and what was closed before it could hear of that: whoever brings its messages shows them here first.
#[derive(Clone, Default)]
pub(crate) struct Ends(Arc<Mutex<Closed>>);

#[derive(Default)]
struct Closed {
    /// The app is to stop.
    all: bool,
    /// So many messages about the end of an area are still on their way.
    areas: BTreeMap<Area, usize>,
    /// The area that the app does something for now, if it is for one, and the mark that says that it is over.
    now: (Option<Area>, Arc<AtomicBool>),
}

impl Closed {
    fn is_over(&self, area: Option<Area>) -> bool {
        self.all || area.is_some_and(|a| self.areas.contains_key(&a))
    }
}

impl Ends {
    /// A message is on its way to the app.
    pub fn comes(&self, m: &ToApp) {
        let mut c = self.0.lock().unwrap();
        match m {
            ToApp::Stop => c.all = true,
            ToApp::Close(a) => *c.areas.entry(*a).or_default() += 1,
            _ => return,
        }
        if c.is_over(c.now.0) {
            c.now.1.store(true, SeqCst);
        }
    }

    /// The app has heard that an area is closed. Another one can have its number from now on.
    fn heard(&self, area: Area) {
        let mut c = self.0.lock().unwrap();
        if let Some(n) = c.areas.get_mut(&area) {
            *n -= 1;
            if *n == 0 {
                c.areas.remove(&area);
            }
        }
    }

    /// Does something for an area, or for none of them: that is only over when the app stops.
    fn busy<T>(&self, area: Option<Area>, f: impl FnOnce() -> T) -> T {
        let mark = {
            let mut c = self.0.lock().unwrap();
            c.now = (area, Arc::new(AtomicBool::new(c.is_over(area))));
            c.now.1.clone()
        };
        busy::until(mark, f)
    }
}

/// The theme that the files of a look make, each on top of the one before.
pub fn theme(l: &Look) -> Theme {
    let mut t = if l.light { Theme::light() } else { Theme::dark() };
    for (n, f) in l.files.iter().enumerate() {
        if let Ok(f) = File::<look::Theme>::read(f) {
            // What it doesn't say comes from Umodo's own look that it is closer to.
            match f.data.scheme.filter(|_| n == 0) {
                Some(look::Scheme::Light) => t = Theme::light(),
                Some(look::Scheme::Dark) => t = Theme::dark(),
                None => (),
            }
            let below = t.clone();
            let mut data = f.data.clone();
            data.base = Some("below".into());
            t = Theme::from_file(&data, &move |_| Some(below.clone()));
        }
    }
    t
}

/// Sets how tooltips, buttons and movements are in a program, after its theme. `many`: it is used with many hotkeys.
pub fn dress(l: &Look, ctx: &Context, many: bool) {
    metalcore::theme::keep_still(ctx, l.still);
    metalcore::button::show_keys(ctx, l.keys && many);
    metalcore::tip::say(ctx, match l.tips.as_str() { "short" => metalcore::tip::Say::Short, "off" => metalcore::tip::Say::Off, _ => metalcore::tip::Say::Full });
}

impl Host {
    pub fn new(app: Box<dyn App>, services: Arc<dyn Services>, say: Arc<dyn Fn(FromApp) + Send + Sync>) -> Host {
        let ctx = Context::default();
        let busy = Arc::new(AtomicBool::new(false));
        let (thread, b, s) = (std::thread::current().id(), busy.clone(), say.clone());
        ctx.set_request_repaint_callback(move |_| {
            // What asks for the next frame while one is drawn is told with that one.
            if std::thread::current().id() != thread || !b.load(SeqCst) {
                s(FromApp::Wake);
            }
        });
        let m = app.manifest();
        let s = say.clone();
        let cx = Cx::new(&m.name, services, Waker(Arc::new(move || s(FromApp::Wake))));
        let many_keys = m.many_keys;
        Host { many_keys, app, cx, ctx, say, busy, held: Default::default(), known: Default::default(), wrote: Default::default(), drawn: false, ends: Default::default(), pulse: None }
    }

    /// The way that its messages come. The app can send itself some too, and has to be told when the last one has come.
    pub(crate) fn itself(mut self, to: Sender<ToApp>, ends: Ends) -> Host {
        self.ends = ends;
        self.cx.teller = Teller(Some(Arc::new(move |name, with| drop(to.send(ToApp::Event { name: name.into(), with })))));
        self
    }

    /// Whoever holds this can see how it gets on.
    pub(crate) fn seen(mut self, p: Arc<Pulse>) -> Host {
        self.pulse = Some(p);
        self
    }

    fn at_work<T>(&mut self, f: impl FnOnce(&mut Host) -> T) -> T {
        match self.pulse.clone() {
            Some(p) => p.at_work(|| f(self)),
            None => f(self),
        }
    }

    /// Takes messages until the last one, and lets the app do what it does while nobody looks.
    pub fn run(mut self, get: Receiver<ToApp>) {
        let mut due: Option<Instant> = None;
        loop {
            let m = match due.map(|d| get.recv_timeout(d.saturating_duration_since(Instant::now()))) {
                Some(Err(RecvTimeoutError::Timeout)) => None,
                Some(Err(RecvTimeoutError::Disconnected)) => break,
                Some(Ok(m)) => Some(m),
                None => match get.recv() {
                    Ok(m) => Some(m),
                    Err(_) => break,
                },
            };
            let news = matches!(m, None | Some(ToApp::Hello(_) | ToApp::Event { .. } | ToApp::Run(_)));
            if let Some(m) = m
                && !self.at_work(|h| h.take(m))
            {
                break;
            }
            if news || self.cx.due || due.is_some_and(|d| d <= Instant::now()) {
                due = self.at_work(Host::beat);
            }
        }
        if !self.known.is_empty() {
            let _ = self.cx.call("say-contexts", json!({ "contexts": [] }));
        }
    }

    /// When the next one is due.
    fn beat(&mut self) -> Option<Instant> {
        self.cx.contexts.clear();
        self.cx.due = false;
        let next = self.ends.busy(None, || self.app.beat(&mut self.cx));
        if self.cx.contexts != self.known {
            self.known = std::mem::take(&mut self.cx.contexts);
            let _ = self.cx.call("say-contexts", json!({ "contexts": self.known }));
        }
        self.tell();
        next.map(|s| Instant::now() + Duration::from_secs_f64(s.clamp(0.05, 86_400.0)))
    }

    /// Outside of a frame, what the app says goes at once.
    fn tell(&mut self) {
        for s in std::mem::take(&mut self.cx.says) {
            (self.say)(FromApp::Say(s));
        }
    }

    /// Does what a message says. False: it was the last one.
    pub fn take(&mut self, m: ToApp) -> bool {
        match m {
            ToApp::Hello(h) => {
                if h.touch {
                    metalcore::fingers::expect(&self.ctx);
                }
                self.look(&h.look);
                self.cx.greet(h);
                self.ends.busy(None, || self.app.start(&mut self.cx));
                (self.say)(FromApp::Ready(Box::new(self.app.manifest())));
            }
            ToApp::Look(l) => {
                self.look(&l);
                self.cx.hello.look = l;
            }
            ToApp::Open(o) => self.ends.busy(Some(o.area), || self.app.open(&mut self.cx, o.area, &o.kind, &o.state)),
            ToApp::Close(a) => {
                self.ends.heard(a);
                self.app.close(&mut self.cx, a)
            }
            ToApp::Frame(f) => {
                let d = self.frame(f);
                (self.say)(FromApp::Drawn(Box::new(d)));
                return true;
            }
            ToApp::Run(r) => {
                // What somebody has told it to do is done, whatever is closed meanwhile.
                self.ends.busy(None, || self.app.run(&mut self.cx, &r));
                (self.say)(FromApp::Wake);
            }
            ToApp::Event { name, with } => {
                if name == "arrangement" && let Some(a) = with["area"].as_u64() {
                    self.cx.arranged.insert(a as Area, with["ui"].clone());
                }
                self.ends.busy(None, || self.app.event(&mut self.cx, &name, &with))
            }
            ToApp::Follow { area, what } => self.ends.busy(Some(area), || self.app.follow(&mut self.cx, area, &what)),
            ToApp::Answer { .. } => (),
            ToApp::Save(area) => (self.say)(FromApp::Saved { area, state: self.app.save(area) }),
            ToApp::Stop => return false,
        }
        self.tell();
        true
    }

    fn look(&self, l: &Look) {
        self.busy.store(true, SeqCst);
        Arc::new(theme(l)).apply(&self.ctx);
        dress(l, &self.ctx, self.many_keys);
        self.busy.store(false, SeqCst);
    }

    pub fn frame(&mut self, f: Frame) -> Drawn {
        self.busy.store(true, SeqCst);
        let viewport = ViewportId(Id::unique(("window", f.window)));
        let mut raw = RawInput {
            viewport_id: viewport,
            screen_rect: Some(Rect::from_min_size(Default::default(), f.size)),
            time: Some(f.time),
            predicted_dt: 1.0 / 60.0,
            events: f.events,
            focused: f.focused,
            max_texture_side: Some(f.max_texture),
            ..Default::default()
        };
        // egui's text fields would delete words and lines with these, but everywhere else they close tabs and make links.
        let mut kept = vec![];
        if self.ctx.text_edit_focused() {
            raw.events.retain(|e| match e {
                Event::Key { key: key @ (Key::W | Key::K | Key::U | Key::H), pressed, modifiers, .. } if modifiers.command && !modifiers.alt => {
                    if *pressed {
                        kept.push((*key, *modifiers));
                    }
                    false
                }
                _ => true,
            });
        }
        raw.viewports.clear();
        let v = raw.viewports.entry(viewport).or_default();
        v.native_pixels_per_point = Some(f.ppp);
        v.focused = Some(f.focused);
        metalcore::set_vkc0(&self.ctx, f.vkc0);
        (self.cx.drag, self.cx.let_go) = (f.drag, f.let_go);
        self.cx.contexts.clear();
        self.cx.window = f.window;
        self.cx.shown = f.places.iter().map(|p| p.area).collect();
        self.ends.busy(None, || self.app.tick(&mut self.cx));
        let mut used: BTreeMap<(Area, Part), Vec2> = Default::default();
        let (app, cx, ends) = (&mut self.app, &mut self.cx, &self.ends);
        let between = LayerId::new(Order::Middle, Id::unique("between what is drawn and what pops up"));
        let (mut drags, mut lets) = (false, false);
        let mut out = self.ctx.run_ui(raw, |ui| {
            for p in &f.places {
                let id = Id::unique(("view", if p.part == Part::Main || p.since == 0 { p.area } else { p.since }, &p.part));
                let mut one = ui.new_child(UiBuilder::new().scope_id(id).max_rect(p.rect).layout(egui::Layout::top_down(egui::Align::Min)));
                one.set_clip_rect(p.clip);
                let v = crate::app::View { area: p.area, kind: &p.kind, part: &p.part, focus: p.focus, room: p.room, flat: p.flat, eye: p.eye, still: p.still };
                ends.busy(Some(p.area), || {
                    if p.alone {
                        egui::ScrollArea::vertical().id_salt("alone").auto_shrink([false, false]).show(&mut one, |ui| app.view(ui, cx, &v));
                    } else {
                        app.view(&mut one, cx, &v);
                    }
                });
                let more = metalcore::flow::wanted(ui.ctx()).map_or(0.0, |y| y - p.rect.min.y);
                let size = one.min_rect().size();
                used.insert((p.area, p.part.clone()), Vec2::new(size.x, size.y.max(more)));
            }
            ui.ctx().layer_painter(between).with_clip_rect(Rect::NOTHING).add(Shape::Noop);
            drags = metalcore::fingers::drags(ui.ctx());
            lets = metalcore::pan::is_left(ui.ctx());
        });
        self.app.drawn(&mut self.cx);
        let shapes = std::mem::take(&mut out.shapes);
        let n = shapes.iter().position(|s| s.clip_rect == Rect::NOTHING && matches!(s.shape, Shape::Noop)).unwrap_or(shapes.len());
        let mut base = shapes;
        let over = base.split_off(n);
        let ppp = out.pixels_per_point;
        let mut d = Drawn { window: f.window, n: f.n, ..Default::default() };
        if f.texts {
            d.texts = metalcore::render::texts(&base);
            d.texts.extend(metalcore::render::texts(&over));
        }
        let embeds = &mut d.embeds;
        let mut cuts = |shapes| {
            let mut out = vec![];
            for p in self.ctx.tessellate(shapes, ppp) {
                match p.primitive {
                    epaint::Primitive::Mesh(mesh) if !mesh.is_empty() => out.push(Cut { clip: Some(p.clip_rect), mesh }),
                    epaint::Primitive::Callback(c) => {
                        if let Some(m) = c.callback.downcast_ref::<Mark>() {
                            embeds.push(Embed { clip: p.clip_rect, at: out.len(), ..m.0.clone() });
                        }
                    }
                    _ => {}
                }
            }
            out
        };
        d.base = cuts(base);
        d.over = cuts(over);
        d.over_at = self.ctx.memory(|m| {
            let mut all: Vec<_> = m.areas().visible_layer_ids().into_iter().filter(|l| l.order > Order::Background && l.order != Order::Tooltip).collect();
            all.sort_by_key(|l| (l.order, l.id.value()));
            all.into_iter().filter_map(|l| m.area_rect(l.id)).collect()
        });
        d.set = out.textures_delta.set.iter().flat_map(|(id, all)| all.iter().map(|x| (*id, x.clone()))).collect();
        d.free = out.textures_delta.free.iter().copied().collect();
        out.textures_delta.clear();
        d.used = used.into_iter().map(|((a, p), s)| (a, p, s)).collect();
        d.next = out.viewport_output.get(&viewport).map_or(f64::MAX, |v| v.repaint_delay.as_secs_f64());
        d.cursor = out.platform_output.cursor_icon;
        (d.drags, d.lets) = (drags, lets);
        d.ime = out.platform_output.ime.as_ref().map(|i| (i.rect, i.cursor_rect));
        d.commands = std::mem::take(&mut out.platform_output.commands);
        let field = self.ctx.text_edit_focused();
        d.typing = metalcore::is_writing(&self.ctx);
        // A key that ended a field was still meant for it.
        let before = if self.ctx.egui_wants_keyboard_input() { self.wrote.insert(d.window, field) } else { self.wrote.remove(&d.window) };
        let busy = before.is_some() || self.wrote.contains_key(&d.window);
        let field = field || before == Some(true);
        self.ctx.input_for(viewport, |i| {
            d.wheel = i.smooth_scroll_delta;
            for e in &i.events {
                if let Event::Key { key, pressed: true, modifiers, .. } = e {
                    if !busy || !typed(*key, *modifiers, field) {
                        d.keys.push((*key, *modifiers));
                    }
                }
            }
        });
        d.keys.extend(kept);
        d.says = std::mem::take(&mut self.cx.says);
        if self.held.get(&d.window) != Some(&self.cx.contexts) {
            self.held.insert(d.window, self.cx.contexts.clone());
            d.says.push(Say::Contexts(self.cx.contexts.iter().cloned().collect()));
        }
        self.drawn = true;
        self.busy.store(false, SeqCst);
        d
    }
}

/// Stands among the shapes of an app where a part of another one is painted.
struct Mark(Embed);

/// Shows a part of an app here. The shell paints it over what was painted before, and under what comes after.
pub fn embed(ui: &egui::Ui, e: Embed) {
    // What lies on all of a canvas is moved by it.
    if e.eye.is_none() || !e.still {
        metalcore::pan::guest(ui, e.rect);
    }
    ui.painter().add(Shape::Callback(epaint::PaintCallback { rect: e.rect, callback: Arc::new(Mark(e)) }));
}

/// What a text does something with. `field`: one of egui's text fields, which have a memory of their own; for all others,
/// going back and forth is a command.
pub fn typed(k: Key, m: Modifiers, field: bool) -> bool {
    if m.alt && !m.command {
        return false;
    }
    if m.command {
        return matches!(k, Key::A | Key::C | Key::V | Key::X | Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown | Key::Home | Key::End | Key::Backspace | Key::Delete) || field && matches!(k, Key::Z | Key::Y);
    }
    !matches!(k, Key::F1 | Key::F2 | Key::F3 | Key::F4 | Key::F5 | Key::F6 | Key::F7 | Key::F8 | Key::F9 | Key::F10 | Key::F11 | Key::F12)
}

/// A color that says that something isn't there.
pub const LOST: Color32 = Color32::from_rgb(255, 0, 255);
