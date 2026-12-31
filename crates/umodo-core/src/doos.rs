//! Doos: scripts and programs in any language, each with a file beside it that says what goes in and what comes out.

use crate::home::{Home, files};
use serde_json::{Map, Value, json};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::RwLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use umodo_formats::doc::File;
use umodo_formats::types::doo::{Doo as Doc, Doos as Group, GoodFor, Talks};
use umodo_formats::types::run::{Input, Output};

/// The endings of files that can be run.
pub const RUNS: &[&str] = &["py", "pyw", "ps1", "cmd", "bat", "js", "mjs", "ts", "ahk", "sh", "rb", "lua", "exe", "udoos"];

/// Whether a file can be run, by its ending.
pub fn is_one(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| RUNS.iter().any(|r| r.eq_ignore_ascii_case(e)))
}

#[derive(Clone, Debug, Default)]
pub struct Doo {
    /// Its file's name: "resize.py". What came with a package has the package's name before it.
    pub name: String,
    pub path: PathBuf,
    /// The folder below the doos' folder.
    pub at: String,
    pub title: String,
    pub about: String,
    pub icon: String,
    pub tags: Vec<String>,
    pub good_for: Vec<GoodFor>,
    pub inputs: Vec<Input>,
    pub outputs: Vec<Output>,
    /// From where: empty for somebody's own.
    pub from: String,
    pub doc: Doc,
    /// Another file with the same name was there first.
    pub twice: bool,
    pub trouble: Option<String>,
}

#[derive(Default)]
pub struct Doos {
    pub all: RwLock<Vec<Doo>>,
    pub mark: AtomicU64,
}

/// The file that describes a doo: "resize.py.udoo".
pub fn sidecar(p: &Path) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(".udoo");
    s.into()
}

impl Doo {
    /// Reads what is known about a file that can be run.
    pub fn read(p: &Path, root: &Path, from: &str) -> Doo {
        read(p, root, from)
    }
}

fn read(p: &Path, root: &Path, from: &str) -> Doo {
    let file = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let stem = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let mut d = Doo {
        name: if from.is_empty() || from == "umodo" { file.clone() } else { format!("{from}/{file}") },
        path: p.into(),
        at: p.parent().and_then(|x| x.strip_prefix(root).ok()).map_or(String::new(), |x| x.to_string_lossy().replace('\\', "/")),
        title: metalcore::theme::pretty(&stem),
        icon: icon_of(p).into(),
        from: from.into(),
        ..Default::default()
    };
    if p.extension().is_some_and(|e| e == "udoos") {
        match File::<Group>::load(p) {
            Ok(f) => {
                d.title = f.data.head.title.clone().unwrap_or(d.title);
                d.about = f.data.head.about.clone().unwrap_or_default();
                d.icon = f.data.head.icon.clone().unwrap_or("workflow".into());
                d.tags = f.data.head.tags.clone();
                (d.inputs, d.outputs, d.good_for) = (f.data.inputs.clone(), f.data.outputs.clone(), f.data.good_for.clone());
                (d.doc.good_for, d.doc.metal) = (f.data.good_for, f.data.metal);
            }
            Err(e) => d.trouble = Some(format!("{e:?}")),
        }
        return d;
    }
    let side = sidecar(p);
    if side.exists() {
        match File::<Doc>::load(&side) {
            Ok(f) => {
                let h = &f.data.head;
                d.title = h.title.clone().unwrap_or(d.title);
                d.about = h.about.clone().unwrap_or_default();
                d.icon = h.icon.clone().unwrap_or(d.icon);
                d.tags = h.tags.clone();
                (d.inputs, d.outputs, d.good_for) = (f.data.inputs.clone(), f.data.outputs.clone(), f.data.good_for.clone());
                d.doc = f.data;
            }
            Err(e) => d.trouble = Some(format!("{}: {e:?}", side.file_name().unwrap_or_default().to_string_lossy())),
        }
    }
    d
}

pub fn icon_of(p: &Path) -> &'static str {
    match p.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "py" | "pyw" => "file-code-2",
        "ps1" | "cmd" | "bat" | "sh" => "square-terminal",
        "js" | "mjs" | "ts" => "file-json-2",
        "ahk" => "keyboard",
        "udoos" => "workflow",
        "exe" => "app-window",
        _ => "file-cog",
    }
}

impl Doos {
    pub fn load(&self, h: &Home, without: &[String]) {
        let mut l: Vec<Doo> = vec![];
        for (root, from) in h.all("doos") {
            for p in files(&root, RUNS, without) {
                let mut d = read(&p, &root, &from);
                d.twice = l.iter().any(|x| x.name.eq_ignore_ascii_case(&d.name));
                l.push(d);
            }
        }
        *self.all.write().unwrap() = l;
        self.mark.fetch_add(1, Ordering::Relaxed);
    }

