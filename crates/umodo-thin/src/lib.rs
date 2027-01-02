//! Stands for a thin app in the core: one that says what is to be seen and doesn't draw. To the shell it is an app like any
//! other. It shows what the app has described, tells it what somebody does with that, and hands on everything else.

mod draw;
mod finds;
mod kit;

use crate::draw::{Draw, Kept, theme_of};
use crate::finds::Finds;
pub use crate::finds::whole;
use egui::Ui;
use serde_json::Value;
use std::collections::HashMap;
use std::io;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use umodo_host::link::Bell;
use umodo_host::{App, LINK, Link, Pulse, ToApp, View, start};
use umodo_explore::Source;
use umodo_sdk::explore::{Did, Item, Wanted};
use umodo_sdk::node::{Node, finite};
use umodo_sdk::run::{Back, CONTRACT, Ends, Seen, To, pack, read, thread, unpack, write};
use umodo_sdk::{Area, Cx, Follow, Manifest, Opened, Part, Run, Services, Waker, Win};

/// It is told with this that the app has said something.
const NEWS: &str = "what the app has said";
/// A message of the core that goes to the app as it is.
const MESSAGE: &str = "a message for the app";
/// So long a picture waits for the app to answer. Then it is drawn as it is, and once more when the answer is there.
const SOON: Duration = Duration::from_millis(120);
/// What hasn't been seen yet is waited for a bit longer: there is nothing else to show.
const FIRST: Duration = Duration::from_millis(400);
/// Where every picture is wanted whole, for tests.
const WHOLE: Duration = Duration::from_secs(20);

/// The index that has the things of all apps, as far as one of them has to do with it. The core gives it.
pub trait Index: Send + Sync {
    /// The app runs from now on, and hasn't brought anything yet.
    fn begins(&self);
    /// Takes in what the app has brought: see [`Back::Bring`].
    fn bring(&self, of: Wanted, all: bool, cut: Vec<String>, put: Vec<Item>, trouble: Option<String>);
    /// What an area of the app shows: things of these types. Whoever shows them is woken when there is something new.
    fn source(&self, kinds: &[String], waker: Waker) -> Box<dyn Source>;
    /// Somebody did something with things that such an area shows. What the app itself has to do comes back.
    fn did(&self, kinds: &[String], what: Did) -> Result<Option<Did>, String>;
}

/// Without a core, as in the tests of one app, nobody finds anything outside of it.
impl Index for umodo_sdk::NoServices {
    fn begins(&self) {}
    fn bring(&self, _: Wanted, _: bool, _: Vec<String>, _: Vec<Item>, _: Option<String>) {}
    fn source(&self, _: &[String], _: Waker) -> Box<dyn Source> {
        Box::new(umodo_explore::Listed::default())
    }
    fn did(&self, _: &[String], what: Did) -> Result<Option<Did>, String> {
        Ok(Some(what))
    }
}

/// What the core says to the app without anything of it being shown. It goes the way of all that an app is told, and starts it.
pub fn message(m: &To) -> ToApp {
    ToApp::Event { name: MESSAGE.into(), with: serde_json::json!(m) }
}

/// Counts what goes to the app, as the app does.
struct Out {
    to: Sender<Vec<u8>>,
    n: u64,
    pulse: Arc<Pulse>,
}

impl Out {
    fn say(&mut self, m: &To) -> u64 {
        let _ = self.to.send(pack(m));
        self.n += 1;
        self.pulse.given(self.n);
        self.n
    }
}

#[derive(Default)]
struct Shown {
    seen: Option<Seen>,
    tree: Option<Arc<Node>>,
    holds: Vec<String>,
    window: Win,
    drawn: bool,
    kept: Kept,
    /// When the tree was said, and how many there were.
    came: Option<Instant>,
    n: u64,
}

