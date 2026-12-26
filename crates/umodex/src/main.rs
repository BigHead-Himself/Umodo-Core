//! Umodex on the command line: `umodex find "@song rating:>4"`.

use serde_json::{Map, Value as Json, json};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use umodex::results::{Live, Row, Sort};
use umodex::serve::{Server, read_act, row_json};
use umodex::{Setup, Umodex};

const HELP: &str = r##"umodex [options] <command>

  find <search>             lists what fits, e.g. find "@song rating:>4 #live"
  watch <search>            the same, and again whenever it changes
  say <file> <what…>        says something: rating=4  +city=Rome  -city=Oslo  year=  @song  "#live"  "!#old"
  about <file>              what is known about a file
  link <file> [<link>]      writes a link that finds the file again (.ulink)
  open <link>               says where a link leads
  explain <search>          says in words what a search means
  serve                     answers questions, one JSON object per line (see serve.rs)

options
  --profile <folder>        where the logs are (umodex/<device>/…) [~/.umodo]
  --device <name>           the name of this device [the computer's name]
  --root <folder>           only index this folder; can be given several times [all disks]
  --index <folder>          where the file indexes are kept [<profile>/local/index]
  --sort <key> [desc]       name, path, size, modified, created, ext, or any info, e.g. --sort "rating desc"
  --count <n>               at most so many lines [50]
  --json                    lines as JSON
"##;

struct Options {
    profile: PathBuf,
    device: String,
    roots: Vec<String>,
    index: Option<PathBuf>,
    sort: Sort,
    count: usize,
    json: bool,
    rest: Vec<String>,
}

fn options() -> Result<Options, String> {
    let home = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default();
    let name = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).or_else(|_| std::fs::read_to_string("/etc/hostname").map(|s| s.trim().to_string()));
    let clean = |s: &str| s.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect::<String>();
    let mut o = Options { profile: Path::new(&home).join(".umodo"), device: clean(&name.unwrap_or("this".into())), roots: vec![], index: None, sort: Sort::default(), count: 50, json: false, rest: vec![] };
    let mut a = std::env::args().skip(1);
    while let Some(x) = a.next() {
        let mut next = || a.next().ok_or(format!("{x} needs a value"));
        match x.as_str() {
            "--profile" => o.profile = next()?.into(),
            "--device" => o.device = clean(&next()?),
            "--root" => o.roots.push(umodo_formats::address::path_text(&std::path::absolute(next()?).map_err(|e| e.to_string())?)),
            "--index" => o.index = Some(next()?.into()),
            "--sort" => o.sort = Sort::read(&next()?),
            "--count" => o.count = next()?.parse().map_err(|_| "--count needs a number")?,
            "--json" => o.json = true,
            "--help" | "-h" => return Err(HELP.into()),
            _ => {
                o.rest.push(x);
                o.rest.extend(a.by_ref());
            }
        }
    }
    if o.rest.is_empty() { Err(HELP.into()) } else { Ok(o) }
}

fn print(rows: &[Row], total: usize, json: bool) {
    let mut out = std::io::stdout().lock();
    for r in rows {
        let _ = if json {
            writeln!(out, "{}", row_json(r))
        } else {
            let place = r.file.as_ref().map(|f| f.path.trim_end_matches('/').to_string()).or_else(|| r.path.as_ref().map(|p| format!("{p} ({})", if r.missing { "missing" } else { "elsewhere" }))).unwrap_or_else(|| r.title.clone());
            let kind = if r.kind.is_empty() { String::new() } else { format!("  @{}", r.kind) };
            let infos: Vec<String> = r.infos.iter().map(|(k, v)| format!("{k}={}", v.as_str().map_or_else(|| v.to_string(), str::to_string))).collect();
            writeln!(out, "{place}{kind}{}{}", if infos.is_empty() { "" } else { "  " }, infos.join(" "))
        };
    }
    if !json {
        let _ = writeln!(out, "{total} found");
    }
}

