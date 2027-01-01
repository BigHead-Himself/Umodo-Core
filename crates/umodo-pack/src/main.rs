//! `umodo-pack <program>… --to <main folder>`: asks an app what it is, and makes the package that Umodo starts it from.

use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use umodo_formats::doc::File;
use umodo_formats::types::own::{Main, Package, Setup, Uses};
use umodo_host::{Manifest, SetBy};

const HELP: &str = "\
umodo-pack <program>… --to <main folder>

Makes a package of an app that is a program of its own, for example of target/release/tracker.exe, and puts it into a main
folder: packages/apps/main/<name>/<version>. Umodo starts it from there. The last older versions of it stay beside it,
and the one that was chosen in Umodo runs until another one is.

<system>=<program>    the same app for another system: linux-x64=tracker, android-arm=libtracker.so
--with <folder>       files that belong to it: its doos, menus and hotkeys are in assets/<kind>
--version <version>   1.0.0, if nothing is said
--user                it isn't one of Umodo's own: packages/apps/users
--by <name>           who made it
";

struct Asked {
    /// The system, and the program for it.
    programs: Vec<(String, PathBuf)>,
    to: PathBuf,
    with: Option<PathBuf>,
    version: String,
    user: bool,
    by: String,
}

fn here() -> String {
    format!("{}-{}", std::env::consts::OS, if std::env::consts::ARCH == "x86_64" { "x64" } else { std::env::consts::ARCH })
}

fn asked() -> Result<Asked, String> {
    let mut a = Asked { programs: vec![], to: PathBuf::new(), with: None, version: "1.0.0".into(), user: false, by: "Umodo".into() };
    let mut l = std::env::args().skip(1);
    while let Some(w) = l.next() {
        let mut next = || l.next().ok_or(format!("{w} needs something after it"));
        match w.as_str() {
            "--to" => a.to = next()?.into(),
            "--with" => a.with = Some(next()?.into()),
            "--version" => a.version = next()?,
            "--by" => a.by = next()?,
            "--user" => a.user = true,
            _ if w.starts_with('-') => return Err(HELP.into()),
            _ => {
                let (system, program) = w.split_once('=').map_or((here(), w.as_str()), |(s, p)| (s.to_string(), p));
                a.programs.push((system, program.into()));
            }
        }
    }
    if a.programs.is_empty() || a.to.as_os_str().is_empty() { Err(HELP.into()) } else { Ok(a) }
}

fn some(s: &str) -> Value {
    if s.is_empty() { Value::Null } else { json!(s) }
}

/// What the package says of itself, from what the app does.
fn manifest(m: &Manifest, a: &Asked, runs: Map<String, Value>) -> Result<Package, String> {
    let brings = |name: &str, title: &str, about: &str, icon: &str| json!({"name": name, "title": some(title), "about": some(about), "icon": some(icon)});
    let settings: Vec<Value> = m.settings.iter().map(|s| {
        let mut v = json!({"input": s.name, "title": s.title, "about": some(&s.about), "default": s.usual, "type": match s.by { SetBy::Switch => "yes-no", SetBy::Number { .. } => "number", SetBy::Choice(_) => "choice", SetBy::Color => "color", SetBy::Text | SetBy::Hotkey => "text" }});
        match &s.by {
            SetBy::Number { min, max, step, unit } => {
                (v["min"], v["max"], v["step"], v["unit"]) = (json!(min), json!(max), json!(step), some(unit));
            }
            SetBy::Choice(l) => v["choices"] = json!(l),
            _ => {}
        }
        v
    }).collect();
    let v = json!({
        "umodo": "package/1", "title": m.title, "about": m.about, "icon": m.icon,
        "package": m.name, "type": "app", "version": a.version, "share": {"by": a.by},
        "runs": runs, "starts": if m.awake { "with-umodo" } else { "when-used" },
        "areas": m.areas.iter().map(|x| brings(&x.name, &x.title, &x.about, &x.icon)).collect::<Vec<_>>(),
        "sections": m.sections.iter().map(|x| brings(&x.name, &x.title, &x.about, &x.icon)).collect::<Vec<_>>(),
        "contexts": m.contexts.iter().map(|x| brings(&x.name, &x.title, &x.about, "")).collect::<Vec<_>>(),
        "doos": m.commands.iter().filter(|c| !c.quiet).map(|x| brings(&x.name, &x.title, &x.about, &x.icon)).collect::<Vec<_>>(),
        "settings": settings,
    });
    serde_json::from_value(without_nulls(v)).map_err(|e| e.to_string())
}

