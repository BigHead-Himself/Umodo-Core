//! Helpers of apps: programs that go on without them. What can't wait until an app has started, or takes hours in which nobody
//! looks at it, an app leaves to a program of its own, as Mindoo does with the one that records. Then the app can end like any
//! other, and its helper stays.
//!
//! The core starts it as long as the app wants it to be there (`Meanwhile::helper`): of several Umodos that run at once, only the
//! one whose hotkeys work in all programs, so that they don't take it from each other. It comes to the same door as the add-ons of
//! bridges (`local/settings/bridges.json`), and both sides talk in lines of JSON. Its first one is
//! `{"word":"…","helper":"mindoo","takes":["send","cancel"]}`, and from then on
//! - it says `{"contexts":["recording/recodoo"]}`: what holds until it says something else, or is gone;
//! - `{"event":"now","with":{…}}`: for its app, which is started for it. With `"wakes":false` the app only hears it while it runs;
//! - `{"run":"menu","with":{…}}`: a command of its app;
//! - `{"id":7,"call":"remind","with":{…}}`: a service of the core, as its app would call it. With an `id` there is an answer:
//!   `{"id":7,"gives":…}` or `{"id":7,"problem":"…"}`;
//! - `{"ends":true}`: somebody has ended it. It isn't started again then until its app asks for it, or Umodo starts again;
//! - Umodo says `{"run":"send","with":{…}}` for a command that the helper takes. Nobody has to wait for the app then.
//!
//! The app hears the event "helper" when it comes and when it is gone, and the service "helper" says whether it is there.

