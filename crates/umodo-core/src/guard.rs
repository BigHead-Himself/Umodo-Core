//! The core watches over Umodo while it runs: it gives memory back that nobody needs any more, and says so when an app has got
//! stuck or when everything together takes too much.

use crate::core::Core;
use crate::os::load;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;
use umodo_host::{Args, pulse};

/// It looks around this often. What takes long is counted in rounds and not by the clock: while a computer sleeps, nobody is
/// stuck.
const ROUND: Duration = Duration::from_secs(1);

// ----- giving memory back ----------------------------------------------------------------------------------------------

/// Memory that programs have freed stays with them, for the next time. So much more than before is worth asking for it.
const MUCH: u64 = 32 << 20;
/// In a round in which its threads work less than this, nobody waits for anything.
const LITTLE: Duration = Duration::from_millis(150);

/// Finds the moments for it: once after something big, when nobody is at work.
struct Spare {
    least: u64,
    worked: Duration,
    quiet: u32,
}

impl Spare {
    /// True: now.
    fn look(&mut self, memory: u64, worked: Duration) -> bool {
        self.quiet = if worked.saturating_sub(self.worked) < LITTLE { self.quiet + 1 } else { 0 };
        self.worked = worked;
        self.least = self.least.min(memory);
        self.quiet >= 2 && memory > self.least + MUCH
    }
}

// ----- apps that are stuck, and too much memory ------------------------------------------------------------------------

/// An app that is at the same thing for so many rounds is stuck.
const LONG: u32 = 5;
/// Whoever wants to wait is asked again after so many.
const AGAIN: u32 = 60;

/// What there is to see of an app in a round.
struct Seen {
    id: u64,
    app: String,
    /// What it is at, see [`umodo_host::Pulse::at`].
    at: Option<u64>,
    /// It was told to stop.
    over: bool,
    /// So much memory its own program takes, if it has one.
    memory: Option<u64>,
    worked: Duration,
}

/// What somebody should hear of.
#[derive(Clone, Debug, PartialEq)]
enum Find {
    /// An app is stuck. It was said before.
    Stuck(String, bool),
    /// It was stopped, and goes on nevertheless.
    Endless(String),
    /// It isn't stuck any more.
    Well(String),
    /// So much memory. Some: one app has more than everything else beside the lists of the index, and how much that is.
    Much(u64, Option<(String, u64)>),
    /// That is over.
    Less,
}

#[derive(Default)]
struct Watch {
    /// What each app was at, and for how many rounds already. It begins anew once it was told to stop.
    at: HashMap<u64, (u64, bool, u32)>,
    stuck: BTreeSet<String>,
    /// How long each has worked until the last round.
    worked: HashMap<u64, Duration>,
    own: Option<u64>,
    /// So much came while an app was at work. "": nobody was.
    took: BTreeMap<String, f64>,
    /// The next time it is said at so much.
    next: u64,
}