/// `rating=4 +city=Rome "#live"`
fn what(words: &[String]) -> Result<Json, String> {
    let mut o = json!({"set": {}, "add": {}, "drop": {}});
    let read = |v: &str| serde_json::from_str::<Json>(v).ok().filter(|v| !v.is_null()).unwrap_or(Json::String(v.into()));
    let mut put = |how: &str, key: &str, v: Json| {
        let m: &mut Map<String, Json> = o[how].as_object_mut().unwrap();
        match m.get_mut(key) {
            Some(Json::Array(l)) => l.push(v),
            _ => drop(m.insert(key.into(), Json::Array(vec![v]))),
        }
    };
    let mut kind = None;
    for w in words {
        if let Some(t) = w.strip_prefix("!#").or_else(|| w.strip_prefix("-#")) {
            put("drop", "tag", t.into());
        } else if let Some(t) = w.strip_prefix('#') {
            put("add", "tag", t.into());
        } else if let Some(k) = w.strip_prefix('@') {
            kind = Some(k.to_string());
        } else {
            let (k, v) = w.split_once('=').ok_or(format!("{w}: this isn't key=value, #tag or @kind"))?;
            match (k.strip_prefix('+'), k.strip_prefix('-')) {
                (Some(k), _) => put("add", k, read(v)),
                (_, Some(k)) => put("drop", k, read(v)),
                _ if v.is_empty() => put("drop", k, Json::Null),
                _ => put("set", k, read(v)),
            }
        }
    }
    // Taking away all values is written as true.
    for v in o["drop"].as_object_mut().unwrap().values_mut() {
        if v.as_array().is_some_and(|l| l.iter().any(Json::is_null)) {
            *v = true.into();
        }
    }
    for how in ["set", "add"] {
        for v in o[how].as_object_mut().unwrap().values_mut() {
            if v.as_array().is_some_and(|l| l.len() == 1) {
                *v = v[0].clone();
            }
        }
    }
    if let Some(k) = kind {
        o["is"] = k.into();
    }
    o.as_object_mut().unwrap().retain(|_, v| v.as_object().is_none_or(|m| !m.is_empty()));
    Ok(o)
}

fn run() -> Result<(), String> {
    let o = options()?;
    let command = o.rest[0].as_str();
    let text = o.rest[1..].join(" ");
    let one = || o.rest.get(1).cloned().ok_or(format!("{command} needs a file"));
    let whole = |p: &str| std::path::absolute(p).map(|p| umodo_formats::address::path_text(&p)).map_err(|e| e.to_string());
    if command == "explain" {
        let s = umodo_formats::query::parse(&text);
        println!("{}", umodo_formats::query::explain(&s, &umodo_formats::time::Now::here()));
        s.hints.iter().for_each(|h| println!("hint: {h:?}"));
        return Ok(());
    }
    if !["find", "watch", "say", "about", "link", "open", "serve"].contains(&command) {
        return Err(format!("{command} isn't a command\n\n{HELP}"));
    }
    let setup = Setup {
        logs: o.profile.join("your-stuff/umodex"),
        device: o.device.clone(),
        files: seekore::seeker::Setup { dir: Some(o.index.clone().unwrap_or_else(|| o.profile.join("local/index"))), roots: o.roots.clone(), ..Default::default() },
    };
    let start = Instant::now();
    let u = Arc::new(Umodex::open(setup, |_| {})?);
    if command != "serve" {
        u.wait(Duration::from_secs(600));
        u.catch_up();
        if !o.json {
            eprintln!("{} files and folders, ready after {} ms", u.files().count(), start.elapsed().as_millis());
        }
    }
    let sort = &o.sort;
    let show = |p: &str| u.row_of(p).map(|r| print(&[r], 1, o.json)).ok_or(format!("there is nothing at {p}"));
    match command {
        "find" => {
            let s = Instant::now();
            let r = u.search(&text, sort);
            let rows = u.files().with(|d| r.rows(&u.state(), d, 0..o.count)).unwrap_or_default();
            let took = s.elapsed();
            print(&rows, r.total(), o.json);
            if !o.json {
                eprintln!("{:.1} ms", took.as_secs_f64() * 1000.0);
            }
        }
        "watch" => {
            let (n, json) = (o.count, o.json);
            let say = move |l: &Live| print(&l.rows(0..n), l.total(), json);
            let l = u.live(&text, sort, say);
            say(&l);
            loop {
                std::thread::park();
            }
        }
        "say" => {
            let p = whole(&one()?)?;
            let mut v = what(&o.rest[2..])?;
            v["file"] = p.clone().into();
            u.say(vec![read_act(&u, &v)?])?;
            show(&p)?;
        }
        "about" => show(&whole(&one()?)?)?,
        "link" => {
            let p = whole(&one()?)?;
            let to = whole(&o.rest.get(2).cloned().unwrap_or(format!("{p}.ulink")))?;
            let t = u.link_to(&p, to.rsplit_once('/').map_or("", |x| x.0))?;
            let mut f = umodo_formats::doc::File::new(umodo_formats::types::info::LinkFile { head: umodo_formats::types::common::Head::new("link", 1), to: t, ..Default::default() });
            f.save(Path::new(&to))?;
            println!("{to}");
        }
        "open" => {
            let p = whole(&one()?)?;
            let f = umodo_formats::doc::File::<umodo_formats::types::info::LinkFile>::load(Path::new(&p)).map_err(|e| e.to_string())?;
            let to = u.follow(&f.data.to, p.rsplit_once('/').map_or("", |x| x.0), &|_: &str| None).ok_or("what it leads to isn't found any more")?;
            println!("{to:?}");
        }
        _ => {
            let mut s = Server::new(u.clone(), |v| {
                let mut out = std::io::stdout().lock();
                let _ = writeln!(out, "{v}").and_then(|_| out.flush());
            });
            for l in std::io::stdin().lock().lines() {
                match l {
                    Ok(l) if l.trim().is_empty() => {}
                    Ok(l) => s.line(&l),
                    Err(_) => break,
                }
            }
        }
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
