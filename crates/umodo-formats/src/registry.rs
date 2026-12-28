//! All types of files: what they are called, which files have them, and how to check one.

use crate::doc::{Access, File, Format, Lined, Lines, NotRead, read_type};
use crate::json;
use crate::schema::{self, Grade, Problem};
use crate::types::{canvas, common::Head, doo, draw, info, look, media, menu, own, text, track, work};
use serde_json::Value;
use std::sync::LazyLock;

/// What a file is to the people who see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// They open, move, share and delete it as one thing.
    Item,
    /// It belongs to the file that it is named after, `song.mp3.jinfo`, or to its folder, `_.jinfo`.
    Companion,
    Both,
    /// Only Umodo reads and writes it.
    Own,
    /// Programs send it to each other. It can also be saved.
    Message,
}

pub struct Type {
    /// "menu" in "menu/1".
    pub name: &'static str,
    /// What it was called before. Files that still say so are read.
    pub was: Option<&'static str>,
    pub version: u32,
    pub title: &'static str,
    /// The extension, without the dot. None for files that have a fixed name.
    pub ext: Option<&'static str>,
    /// The fixed name, or where such files are.
    pub file: Option<&'static str>,
    pub role: Role,
    /// Who uses it the most.
    pub app: &'static str,
    /// One JSON object per line.
    pub lines: bool,
    pub about: &'static str,
    /// The schema of the file, or of its first line.
    pub schema: &'static LazyLock<Value>,
    /// The schema of the other lines.
    pub line_schema: Option<&'static LazyLock<Value>>,
    check: fn(&str) -> Result<Checked, NotRead>,
    tidy: fn(&str) -> Result<String, NotRead>,
}

struct Checked {
    access: Access,
    problems: Vec<Problem>,
}

/// What there is to say about a file.
pub struct Report {
    pub kind: Option<&'static Type>,
    pub access: Access,
    pub problems: Vec<Problem>,
}

impl Report {
    pub fn good(&self) -> bool {
        self.kind.is_some() && !self.problems.iter().any(|p| p.grade == Grade::Wrong)
    }
}