impl Watch {
    /// `own` is the memory of this program, without the lists of the index: they belong to nobody, and are as long as there
    /// are files.
    fn look(&mut self, all: &[Seen], own: u64, lists: u64, most: u64) -> Vec<Find> {
        let mut out = vec![];
        let mut stuck = BTreeSet::new();
        let before = std::mem::take(&mut self.at);
        for s in all {
            let Some(at) = s.at else { continue };
            let n = before.get(&s.id).filter(|b| (b.0, b.1) == (at, s.over)).map_or(0, |b| b.2 + 1);
            self.at.insert(s.id, (at, s.over, n));
            if n < LONG {
                continue;
            }
            stuck.insert(s.app.clone());
            if (n - LONG).is_multiple_of(AGAIN) {
                match s.over {
                    true if n == LONG => out.push(Find::Endless(s.app.clone())),
                    true => (),
                    false => out.push(Find::Stuck(s.app.clone(), n > LONG)),
                }
            }
        }
        out.extend(self.stuck.difference(&stuck).cloned().map(Find::Well));
        self.stuck = stuck;

        self.share(all, own);
        let beside = own + all.iter().filter_map(|s| s.memory).sum::<u64>();
        if most > 0 && beside > self.next.max(most) {
            let mut each = self.took.clone();
            for s in all {
                *each.entry(s.app.clone()).or_default() += s.memory.unwrap_or(0) as f64;
            }
            let who = each.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).filter(|x| x.1 > beside as f64 / 2.0 && !x.0.is_empty());
            out.push(Find::Much(beside + lists, who.map(|x| (x.0, x.1 as u64))));
            self.next = beside + beside / 2;
        } else if self.next > 0 && beside < most / 10 * 9 {
            self.next = 0;
            out.push(Find::Less);
        }
        out
    }

    /// Nobody writes down who takes memory in this program. What came in a round came for those who were at work.
    fn share(&mut self, all: &[Seen], own: u64) {
        let before = std::mem::replace(&mut self.worked, all.iter().map(|s| (s.id, s.worked)).collect());
        let Some(was) = self.own.replace(own) else {
            self.took.insert(String::new(), own as f64);
            return;
        };
        if own <= was {
            self.took.values_mut().for_each(|t| *t *= own as f64 / was.max(1) as f64);
            return;
        }
        let l: Vec<(&str, f64)> = all.iter().filter(|s| s.memory.is_none()).map(|s| (s.app.as_str(), s.worked.saturating_sub(before.get(&s.id).copied().unwrap_or_default()).as_secs_f64())).collect();
        let sum: f64 = l.iter().map(|x| x.1).sum();
        let new = (own - was) as f64;
        // A moment of work isn't what it was for.
        if sum < 0.05 {
            *self.took.entry(String::new()).or_default() += new;
            return;
        }
        for (app, t) in l {
            *self.took.entry(app.into()).or_default() += new * t / sum;
        }
    }
}

// ----- the two together ------------------------------------------------------------------------------------------------

struct Guard {
    spare: Spare,
    watch: Watch,
}

impl Guard {
    fn new() -> Guard {
        Guard { spare: Spare { least: u64::MAX, worked: load::worked(), quiet: 0 }, watch: Watch::default() }
    }

    fn round(&mut self, core: &Core) {
        let me = std::process::id();
        let memory = load::memory(me).unwrap_or(0);
        if self.spare.look(memory, load::worked()) {
            load::give_back();
            self.spare.least = load::memory(me).unwrap_or(memory);
        }
        let all: Vec<Seen> = pulse::all().iter().map(|p| Seen { id: p.id, app: p.app.clone(), at: p.at(), over: p.is_over(), memory: p.program.and_then(load::memory), worked: p.worked() }).collect();
        let lists = core.index.memory();
        for f in self.watch.look(&all, memory.saturating_sub(lists), lists, core.most_memory()) {
            core.found(f);
        }
    }
}

impl Core {
    /// Begins to watch, until the core is gone.
    pub fn guard(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        let run = move || {
            let mut g = Guard::new();
            loop {
                std::thread::sleep(ROUND);
                let Some(core) = weak.upgrade() else { return };
                g.round(&core);
            }
        };
        let _ = std::thread::Builder::new().name("umodo-guard".into()).spawn(run);
    }

    /// As it is set, in bytes. 0: it may take whatever it takes.
    fn most_memory(&self) -> u64 {
        (self.settings.get("umodo", "most-memory").as_f64().unwrap_or(0.0) * f64::from(1 << 30)) as u64
    }

