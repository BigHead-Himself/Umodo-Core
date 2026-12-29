//! The apps that run: what they said last, and their pictures.

use egui::{Context, Event, Rect, TextureId, Vec2};
use epaint::Mesh;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};
use umodo_sdk::*;

/// How an app is started.
pub type Starter = Arc<dyn Fn(link::Bell) -> Result<Link, String> + Send + Sync>;

/// An app that is installed, running or not.
#[derive(Clone)]
pub struct Known {
    pub manifest: Manifest,
    pub start: Starter,
}

/// The last picture of an app in a window.
#[derive(Default)]
pub struct Picture {
    pub n: u64,
    pub base: Vec<(Rect, Arc<Mesh>)>,
    pub over: Vec<(Rect, Arc<Mesh>)>,
    pub over_at: Vec<Rect>,
    pub cursor: egui::CursorIcon,
    pub drags: bool,
    pub ime: Option<(Rect, Rect)>,
    pub typing: bool,
    pub wheel: Vec2,
    pub keys: Vec<(egui::Key, egui::Modifiers)>,
    pub commands: Vec<egui::OutputCommand>,
    pub texts: Vec<(String, Rect)>,
    /// Parts of apps that it shows in its boxes.
    pub embeds: Vec<Embed>,
    /// The contexts that held when it was made.
    pub contexts: Vec<String>,
    /// When it wants to draw again.
    pub again: f64,
    asked: u64,
    /// Up to which change of the app it is.
    knows: u64,
    /// Nothing of the app is in this window now.
    idle: bool,
    places: Vec<Place>,
}

pub struct Running {
    link: Link,
    pub pictures: HashMap<Win, Picture>,
    /// Its textures, by the numbers they have in the app.
    textures: HashMap<TextureId, TextureId>,
    pub used: HashMap<(Area, Part), Vec2>,
    /// How often it has said that it has something new to draw.
    woken: u64,
}

pub struct Apps {
    pub known: BTreeMap<String, Known>,
    pub running: BTreeMap<String, Running>,
    /// Those that stopped by themselves, and why.
    pub gone: BTreeMap<String, String>,
    pub hello: Hello,
    pub bell: link::Bell,
    /// Frames wait as long as it takes: for tests and pictures.
    pub patient: bool,
    free: Vec<TextureId>,
    n: u64,
}

impl Apps {
    pub fn new(hello: Hello, bell: link::Bell) -> Apps {
        Apps { known: Default::default(), running: Default::default(), gone: Default::default(), hello, bell, patient: false, free: vec![], n: 0 }
    }

    pub fn manifest(&self, app: &str) -> Option<Manifest> {
        self.known.get(app).map(|k| k.manifest.clone())
    }

    /// The app, started if need be.
    pub fn run(&mut self, app: &str) -> Option<&mut Running> {
        if !self.running.contains_key(app) {
            if self.gone.contains_key(app) {
                return None;
            }
            let k = self.known.get(app)?;
            match (k.start)(self.bell.clone()) {
                Ok(link) => {
                    let mut h = self.hello.clone();
                    h.look = h.look.of(app);
                    if !h.own.is_empty() {
                        h.own = format!("{}/{app}", h.own);
                    }
                    link.say(ToApp::Hello(h));
                    self.running.insert(app.into(), Running { link, pictures: Default::default(), textures: Default::default(), used: Default::default(), woken: 1 });
                }
                Err(e) => {
                    self.gone.insert(app.into(), e);
                    return None;
                }
            }
        }
        self.running.get_mut(app)
    }

    /// Starts the apps that run as long as Umodo does.
    pub fn wake(&mut self) {
        let l: Vec<String> = self.known.iter().filter(|(n, k)| k.manifest.awake && !self.running.contains_key(*n)).map(|(n, _)| n.clone()).collect();
        for n in l {
            self.run(&n);
        }
    }

    pub fn say(&mut self, app: &str, m: ToApp) {
        if let Some(r) = self.run(app) {
            r.link.say(m);
            r.woken += 1;
        }
    }

    /// Tells every app that runs.
    pub fn say_all(&mut self, m: &ToApp) {
        for r in self.running.values_mut() {
            r.link.say(m.clone());
            r.woken += 1;
        }
    }

    pub fn look(&mut self, l: Look) {
        for (name, r) in &mut self.running {
            r.link.say(ToApp::Look(l.of(name)));
            r.woken += 1;
        }
        self.hello.look = l;
    }

    /// What the apps have said since the last time.
    pub fn hear(&mut self, ctx: &Context) -> Vec<(String, FromApp)> {
        let mut out = vec![];
        let names: Vec<String> = self.running.keys().cloned().collect();
        for name in names {
            while let Some(m) = self.running.get(&name).and_then(|r| r.link.from.try_recv().ok()) {
                self.take(ctx, &name, m, &mut out);
            }
        }
        out
    }

