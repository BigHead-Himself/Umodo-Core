//! Runs an app: takes what the core says, lets the app describe what is to be seen, and sends what has become of it.
//!
//! What they say to each other is JSON, each message with its length before it (4 bytes, the lowest first). It is the same whether
//! the app is a program of its own or a thread of the core. Both sides count the messages that go to the app, so that it can say
//! which of them it has seen. One that can't be read is passed over: it comes from a side that knows more.

use crate::cx::{Cx, Run, Services, Teller, Waker};
use crate::explore::{About, Bring, Do, Item, Saved, Setup, Sight, Wanted};
use crate::manifest::Manifest;
use crate::meanwhile::Meanwhile;
use crate::node::{Did, Node, What};
use crate::say::*;
use crate::ui::{Ctx, Data, Keep, Ui};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{self, Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The version of the contract between the core and its apps: these messages, what a view is made of, and the services. Whatever
/// is added to it gives it a higher number. Nothing is taken away, so that a core understands every app up to its own number.
pub const CONTRACT: u32 = 2;
/// The first version of Umodo that has this contract.
pub const SINCE: &str = "0.1.1";

/// What the core says to an app.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "m", rename_all = "kebab-case")]
pub enum To {
    /// The first message, once the app has said who it is.
    Hello { contract: u32, with: Box<Hello> },
    Look(Look),
    /// An inner area is there from now on, with what it was saved with.
    Open(Opened),
    Close { area: Area },
    /// A part of an area can be seen from now on, or in another way than before.
    Show { area: Area, part: Part, #[serde(flatten)] seen: Seen },
    /// Nobody can see it any more.
    Hide { area: Area, part: Part },
    /// Somebody did something with a thing of a view.
    Did { area: Area, part: Part, id: u64, what: Did },
    /// What the mouse carries now.
    Drag { load: Option<Load> },
    Run(Run),
    Event { name: String, #[serde(default)] with: Value },
    Follow { area: Area, what: Follow },
    /// The things of the app's types that somebody looks for now: see [`Back::Bring`]. `anew`: whatever was brought before is gone.
    Wanted { all: Vec<Wanted>, #[serde(default)] anew: bool },
    /// What is to be seen now in an area with results, and what somebody did there. Area 0: with things of the app elsewhere.
    Explored { area: Area, sight: Box<Sight>, #[serde(default)] did: Vec<crate::explore::Did> },
    Answer { call: u64, #[serde(default)] with: Value, #[serde(default)] error: Option<String> },
    Stop,
    #[serde(other)]
    Unknown,
}

/// What an app says to the core.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "m", rename_all = "kebab-case")]
pub enum Back {
    /// Before anything else.
    Ready { contract: u32, manifest: Box<Manifest> },
    /// What a part shows now. `holds`: the contexts that hold while it is seen.
    View { area: Area, part: Part, view: Node, #[serde(default)] holds: Vec<String> },
    /// The contexts that hold whatever part is seen.
    Holds { all: Vec<String> },
    Say { say: Say },
    /// What the area has to be saved with from now on.
    Saved { area: Area, state: Value },
    Call { call: u64, what: String, #[serde(default)] with: Value },
    /// What has changed of something that is wanted: what is gone, by its id, and what is new or different. `all`: `put` is all
    /// that there is. Before the first of those, more is still to come. `trouble`: why it doesn't come.
    Bring { of: Wanted, #[serde(default)] all: bool, #[serde(default)] cut: Vec<String>, #[serde(default)] put: Vec<Item>, #[serde(default)] trouble: Option<String> },
    /// The searches that the app comes with.
    Seeks { all: Vec<Saved> },
    /// What a list of things is about. None: it isn't needed any more.
    List { list: u64, about: Option<Box<About>> },
    /// What has changed in a list: from the `at`th on, `cut` things are taken out, and these are put there.
    Things { list: u64, at: usize, cut: usize, put: Vec<Item> },
    /// An area shows results, and how.
    Explorer { area: Area, setup: Box<Setup> },
    Do { area: Area, what: Do },
    /// A command that the app leaves to the core: one that belongs to the results.
    Run { run: Run },
    /// Everything that comes of the first `n` messages is said.
    Seen { n: u64 },
    /// It is gone, and why.
    Gone { why: String },
    #[serde(other)]
    Unknown,
}

/// How a part is seen.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Seen {
    pub kind: String,
    /// It has the keyboard.
    pub focus: bool,
    /// How much of its first row belongs to the icons in the corners, at the left and at the right.
    pub room: [f32; 2],
    /// A section of a panel at the top or at the bottom: it has width to spare, and little height.
    pub flat: bool,
    pub size: [f32; 2],
    /// It lies on a canvas: which place of its own is at its left upper corner, and how much larger than life it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eye: Option<[f64; 3]>,
    /// It is only looked at: whoever shows it in a box has the mouse.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub still: bool,
}

/// The part of an area that is to be described.
pub struct View<'a> {
    pub area: Area,
    pub kind: &'a str,
    pub part: &'a Part,
    /// It has the keyboard.
    pub focus: bool,
    pub room: [f32; 2],
    /// A section of a panel at the top or at the bottom: it has width to spare, and little height.
    pub flat: bool,
    /// It lies on a canvas: which place of its own is at its left upper corner, and how much larger than life it is.
    pub eye: Option<[f64; 3]>,
    /// It is only looked at: whoever shows it in a box has the mouse. Nothing that only helps to change it needs to be seen.
    pub still: bool,
}

impl View<'_> {
    /// The section that is meant, or "" for the main part. One that there can be several of has a number behind its name
    /// from the second on: "mini~2".
    pub fn section(&self) -> &str {
        if let Part::Section(s) = self.part { s } else { "" }
    }
    pub fn is_main(&self) -> bool {
        *self.part == Part::Main
    }
    /// The first row of a part that goes up to the top of its area: between the icons in the corners.
    pub fn first_row<R>(&self, ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R {
        ui.group(crate::node::Group::default().how("first"), f).inner
    }
}

/// An app.
pub trait App {
    fn manifest(&self) -> Manifest;
    /// Before anything else.
    fn start(&mut self, _cx: &mut Cx) {}
    /// An inner area was opened. `state` is what `save` gave for it once, or null.
    fn open(&mut self, _cx: &mut Cx, _area: Area, _kind: &str, _state: &Value) {}
    fn close(&mut self, _cx: &mut Cx, _area: Area) {}
    fn save(&self, _area: Area) -> Value {
        Value::Null
    }
    /// Before the views, each time that they run.
    fn tick(&mut self, _cx: &mut Cx) {}
    /// Describes a part of an area.
    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View);
    /// After the views.
    fn drawn(&mut self, _cx: &mut Cx) {}
    /// Runs a command. False: it isn't one of its own.
    fn run(&mut self, _cx: &mut Cx, _r: &Run) -> bool {
        false
    }
    fn event(&mut self, _cx: &mut Cx, _name: &str, _with: &Value) {}
    /// An area follows another one from now on, or something else is chosen in that one. Only for kinds of areas that say what
    /// they take (`AreaKind::takes`).
    fn follow(&mut self, _cx: &mut Cx, _area: Area, _what: &Follow) {}
    /// Brings things of one of the app's types ([`crate::explore::ItemType`]), as long as somebody looks for them, in an area of the
    /// app or anywhere else. It is asked for each thing that is wanted whenever the app has done something: after its views, an
    /// event, or a beat. Nothing of the app needs to be open.
    fn bring(&mut self, _cx: &mut Cx, _b: &mut Bring) {}
    /// Somebody did something with things of the app that are shown elsewhere: opened one, chose an action of its type, or gave an
    /// info that can be changed another value.
    fn did(&mut self, _cx: &mut Cx, _what: crate::explore::Did) {}
    /// What it does while nobody looks: reminders, and the contexts that hold wherever somebody is (`cx.context`), which
    /// the core then knows. It is called when the app has started, after an event or a command, after `cx.beat()`, and once
    /// the seconds have passed that it gave the last time.
    fn beat(&mut self, _cx: &mut Cx) -> Option<f64> {
        None
    }
    /// What the core does for the app, also while the app doesn't run: an app is ended some minutes after the last thing of it was
    /// closed. It is asked for after each `beat`. None: that isn't known yet, and what it gave last goes on.
    fn meanwhile(&mut self, _cx: &mut Cx) -> Option<Meanwhile> {
        Some(Meanwhile::default())
    }
}

/// What comes in.
enum In {
    /// From the core: these are counted.
    Said(To),
    /// An answer. Whoever asked has got it already: it is only counted.
    Answered,
    /// From a thread of the app's own.
    Own(To),
    Wake,
}

#[derive(Default)]
struct Shown {
    on: bool,
    seen: Seen,
    keep: Keep,
    due: Option<Instant>,
    /// What the core has of it.
    sent: Option<(Node, Vec<String>)>,
}

type Tell = Arc<dyn Fn(Back) + Send + Sync>;

struct Runner {
    app: Box<dyn App>,
    cx: Cx,
    tell: Tell,
    parts: BTreeMap<(Area, Part), Shown>,
    /// What each area is saved with.
    saved: BTreeMap<Area, Value>,
    data: Data,
    holds: BTreeSet<String>,
    known: BTreeSet<String>,
    left: Option<Meanwhile>,
    brings: Vec<Bring>,
    began: Instant,
    n: u64,
}

fn after(s: f64) -> Instant {
    Instant::now() + Duration::from_secs_f64(s.clamp(0.0, 86_400.0))
}

impl Runner {
    fn run(mut self, get: Receiver<In>) {
        let mut beat: Option<Instant> = None;
        let mut on = true;
        while on {
            let due = self.parts.values().filter(|p| p.on).filter_map(|p| p.due).chain(beat).min();
            let first = match due.map(|d| get.recv_timeout(d.saturating_duration_since(Instant::now()))) {
                Some(Err(RecvTimeoutError::Timeout)) => None,
                Some(Ok(m)) => Some(m),
                Some(Err(RecvTimeoutError::Disconnected)) => break,
                None => match get.recv() {
                    Ok(m) => Some(m),
                    Err(_) => break,
                },
            };
            // Answers alone are no reason to describe everything anew: a view that asks for something each time would never rest.
            let (mut only, mut next, mut news) = (first.is_some(), first, false);
            while let Some(m) = next {
                let m = match m {
                    In::Answered => {
                        self.n += 1;
                        next = get.try_recv().ok();
                        continue;
                    }
                    In::Said(m) => {
                        self.n += 1;
                        m
                    }
                    In::Own(m) => m,
                    In::Wake => To::Unknown,
                };
                only = false;
                news |= matches!(m, To::Hello { .. } | To::Event { .. } | To::Run(_) | To::Wanted { .. });
                on = self.take(m);
                if !on {
                    break;
                }
                next = get.try_recv().ok();
            }
            if only {
                (self.tell)(Back::Seen { n: self.n });
                continue;
            }
            let mut due = news || self.cx.due || beat.is_some_and(|d| d <= Instant::now());
            // Once more if a view has changed what the beat goes by. One that says so each time doesn't go on for ever.
            for _ in 0..2 {
                if on && due {
                    beat = self.beat();
                }
                self.settle(on);
                due = on && self.cx.due;
                if !due {
                    break;
                }
            }
        }
        if !self.known.is_empty() {
            let _ = self.cx.call("say-contexts", json!({ "contexts": [] }));
        }
    }

    fn wire(&self) -> std::sync::MutexGuard<'_, crate::explore::Wire> {
        self.cx.wire.lock().unwrap()
    }

    fn beat(&mut self) -> Option<Instant> {
        self.cx.contexts.clear();
        self.cx.due = false;
        let next = self.app.beat(&mut self.cx);
        if self.cx.contexts != self.known {
            self.known = std::mem::take(&mut self.cx.contexts);
            let _ = self.cx.call("say-contexts", json!({ "contexts": self.known }));
        }
        // The core hears it at least once: then it knows that the app has started as it is now.
        let m = self.app.meanwhile(&mut self.cx);
        if m.is_some() && m != self.left {
            let _ = self.cx.call("meanwhile", json!(m));
            self.left = m;
        }
        next.map(|s| after(s.max(0.05)))
    }

    /// Does what a message says. False: it was the last one.
    fn take(&mut self, m: To) -> bool {
        match m {
            To::Hello { with, .. } => {
                self.cx.greet(*with);
                self.app.start(&mut self.cx);
            }
            To::Look(l) => self.cx.hello.look = l,
            To::Open(o) => {
                self.app.open(&mut self.cx, o.area, &o.kind, &o.state);
                self.saved.insert(o.area, o.state);
            }
            To::Close { area } => {
                self.app.close(&mut self.cx, area);
                self.parts.retain(|k, _| k.0 != area);
                self.saved.remove(&area);
            }
            To::Show { area, part, seen } => {
                let p = self.parts.entry((area, part)).or_default();
                let size = emath::Vec2::from(seen.size);
                let by = size - p.keep.size;
                // Most of what is in it gets as much wider as the part itself. The core says it where that isn't so.
                p.keep.rooms.values_mut().for_each(|r| *r = [(r[0] + by.x).max(0.0), (r[1] + by.y).max(0.0)]);
                p.keep.size = size;
                p.seen = seen;
                if !std::mem::replace(&mut p.on, true) {
                    p.sent = None;
                }
            }
            To::Hide { area, part } => {
                if let Some(p) = self.parts.get_mut(&(area, part)) {
                    (p.on, p.due, p.keep.over, p.keep.focus, p.keep.writes, p.keep.held) = (false, None, None, None, false, false);
                }
            }
            To::Did { area, part, id, what } => self.did((area, part), id, what),
            To::Drag { load } => self.cx.drag = load,
            To::Run(r) => {
                if !self.app.run(&mut self.cx, &r) {
                    self.wire().outs.push(Back::Run { run: r });
                }
            }
            To::Wanted { all, anew } => {
                let mut had = std::mem::take(&mut self.brings);
                if anew {
                    had.iter_mut().for_each(Bring::anew);
                }
                let one = |w: &Wanted| had.iter().position(|b| b.wanted() == w).map_or_else(|| Bring::new(w.clone()), |i| had.swap_remove(i));
                self.brings = all.iter().map(one).collect();
                self.cx.wanted = all;
            }
            To::Explored { area: 0, did, .. } => did.into_iter().for_each(|d| self.app.did(&mut self.cx, d)),
            To::Explored { area, sight, did } => {
                let mut w = self.wire();
                w.sees(area, *sight);
                w.did.extend(did.into_iter().map(|d| (area, d)));
            }
            To::Event { name, with } => {
                if name == "arrangement" && let Some(a) = with["area"].as_u64() {
                    self.cx.arranged.insert(a as Area, with["ui"].clone());
                }
                self.app.event(&mut self.cx, &name, &with);
            }
            To::Follow { area, what } => self.app.follow(&mut self.cx, area, &what),
            To::Answer { .. } | To::Unknown => (),
            To::Stop => return false,
        }
        true
    }

    fn did(&mut self, at: (Area, Part), id: u64, did: Did) {
        let Some(k) = self.parts.get_mut(&at).map(|p| &mut p.keep) else { return };
        match &did {
            Did::Opened { on } => drop(k.open.insert(id, *on)),
            Did::Room { wide, high } => drop(k.rooms.insert(id, [*wide, *high])),
            Did::Over { at } => match at {
                Some(at) => k.over = Some((id, *at)),
                None if k.over.is_some_and(|o| o.0 == id) => k.over = None,
                None => (),
            },
            Did::Focus { on } => match on {
                true => k.focus = Some(id),
                false if k.focus == Some(id) => k.focus = None,
                false => (),
            },
            Did::Writes { on } => k.writes = *on,
            Did::Set { more, .. } => k.held = *more,
            _ => (),
        }
        // For these the next run is enough: nothing in it asks whether they happened just now.
        if !matches!(did, Did::Room { .. } | Did::Over { .. } | Did::Opened { .. } | Did::Writes { .. } | Did::Unknown) {
            self.view(&at, Some((id, did)));
        }
    }

    /// Lets a part describe itself.
    fn view(&mut self, at: &(Area, Part), did: Option<(u64, Did)>) -> (Node, Vec<String>) {
        let p = self.parts.get_mut(at).expect("a part that is there");
        let mut keep = std::mem::take(&mut p.keep);
        keep.data = std::mem::take(&mut self.data);
        keep.time = self.began.elapsed().as_secs_f64();
        keep.again = None;
        let was = std::mem::take(&mut self.cx.contexts);
        let (app, cx, s) = (&mut self.app, &mut self.cx, &p.seen);
        let v = View { area: at.0, kind: &s.kind, part: &at.1, focus: s.focus, room: s.room, flat: s.flat, eye: s.eye, still: s.still };
        let (node, mut keep) = Ctx::run(crate::ui::Id::new((at.0, &at.1)), keep, did, |ui| app.view(ui, cx, &v));
        self.data = std::mem::take(&mut keep.data);
        p.due = keep.again.map(after);
        p.keep = keep;
        let holds = std::mem::replace(&mut self.cx.contexts, was);
        (node, holds.into_iter().collect())
    }

    /// Sends what has become of it all.
    fn settle(&mut self, on: bool) {
        self.cx.contexts.clear();
        self.cx.shown = self.parts.iter().filter(|p| p.1.on).map(|p| p.0.0).collect();
        let mut views = BTreeMap::new();
        if on && !self.cx.shown.is_empty() {
            self.app.tick(&mut self.cx);
            let all: Vec<(Area, Part)> = self.parts.iter().filter(|p| p.1.on).map(|p| p.0.clone()).collect();
            // One that asks for the next run at once gets it here: with its first one it only found out what there is. And once they
            // have taken up what somebody did with the results, all of them run again.
            let mut all_again = false;
            for round in 0..3 {
                let heard = !self.wire().did.is_empty();
                let mut again = heard;
                for at in &all {
                    if round > 0 && !all_again && self.parts[at].due.is_none_or(|d| d > Instant::now()) {
                        continue;
                    }
                    let new = self.view(at, None);
                    again |= self.parts[at].due.is_some_and(|d| d <= Instant::now());
                    views.insert(at.clone(), new);
                }
                all_again = heard;
                if !again {
                    break;
                }
            }
            self.app.drawn(&mut self.cx);
        }
        // What the views show is found in the index: it gets there before them.
        for b in self.brings.iter_mut().filter(|_| on) {
            self.app.bring(&mut self.cx, b);
            if let Some(m) = b.news() {
                (self.tell)(m);
            }
        }
        // The lists come before the views that show them.
        let outs = std::mem::take(&mut self.wire().outs);
        outs.into_iter().for_each(|m| (self.tell)(m));
        for (at, new) in views {
            let p = self.parts.get_mut(&at).expect("a part that is there");
            if p.sent.as_ref() != Some(&new) {
                // Of what is as it was, only that is said.
                let view = p.sent.as_ref().map_or_else(|| new.0.clone(), |had| new.0.news(&had.0));
                (self.tell)(Back::View { area: at.0, part: at.1, view, holds: new.1.clone() });
                p.sent = Some(new);
            }
        }
        if self.cx.contexts != self.holds {
            self.holds = self.cx.contexts.clone();
            (self.tell)(Back::Holds { all: self.holds.iter().cloned().collect() });
        }
        for (area, was) in &mut self.saved {
            let now = self.app.save(*area);
            if *was != now {
                was.clone_from(&now);
                (self.tell)(Back::Saved { area: *area, state: now });
            }
        }
        for say in std::mem::take(&mut self.cx.says) {
            (self.tell)(Back::Say { say });
        }
        (self.tell)(Back::Seen { n: self.n });
    }
}

// ----- the way between the two -----------------------------------------------------------------------------------------

/// A message as it goes through a pipe or to another thread, without its length.
pub fn pack(m: &impl Serialize) -> Vec<u8> {
    serde_json::to_vec(m).expect("a message can be written")
}

/// None: it is of a kind that isn't known here.
pub fn unpack<T: DeserializeOwned>(b: &[u8]) -> Option<T> {
    serde_json::from_slice(b).ok()
}

pub fn write(w: &mut impl Write, b: &[u8]) -> io::Result<()> {
    w.write_all(&(b.len() as u32).to_le_bytes())?;
    w.write_all(b)?;
    w.flush()
}

pub fn read(r: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut n = [0; 4];
    r.read_exact(&mut n)?;
    let n = u32::from_le_bytes(n) as usize;
    if n > 512 << 20 {
        return Err(io::Error::other("a message that long can't be one"));
    }
    let mut b = vec![0; n];
    r.read_exact(&mut b)?;
    Ok(b)
}

type Answer = Result<Value, String>;
type Waits = Arc<Mutex<HashMap<u64, SyncSender<Answer>>>>;

/// The services of the core, asked for with messages.
struct Far {
    tell: Tell,
    next: AtomicU64,
    waits: Waits,
}

impl Services for Far {
    fn call(&self, what: &str, with: Value) -> Answer {
        let call = self.next.fetch_add(1, SeqCst);
        let (tell, get) = sync_channel(1);
        self.waits.lock().unwrap().insert(call, tell);
        (self.tell)(Back::Call { call, what: what.into(), with });
        let a = get.recv_timeout(Duration::from_secs(5));
        self.waits.lock().unwrap().remove(&call);
        a.unwrap_or_else(|_| Err(format!("No answer to \"{what}\"")))
    }
}

/// An app that doesn't say which contract it needs was made for this one.
fn known(mut m: Manifest) -> Manifest {
    if m.needs == 0 {
        (m.needs, m.since) = (CONTRACT, SINCE.into());
    }
    m
}

/// Runs an app until nobody is there any more. `next` gives what the core says, `send` takes what the app says.
fn go(make: impl FnOnce() -> Box<dyn App>, mut next: impl FnMut() -> Option<Vec<u8>> + Send + 'static, send: impl Fn(Vec<u8>) + Send + Sync + 'static, gone: impl FnOnce() + Send + 'static) {
    let tell: Tell = Arc::new(move |m| send(pack(&m)));
    let app = make();
    let m = known(app.manifest());
    let name = m.name.clone();
    tell(Back::Ready { contract: CONTRACT, manifest: Box::new(m) });
    let waits: Waits = Default::default();
    let far = Far { tell: tell.clone(), next: AtomicU64::new(1), waits: waits.clone() };
    let (to, get): (Sender<In>, _) = channel();
    let (wake, own) = (to.clone(), to.clone());
    std::thread::spawn(move || {
        while let Some(b) = next() {
            // An answer goes to the thread that waits for it, past everything else.
            let m = match unpack(&b).unwrap_or(To::Unknown) {
                To::Answer { call, with, error } => {
                    if let Some(w) = waits.lock().unwrap().remove(&call) {
                        let _ = w.send(error.map_or(Ok(with), Err));
                    }
                    In::Answered
                }
                m => In::Said(m),
            };
            if to.send(m).is_err() {
                return;
            }
        }
        // Umodo is gone. The app gets a moment to save, and nothing that it waits for comes any more.
        let _ = to.send(In::Own(To::Stop));
        waits.lock().unwrap().clear();
        gone();
    });
    let mut cx = Cx::new(&name, Arc::new(far), Waker(Arc::new(move || drop(wake.send(In::Wake)))));
    cx.teller = Teller(Some(Arc::new(move |name, with| drop(own.send(In::Own(To::Event { name: name.into(), with }))))));
    let r = Runner { app, cx, tell, parts: Default::default(), saved: Default::default(), data: Default::default(), holds: Default::default(), known: Default::default(), left: None, brings: vec![], began: Instant::now(), n: 0 };
    r.run(get);
}

/// The main function of an app that is a program of its own.
pub fn serve(make: impl FnOnce() -> Box<dyn App>) {
    if std::env::args().any(|a| a == "--manifest") {
        let mut m = serde_json::to_value(known(make().manifest())).unwrap();
        m["contract"] = CONTRACT.into();
        println!("{}", serde_json::to_string_pretty(&m).unwrap());
        return;
    }
    let out = Mutex::new(io::BufWriter::with_capacity(1 << 20, io::stdout()));
    let mut input = io::BufReader::with_capacity(1 << 20, io::stdin());
    let end = || {
        std::thread::sleep(Duration::from_secs(5));
        std::process::exit(0);
    };
    go(make, move || read(&mut input).ok(), move |b| drop(write(&mut *out.lock().unwrap(), &b)), end);
}

/// The two ends of the way to an app that runs somewhere, for the core.
pub struct Ends {
    pub to: Sender<Vec<u8>>,
    pub from: Receiver<Vec<u8>>,
}

/// Runs an app on a thread of its own, as the same app runs in a program of its own.
pub fn thread(make: impl FnOnce() -> Box<dyn App> + Send + 'static) -> Ends {
    let (to, get) = channel::<Vec<u8>>();
    let (tell, from) = channel::<Vec<u8>>();
    std::thread::Builder::new()
        .name("umodo-app".into())
        .stack_size(8 << 20)
        .spawn(move || {
            let gone = tell.clone();
            let tell = Mutex::new(tell);
            let run = catch_unwind(AssertUnwindSafe(move || go(make, move || get.recv().ok(), move |b| drop(tell.lock().unwrap().send(b)), || ())));
            let why = run.err().map(|e| e.downcast_ref::<String>().cloned().or(e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or("It stopped".into()));
            let _ = gone.send(pack(&Back::Gone { why: why.unwrap_or_default() }));
        })
        .expect("a thread");
    Ends { to, from }
}

/// The things in a view that `f` says something of, those inside of others too.
pub fn find<'a, T>(n: &'a Node, f: &mut impl FnMut(&'a Node) -> Option<T>) -> Option<T> {
    f(n).or_else(|| n.inside.iter().find_map(|n| find(n, f)))
}

impl Node {
    /// The id of the thing that says this. For tests.
    pub fn saying(&self, text: &str) -> Option<u64> {
        find(self, &mut |n| {
            let t = match &n.what {
                What::Btn(b) => &b.text,
                What::Row(r) => &r.text,
                What::Text(t) => &t.text,
                What::Toggle(t) => &t.text,
                What::Nest(t) => &t.title,
                What::Field(t) => &t.faint,
                _ => return None,
            };
            (t == text).then_some(n.id)
        })
    }
}