    fn found(&self, f: Find) {
        let title = |a: &str| self.app(a).map_or_else(|| a.to_string(), |m| m.title.clone());
        let stop = |a: &str, text: String| (text, "stop-app", json!({ "app": a }));
        let restart = || ("Restart Umodo".to_string(), "restart", Value::Null);
        let wait = |text: &str| (text.to_string(), "", Value::Null);
        match f {
            Find::Well(a) => self.window(move |s| s.unask(&a)),
            Find::Less => self.window(|s| s.unask(MEMORY)),
            Find::Stuck(a, again) => self.ask_about(&a, "hourglass", format!("{} isn't answering", title(&a)), vec![stop(&a, "Stop it".into()), wait("Wait")], again),
            Find::Endless(a) => self.ask_about(&a, "hourglass", format!("{} was stopped, but what it was at goes on. Only a restart ends that", title(&a)), vec![restart(), wait("Leave it")], false),
            Find::Much(n, who) => {
                let gb = |n: u64| format!("{:.1} GB", n as f64 / f64::from(1 << 30));
                let text = format!("Umodo takes {} of memory", gb(n));
                match who {
                    Some((a, its)) => self.ask_about(MEMORY, "memory-stick", format!("{text}, {} of it for {}", gb(its), title(&a)), vec![stop(&a, format!("Stop {}", title(&a))), restart(), wait("Leave it")], true),
                    None => self.ask_about(MEMORY, "memory-stick", text, vec![restart(), wait("Leave it")], true),
                }
            }
        }
    }

    /// Asks about something that goes on, until somebody answers or it is over. `loud`: also as a message of the system if
    /// nobody is at Umodo's windows.
    fn ask_about(&self, about: &str, icon: &str, text: String, buttons: Vec<(String, &str, Value)>, loud: bool) {
        if loud && !self.in_front.load(Ordering::Relaxed) {
            self.message("Umodo", &text);
        }
        let (a, i) = (about.to_string(), icon.to_string());
        let b = buttons.into_iter().map(|(label, command, with)| (label, String::new(), command.to_string(), Args(with))).collect();
        self.window(move |s| s.ask_about(&a, &i, text, b));
    }

    /// What Umodo takes now: its memory, that of the lists of files in it, and its apps.
    pub(crate) fn load(&self) -> Value {
        let apps: Vec<Value> = pulse::all().iter().map(|p| json!({ "app": p.app, "program": p.program, "memory": p.program.and_then(load::memory), "worked": p.worked().as_secs_f64(), "busy": p.at().is_some() })).collect();
        json!({ "memory": load::memory(std::process::id()), "files": self.index.memory(), "worked": load::worked().as_secs_f64(), "apps": apps })
    }
}