    /// By its name, with or without its ending, or by its path. A path leads to doos that are in none of the folders for them
    /// too, such as those that lie in a space.
    pub fn get(&self, name: &str) -> Option<Doo> {
        let l = self.all.read().unwrap();
        let n = name.trim_start_matches("umodo/");
        let p = Path::new(name);
        l.iter().find(|d| d.name.eq_ignore_ascii_case(n) && !d.twice).or_else(|| l.iter().find(|d| d.name.rsplit_once('.').is_some_and(|x| x.0.eq_ignore_ascii_case(n)))).or_else(|| l.iter().find(|d| d.path == p)).cloned().or_else(|| (p.is_absolute() && is_one(p) && p.is_file()).then(|| read(p, p.parent().unwrap_or(p), "")))
    }

    pub fn mark(&self) -> u64 {
        self.mark.load(Ordering::Relaxed)
    }

    pub fn save(&self, d: &Doo) -> Result<(), String> {
        let p = sidecar(&d.path);
        let mut f = File::<Doc>::load(&p).unwrap_or_else(|_| File::new(Doc { head: umodo_formats::types::common::Head::new("doo", 1), ..Default::default() }));
        f.data = d.doc.clone();
        if f.data.head.umodo.is_empty() {
            f.data.head.umodo = "doo/1".into();
        }
        f.data.head.title = Some(d.title.clone());
        f.data.head.about = Some(d.about.clone()).filter(|a| !a.is_empty());
        f.data.head.icon = Some(d.icon.clone()).filter(|a| !a.is_empty());
        f.data.head.tags = d.tags.clone();
        (f.data.inputs, f.data.outputs, f.data.good_for) = (d.inputs.clone(), d.outputs.clone(), d.good_for.clone());
        f.save(&p).map(|_| ())
    }
}

/// What a run gave.
#[derive(Clone, Debug, Default)]
pub struct Ran {
    pub out: Map<String, Value>,
    /// What it wrote besides.
    pub said: String,
    pub took: Duration,
}

/// Programs that run a file with a certain ending, and whether they are there.
fn program(p: &Path) -> Result<Command, String> {
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let with = |name: &str, args: &[&str]| {
        let mut c = Command::new(name);
        c.args(args).arg(p);
        c
    };
    Ok(match ext.as_str() {
        "py" | "pyw" => with(if cfg!(windows) { "python" } else { "python3" }, &["-X", "utf8"]),
        "ps1" => with("pwsh", &["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"]),
        "cmd" | "bat" => with("cmd", &["/D", "/C"]),
        "js" | "mjs" => with("node", &[]),
        "ts" => with("node", &["--experimental-strip-types", "--no-warnings"]),
        "sh" => with("sh", &[]),
        "rb" => with("ruby", &[]),
        "lua" => with("lua", &[]),
        "ahk" if cfg!(windows) => {
            let exe = ["C:/Program Files/AutoHotkey/v2/AutoHotkey64.exe", "C:/Program Files/AutoHotkey/v2/AutoHotkey.exe"].into_iter().find(|p| Path::new(p).exists()).ok_or("AutoHotkey v2 isn't installed")?;
            with(exe, &["/CP65001", "/ErrorStdOut=UTF-8"])
        }
        _ => Command::new(p),
    })
}

fn text_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        o => o.to_string(),
    }
}

impl Doo {
    /// The given inputs, with the usual values for the rest.
    pub fn with_usual(&self, with: &Map<String, Value>) -> Map<String, Value> {
        let mut all = Map::new();
        for i in &self.inputs {
            if let Some(v) = with.get(&i.input).or(i.value.default.as_ref()) {
                all.insert(i.input.clone(), v.clone());
            }
        }
        for (k, v) in with {
            all.entry(k.clone()).or_insert_with(|| v.clone());
        }
        all
    }