pub struct Thin {
    out: Arc<Mutex<Out>>,
    from: Option<Receiver<Vec<u8>>>,
    put: Sender<Back>,
    get: Receiver<Back>,
    manifest: Manifest,
    /// Its program, if it has one of its own.
    child: Option<Child>,
    parts: HashMap<(Area, Part), Shown>,
    holds: Vec<String>,
    saved: HashMap<Area, Value>,
    /// The app has seen so many messages.
    seen: u64,
    carried: Option<umodo_sdk::Load>,
    index: Arc<dyn Index>,
    finds: Finds,
    wait: [Duration; 2],
}

impl Thin {
    /// Waits until the app has said who it is.
    fn new(ends: Ends, child: Option<Child>, index: Arc<dyn Index>) -> Thin {
        let (put, get) = channel();
        let m = ends.from.recv_timeout(WHOLE).ok().and_then(|b| unpack::<Back>(&b));
        let (contract, manifest) = match m {
            Some(Back::Ready { contract, manifest }) => (contract, *manifest),
            Some(Back::Gone { why }) => panic!("{why}"),
            _ => panic!("It didn't say what it is"),
        };
        if let Err(e) = fits(contract, &manifest) {
            panic!("{e}");
        }
        let pulse = Pulse::new(&manifest.name, child.as_ref().map(Child::id));
        Thin { out: Arc::new(Mutex::new(Out { to: ends.to, n: 0, pulse })), from: Some(ends.from), put, get, manifest: whole(manifest), child, parts: Default::default(), holds: vec![], saved: Default::default(), seen: 0, carried: None, finds: Finds::new(index.clone()), index, wait: [FIRST, SOON] }
    }

    fn say(&self, m: To) -> u64 {
        self.out.lock().unwrap().say(&m)
    }

    fn take(&mut self, cx: &mut Cx, m: Back) -> bool {
        match m {
            Back::View { area, part, view, holds } => {
                let p = self.parts.entry((area, part)).or_default();
                let view = match &p.tree {
                    Some(old) => view.whole(old),
                    None => view,
                };
                (p.tree, p.holds, p.came, p.n) = (Some(Arc::new(view)), holds, Some(Instant::now()), p.n + 1);
                return true;
            }
            Back::Holds { all } => {
                self.holds = all;
                return true;
            }
            Back::Saved { area, state } => drop(self.saved.insert(area, state)),
            Back::Say { say } => cx.say(say),
            Back::Run { run } => return self.finds.ex.run(cx, &run),
            m @ (Back::Seeks { .. } | Back::List { .. } | Back::Things { .. } | Back::Explorer { .. } | Back::Do { .. }) => {
                self.finds.take(cx, &self.manifest.name, m);
                return true;
            }
            Back::Seen { n } => {
                self.seen = n;
                self.parts.values_mut().for_each(|p| p.kept.set.retain(|_, v| v.1 > n));
            }
            Back::Gone { why } => panic!("{}", if why.is_empty() { "It stopped" } else { &why }),
            Back::Ready { .. } | Back::Call { .. } | Back::Bring { .. } | Back::Unknown => (),
        }
        false
    }

    /// Takes what is there. True: something looks different now.
    fn news(&mut self, cx: &mut Cx) -> bool {
        let mut new = false;
        while let Ok(m) = self.get.try_recv() {
            new |= self.take(cx, m);
        }
        new
    }

    /// Waits until the app has seen this message, but not for long.
    fn until(&mut self, cx: &mut Cx, n: u64, most: Duration) -> bool {
        let end = Instant::now() + most;
        while self.seen < n {
            match self.get.recv_timeout(end.saturating_duration_since(Instant::now())) {
                Ok(m) => drop(self.take(cx, m)),
                Err(_) => return false,
            }
        }
        true
    }