/// What a question about it is named, which no app is.
const MEMORY: &str = "memory of everything";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Home, sys::Sys};
    use std::sync::Mutex;
    use std::sync::atomic::AtomicBool;
    use std::sync::mpsc::channel;
    use std::time::Instant;
    use umodo_host::{App, Cx, Hello, Manifest, NoServices, ToApp, View, busy};
    use egui::Ui;
    use umodo_shell::{NoDesk, Shell};

    const MB: u64 = 1 << 20;
    const GB: u64 = 1 << 30;

    #[test]
    fn memory_goes_back_once_after_something_big() {
        let ms = Duration::from_millis;
        let mut s = Spare { least: u64::MAX, worked: ms(0), quiet: 0 };
        // The index is read and a window opens.
        let l = [(100, 900), (600, 2900), (700, 2950), (700, 2960), (700, 2970)];
        assert_eq!(l.map(|(m, w)| s.look(m * MB, ms(w))), [false, false, false, true, true]);
        s.least = 640 * MB;
        // Nothing more comes of it, until much is taken again.
        assert_eq!([(650, 2980), (660, 2990), (680, 9000), (690, 9010), (690, 9020)].map(|(m, w)| s.look(m * MB, ms(w))), [false, false, false, false, true]);
    }

    fn app(id: u64, name: &str, at: Option<u64>) -> Seen {
        Seen { id, app: name.into(), at, over: false, memory: None, worked: Duration::ZERO }
    }

    #[test]
    fn who_stays_at_the_same_thing_is_stuck() {
        let mut w = Watch::default();
        let mut rounds = |n: u32, l: &[Seen]| (0..n).flat_map(|_| w.look(l, 0, 0, 0)).collect::<Vec<_>>();
        // Much to do, one thing after the other.
        for n in 0..20 {
            assert_eq!(rounds(1, &[app(1, "busy", Some(n)), app(2, "idle", None)]), []);
        }
        let stuck = [app(1, "busy", Some(7)), app(2, "idle", None)];
        assert_eq!(rounds(5, &stuck), []);
        assert_eq!(rounds(1, &stuck), [Find::Stuck("busy".into(), false)]);
        assert_eq!(rounds(59, &stuck), []);
        assert_eq!(rounds(2, &stuck), [Find::Stuck("busy".into(), true)]);
        // It goes on after all, and then gets stuck once more.
        assert_eq!(rounds(4, &[app(1, "busy", Some(8))]), [Find::Well("busy".into())]);
        assert_eq!(rounds(2, &[app(1, "busy", Some(8))]), [Find::Stuck("busy".into(), false)]);
        // It is stopped, and starts again, but the thread from before goes on.
        let gone = || Seen { over: true, ..app(1, "busy", Some(8)) };
        assert_eq!(rounds(5, &[gone()]), [Find::Well("busy".into())]);
        assert_eq!(rounds(200, &[gone(), app(3, "busy", None)]), [Find::Endless("busy".into())]);
        assert_eq!(rounds(3, &[app(3, "busy", None)]), [Find::Well("busy".into())]);
    }

    #[test]
    fn who_takes_much_memory() {
        let mut w = Watch::default();
        let at = |a: f32, b: f32, own: u64| [Seen { worked: Duration::from_secs_f32(a), ..app(1, "files", None) }, Seen { worked: Duration::from_secs_f32(b), ..app(2, "notes", None) }, Seen { memory: Some(own), ..app(3, "tracks", None) }];
        // Everything opens, and the lists of files are long: nobody hears of them.
        assert_eq!(w.look(&at(0.0, 0.0, 100 * MB), 524 * MB, 9 * GB, 2 * GB), []);
        assert_eq!(w.look(&at(0.75, 0.25, 100 * MB), 1548 * MB, 9 * GB, 2 * GB), []);
        // One works on, and it grows and grows.
        assert_eq!(w.look(&at(1.75, 0.25, 100 * MB), 2060 * MB, 9 * GB, 2 * GB), [Find::Much(9 * GB + 2160 * MB, Some(("files".into(), 1280 * MB)))]);
        assert_eq!(w.look(&at(2.75, 0.25, 100 * MB), 3 * GB, 9 * GB, 2 * GB), []);
        assert_eq!(w.look(&at(3.75, 0.25, 100 * MB), 4 * GB, 9 * GB, 2 * GB), [Find::Much(13 * GB + 100 * MB, Some(("files".into(), 1280 * MB + 2036 * MB)))]);
        assert_eq!(w.look(&at(4.0, 0.25, 100 * MB), 700 * MB, 9 * GB, 2 * GB), [Find::Less]);
        // The program of an app is known to the byte.
        assert_eq!(w.look(&at(4.0, 0.25, 3 * GB), 700 * MB, 9 * GB, 2 * GB), [Find::Much(9 * GB + 3 * GB + 700 * MB, Some(("tracks".into(), 3 * GB)))]);
        let mut w = Watch::default();
        assert_eq!(w.look(&at(0.0, 0.0, 1200 * MB), GB, 0, 2 * GB), [Find::Much(GB + 1200 * MB, Some(("tracks".into(), 1200 * MB)))]);
        // Nobody has more than all others.
        let mut w = Watch::default();
        assert_eq!(w.look(&at(0.0, 0.0, GB), 1100 * MB, 0, 2 * GB), [Find::Much(GB + 1100 * MB, None)]);
        // It may take what it wants.
        assert_eq!(Watch::default().look(&at(0.0, 0.0, 90 * GB), GB, 0, 0), []);
    }

    #[derive(Clone, Default)]
    struct Marks {
        begun: Arc<AtomicBool>,
        /// It goes on even when it is told to stop.
        deaf: Arc<AtomicBool>,
        end: Arc<AtomicBool>,
    }

    /// Is at the first thing that it hears of until somebody stops it.
    struct Endless(Marks);

    impl App for Endless {
        fn manifest(&self) -> Manifest {
            Manifest::new("endless", "Endless", "clock", 0.0, "")
        }
        fn view(&mut self, _: &mut Ui, _: &mut Cx, _: &View) {}
        fn event(&mut self, _: &mut Cx, _: &str, _: &Value) {
            self.0.begun.store(true, Ordering::SeqCst);
            while !self.0.end.load(Ordering::SeqCst) && (self.0.deaf.load(Ordering::SeqCst) || !busy::is_over()) {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }

    #[derive(Default)]
    struct Messages(Mutex<Vec<String>>);

    impl Sys for Messages {
        fn notify(&self, _: &str, text: &str) -> bool {
            self.0.lock().unwrap().push(text.into());
            true
        }
    }

    fn until(what: &str, f: impl Fn() -> bool) {
        let since = Instant::now();
        while !f() {
            assert!(since.elapsed() < Duration::from_secs(10), "never came true: {what}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn an_app_that_is_stuck_can_be_stopped() {
        let root = std::env::temp_dir().join(format!("umodo-guard-test-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("umodo.json"), "{\"umodo\":\"main/1\"}").unwrap();
        let (sys, marks) = (Arc::new(Messages::default()), Marks::default());
        let manifest = Endless(marks.clone()).manifest();
        let core = Core::open(Home::open(&root).unwrap(), sys.clone(), vec![manifest.clone()]);
        let (tell, wants) = channel();
        core.listen(move |f| drop(tell.send(f)));
        let mut shell = Shell::new(Hello::default(), Arc::new(|| ()), Arc::new(NoDesk));
        let m = marks.clone();
        shell.install(manifest, Arc::new(move |bell| {
            let m = m.clone();
            Ok(umodo_host::start("endless", move || Box::new(Endless(m)), Arc::new(NoServices), bell))
        }));
        let mut g = Guard::new();
        // So many rounds, and the questions that are there then, with their buttons.
        let mut rounds = |n: u32, shell: &mut Shell| -> Vec<String> {
            (0..n).for_each(|_| g.round(&core));
            wants.try_iter().for_each(|f| f(shell));
            shell.toasts.iter().map(|t| format!("{}: {}", t.text, t.buttons.iter().map(|b| b.0.as_str()).collect::<Vec<_>>().join(", "))).collect()
        };
        let begin = |shell: &mut Shell| {
            marks.begun.store(false, Ordering::SeqCst);
            shell.apps.say("endless", ToApp::Event { name: "go".into(), with: Value::Null });
            until("it has begun", || marks.begun.load(Ordering::SeqCst));
        };
        let press = |shell: &mut Shell| {
            let (_, app, command, with) = shell.toasts[0].buttons[0].clone();
            shell.run(&app, &command, with, None);
        };
        let runs = || pulse::all().iter().any(|p| p.app == "endless");

        begin(&mut shell);
        assert_eq!(rounds(LONG, &mut shell), [""; 0]);
        assert_eq!(rounds(1, &mut shell), ["Endless isn't answering: Stop it, Wait"]);
        // Whoever isn't there hears of it when it goes on, and the question is still one.
        assert!(sys.0.lock().unwrap().is_empty());
        assert_eq!(rounds(AGAIN, &mut shell), ["Endless isn't answering: Stop it, Wait"]);
        assert_eq!(*sys.0.lock().unwrap(), ["Endless isn't answering"]);
        press(&mut shell);
        assert!(shell.apps.gone.contains_key("endless"));
        until("it has ended", || !runs());
        assert_eq!(rounds(1, &mut shell), [""; 0]);

        // One that doesn't look whether it is to end.
        marks.deaf.store(true, Ordering::SeqCst);
        shell.apps.again("endless");
        begin(&mut shell);
        assert_eq!(rounds(LONG + 1, &mut shell).len(), 1);
        press(&mut shell);
        assert_eq!(rounds(LONG + 1, &mut shell), ["Endless was stopped, but what it was at goes on. Only a restart ends that: Restart Umodo, Leave it"]);
        marks.end.store(true, Ordering::SeqCst);
        until("it has ended", || !runs());
        assert_eq!(rounds(1, &mut shell), [""; 0]);
        let _ = std::fs::remove_dir_all(root);
    }
}
