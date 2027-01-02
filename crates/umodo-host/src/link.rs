//! The way between the shell and an app: a channel to a thread, or the standard streams of a process.

use crate::app::App;
use crate::host::{Ends, Host};
use crate::pulse::Pulse;
use crate::say::*;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use umodo_sdk::Services;

/// What the shell holds of an app that runs.
pub struct Link {
    to: Box<dyn Fn(ToApp) -> bool>,
    pub from: Receiver<FromApp>,
    child: Option<Child>,
}

impl Link {
    /// False: it is gone.
    pub fn say(&self, m: ToApp) -> bool {
        (self.to)(m)
    }

    /// Ends the app without waiting for it.
    pub fn end(mut self) {
        self.say(ToApp::Stop);
        if let Some(c) = self.child.take() {
            std::thread::spawn(move || wait(c));
        }
    }
}

impl std::ops::Drop for Link {
    fn drop(&mut self) {
        self.say(ToApp::Stop);
        if let Some(c) = self.child.take() {
            wait(c);
        }
    }
}

/// A program that was told to stop gets a moment to save.
fn wait(mut c: Child) {
    for _ in 0..40 {
        if matches!(c.try_wait(), Ok(Some(_))) {
            return;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let _ = c.kill();
    let _ = c.wait();
}

/// Told that an app has said something.
pub type Bell = Arc<dyn Fn() + Send + Sync>;

/// Runs an app on a thread of its own.
pub fn start(name: &str, make: impl FnOnce() -> Box<dyn App> + Send + 'static, services: Arc<dyn Services>, bell: Bell) -> Link {
    let (to, get) = channel::<ToApp>();
    let (tell, from) = channel::<FromApp>();
    let tell = Mutex::new(tell);
    let say: Arc<dyn Fn(FromApp) + Send + Sync> = Arc::new(move |m| {
        let _ = tell.lock().unwrap().send(m);
        bell();
    });
    let (itself, ends, pulse) = (to.clone(), Ends::default(), Pulse::new(name, None));
    let (e, p) = (ends.clone(), pulse.clone());
    let thread = std::thread::Builder::new().name(format!("umodo-{name}")).stack_size(8 << 20);
    thread
        .spawn(move || {
            let gone = say.clone();
            let run = catch_unwind(AssertUnwindSafe(move || {
                Host::new(make(), services, say).itself(itself, e).seen(p).run(get);
            }));
            let why = run.err().map(|e| e.downcast_ref::<String>().cloned().or(e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or("It stopped".into()));
            gone(FromApp::Gone(why.unwrap_or_default()));
        })
        .expect("a thread");
    let to = move |m| {
        ends.comes(&m);
        if matches!(m, ToApp::Stop) {
            pulse.end();
        }
        to.send(m).is_ok()
    };
    Link { to: Box::new(to), from, child: None }
}

fn write<T: Serialize>(w: &mut impl Write, m: &T) -> io::Result<()> {
    let b = postcard::to_stdvec(m).map_err(io::Error::other)?;
    w.write_all(&(b.len() as u32).to_le_bytes())?;
    w.write_all(&b)?;
    w.flush()
}

fn read<T: DeserializeOwned>(r: &mut impl Read) -> io::Result<T> {
    let mut n = [0; 4];
    r.read_exact(&mut n)?;
    let n = u32::from_le_bytes(n) as usize;
    if n > 512 << 20 {
        return Err(io::Error::other("a message that long can't be one"));
    }
    let mut b = vec![0; n];
    r.read_exact(&mut b)?;
    postcard::from_bytes(&b).map_err(io::Error::other)
}

type Answer = Result<Value, String>;

/// The number of the messages between Umodo and its apps. It is another one whenever something in them changes: a
/// program that was made with others can't be understood. `<app> --manifest` says it as "link".
pub const LINK: u32 = {
    let (b, mut n, mut i) = (env!("UMODO_LINK").as_bytes(), 0u32, 0);
    while i < b.len() {
        n = n * 10 + (b[i] - b'0') as u32;
        i += 1;
    }
    n
};

/// The services of the core, asked for over the link.
struct Far {
    say: Arc<dyn Fn(FromApp) + Send + Sync>,
    next: AtomicU64,
    waits: Arc<Mutex<HashMap<u64, SyncSender<Answer>>>>,
}

impl Services for Far {
    fn call(&self, what: &str, with: Value) -> Answer {
        let call = self.next.fetch_add(1, SeqCst);
        let (tell, get) = sync_channel(1);
        self.waits.lock().unwrap().insert(call, tell);
        (self.say)(FromApp::Call { call, what: what.into(), with });
        let a = get.recv_timeout(Duration::from_secs(5));
        self.waits.lock().unwrap().remove(&call);
        a.unwrap_or_else(|_| Err(format!("No answer to \"{what}\"")))
    }
}

/// The main function of an app that is a program of its own.
pub fn serve(make: impl FnOnce() -> Box<dyn App>) {
    if std::env::args().any(|a| a == "--manifest") {
        let mut m = serde_json::to_value(make().manifest()).unwrap();
        m["link"] = LINK.into();
        println!("{}", serde_json::to_string_pretty(&m).unwrap());
        return;
    }
    let out = Mutex::new(io::BufWriter::with_capacity(1 << 20, io::stdout()));
    // Once nobody is there any more, nothing comes in either, and the app ends: see below.
    let say: Arc<dyn Fn(FromApp) + Send + Sync> = Arc::new(move |m| drop(write(&mut *out.lock().unwrap(), &m)));
    let waits: Arc<Mutex<HashMap<u64, SyncSender<Answer>>>> = Default::default();
    let far = Far { say: say.clone(), next: AtomicU64::new(1), waits: waits.clone() };
    let (to, get): (Sender<ToApp>, _) = channel();
    let (itself, ends) = (to.clone(), Ends::default());
    let e = ends.clone();
    std::thread::spawn(move || {
        let mut r = io::BufReader::with_capacity(1 << 20, io::stdin());
        // An answer goes to the thread that waits for it, past everything else.
        while let Ok(m) = read::<ToApp>(&mut r) {
            if let ToApp::Answer { call, with, error } = m {
                if let Some(w) = waits.lock().unwrap().remove(&call) {
                    let _ = w.send(error.map_or(Ok(with), Err));
                }
                continue;
            }
            e.comes(&m);
            if to.send(m).is_err() {
                return;
            }
        }
        // Umodo is gone. The app gets a moment to save, and nothing that it waits for comes any more.
        e.comes(&ToApp::Stop);
        let _ = to.send(ToApp::Stop);
        waits.lock().unwrap().clear();
        std::thread::sleep(Duration::from_secs(5));
        std::process::exit(0);
    });
    Host::new(make(), Arc::new(far), say).itself(itself, ends).run(get);
}

/// Starts an app that is a program of its own. `services` answers what it asks for.
pub fn spawn(name: &str, mut program: Command, services: Arc<dyn Services>, bell: Bell) -> io::Result<Link> {
    program.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        program.creation_flags(0x0800_0000); // no console
    }
    let mut child = program.spawn()?;
    let mut stdin = io::BufWriter::with_capacity(1 << 20, child.stdin.take().expect("its input"));
    let mut stdout = io::BufReader::with_capacity(1 << 20, child.stdout.take().expect("its output"));
    let (to, get) = channel::<ToApp>();
    let (tell, from) = channel();
    // So many pictures it was asked for, and so many of them have come.
    let (pulse, mut drawn) = (Pulse::new(name, Some(child.id())), 0);
    let p = pulse.clone();
    // Writing has a thread of its own: an app that doesn't read can't stop the shell.
    std::thread::spawn(move || {
        let mut asked = 0;
        while let Ok(m) = get.recv() {
            if matches!(m, ToApp::Frame(_)) {
                asked += 1;
                p.given(asked);
            }
            if write(&mut stdin, &m).is_err() {
                return;
            }
        }
    });
    let back = to.clone();
    std::thread::spawn(move || {
        loop {
            match read::<FromApp>(&mut stdout) {
                Ok(FromApp::Call { call, what, with }) => {
                    let (services, back) = (services.clone(), back.clone());
                    // One that takes its time doesn't hold up the pictures.
                    std::thread::spawn(move || {
                        let a = services.call(&what, with);
                        let error = a.as_ref().err().cloned();
                        let _ = back.send(ToApp::Answer { call, with: a.unwrap_or(Value::Null), error });
                    });
                    continue;
                }
                Ok(m) => {
                    if matches!(m, FromApp::Drawn(_)) {
                        drawn += 1;
                        pulse.done(drawn);
                    }
                    if tell.send(m).is_err() {
                        return;
                    }
                }
                Err(e) => {
                    let _ = tell.send(FromApp::Gone(e.to_string()));
                    bell();
                    return;
                }
            }
            bell();
        }
    });
    Ok(Link { to: Box::new(move |m| to.send(m).is_ok()), from, child: Some(child) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::View;
    use umodo_sdk::*;
    use egui::{Event, Rect, Ui, pos2, vec2};
    use serde_json::json;

    struct Double;
    impl Services for Double {
        fn call(&self, what: &str, with: Value) -> Answer {
            if what == "double" { Ok(json!(with.as_i64().unwrap_or(0) * 2)) } else { Err("no".into()) }
        }
    }

    fn frame(n: u64, events: Vec<Event>) -> ToApp {
        let r = Rect::from_min_size(pos2(100.0, 50.0), vec2(200.0, 100.0));
        ToApp::Frame(Frame { window: 1, n, size: vec2(400.0, 300.0), ppp: 1.0, time: n as f64 / 60.0, focused: true, max_texture: 4096, events, places: vec![Place { area: 7, since: 7, kind: "main".into(), part: Part::Main, rect: r, clip: r, focus: true, room: [0.0; 2], alone: false, flat: false, eye: None, still: false }], drag: None, let_go: false, texts: true, vkc0: false })
    }

    #[test]
    fn messages_survive_the_way() {
        let mut b = vec![];
        let m = frame(3, vec![Event::Text("ß".into()), Event::PointerGone]);
        write(&mut b, &m).unwrap();
        let ToApp::Frame(f) = read::<ToApp>(&mut &b[..]).unwrap() else { panic!() };
        assert_eq!((f.n, f.events.len(), f.places.len()), (3, 2, 1));
        let mut b = vec![];
        write(&mut b, &FromApp::Say(Say::Open { app: "idex".into(), kind: "page".into(), how: How::Tab, from: None, state: json!({ "a": [1, null] }) })).unwrap();
        let FromApp::Say(Say::Open { state, .. }) = read(&mut &b[..]).unwrap() else { panic!() };
        assert_eq!(state["a"][0], 1);
    }

    /// What it does while nobody looks: every few milliseconds, and the core hears of its contexts.
    #[test]
    fn it_beats_without_a_window() {
        struct Clock(u32);
        impl App for Clock {
            fn manifest(&self) -> Manifest {
                Manifest { awake: true, ..Manifest::new("clock", "Clock", "clock", 0.0, "") }
            }
            fn view(&mut self, _: &mut Ui, _: &mut Cx, _: &View) {}
            fn beat(&mut self, cx: &mut Cx) -> Option<f64> {
                self.0 += 1;
                cx.context(if self.0 < 3 { "early" } else { "late" });
                if self.0 == 3 {
                    cx.toast("bell", "It is late");
                }
                (self.0 < 4).then_some(0.05)
            }
        }
        #[derive(Default)]
        struct Hears(Mutex<Vec<Value>>);
        impl Services for Hears {
            fn call(&self, what: &str, with: Value) -> Answer {
                assert_eq!(what, "say-contexts");
                self.0.lock().unwrap().push(with["contexts"].clone());
                Ok(Value::Null)
            }
        }
        let core = Arc::new(Hears::default());
        let l = start("clock", || Box::new(Clock(0)), core.clone(), Arc::new(|| ()));
        l.say(ToApp::Hello(Hello::default()));
        let says = |l: &Link| loop {
            if let FromApp::Say(Say::Toast { text, .. }) = l.from.recv_timeout(Duration::from_secs(20)).unwrap() {
                break text;
            }
        };
        assert_eq!(says(&l), "It is late");
        l.say(ToApp::Stop);
        while !matches!(l.from.recv_timeout(Duration::from_secs(20)), Ok(FromApp::Gone(_)) | Err(_)) {}
        assert_eq!(json!(*core.0.lock().unwrap()), json!([["clock:early"], ["clock:late"], []]));
    }

    /// It never finishes a picture, a command or what it does by itself, unless nobody waits for that any more.
    #[test]
    fn what_is_closed_ends() {
        struct Endless;
        impl Endless {
            fn work(&self, cx: &mut Cx, what: &str) {
                cx.toast("hourglass", format!("{what} begins"));
                while !busy::is_over() {
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        }
        impl App for Endless {
            fn manifest(&self) -> Manifest {
                Manifest::new("endless", "Endless", "clock", 0.0, "")
            }
            fn open(&mut self, cx: &mut Cx, area: Area, _: &str, _: &Value) {
                if area == 8 {
                    self.work(cx, "Opening");
                }
            }
            fn close(&mut self, cx: &mut Cx, area: Area) {
                cx.toast("x", format!("{area} closed"));
            }
            fn view(&mut self, _: &mut Ui, cx: &mut Cx, v: &View) {
                if v.area == 7 {
                    self.work(cx, "A picture");
                }
            }
            fn run(&mut self, cx: &mut Cx, _: &Run) -> bool {
                self.work(cx, "A command");
                true
            }
        }
        let l = start("endless", || Box::new(Endless), Arc::new(Double), Arc::new(|| ()));
        let hears = |what: &str| loop {
            match l.from.recv_timeout(Duration::from_secs(20)).unwrap() {
                FromApp::Say(Say::Toast { text, .. }) if text == what => break,
                FromApp::Drawn(d) if d.says.iter().any(|s| matches!(s, Say::Toast { text, .. } if text == what)) => break,
                _ => (),
            }
        };
        let quiet = |ms: u64| std::thread::sleep(Duration::from_millis(ms));
        l.say(ToApp::Hello(Hello::default()));
        let open = |area: Area| l.say(ToApp::Open(Opened { area, kind: "main".into(), state: Value::Null }));
        open(7);
        l.say(frame(1, vec![]));
        quiet(60);
        // Another one that is closed has nothing to do with it.
        l.say(ToApp::Close(9));
        assert!(l.from.try_iter().all(|m| !matches!(m, FromApp::Drawn(_))));
        l.say(ToApp::Close(7));
        hears("A picture begins");
        hears("9 closed");
        hears("7 closed");
        // The same number again, also if it is closed before anybody has come to open it.
        open(8);
        quiet(30);
        l.say(ToApp::Close(8));
        open(8);
        l.say(ToApp::Close(8));
        for what in ["Opening begins", "8 closed", "Opening begins", "8 closed"] {
            hears(what);
        }
        // A command goes on when something is closed, but not when the app is to stop.
        l.say(ToApp::Run(Run { command: "work".into(), ..Default::default() }));
        l.say(ToApp::Close(7));
        quiet(60);
        assert!(!l.from.try_iter().any(|m| matches!(m, FromApp::Say(_))));
        l.say(ToApp::Stop);
        hears("A command begins");
        while !matches!(l.from.recv_timeout(Duration::from_secs(20)), Ok(FromApp::Gone(_)) | Err(_)) {}
    }

    #[test]
    fn a_crash_is_told() {
        struct Bad;
        impl App for Bad {
            fn manifest(&self) -> Manifest {
                Manifest::default()
            }
            fn view(&mut self, _: &mut Ui, _: &mut Cx, _: &View) {
                panic!("on purpose");
            }
        }
        let l = start("bad", || Box::new(Bad), Arc::new(Double), Arc::new(|| ()));
        l.say(ToApp::Hello(Hello::default()));
        l.say(frame(1, vec![]));
        let why = loop {
            if let FromApp::Gone(why) = l.from.recv_timeout(Duration::from_secs(20)).unwrap() {
                break why;
            }
        };
        assert_eq!(why, "on purpose");
    }
}