macro_rules! heads {
    ($($t:ty: $name:literal $(was $was:literal)?, $head:expr, $check:expr;)*) => {$(
        impl Format for $t {
            const TYPE: &'static str = $name;
            $(const WAS: Option<&'static str> = Some($was);)?
            fn head(&self) -> &Head { let f: fn(&$t) -> &Head = $head; f(self) }
            fn problems(&self, out: &mut Vec<Problem>) { let f: fn(&$t, &mut Vec<Problem>) = $check; f(self, out) }
        }
    )*};
}

heads! {
    menu::Menu: "menu", |m| &m.head, menu::Menu::check;
    menu::Autos: "auto", |m| &m.head, |_, _| {};
    doo::Keys: "keys", |m| &m.head, doo::Keys::check;
    doo::Doo: "doo", |m| &m.head, doo::Doo::check;
    doo::Doos: "doos", |m| &m.head, doo::Doos::check;
    doo::When: "when", |m| &m.head, doo::When::check;
    look::Theme: "look", |m| &m.head, |t, out| t.look.check("", out);
    info::LinkFile: "link", |m| &m.head, |l, out| if l.to.address().is_none() && l.to.item.is_none() && l.to.ids.is_empty() && l.to.hash.is_none() {
        out.push(Problem { grade: Grade::Wrong, at: String::new(), say: "nothing says what the link points to: `file`, `folder`, `item` or `web` is needed".into() });
    };
    info::Jinfo: "jinfo", |m| &m.head, info::Jinfo::check;
    info::Seek: "seek", |m| &m.head, info::Seek::check;
    info::GotHead: "got", |m| &m.head, |_, _| {};
    info::StoreHead: "store", |m| &m.head, |_, _| {};
    work::Work: "work", |m| &m.head, work::Work::check;
    text::Stak: "stak", |m| &m.0.head, |_, _| {};
    text::Boxy: "boxy", |m| &m.0.head, |_, _| {};
    canvas::Canvas: "ican", |m| &m.head, canvas::Canvas::check;
    draw::Drawing: "draw", |m| &m.head, draw::Drawing::check;
    track::TrackHead: "track", |m| &m.head, |_, _| {};
    media::Edit: "cura", |m| &m.head, media::Edit::check;
    media::Kiips: "kiip", |m| &m.head, media::Kiips::check;
    own::Recodoo: "recodoo", |m| &m.0.head, |_, _| {};
    own::Showdoo: "showdoo", |m| &m.0.head, |_, _| {};
    own::Space: "space" was "idek", |m| &m.head, |_, _| {};
    own::Main: "main", |m| &m.head, |_, _| {};
    own::Setup: "setup", |m| &m.head, |_, _| {};
    own::Settings: "settings", |m| &m.head, |_, _| {};
    own::Package: "package", |m| &m.head, |_, _| {};
    own::EntryHead: "entries", |m| &m.head, |_, _| {};
}

impl Lined for text::Stak {
    type Line = text::Line;
    fn line_problems(&self, lines: &[(usize, text::Line)], out: &mut Vec<Problem>) {
        text::check_page(&self.0, lines, false, out);
    }
}
impl Lined for text::Boxy {
    type Line = text::Line;
    fn line_problems(&self, lines: &[(usize, text::Line)], out: &mut Vec<Problem>) {
        text::check_page(&self.0, lines, true, out);
    }
}
impl Lined for info::GotHead {
    type Line = info::Found;
}
impl Lined for info::StoreHead {
    type Line = info::Act;
}
impl Lined for track::TrackHead {
    type Line = track::Record;
    fn line_problems(&self, lines: &[(usize, track::Record)], out: &mut Vec<Problem>) {
        let mut last = None;
        for (n, r) in lines {
            if r.t.micros().is_none() {
                out.push(Problem {
                    grade: Grade::Wrong,
                    at: format!("line {n}/t"),
                    say: "isn't a moment: microseconds since 1970, or a text like 2026-12-26T09:12:03Z".into(),
                });
            }
            if let (Some(a), Some(b)) = (last, r.seq)
                && b <= a
            {
                out.push(Problem { grade: Grade::Odd, at: format!("line {n}/seq"), say: format!("{b} comes after {a}") });
            }
            last = r.seq.or(last);
        }
    }
}
impl Lined for own::EntryHead {
    type Line = own::Entry;
}

fn check_json<T: Format>(text: &str) -> Result<Checked, NotRead> {
    let f = File::<T>::read(text)?;
    let mut problems = f.problems();
    let mut v = crate::doc::read_json::<T>(text).map(|r| r.0).unwrap_or(Value::Null);
    crate::doc::as_meant::<T>(text, &mut v, "", &mut vec![]);
    add(&mut problems, schema::check(&schema_of::<T>(), &v), "");
    // Places are easier to find by their lines.
    for p in problems.iter_mut().filter(|p| p.at.starts_with('/')) {
        if let Some(n) = schema::line_of(text, &p.at) {
            p.at = format!("line {n}, {}", p.at);
        }
    }
    Ok(Checked { access: f.access, problems })
}

fn check_lines<H: Lined>(text: &str) -> Result<Checked, NotRead> {
    let f = Lines::<H>::read(text)?;
    let mut problems = f.problems();
    let (head, line) = (schema_of::<H>(), schema_of::<H::Line>());
    let mut first = true;
    for (n, l) in text.lines().enumerate().filter(|l| !l.1.trim().is_empty()) {
        let Ok(mut v) = json::glance(l) else { continue };
        let s = if first && v.get("umodo").is_some() {
            first = false;
            crate::doc::as_meant::<H>(l, &mut v, "", &mut vec![]);
            &head
        } else {
            crate::doc::as_meant::<H::Line>(l, &mut v, "", &mut vec![]);
            &line
        };
        add(&mut problems, schema::check(s, &v), &format!("line {}", n + 1));
    }
    Ok(Checked { access: f.access, problems })
}

/// What was already said about a place isn't said again.
fn add(to: &mut Vec<Problem>, more: Vec<Problem>, before: &str) {
    for p in more {
        let at = format!("{before}{}", p.at);
        // The same fault is told once. About a key that is missing, the schema says more, because it knows what the key is for.
        if let Some(q) = to.iter_mut().find(|q| q.at == at && p.say.starts_with(&q.say)) {
            q.say = p.say;
        } else if !to.iter().any(|q| q.at == at && (p.grade != Grade::Wrong || p.say.contains(schema::NO_FIT))) {
            to.push(Problem { at, ..p });
        }
    }
}

fn schema_of<T: schemars::JsonSchema>() -> Value {
    schemars::schema_for!(T).to_value()
}

fn tidy_json<T: Format>(text: &str) -> Result<String, NotRead> {
    File::<T>::read(text).map(|f| f.text())
}
fn tidy_lines<H: Lined>(text: &str) -> Result<String, NotRead> {
    Lines::<H>::read(text).map(|f| f.text())
}

macro_rules! types {
    ($($name:literal $title:literal $ext:expr, $file:expr, $role:ident $app:literal $t:ty $(=> $line:ty)?: $about:literal;)*) => {
        pub static TYPES: &[Type] = &[$({
            static HEAD: LazyLock<Value> = LazyLock::new(|| schema::publish::<$t>($name, <$t as Format>::VERSION, $title, $about, types!(@part $($line)?)));
            $(static LINE: LazyLock<Value> = LazyLock::new(|| schema::publish::<$line>($name, <$t as Format>::VERSION, $title, $about, Some("line")));)?
            Type {
                name: $name, was: <$t as Format>::WAS, version: <$t as Format>::VERSION, title: $title, ext: $ext, file: $file, role: Role::$role, app: $app, about: $about,
                lines: types!(@lines $($line)?), schema: &HEAD, line_schema: types!(@schema LINE $($line)?),
                check: types!(@check $t $(, $line)?), tidy: types!(@tidy $t $(, $line)?),
            }
        }),*];
    };
    (@part) => { None };
    (@part $l:ty) => { Some("head") };
    (@lines) => { false };
    (@lines $l:ty) => { true };
    (@schema $s:ident) => { None };
    (@schema $s:ident $l:ty) => { Some(&$s) };
    (@check $t:ty) => { check_json::<$t> };
    (@check $t:ty, $l:ty) => { check_lines::<$t> };
    (@tidy $t:ty) => { tidy_json::<$t> };
    (@tidy $t:ty, $l:ty) => { tidy_lines::<$t> };
}

types! {
    "stak" "Stak" Some("stak"), None, Both "Idex" text::Stak => text::Line: "Text in boxes that belong together, one line per block, read from top to bottom. As `_.stak` it describes the folder that it lies in.";
    "boxy" "Box" Some("boxy"), None, Both "Idex" text::Boxy => text::Line: "One box: text, files and parts of apps. As `budget.xlsx.boxy` it is what is written around that file, and as `_.boxy` what is around the files of its folder.";
    "ican" "Canvas" Some("ican"), None, Companion "Idex" canvas::Canvas: "Where the boxes of a space lie on its canvas, and the lines between them. There is one per space, `_space/idex/_.ican`.";
    "draw" "Drawdoo" Some("draw"), None, Item "Drawdoo" draw::Drawing: "Objects drawn on a screen, a picture, a video or a canvas. It holds all that is needed to draw them, but the pictures and videos.";
    "track" "Track" Some("tcore"), None, Companion "trakore" track::TrackHead => track::Record: "What happened, one line per event. Beside a file, `plan.stak.tcore`, it is the history of that file; in the folder of a device it is what trakore recorded there.";
    "jinfo" "Infos" Some("jinfo"), None, Companion "Umodex" info::Jinfo: "Infos about the file or folder that it is named after, and about many files at once.";
    "link" "Link" Some("ulink"), None, Companion "Umodex" info::LinkFile: "A link to a file, a folder or a page that still works after it was moved or renamed, on every system.";
    "seek" "Search" Some("seek"), None, Item "Explorer" info::Seek: "A saved search: what is searched, which infos are shown, and how.";
    "got" "Results" Some("got"), None, Item "Explorer" info::GotHead => info::Found: "What a search found, one line per result. The first line says which search it was, and when.";
    "work" "Workspace" Some("uwork"), None, Item "Umodo" work::Work: "How windows, apps, areas or panels are arranged, and what is open in them.";
    "menu" "Menu" Some("umenu"), None, Item "Menus" menu::Menu: "A menu: its slots, what they do, where it appears and how it looks.";
    "keys" "Hotkeys" Some("ukeys"), None, Item "Hotkeys" doo::Keys: "A set of hotkeys and hotstrings: the keys, what they run, and when they hold.";
    "when" "Trigger" Some("uwhen"), None, Item "Triggers" doo::When: "Something that runs by itself when something else happens.";
    "doo" "Doo" Some("udoo"), None, Companion "Doos" doo::Doo: "What the code file beside it takes, gives and is good for, so that it can be used as a node, in menus, as an effect and with hotkeys.";
    "doos" "Doo group" Some("udoos"), None, Item "Doos" doo::Doos: "Doos that are wired together and used like one.";
    "look" "Theme" Some("ulook"), None, Item "Themes" look::Theme: "Colors, shapes and fonts. Only what is different from the theme that it starts from.";
    "cura" "Edit" Some("cura"), None, Item "Curator" media::Edit: "An edit of pictures, video and sound: tracks of clips, with their effects, and the prompts that made them. The media stay as they are.";
    "kiip" "Kiips" Some("kiip"), None, Item "Curator, Umofy" media::Kiips: "Parts of videos, music and podcasts that somebody picked, to be played one after the other. Others find the media through their ids on platforms and catalogs.";
    "recodoo" "Recodoo" Some("recodoo"), None, Companion "Mindoo" own::Recodoo: "A recording that an AI works from: which stretch of which tracks it keeps, the recordings beside it, the task and what came of it.";
    "showdoo" "Showdoo" Some("showdoo"), None, Companion "Mindoo" own::Showdoo: "A recording that is made into a video, described in the same way as a recodoo.";
    "auto" "Automenu data" None, None, Message "Menus" menu::Autos: "What an automenu sends each time that it runs: what it found, and if it wants, how that is shown and what it does.";
    "space" "Space" None, Some("_space/id.json"), Own "Umodo" own::Space: "Says that the folder above is a space, and which one.";
    "package" "Package" None, Some("manifest.json"), Own "Umodo" own::Package: "What an app, a plugin, a service or a bridge is, what it brings, and what it wants to be allowed to do.";
    "settings" "Settings" None, Some("setup/settings/<app>/settings.json"), Own "Umodo" own::Settings: "The settings of one app or plugin that are different from how they come.";
    "setup" "Setup" None, Some("setup/setup.json"), Own "Umodo" own::Setup: "The apps, plugins and bridges that a profile uses.";
    "main" "Main folder" None, Some("umodo.json"), Own "Umodo" own::Main: "What this computer runs: its name, the versions, and where the profiles are.";
    "store" "Umodex log" None, Some("umodex/<device>/<year>-<month>.jsonl"), Own "Umodex" info::StoreHead => info::Act: "What was said about items on one device in one month, one line per act. The items are made from all such logs together.";
    "entries" "Entries outside" None, Some("local/os-entries.jsonl"), Own "Umodo" own::EntryHead => own::Entry: "Everything that Umodo wrote outside of its main folder, so that it can be taken away again.";
}

/// The type called `name`.
pub fn by_name(name: &str) -> Option<&'static Type> {
    TYPES.iter().find(|t| t.name == name || t.was == Some(name))
}