fn without_nulls(v: Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(m.into_iter().filter(|(_, v)| !v.is_null()).map(|(k, v)| (k, without_nulls(v))).collect()),
        Value::Array(l) => Value::Array(l.into_iter().map(without_nulls).collect()),
        v => v,
    }
}

fn copy_all(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let at = to.join(e.file_name());
        if e.path().is_dir() { copy_all(&e.path(), &at)? } else { std::fs::copy(e.path(), at).map(drop)? }
    }
    Ok(())
}

/// The folder of the package.
fn pack(a: &Asked) -> Result<PathBuf, String> {
    let say = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    let own = here();
    let mine = a.programs.iter().find(|p| p.0 == own).or(a.programs.first()).unwrap();
    let out = std::process::Command::new(&mine.1).arg("--manifest").output().map_err(|e| say(&mine.1, e))?;
    let no = |e| format!("{} doesn't say what it is: {e}", mine.1.display());
    let whole: Value = serde_json::from_slice(&out.stdout).map_err(no)?;
    let m: Manifest = serde_json::from_value(whole.clone()).map_err(no)?;
    if m.name.is_empty() {
        return Err(format!("{} has no name", mine.1.display()));
    }
    let up = a.to.join("packages/apps").join(if a.user { "users" } else { "main" }).join(&m.name);
    let half = up.join(".getting");
    let _ = std::fs::remove_dir_all(&half);
    std::fs::create_dir_all(&half).map_err(|e| say(&half, e))?;
    if let Some(w) = &a.with {
        copy_all(w, &half).map_err(|e| say(w, e))?;
    }
    let mut runs = Map::new();
    for (system, p) in &a.programs {
        let name = p.file_name().ok_or("A program has a name")?.to_string_lossy().into_owned();
        let to = half.join("code").join(system);
        std::fs::create_dir_all(&to).map_err(|e| say(&to, e))?;
        std::fs::copy(p, to.join(&name)).map_err(|e| say(p, e))?;
        runs.insert(system.clone(), json!([format!("{{folder}}/code/{system}/{name}")]));
    }
    File::new(manifest(&m, a, runs)?).save(&half.join("manifest.json"))?;
    std::fs::write(half.join("app.json"), serde_json::to_string_pretty(&whole).unwrap()).map_err(|e| say(&half, e))?;
    // What is replaced goes now, and not before: should something be wrong, the one that is there stays.
    let to = up.join(&a.version);
    if to.exists() {
        std::fs::remove_dir_all(&to).map_err(|x| format!("{}. Does Umodo run?", say(&to, x)))?;
    }
    std::fs::rename(&half, &to).map_err(|e| say(&to, e))?;
    let keep = File::<Main>::load(&a.to.join("umodo.json")).ok().and_then(|f| f.data.keep).unwrap_or(3);
    umodo_formats::versions::tidy(&up, &a.version, keep as usize);
    let p = a.to.join("your-stuff/setup/setup.json");
    let mut d = File::<Setup>::load(&p).unwrap_or_else(|_| File::new(Setup { head: umodo_formats::types::common::Head::new("setup", 1), uses: Default::default() }));
    if !d.data.uses.good().any(|u| u.package == m.name) {
        d.data.uses.push(Uses { package: m.name.clone(), ..Default::default() });
        d.save(&p)?;
    }
    Ok(to)
}

fn main() -> ExitCode {
    match asked().and_then(|a| pack(&a)) {
        Ok(p) => {
            println!("{}", p.display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