    /// Runs its file. `stop`: ends it early once it says so.
    pub fn run(&self, with: &Map<String, Value>, stop: &dyn Fn() -> bool) -> Result<Ran, String> {
        let all = self.with_usual(with);
        if let Some(i) = self.inputs.iter().find(|i| i.value.needed && all.get(&i.input).is_none_or(Value::is_null)) {
            return Err(format!("\"{}\" is needed", i.value.title.as_deref().unwrap_or(&i.input)));
        }
        let runs = self.doc.runs.clone().unwrap_or_default();
        let sys = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
        let words = runs.on.get(&sys).or(runs.on.get(std::env::consts::OS)).cloned().unwrap_or(runs.command.clone());
        let talks = runs.talks.unwrap_or(Talks::Json);
        let mut c = if words.is_empty() { program(&self.path)? } else {
            let mut m = all.clone();
            m.insert("doo".into(), json!(self.path.to_string_lossy()));
            m.insert("folder".into(), json!(self.path.parent().map_or(String::new(), |p| p.to_string_lossy().into_owned())));
            let w: Vec<String> = words.iter().map(|w| metalcore::files::fill(w, &m)).collect();
            let mut c = Command::new(&w[0]);
            c.args(&w[1..]);
            c
        };
        if talks == Talks::Args {
            for i in &self.inputs {
                c.arg(all.get(&i.input).map_or(String::new(), text_of));
            }
        }
        for (k, v) in &all {
            c.env(env_name(k), text_of(v));
        }
        c.env("PYTHONIOENCODING", "utf-8");
        if let Some(d) = self.path.parent() {
            c.current_dir(d);
        }
        quiet(&mut c);
        let since = Instant::now();
        let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("{} can't be started: {e}", c.get_program().to_string_lossy()))?;
        // Each stream has a thread, so that a doo that writes much before it reads doesn't get stuck.
        let input = serde_json::to_vec(&all).unwrap_or_default();
        let mut stdin = child.stdin.take().unwrap();
        std::thread::spawn(move || {
            let _ = stdin.write_all(&input);
        });
        let read = |mut r: Box<dyn Read + Send>| {
            std::thread::spawn(move || {
                let mut v = vec![];
                let _ = r.read_to_end(&mut v);
                String::from_utf8_lossy(&v).into_owned()
            })
        };
        let (out, err) = (read(Box::new(child.stdout.take().unwrap())), read(Box::new(child.stderr.take().unwrap())));
        let most = runs.within.as_ref().map_or(Duration::from_secs(120), |d| Duration::from_micros(d.micros().unwrap_or(120_000_000).max(0) as u64));
        let status = loop {
            match child.try_wait() {
                Ok(Some(s)) => break s,
                Ok(None) if stop() || since.elapsed() > most => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(if stop() { "It was stopped".into() } else { format!("It took longer than {} s", most.as_secs()) });
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(if since.elapsed().as_millis() < 300 { 3 } else { 20 })),
                Err(e) => return Err(e.to_string()),
            }
        };
        let (out, err) = (out.join().unwrap_or_default(), err.join().unwrap_or_default());
        if !status.success() {
            let last = err.trim().lines().last().unwrap_or(out.trim().lines().last().unwrap_or("")).to_string();
            return Err(if last.is_empty() { format!("It ended with {status}") } else { format!("{last}\n{}", err.trim()) });
        }
        let (out, more) = self.read_out(out.trim());
        Ok(Ran { out, said: [more, err].into_iter().filter(|s| !s.trim().is_empty()).collect::<Vec<_>>().join("\n"), took: since.elapsed() })
    }

    /// The whole of what it printed as JSON, or its last line; otherwise it is the text of its only output.
    fn read_out(&self, s: &str) -> (Map<String, Value>, String) {
        if let Ok(v) = serde_json::from_str::<Value>(s) {
            return (self.as_map(v), String::new());
        }
        if let Some((rest, last)) = s.rsplit_once('\n') && let Ok(v @ (Value::Object(_) | Value::Array(_))) = serde_json::from_str::<Value>(last.trim()) {
            return (self.as_map(v), rest.into());
        }
        if s.is_empty() { (Map::new(), String::new()) } else { (self.as_map(json!(s)), String::new()) }
    }

    fn as_map(&self, v: Value) -> Map<String, Value> {
        match v {
            Value::Object(m) => m,
            v => [(self.outputs.first().map_or("out".to_string(), |o| o.output.clone()), v)].into_iter().collect(),
        }
    }
}

/// "file-path" is UMODO_IN_FILE_PATH.
pub fn env_name(k: &str) -> String {
    format!("UMODO_IN_{}", k.to_uppercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect::<String>())
}

/// No console window flashes up.
pub fn quiet(c: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let _ = c;
}

impl Doo {
    /// What starts it, for programs that keep running.
    pub fn program(&self) -> Result<Command, String> {
        let words = self.doc.runs.clone().unwrap_or_default().command;
        let mut c = if words.is_empty() { program(&self.path)? } else {
            let m: Map<String, Value> = [("doo".to_string(), json!(self.path.to_string_lossy())), ("folder".to_string(), json!(self.path.parent().map_or(String::new(), |p| p.to_string_lossy().into_owned())))].into_iter().collect();
            let w: Vec<String> = words.iter().map(|w| metalcore::files::fill(w, &m)).collect();
            let mut c = Command::new(&w[0]);
            c.args(&w[1..]);
            c
        };
        if let Some(d) = self.path.parent() {
            c.current_dir(d);
        }
        Ok(c)
    }
}