    /// What was done on the board of a part goes to the app.
    fn on_board(&mut self, ui: &Ui, key: &(Area, Part), focus: bool) -> Option<u64> {
        let k = &mut self.parts.get_mut(key)?.kept;
        let mut b = k.board.take()?;
        let (id, all) = (b.id, b.input(ui, focus));
        k.before = Some(b);
        let what = umodo_sdk::node::Did::Input { all };
        matches!(&what, umodo_sdk::node::Did::Input { all } if !all.is_empty()).then(|| self.say(To::Did { area: key.0, part: key.1.clone(), id, what }))
    }

    /// What is to be seen now where results are, and what somebody did there, goes to the app if it is new.
    fn explored(&mut self, cx: &mut Cx) -> Option<u64> {
        let news = self.finds.news(cx);
        news.into_iter().map(|m| self.say(m)).max()
    }

    /// Where every picture is wanted whole, what comes of a message is there before the next thing happens.
    fn told(&mut self, cx: &mut Cx, m: To) {
        let n = self.say(m);
        if cx.hello.quiet {
            self.until(cx, n, WHOLE);
        }
    }
}

/// Whether an app that was made with this contract can be understood here.
pub fn fits(contract: u32, m: &Manifest) -> Result<(), String> {
    let needs = if m.needs == 0 { contract } else { m.needs };
    if needs <= CONTRACT {
        return Ok(());
    }
    let since = if m.since.is_empty() { String::new() } else { format!(" {}", m.since) };
    Err(format!("{} needs a newer Umodo:{since} or later", m.title))
}

/// How a main app or a user app talks to the core.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// It describes its views.
    Thin,
    /// It draws by itself, with messages that it has to share with the core to the last byte.
    Own,
}

/// What its `app.json` says about that: what `<app> --manifest` has written. Err: why it can't be started.
pub fn way(app: &Value) -> Result<Way, String> {
    if let Some(c) = app["contract"].as_u64() {
        let m: Manifest = serde_json::from_value(app.clone()).map_err(|e| e.to_string())?;
        return fits(c as u32, &m).map(|_| Way::Thin);
    }
    match app["link"].as_u64() {
        Some(l) if l == LINK as u64 => Ok(Way::Own),
        _ => Err("It was made for another version of Umodo. Moapps may have a newer one.".into()),
    }
}

impl App for Thin {
    fn manifest(&self) -> Manifest {
        self.manifest.clone()
    }

    fn start(&mut self, cx: &mut Cx) {
        if cx.hello.quiet {
            self.wait = [WHOLE; 2];
        }
        let Some(from) = self.from.take() else { return };
        let (put, out, services, teller) = (self.put.clone(), self.out.clone(), cx.services.clone(), cx.teller.clone());
        let pulse = self.out.lock().unwrap().pulse.clone();
        let index = self.index.clone();
        std::thread::spawn(move || {
            for b in from {
                match unpack::<Back>(&b) {
                    // One that takes its time doesn't hold up the pictures.
                    Some(Back::Call { call, what, with }) => {
                        let (services, out) = (services.clone(), out.clone());
                        std::thread::spawn(move || {
                            let a = services.call(&what, with);
                            let error = a.as_ref().err().cloned();
                            out.lock().unwrap().say(&To::Answer { call, with: a.unwrap_or(Value::Null), error });
                        });
                    }
                    // The index has it before a view shows it.
                    Some(Back::Bring { of, all, cut, put, trouble }) => index.bring(of, all, cut, put, trouble),
                    Some(m) => {
                        if let Back::Seen { n } = &m {
                            pulse.done(*n);
                        }
                        if put.send(m).is_err() {
                            return;
                        }
                        teller.tell(NEWS, Value::Null);
                    }
                    None => (),
                }
            }
            let _ = put.send(Back::Gone { why: String::new() });
            teller.tell(NEWS, Value::Null);
        });
        self.told(cx, To::Hello { contract: CONTRACT, with: Box::new(cx.hello.clone()) });
        self.index.begins();
    }