use crate::core::{Core, core, has_core};
use crate::doos::quiet;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Write};
use std::net::{Shutdown, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use umodo_host::{Args, Run, ToApp};

/// One that is gone, or never came, is started again after this long. Each time that it is in vain, it takes twice as long.
const AGAIN: Duration = Duration::from_secs(30);
const MOST: Duration = Duration::from_secs(600);

struct Link {
    /// Another program can take the place of this one.
    id: u64,
    takes: Vec<String>,
    say: Sender<String>,
    s: TcpStream,
}

#[derive(Default)]
struct State {
    links: BTreeMap<String, Link>,
    /// When each one was started last, or was gone, and how often in vain since it was there.
    starts: BTreeMap<String, (Instant, u32)>,
    /// Those that somebody has ended.
    ended: BTreeSet<String>,
    /// Those that this program has started.
    children: Vec<Child>,
    n: u64,
}

#[derive(Default)]
pub struct Helpers {
    state: Mutex<State>,
    /// For tests: after how long one is started again, instead of what is usual.
    pub again: Mutex<Option<Duration>>,
}

impl Helpers {
    fn hold(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn is_there(&self, app: &str) -> bool {
        self.hold().links.contains_key(app)
    }

    /// The apps whose helpers are there.
    pub fn all(&self) -> Vec<String> {
        self.hold().links.keys().cloned().collect()
    }

    /// Gives a command of an app to its helper. False: there is none that takes it.
    pub(crate) fn hand_over(&self, app: &str, command: &str, with: &Value) -> bool {
        let s = self.hold();
        s.links.get(app).is_some_and(|l| l.takes.iter().any(|t| t == command) && l.say.send(json!({"run": command, "with": with}).to_string()).is_ok())
    }

    /// Nobody listens to it any more.
    pub(crate) fn close(&self, app: &str) {
        if let Some(l) = self.hold().links.get(app) {
            let _ = l.s.shutdown(Shutdown::Both);
        }
    }

    pub(crate) fn end(&self) {
        self.hold().links.values().for_each(|l| drop(l.s.shutdown(Shutdown::Both)));
    }
}

impl Core {
    /// Starts those helpers that aren't there. `wants`: the apps that want one, and what it is started with.
    pub(crate) fn look_after_helpers(&self, wants: Vec<(String, Vec<String>)>) {
        let again = self.helpers.again.lock().unwrap().unwrap_or(AGAIN);
        let due: Vec<_> = {
            let mut s = self.helpers.hold();
            s.children.retain_mut(|c| matches!(c.try_wait(), Ok(None)));
            if !self.settings.is_on("umodo", "hotkeys-on") {
                return;
            }
            wants.into_iter().filter(|(app, _)| !s.links.contains_key(app) && !s.ended.contains(app) && s.starts.get(app).is_none_or(|(at, n)| at.elapsed() >= (again * 2u32.pow((*n).min(5))).min(MOST))).collect()
        };
        for (app, words) in due {
            if let Err(e) = self.start_helper(&app, &words) {
                eprintln!("the helper of {app}: {e}");
            }
        }
    }

    /// Starts the helper of an app. It says by itself when it is there.
    pub(crate) fn start_helper(&self, app: &str, words: &[String]) -> Result<(), String> {
        {
            let mut s = self.helpers.hold();
            s.ended.remove(app);
            let n = s.starts.get(app).map_or(0, |x| x.1 + 1);
            s.starts.insert(app.into(), (Instant::now(), n));
        }
        self.may(app, "run")?;
        let door: Map<String, Value> = [("door".to_string(), json!(self.home.local("settings").join("bridges.json").to_string_lossy()))].into_iter().collect();
        let words: Vec<String> = words.iter().map(|w| metalcore::files::fill(w, &door)).collect();
        let (program, with) = words.split_first().ok_or("It isn't said which program it is")?;
        let mut c = Command::new(program);
        c.args(with).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        // It can outlive the folder that Umodo runs in, which is another one for each version.
        if let Some(d) = Path::new(program).parent().filter(|d| d.is_dir()) {
            c.current_dir(d);
        }
        quiet(&mut c);
        #[cfg(windows)]
        crate::os::win::keep_own_lines();
        let child = c.spawn().map_err(|e| format!("{program} can't be started: {e}"))?;
        self.helpers.hold().children.push(child);
        Ok(())
    }

    /// Tells an app something that its helper has said. It is started for it if it is to be.
    fn tell_from_helper(self: &Arc<Core>, app: &str, m: ToApp, wakes: bool) {
        let (c, app) = (self.clone(), app.to_string());
        self.window(move |s| {
            let runs = s.apps.running.contains_key(&app);
            if runs || wakes {
                if !runs {
                    c.whiles.begins(&app);
                }
                s.apps.say(&app, m);
            }
            // There is nothing to see of it before the app says so.
            s.unseen = true;
        });
    }

    fn say_helper(self: &Arc<Core>, app: &str, there: bool) {
        self.tell_from_helper(app, ToApp::Event { name: "helper".into(), with: json!({"there": there}) }, false);
    }
}

/// One has come to the door and knows the word. `first`: what it said there.
pub(crate) fn meet(s: TcpStream, r: BufReader<TcpStream>, app: &str, first: &Value) -> std::io::Result<()> {
    // Without its app there is nothing that it could help with.
    let Some(core) = has_core().then(core).filter(|c| c.app(app).is_some()) else { return Ok(()) };
    let takes = first["takes"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
    let (say, lines) = channel::<String>();
    let mut w = s.try_clone()?;
    // One that doesn't read what it is told keeps nobody waiting.
    std::thread::spawn(move || {
        for l in lines {
            if writeln!(w, "{l}").is_err() {
                break;
            }
        }
        let _ = w.shutdown(Shutdown::Both);
    });
    let id = {
        let mut h = core.helpers.hold();
        h.n += 1;
        let id = h.n;
        h.starts.remove(app);
        h.ended.remove(app);
        if let Some(old) = h.links.insert(app.into(), Link { id, takes, say: say.clone(), s }) {
            let _ = old.s.shutdown(Shutdown::Both);
        }
        id
    };
    // What the one before has said doesn't hold any more.
    core.say(&said(app), vec![]);
    core.say_helper(app, true);
    for l in r.lines().map_while(Result::ok) {
        if core.helpers.hold().links.get(app).is_none_or(|l| l.id != id) {
            return Ok(());
        }
        hear(core, app, &l, &say);
    }
    {
        let mut h = core.helpers.hold();
        if h.links.get(app).is_none_or(|l| l.id != id) {
            // Another one has taken its place.
            return Ok(());
        }
        h.links.remove(app);
        h.starts.insert(app.into(), (Instant::now(), 0));
    }
    core.say(&said(app), vec![]);
    core.say_helper(app, false);
    Ok(())
}

/// Whose contexts they are: not those that the app says itself.
fn said(app: &str) -> String {
    format!("{app}, its helper")
}

fn hear(core: &Arc<Core>, app: &str, line: &str, say: &Sender<String>) {
    let Ok(v) = serde_json::from_str::<Value>(line) else { return };
    if v["ends"] == true {
        core.helpers.hold().ended.insert(app.into());
    }
    if let Some(l) = v["contexts"].as_array() {
        core.say(&said(app), l.iter().filter_map(Value::as_str).map(|c| if c.contains(':') { c.to_string() } else { format!("{app}:{c}") }).collect());
    }
    if let Some(what) = v["call"].as_str() {
        let a = crate::services::call(core, app, what, v["with"].clone());
        if let Some(id) = v.get("id") {
            let _ = say.send(match a { Ok(g) => json!({"id": id, "gives": g}), Err(e) => json!({"id": id, "problem": e}) }.to_string());
        }
    }
    if let Some(e) = v["event"].as_str() {
        core.tell_from_helper(app, ToApp::Event { name: e.into(), with: v["with"].clone() }, v["wakes"] != false);
    }
    if let Some(c) = v["run"].as_str() {
        core.tell_from_helper(app, ToApp::Run(Run { command: c.into(), args: Args(v["with"].clone()), area: None }), true);
    }
}
