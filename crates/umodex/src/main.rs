//! Umodex on the command line: `umodex find "@song rating:>4"`.

use serde_json::{Map, Value as Json, json};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use umodex::ask::Ask;
use umodex::export;
use umodex::link::To;
use umodex::live::Live;
use umodex::results::{Group, Page, Row};
use umodex::serve::{Server, read_act};
use umodex::{Setup, Umodex};
use umodo_formats::arrange::{By, What};

const HELP: &str = r##"umodex [options] <command>

  find <search>             lists what fits, e.g. find "@song rating:>4 #live"
  watch <search>            the same, and again whenever it changes
  seek <file>               lists what a saved search (.seek) finds
  say <file> <what…>        says something: rating=4  +city=Rome  -city=Oslo  year=  @song  "#live"  "!#old"
  about <file>              what is known about a file
  link <file> [<link>]      writes a link that finds the file again (.ulink)
  open <link>               says where a link leads
  explain <search>          says in words what a search means
  serve                     answers questions, one JSON object per line (see serve.rs)

options
  --profile <folder>        Umodo's folder: the logs are in your-stuff/umodex/<device> [~/.umodo]
  --device <name>           the name of this device [the computer's name]
  --root <folder>           only index this folder; can be given several times [all disks]
  --index <folder>          where the file indexes are kept [<profile>/local/index]
  --inside <search>         looks into these files too, for the artist of a song, the size of a picture or the headings of
                            a note, e.g. --inside "@audio in:C:/Music"; can be given several times [none]
  --sort <keys>             by any infos and formulas, e.g. --sort "rating desc; modified desc" [name]
  --group <keys>            in groups, e.g. --group "genre; year by decade"
  --show <infos>            which infos each line has, e.g. --show "rating; p.album.year; =size / 1mb" [its own]
  --count <n>               at most so many lines [50]
  --as <form>               text, lines (one JSON object per line), json, csv, or got (a .got file) [text]
"##;

struct Options {
    profile: PathBuf,
    device: String,
    roots: Vec<String>,
    index: Option<PathBuf>,
    inside: Vec<String>,
    ask: Ask,
    count: usize,
    form: Form,
    rest: Vec<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Form {
    Text,
    Lines,
    Json,
    Csv,
    Got,
}

/// The whole path of what was typed. `C:` is the disk here, and not the folder that Windows would take it for: the one in
/// which somebody last worked on that disk.
fn whole(p: &str) -> Result<String, String> {
    let disk = cfg!(windows) && p.len() == 2 && p.ends_with(':');
    std::path::absolute(if disk { format!("{p}/") } else { p.into() }).map(|p| umodo_formats::address::path_text(&p)).map_err(|e| e.to_string())
}

fn options() -> Result<Options, String> {
    let home = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default();
    let name = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .or_else(|_| std::fs::read_to_string("/etc/hostname").map(|s| s.trim().to_string()));
    let clean = |s: &str| s.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect::<String>();
    let mut o = Options {
        profile: Path::new(&home).join(".umodo"),
        device: clean(&name.unwrap_or("this".into())),
        roots: vec![],
        index: None,
        inside: vec![],
        ask: Ask::default(),
        count: 50,
        form: Form::Text,
        rest: vec![],
    };
    let mut a = std::env::args().skip(1);
    while let Some(x) = a.next() {
        let mut next = || a.next().ok_or(format!("{x} needs a value"));
        match x.as_str() {
            "--profile" => o.profile = next()?.into(),
            "--device" => o.device = clean(&next()?),
            "--root" => o.roots.push(whole(&next()?)?),
            "--index" => o.index = Some(next()?.into()),
            "--inside" => o.inside.push(next()?),
            "--sort" => o.ask = o.ask.sort(&next()?)?,
            "--group" => o.ask = o.ask.group(&next()?)?,
            "--show" => o.ask = o.ask.show(&next()?)?,
            "--count" => o.count = next()?.parse().map_err(|_| "--count needs a number")?,
            "--as" => {
                o.form = match next()?.as_str() {
                    "text" => Form::Text,
                    "lines" => Form::Lines,
                    "json" => Form::Json,
                    "csv" => Form::Csv,
                    "got" => Form::Got,
                    f => return Err(format!("{f}: --as takes text, lines, json, csv or got")),
                }
            }
            "--help" | "-h" => return Err(HELP.into()),
            _ => {
                o.rest.push(x);
                o.rest.extend(a.by_ref());
            }
        }
    }
    if o.rest.is_empty() { Err(HELP.into()) } else { Ok(o) }
}

fn line(r: &Row) -> String {
    let place = r
        .file
        .as_ref()
        .map(|f| f.path.trim_end_matches('/').to_string())
        .or_else(|| r.path.as_ref().map(|p| format!("{p} ({})", if r.missing { "missing" } else { "elsewhere" })))
        .unwrap_or_else(|| r.title.clone());
    let kind = if r.kind.is_empty() { String::new() } else { format!("  @{}", r.kind) };
    let infos: Vec<String> = r.infos.iter().map(|(k, v)| format!("{k}={}", v.as_str().map_or_else(|| v.to_string(), str::to_string))).collect();
    format!("{place}{kind}{}{}", if infos.is_empty() { "" } else { "  " }, infos.join(" "))
}

/// The headings that stand above this row.
fn headings(l: &[Group], row: usize, depth: usize, out: &mut Vec<String>) {
    let Some(g) = l.iter().find(|g| (g.start..g.start + g.count).contains(&row)) else { return };
    if g.start == row {
        out.push(format!("{} {} ({})", "#".repeat(depth), if g.title.is_empty() { "-" } else { &g.title }, g.count));
    }
    headings(&g.groups, row, depth + 1, out);
}

fn print(ask: &Ask, seek: Option<&str>, p: &Page, form: Form) {
    let mut out = std::io::stdout().lock();
    let _ = match form {
        Form::Lines => p.rows.iter().try_for_each(|r| writeln!(out, "{}", export::row(r))),
        Form::Json => writeln!(out, "{:#}", Json::Object(export::page(p))),
        Form::Csv => write!(out, "{}", export::csv(ask, p)),
        Form::Got => write!(out, "{}", export::got(ask, seek, p)),
        Form::Text => p
            .rows
            .iter()
            .enumerate()
            .try_for_each(|(i, r)| {
                let mut h = vec![];
                headings(&p.groups, i, 1, &mut h);
                h.iter().try_for_each(|h| writeln!(out, "{h}"))?;
                writeln!(out, "{}", line(r))
            })
            .and_then(|_| p.step.map_or(Ok(()), |s| writeln!(out, "in steps of {s}")))
            .and_then(|_| writeln!(out, "{} found", p.total)),
    };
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
    if command == "explain" {
        let s = umodo_formats::query::parse(&text);
        println!("{}", umodo_formats::query::explain(&s, &umodo_formats::time::Now::here()));
        s.hints.iter().for_each(|h| println!("hint: {}", h.say));
        return Ok(());
    }
    if !["find", "watch", "seek", "say", "about", "link", "open", "serve"].contains(&command) {
        return Err(format!("{command} isn't a command\n\n{HELP}"));
    }
    let setup = Setup {
        logs: o.profile.join("your-stuff/umodex"),
        device: o.device.clone(),
        files: seekore::seeker::Setup {
            dir: Some(o.index.clone().unwrap_or_else(|| o.profile.join("local/index"))),
            roots: o.roots.clone(),
            ..Default::default()
        },
        umodo: Some(o.profile.clone()),
        inside: o.inside.clone(),
    };
    let start = Instant::now();
    let u = Arc::new(Umodex::open(setup, |_| {})?);
    if command != "serve" {
        u.wait(Duration::from_secs(600));
        u.catch_up();
        if o.form == Form::Text {
            eprintln!("{} files and folders, ready after {} ms", u.files().count(), start.elapsed().as_millis());
        }
    }
    let show = |p: &str| {
        u.row_of(p).map(|r| print(&o.ask, None, &Page { total: 1, rows: vec![r], ..Default::default() }, o.form)).ok_or(format!("there is nothing at {p}"))
    };
    match command {
        "find" | "seek" => {
            let (mut ask, mut seek) = (o.ask.clone(), None);
            if command == "seek" {
                let p = whole(&one()?)?;
                let s = u.saved(&p)?;
                // What stands on the command line counts more than what is in the file.
                let or = |a: Vec<By>, b: Vec<By>| if a.is_empty() { b } else { a };
                let show: Vec<What> = if ask.show.is_empty() { s.show } else { ask.show };
                ask = Ask { find: s.find, sort: or(ask.sort, s.sort), group: or(ask.group, s.group), show };
                seek = Some(p);
            } else {
                ask.find = text.clone();
            }
            let s = Instant::now();
            let page = u.search(ask.clone(), 0..o.count);
            let took = s.elapsed();
            print(&ask, seek.as_deref(), &page, o.form);
            if o.form == Form::Text {
                umodo_formats::query::parse(&ask.find).hints.iter().for_each(|h| eprintln!("hint: {}", h.say));
                eprintln!("{:.1} ms", took.as_secs_f64() * 1000.0);
            }
        }
        "watch" => {
            let (n, form) = (o.count, o.form);
            let say = move |l: &Live| print(&l.ask, None, &l.page(0..n), form);
            let l = u.live(Ask { find: text, ..o.ask.clone() }, say);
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
            let mut f = umodo_formats::doc::File::new(umodo_formats::types::info::LinkFile {
                head: umodo_formats::types::common::Head::new("link", 1),
                to: t,
                ..Default::default()
            });
            f.save(Path::new(&to))?;
            println!("{to}");
        }
        "open" => {
            let p = whole(&one()?)?;
            let f = umodo_formats::doc::File::<umodo_formats::types::info::LinkFile>::load(Path::new(&p)).map_err(|e| e.to_string())?;
            match u.follow(&f.data.to, p.rsplit_once('/').map_or("", |x| x.0)).ok_or("what it leads to isn't found any more")? {
                To::File { path, .. } => println!("{path}"),
                To::Web(w) => println!("{w}"),
                To::Item(i) => println!("item:{}", umodex::items::id_text(i)),
            }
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