    fn take(&mut self, ctx: &Context, app: &str, m: FromApp, out: &mut Vec<(String, FromApp)>) {
        let Some(r) = self.running.get_mut(app) else { return };
        match m {
            FromApp::Drawn(d) => {
                let mut d = *d;
                for (id, delta) in std::mem::take(&mut d.set) {
                    let manager = ctx.tex_manager();
                    let mut manager = manager.write();
                    match r.textures.get(&id) {
                        // The atlas of its fonts grew: the whole picture comes anew.
                        Some(mine) if delta.pos.is_some() || manager.meta(*mine).is_some() => manager.set(*mine, delta),
                        _ => {
                            let mine = manager.alloc(format!("{app} {id:?}"), delta.image, delta.options);
                            r.textures.insert(id, mine);
                        }
                    }
                }
                for id in &d.free {
                    // What was drawn with it before may still be shown in this frame.
                    self.free.extend(r.textures.remove(id));
                }
                for (a, p, s) in &d.used {
                    r.used.insert((*a, p.clone()), *s);
                }
                let say = |cuts: Vec<Cut>| -> Vec<(Rect, Arc<Mesh>)> {
                    cuts.into_iter()
                        .filter_map(|c| {
                            let mut m = c.mesh;
                            m.texture_id = *r.textures.get(&m.texture_id)?;
                            Some((c.clip.unwrap_or(Rect::EVERYTHING), Arc::new(m)))
                        })
                        .collect()
                };
                let (base, over) = (say(d.base), say(d.over));
                let p = r.pictures.entry(d.window).or_default();
                p.n = d.n;
                (p.base, p.over, p.over_at) = (base, over, d.over_at);
                (p.cursor, p.drags, p.ime, p.typing, p.wheel) = (d.cursor, d.drags, d.ime, d.typing, d.wheel);
                p.keys.extend(d.keys);
                p.commands.extend(d.commands);
                p.texts = d.texts;
                p.embeds = d.embeds;
                p.again = ctx.input(|i| i.time) + d.next;
                for s in d.says {
                    if let Say::Contexts(c) = s { p.contexts = c } else { out.push((app.into(), FromApp::Say(s))) }
                }
            }
            FromApp::Wake => r.woken += 1,
            FromApp::Gone(why) => {
                let r = self.running.remove(app).unwrap();
                self.free.extend(r.textures.into_values());
                self.gone.insert(app.into(), if why.is_empty() { "It stopped".into() } else { why.clone() });
                out.push((app.into(), FromApp::Gone(why)));
            }
            FromApp::Ready(m) => {
                if let Some(k) = self.known.get_mut(app) {
                    k.manifest = (*m).clone();
                }
                out.push((app.into(), FromApp::Ready(m)));
            }
            m => out.push((app.into(), m)),
        }
    }

    /// Frees the textures that no picture has any more. Before a frame.
    pub fn sweep(&mut self, ctx: &Context) {
        let manager = ctx.tex_manager();
        let mut manager = manager.write();
        for id in self.free.drain(..) {
            manager.free(id);
        }
    }

    /// Lets the apps draw their parts of a window, those that have something new. Returns what they said meanwhile.
    pub fn draw(&mut self, ctx: &Context, frame: &Frame, asks: BTreeMap<String, (Vec<Place>, Vec<Event>)>) -> Vec<(String, FromApp)> {
        self.n += 1;
        // Those that have nothing in this window any more.
        for (_, r) in self.running.iter_mut().filter(|(name, _)| !asks.contains_key(*name)) {
            if let Some(p) = r.pictures.get_mut(&frame.window) {
                *p = Picture { n: p.n, asked: p.asked, again: f64::MAX, idle: true, contexts: std::mem::take(&mut p.contexts), ..Default::default() };
            }
        }
        let mut waits: Vec<String> = vec![];
        for (app, (places, events)) in asks {
            let n = self.n;
            let texts = frame.texts;
            let Some(r) = self.run(&app) else { continue };
            let p = r.pictures.entry(frame.window).or_default();
            let new = p.places != places;
            if !(new || !events.is_empty() || p.knows != r.woken || frame.time >= p.again || p.n == 0 || frame.drag.is_some() || (texts && p.texts.is_empty())) {
                continue;
            }
            p.asked = n;
            p.places = places.clone();
            p.knows = r.woken;
            p.idle = false;
            r.link.say(ToApp::Frame(Frame { n, events, places, ..frame.clone() }));
            waits.push(app);
        }
        let mut out = vec![];
        // An app that is quick is in this very frame. A slow one shows what it had, until it is done.
        let start = Instant::now();
        for app in waits {
            loop {
                let Some(r) = self.running.get(&app) else { break };
                let p = &r.pictures[&frame.window];
                if p.n >= p.asked {
                    break;
                }
                let first = p.n == 0;
                let most = Duration::from_millis(if self.patient { 20_000 } else if first { 120 } else { 24 });
                let left = most.saturating_sub(start.elapsed());
                match r.link.from.recv_timeout(left) {
                    Ok(m) => self.take(ctx, &app, m, &mut out),
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => {
                        self.take(ctx, &app, FromApp::Gone(String::new()), &mut out);
                        break;
                    }
                }
            }
        }
        out
    }

    /// Whether everything that was asked for has come.
    pub fn done(&self) -> bool {
        self.running.values().all(|r| r.pictures.values().all(|p| p.idle || p.knows == r.woken && p.n >= p.asked))
    }

    /// Forgets the pictures of a window that is gone.
    pub fn forget(&mut self, w: Win) {
        self.running.values_mut().for_each(|r| {
            r.pictures.remove(&w);
        });
    }

    /// Ends an app. It starts again once something of it is shown.
    pub fn stop(&mut self, app: &str) {
        if let Some(r) = self.running.remove(app) {
            self.free.extend(r.textures.into_values());
        }
        self.gone.insert(app.into(), "It was stopped.".into());
    }

    /// Lets an app that stopped start again.
    pub fn again(&mut self, app: &str) {
        self.gone.remove(app);
    }

    /// All apps draw themselves again.
    pub fn nudge(&mut self) {
        self.running.values_mut().for_each(|r| r.woken += 1);
    }

    pub fn woken(&self) -> bool {
        self.running.values().any(|r| r.pictures.values().any(|p| !p.idle && p.knows != r.woken))
    }
}