    fn open(&mut self, cx: &mut Cx, area: Area, kind: &str, state: &Value) {
        self.saved.insert(area, state.clone());
        if self.manifest.areas.iter().any(|a| a.finds && a.name == kind) {
            self.finds.states.insert(area, state.clone());
        }
        self.told(cx, To::Open(Opened { area, kind: kind.into(), state: state.clone() }));
    }

    fn close(&mut self, cx: &mut Cx, area: Area) {
        self.parts.retain(|k, _| k.0 != area);
        self.saved.remove(&area);
        self.finds.close(area);
        self.told(cx, To::Close { area });
    }

    fn save(&self, area: Area) -> Value {
        self.finds.save(area, self.saved.get(&area))
    }

    fn tick(&mut self, cx: &mut Cx) {
        self.news(cx);
        self.parts.values_mut().for_each(|p| p.drawn = false);
        if self.carried != cx.drag {
            self.carried.clone_from(&cx.drag);
            self.say(To::Drag { load: cx.drag.clone() });
        }
        for c in &self.holds {
            cx.context(c);
        }
    }

    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View) {
        // One pass for what somebody does, one for what comes of it, and one for what has another size then.
        if ui.ctx().options(|o| o.max_passes.get()) < 3 {
            ui.ctx().options_mut(|o| o.max_passes = 3.try_into().unwrap());
        }
        let key = (v.area, v.part.clone());
        let size = <[f32; 2]>::from(ui.available_size()).map(finite);
        let now = Seen { kind: v.kind.into(), focus: v.focus, room: v.room, flat: v.flat, size, eye: v.eye, still: v.still };
        let p = self.parts.entry(key.clone()).or_default();
        (p.drawn, p.window) = (true, cx.window);
        if p.seen.as_ref() != Some(&now) {
            let first = p.tree.is_none() || p.seen.is_none();
            // What lies on a canvas moves with it, and not a picture later.
            let moved = p.seen.as_ref().is_some_and(|s| s.eye != now.eye);
            p.seen = Some(now.clone());
            let n = self.say(To::Show { area: v.area, part: v.part.clone(), seen: now });
            if first || cx.hello.quiet {
                self.until(cx, n, self.wait[0]);
                // Now it can be that results are shown, and then the app wants to know which.
                if let Some(n) = self.explored(cx) {
                    self.until(cx, n, self.wait[0]);
                }
            } else if moved {
                self.until(cx, n, self.wait[1]);
            }
        }
        // What is done on a board is in the picture that is drawn now, not only in the next one.
        if let Some(n) = self.on_board(ui, &key, v.focus) {
            self.until(cx, n, self.wait[1]);
        }
        let p = self.parts.get_mut(&key).expect("a part that is shown");
        let Some(tree) = p.tree.clone() else { return };
        for c in &p.holds {
            cx.context(c);
        }
        let mut last = 0;
        if v.focus && let umodo_sdk::node::What::Group(g) = &tree.what {
            // While somebody types, what is typed belongs to the field.
            let typed = if metalcore::is_writing(ui.ctx()) { &[][..] } else { &g.typed[..] };
            let letter = |k: &str| k.chars().count() == 1;
            let keys = g.keys.iter().chain(typed.iter().filter(|k| !letter(k)));
            let mut all: Vec<String> = keys.filter(|k| egui::Key::from_name(k).is_some_and(|key| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)))).cloned().collect();
            // A letter or a number counts as it was written, wherever it is on the keyboard.
            if typed.iter().any(|k| letter(k)) {
                ui.input(|i| i.events.iter().for_each(|e| if let egui::Event::Text(s) = e { all.extend(s.chars().map(String::from).filter(|c| typed.contains(c))) }));
            }
            for key in all {
                let what = umodo_sdk::node::Did::Key { key, held: Default::default() };
                last = self.out.lock().unwrap().say(&To::Did { area: v.area, part: v.part.clone(), id: 0, what });
            }
        }
        let p = self.parts.get_mut(&key).expect("a part that is shown");
        let since = p.came.map_or(0.0, |c| c.elapsed().as_secs_f64());
        let mut d = Draw { t: theme_of(ui), k: &mut p.kept, cx, did: vec![], v, room: None, finds: &mut self.finds.ex, found: false, down: ui.input(|i| i.pointer.any_down()), since, n: p.n, play: None };
        d.inside(ui, &tree.inside);
        d.after(ui, &tree);
        let (did, found) = (d.did, d.found);
        for (id, what) in did {
            last = self.say(To::Did { area: v.area, part: v.part.clone(), id, what });
            let k = &mut self.parts.get_mut(&key).expect("a part that is shown").kept;
            if let Some(s) = k.set.get_mut(&id).filter(|s| s.1 == u64::MAX) {
                s.1 = last;
            }
        }
        if found && let Some(n) = self.explored(cx) {
            last = n;
        }
        // The picture that is seen has what comes of it already.
        if last > 0 && self.until(cx, last, self.wait[1]) {
            ui.ctx().request_discard("the app's answer");
        }
    }

    fn drawn(&mut self, cx: &mut Cx) {
        self.explored(cx);
        let out = &self.out;
        for (k, p) in self.parts.iter_mut().filter(|(_, p)| !p.drawn && p.window == cx.window && p.seen.is_some()) {
            p.seen = None;
            out.lock().unwrap().say(&To::Hide { area: k.0, part: k.1.clone() });
        }
    }

    fn run(&mut self, cx: &mut Cx, r: &Run) -> bool {
        self.told(cx, To::Run(r.clone()));
        true
    }

    fn event(&mut self, cx: &mut Cx, name: &str, with: &Value) {
        match name {
            NEWS => if self.news(cx) {
                cx.waker.wake();
            },
            MESSAGE => if let Ok(m) = serde_json::from_value(with.clone()) {
                self.told(cx, m);
            },
            _ => self.told(cx, To::Event { name: name.into(), with: with.clone() }),
        }
    }

    fn follow(&mut self, cx: &mut Cx, area: Area, what: &Follow) {
        self.told(cx, To::Follow { area, what: what.clone() });
    }
}

