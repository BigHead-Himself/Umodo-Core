//! The apps that run: what they said last, and their pictures.

use egui::{Context, Event, Rect, TextureId, Vec2};
use epaint::Mesh;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};
use umodo_host::*;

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
    pub lets: bool,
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
    /// What was done while it was still drawing the one before: it gets all of it at once, with the next one.
    held: Vec<Event>,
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
    /// When somebody has told it to do something last, or has closed something of it.
    last: Option<Instant>,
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
    /// Something was said that isn't in the frame that heard it, so there is something new to draw. Taken by whoever draws.
    pub news: bool,
}

/// So long a window waits for the pictures of its apps, so that they are in the same frame as what they are about.
const SOON: Duration = Duration::from_millis(24);
/// The same for the first picture of an app.
const FIRST: Duration = Duration::from_millis(120);
/// The same when its places are others than before, as while an edge is dragged: a picture that was made for another size
/// beside edges that have moved already looks torn, and so does one on a canvas that looks elsewhere already. The mouse can't run ahead meanwhile, since the system only says where it
/// is once somebody asks.
const MOVED: Duration = Duration::from_millis(250);

impl Apps {
    pub fn new(hello: Hello, bell: link::Bell) -> Apps {
        Apps { known: Default::default(), running: Default::default(), gone: Default::default(), hello, bell, patient: false, free: vec![], n: 0, news: false }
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
                    self.running.insert(app.into(), Running { link, pictures: Default::default(), textures: Default::default(), used: Default::default(), woken: 1, last: None });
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
            if matches!(m, ToApp::Run(_) | ToApp::Open(_) | ToApp::Close(_)) {
                r.last = Some(Instant::now());
            }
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
                self.news = true;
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
                // The window can be closed by now.
                let Some(p) = r.pictures.get_mut(&d.window) else {
                    out.extend(d.says.into_iter().filter(|s| !matches!(s, Say::Contexts(_))).map(|s| (app.into(), FromApp::Say(s))));
                    return;
                };
                p.n = d.n;
                (p.base, p.over, p.over_at) = (base, over, d.over_at);
                (p.cursor, p.drags, p.lets, p.ime, p.typing, p.wheel) = (d.cursor, d.drags, d.lets, d.ime, d.typing, d.wheel);
                p.keys.extend(d.keys);
                p.commands.extend(d.commands);
                p.texts = d.texts;
                p.embeds = d.embeds;
                p.again = ctx.input(|i| i.time) + d.next;
                for s in d.says {
                    match s {
                        Say::Contexts(c) => p.contexts = c,
                        s => {
                            out.push((app.into(), FromApp::Say(s)));
                            self.news = true;
                        }
                    }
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
                    k.manifest = crate::sheet::with((*m).clone());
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
        // Those that have nothing in this window any more.
        for (_, r) in self.running.iter_mut().filter(|(name, _)| !asks.contains_key(*name)) {
            if let Some(p) = r.pictures.get_mut(&frame.window) {
                *p = Picture { n: p.n, asked: p.asked, again: f64::MAX, idle: true, contexts: std::mem::take(&mut p.contexts), ..Default::default() };
            }
        }
        let mut out = vec![];
        // An app that is quick is in this very frame. A slow one shows what it had, until it is done.
        let start = Instant::now();
        let is_late = |s: &Apps, app: &str| s.running.get(app).and_then(|r| r.pictures.get(&frame.window)).is_some_and(|p| p.n < p.asked);
        // Those that can begin at once do so while the others are waited for.
        let (late, ready): (Vec<_>, Vec<_>) = asks.into_iter().partition(|(app, _)| is_late(self, app));
        let mut waits: Vec<(String, Duration)> = vec![];
        for (app, (places, events)) in ready.into_iter().chain(late) {
            let Some(r) = self.run(&app) else { continue };
            let p = r.pictures.entry(frame.window).or_default();
            p.held.extend(events);
            if !(p.places != places || !p.held.is_empty() || p.knows != r.woken || frame.time >= p.again || p.n == 0 || frame.drag.is_some() || (frame.texts && p.texts.is_empty())) {
                continue;
            }
            // Only one picture at a time is asked for. If an app takes longer than the time between two frames, it would
            // otherwise still be working on what the mouse did long ago, one frame after the other.
            self.wait(ctx, &app, frame.window, start, SOON, &mut out);
            if is_late(self, &app) {
                continue;
            }
            self.n += 1;
            let n = self.n;
            let Some(r) = self.running.get_mut(&app) else { continue };
            let p = r.pictures.entry(frame.window).or_default();
            let moved = !p.places.iter().map(|p| (p.rect, p.clip, p.eye)).eq(places.iter().map(|p| (p.rect, p.clip, p.eye)));
            let most = if p.n == 0 { FIRST } else if moved { MOVED } else { SOON };
            p.asked = n;
            p.places = places.clone();
            p.knows = r.woken;
            p.idle = false;
            let events = std::mem::take(&mut p.held);
            r.link.say(ToApp::Frame(Frame { n, events, places, ..frame.clone() }));
            waits.push((app, most));
        }
        for (app, most) in waits {
            self.wait(ctx, &app, frame.window, start, most, &mut out);
        }
        out
    }

    /// Waits for the picture that an app was asked for last, until `most` after `start`.
    fn wait(&mut self, ctx: &Context, app: &str, win: Win, start: Instant, most: Duration, out: &mut Vec<(String, FromApp)>) {
        let most = if self.patient { Duration::from_secs(20) } else { most };
        while let Some(r) = self.running.get(app).filter(|r| r.pictures.get(&win).is_some_and(|p| p.n < p.asked)) {
            match r.link.from.recv_timeout(most.saturating_sub(start.elapsed())) {
                Ok(m) => {
                    self.news |= !matches!(&m, FromApp::Drawn(d) if d.window == win);
                    self.take(ctx, app, m, out)
                }
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => self.take(ctx, app, FromApp::Gone(String::new()), out),
            }
        }
    }

    /// Whether everything that was asked for has come.
    pub fn done(&self) -> bool {
        self.running.values().all(|r| r.pictures.values().all(|p| p.idle || p.knows == r.woken && p.n >= p.asked && p.held.is_empty()))
    }

    /// Forgets the pictures of a window that is gone.
    pub fn forget(&mut self, w: Win) {
        self.running.values_mut().for_each(|r| {
            r.pictures.remove(&w);
        });
    }

    /// Whether it runs, and nobody has told it to do anything for so long.
    pub fn is_idle(&self, app: &str, long: Duration) -> bool {
        self.running.get(app).is_some_and(|r| r.last.is_none_or(|t| t.elapsed() >= long))
    }

    /// Ends an app that isn't needed now. It starts by itself with the next thing that somebody wants of it.
    pub fn rest(&mut self, app: &str) {
        if let Some(r) = self.running.remove(app) {
            self.free.extend(r.textures.into_values());
            r.link.end();
        }
    }

    /// Ends an app. It starts again once something of it is shown.
    pub fn stop(&mut self, app: &str) {
        if let Some(r) = self.running.remove(app) {
            self.free.extend(r.textures.into_values());
        }
        self.gone.insert(app.into(), "It was stopped. What was open in it is still here.".into());
    }

    /// Lets an app that stopped start again.
    pub fn again(&mut self, app: &str) {
        self.gone.remove(app);
    }

    /// An app has something new to draw, in whatever window.
    pub fn anew(&mut self, app: &str) {
        if let Some(r) = self.running.get_mut(app) {
            r.woken += 1;
            self.news = true;
            (self.bell)();
        }
    }

    /// All apps draw themselves again.
    pub fn nudge(&mut self) {
        self.running.values_mut().for_each(|r| r.woken += 1);
    }

    pub fn woken(&self) -> bool {
        self.running.values().any(|r| r.pictures.values().any(|p| !p.idle && p.knows != r.woken))
    }
}