/// The type of a file by its name.
pub fn by_file(name: &str) -> Option<&'static Type> {
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name).to_lowercase();
    let ext = name.rsplit_once('.').map(|x| x.1)?;
    TYPES.iter().find(|t| t.ext == Some(ext)).or_else(|| TYPES.iter().find(|t| t.file.is_some_and(|f| f.rsplit('/').next() == Some(&name))))
}

/// The type of a file by what is in it. The first key says it, wherever the file came from and whatever it is called.
pub fn by_text(text: &str) -> Option<&'static Type> {
    let first = |v: &Value| v.get("umodo").and_then(Value::as_str).and_then(read_type).and_then(|t| by_name(t.0));
    let line = text.trim_start_matches('\u{feff}').lines().find(|l| !l.trim().is_empty())?;
    if let Ok(v) = json::glance(line) {
        return first(&v);
    }
    match json::glance(text) {
        Ok(v) => first(&v),
        // Something is wrong in it, but the word is there.
        Err(_) => {
            let (_, rest) = text.split_once("umodo")?;
            let name = rest.trim_start_matches(['"', ':', ' ']).split(['"', ',', '\n']).next()?;
            read_type(name).and_then(|t| by_name(t.0))
        }
    }
}

/// Checks a file. Its name only counts if its content doesn't say what it is.
pub fn check(text: &str, name: Option<&str>) -> Report {
    let Some(kind) = by_text(text).or_else(|| name.and_then(by_file)) else {
        let say = match json::read(text) {
            Err(e) => {
                return Report {
                    kind: None,
                    access: Access::Full,
                    problems: vec![Problem { grade: Grade::Wrong, at: format!("line {}", e.line), say: e.what }],
                };
            }
            Ok((v, _)) => match v.get("umodo").and_then(Value::as_str) {
                Some(t) => {
                    let near = crate::query::words::closest(t.split('/').next().unwrap_or(t), TYPES.iter().map(|t| t.name))
                        .map_or(String::new(), |c| format!("; did you mean {c}?"));
                    format!("Umodo knows no type called \"{t}\"{near}")
                }
                None => format!("the first key should be \"umodo\", with one of these types: {}", TYPES.iter().map(|t| t.name).collect::<Vec<_>>().join(", ")),
            },
        };
        return Report { kind: None, access: Access::Full, problems: vec![Problem { grade: Grade::Wrong, at: String::new(), say }] };
    };
    match (kind.check)(text) {
        Ok(c) => Report { kind: Some(kind), access: c.access, problems: c.problems },
        Err(e) => {
            let at = if let NotRead::Broken(b) = &e { format!("line {}, column {}", b.line, b.column) } else { String::new() };
            let say = if let NotRead::Broken(b) = &e { b.what.clone() } else { e.to_string() };
            Report { kind: Some(kind), access: Access::Full, problems: vec![Problem { grade: Grade::Wrong, at, say }] }
        }
    }
}

/// The file as Umodo writes it: tidy, its small faults put right, everything else as it was.
pub fn tidy(text: &str, name: Option<&str>) -> Result<String, String> {
    let kind = by_text(text).or_else(|| name.and_then(by_file)).ok_or("this isn't a file of Umodo's")?;
    (kind.tidy)(text).map_err(|e| e.to_string())
}