impl Drop for Thin {
    fn drop(&mut self) {
        self.say(To::Stop);
        self.out.lock().unwrap().pulse.end();
        if let Some(c) = &mut self.child {
            // It gets a moment to save.
            for _ in 0..40 {
                if matches!(c.try_wait(), Ok(Some(_))) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// Runs a thin app on a thread of its own. `core`: what it can ask for.
pub fn run(name: &str, make: impl FnOnce() -> Box<dyn umodo_sdk::run::App> + Send + 'static, core: Arc<impl Services + Index + 'static>, bell: Bell) -> Link {
    let index: Arc<dyn Index> = core.clone();
    start(name, move || Box::new(Thin::new(thread(make), None, index)), core, bell)
}

/// Starts a thin app that is a program of its own.
pub fn spawn(name: &str, mut program: Command, core: Arc<impl Services + Index + 'static>, bell: Bell) -> io::Result<Link> {
    program.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        program.creation_flags(0x0800_0000); // no console
    }
    let mut child = program.spawn()?;
    let mut stdin = io::BufWriter::with_capacity(1 << 20, child.stdin.take().expect("its input"));
    let mut stdout = io::BufReader::with_capacity(1 << 20, child.stdout.take().expect("its output"));
    let (to, get) = channel::<Vec<u8>>();
    let (tell, from) = channel();
    // Writing has a thread of its own: an app that doesn't read can't stop the core.
    std::thread::spawn(move || {
        while let Ok(b) = get.recv() {
            if write(&mut stdin, &b).is_err() {
                return;
            }
        }
    });
    std::thread::spawn(move || {
        while let Ok(b) = read(&mut stdout) {
            if tell.send(b).is_err() {
                return;
            }
        }
    });
    let index: Arc<dyn Index> = core.clone();
    Ok(start(name, move || Box::new(Thin::new(Ends { to, from }, Some(child), index)), core, bell))
}
