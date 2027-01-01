//! The file of a page. What it holds decides which one it is: `my-note.boxy`, `budget.xlsx` with `budget.xlsx.boxy` beside it,
//! a folder with `_.boxy` in it, `my-stak.stak`, or a folder with `_.stak` in it.

use crate::md;
use crate::page::{Block, Kind, Page, Sel};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;
use umodo_formats::doc::{Access, Lines, Row};
use umodo_formats::history::{History, page_tree};
use umodo_formats::types::common::Link;
use umodo_formats::types::text::{Boxy, Line, PageHead, Stak};
use umodo_formats::{address, disk};

/// What kind of file a page is in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Form {
    /// Its own file, or none yet: `.boxy`, `.stak`.
    #[default]
    Own,
    Markdown,
    /// Any other text: code, plain text, JSON.
    Code,
    /// A picture, a table, a film: the page shows it, and gets a file beside it as soon as there is something to say.
    Shown,
}

#[derive(Default)]
enum Disk {
    #[default]
    None,
    Stak(Lines<Stak>),
    Boxy(Lines<Boxy>),
    /// Its text as it was read or written last.
    Text(String),
}

/// A page with its file.
#[derive(Default)]
pub struct Doc {
    pub page: Page,
    /// The file that is written. For a folder, `_.stak` or `_.boxy` in it. None: it has never been saved.
    pub path: Option<PathBuf>,
    /// The folder that a new one goes into.
    pub home: PathBuf,
    pub form: Form,
    disk: Disk,
    /// The blocks as they are in a Markdown file.
    was: Vec<Arc<Block>>,
    saved: u64,
    past: History,
    before: Value,
    seen: Option<(SystemTime, u64)>,
    /// The title that its file was named after.
    named: String,
    /// What was in it is in another page now, or in the recycle bin.
    pub dead: bool,
}

fn stamp(p: &Path) -> Option<(SystemTime, u64)> {
    std::fs::metadata(p).ok().and_then(|m| Some((m.modified().ok()?, m.len())))
}

/// Endings of texts that are shown and changed as they are.
pub const TEXTS: &[&str] = &[
    "txt", "log", "json", "jsonl", "yaml", "yml", "toml", "ini", "cfg", "xml", "html", "htm", "css", "scss", "js", "mjs", "cjs", "ts", "tsx", "jsx", "py", "rs", "c", "h", "cpp", "hpp", "cs", "java", "kt", "go",
    "rb", "php", "lua", "sh", "bash", "ps1", "bat", "cmd", "ahk", "sql", "r", "swift", "vue", "svelte", "tex", "bib", "srt", "vtt", "svg", "udoo", "umenu", "uwhen", "ulook", "ukeys", "seek", "uwork", "jinfo", "kiip", "ican",
];

/// The file of the same name with another ending behind it, which says more about it.
fn beside(p: &Path, end: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(".");
    s.push(end);
    s.into()
}

pub fn ending(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// The page that a path stands for: `_.stak` in a folder, the companion of a file.
/// The file of a page that has another form by now: `Trip.boxy` may have become `Trip/_.stak`.
pub fn same_page(p: &Path) -> Option<PathBuf> {
    if p.exists() {
        return Some(p.into());
    }
    if !matches!(ending(p).as_str(), "boxy" | "stak") {
        return None;
    }
    let dir = if p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("_.")) { p.parent()?.parent()? } else { p.parent()? };
    let stem = name_of(p);
    [format!("{stem}.boxy"), format!("{stem}.stak"), format!("{stem}/_.stak"), format!("{stem}/_.boxy")].iter().map(|n| dir.join(n)).find(|p| p.is_file())
}

pub fn page_at(p: &Path) -> PathBuf {
    if p.is_dir() {
        for n in ["_.stak", "_.boxy"] {
            if p.join(n).is_file() {
                return p.join(n);
            }
        }
    }
    if !matches!(ending(p).as_str(), "boxy" | "stak") {
        let mut n = p.file_name().unwrap_or_default().to_os_string();
        n.push(".boxy");
        let beside = p.with_file_name(n);
        if beside.is_file() {
            return beside;
        }
    }
    p.into()
}

/// The name that people see: of the folder for `_.stak`, without its ending.
pub fn name_of(p: &Path) -> String {
    let n = p.file_name().unwrap_or_default().to_string_lossy();
    if matches!(&*n, "_.stak" | "_.boxy") {
        return p.parent().and_then(Path::file_name).unwrap_or_default().to_string_lossy().into();
    }
    let p = Path::new(&*n);
    let stem = p.file_stem().unwrap_or_default().to_string_lossy();
    // budget.xlsx.boxy is the page of budget.xlsx.
    if ending(p) == "boxy" { Path::new(&*stem).file_stem().unwrap_or_default().to_string_lossy().into() } else { stem.into() }
}

/// A name for a file, out of a title or the first words.
pub fn file_name(words: &str) -> Option<String> {
    let mut out = String::new();
    for w in words.split_whitespace().take(8) {
        if out.chars().count() + w.chars().count() > 50 && !out.is_empty() {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.extend(w.chars().filter(|c| !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') && !c.is_control() && *c != crate::flat::OBJECT).take(50));
    }
    let out = out.trim_matches([' ', '.', '#']).to_string();
    (!out.is_empty() && address::bad_name(&out).is_none()).then_some(out)
}

/// A path that nothing has yet: "Name", "Name 2".
pub fn free(dir: &Path, stem: &str, end: &str) -> PathBuf {
    let there = |s: &str| ["", ".boxy", ".stak"].iter().any(|e| dir.join(format!("{s}{e}")).exists()) || dir.join(format!("{s}{end}")).exists();
    let s = std::iter::once(stem.to_string()).chain((2..).map(|n| format!("{stem} {n}"))).find(|s| !there(s)).unwrap();
    dir.join(format!("{s}{end}"))
}

/// Files in the folder of a stak that it doesn't list go at its end, each in a box.
fn strays(p: &Path, h: &PageHead, rows: &mut Vec<Block>) {
    let dir = p.parent().unwrap_or(Path::new(""));
    let mut l: Vec<String> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.path().is_file()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    l.sort_by(|a, b| crate::space::by_name(a, b));
    let there: Vec<String> = rows.iter().filter_map(|b| b.line.file.as_ref().and_then(Link::address)).map(|a| a.trim_start_matches("./").to_lowercase()).collect();
    for n in &l {
        let low = n.to_lowercase();
        if crate::space::is_beside(n, &l) || there.contains(&low) || h.hides.iter().any(|x| x.eq_ignore_ascii_case(n)) || rows.iter().any(|b| b.kind == Kind::Foreign && b.text.text().contains(n.as_str())) {
            continue;
        }
        let mut t = Block::new(Kind::Box, name_of(Path::new(n)).as_str());
        t.line.level = Some(1);
        let mut b = Block::new(Kind::Embed, name_of(Path::new(n)).as_str());
        b.line.file = Some(Link::At(n.clone()));
        rows.extend([t, b]);
    }
}

impl Doc {
    /// A page that isn't in a file yet. It gets one in this folder as soon as something is in it.
    pub fn new(home: &Path) -> Doc {
        let page = Page::new(PageHead::default(), vec![Block::new(Kind::Box, ""), Block::new(Kind::Text, "")]);
        Doc { saved: page.version, page, home: home.into(), ..Default::default() }
    }

    pub fn open(path: &Path) -> Result<Doc, String> {
        let p = page_at(path);
        let end = ending(&p);
        // Texts of many megabytes are for other programs.
        if !matches!(end.as_str(), "stak" | "boxy") && std::fs::metadata(&p).is_ok_and(|m| m.is_file() && m.len() > 2_000_000) {
            return Ok(Doc::shown(&p));
        }
        // A script that says what goes into it and what comes out is there to be run.
        if TEXTS.contains(&end.as_str()) && beside(&p, "udoo").is_file() {
            return Ok(Doc::shown(&p));
        }
        let home = p.parent().map(Path::to_path_buf).unwrap_or_default();
        let mut d = Doc { path: Some(p.clone()), home, seen: stamp(&p), ..Default::default() };
        match end.as_str() {
            "stak" | "boxy" => d.read()?,
            _ if p.is_dir() => return Err("This is a folder without a page in it".into()),
            "md" | "markdown" => d.read()?,
            e if TEXTS.contains(&e) || e.is_empty() && disk::read(&p).is_ok_and(|t| !t.contains('\0')) => d.read()?,
            _ => return Ok(Doc::shown(&p)),
        }
        d.saved = d.page.version;
        d.named = d.page.title();
        Ok(d)
    }

    /// A page around a file that isn't one itself.
    pub fn shown(p: &Path) -> Doc {
        let mut b = Block::new(Kind::Embed, name_of(p).as_str());
        b.line = Line { file: Some(Link::At(p.file_name().unwrap_or_default().to_string_lossy().into())), ..Default::default() };
        let page = Page::new(PageHead::default(), vec![Block::new(Kind::Box, name_of(p).as_str()), b]);
        Doc { path: Some(p.into()), home: p.parent().map(Path::to_path_buf).unwrap_or_default(), form: Form::Shown, seen: stamp(p), saved: page.version, named: page.title(), page, ..Default::default() }
    }

    /// The file that this page is around, if nothing else is in it.
    pub fn around(&self) -> Option<PathBuf> {
        let [t, b] = &self.page.blocks[..] else { return None };
        let p = self.path.as_ref()?;
        let f = p.parent()?.join(b.line.file.as_ref().filter(|_| b.kind == Kind::Embed)?.address()?);
        (self.form == Form::Shown || *p == beside(&f, "boxy") && t.text.text() == name_of(&f)).then_some(f)
    }

    /// Another page takes the place of this one, for all who show it.
    pub fn become_of(&mut self, mut d: Doc) {
        let by = self.page.version + 1;
        let clean = !d.is_changed();
        d.page.version += by;
        if clean {
            d.saved = d.page.version;
        }
        *self = d;
    }

    /// A folder above it has another name now.
    pub fn moved_to(&mut self, was: &Path, now: &Path) {
        for p in self.path.iter_mut().chain([&mut self.home]) {
            if let Ok(r) = p.strip_prefix(was) {
                *p = now.join(r);
            }
        }
    }

    /// What was in it isn't in this file any more.
    pub fn gone(&mut self) {
        let mut d = Doc::new(&self.home.clone());
        d.dead = true;
        self.become_of(d);
    }

    /// Its title was changed since its file got its name.
    pub fn wants_name(&self) -> bool {
        self.form == Form::Own && self.path.is_some() && self.page.blocks.first().is_some_and(|b| b.text.text() != self.named)
    }

    fn read(&mut self) -> Result<(), String> {
        let p = self.path.clone().unwrap();
        let mut page = match ending(&p).as_str() {
            "stak" => {
                let l = Lines::<Stak>::load(&p).map_err(|e| e.to_string())?;
                let head = l.head().0.clone();
                let mut rows: Vec<Block> = l.rows.iter().cloned().map(Block::from_row).collect();
                if p.file_name().is_some_and(|n| n == "_.stak") {
                    strays(&p, &head, &mut rows);
                }
                let mut page = Page::new(head.clone(), self.begin(&head, rows));
                page.locked = if let Access::Look(why) = &l.access { Some(why.clone()) } else { None };
                self.disk = Disk::Stak(l);
                page
            }
            "boxy" => {
                let l = Lines::<Boxy>::load(&p).map_err(|e| e.to_string())?;
                let head = l.head().0.clone();
                let mut page = Page::new(head.clone(), self.begin(&head, l.rows.iter().cloned().map(Block::from_row).collect()));
                page.locked = if let Access::Look(why) = &l.access { Some(why.clone()) } else { None };
                self.disk = Disk::Boxy(l);
                page
            }
            "md" | "markdown" => {
                let t = disk::read(&p)?;
                self.form = Form::Markdown;
                let mut b = md::read(&t);
                b.insert(0, Block::new(Kind::Box, name_of(&p).as_str()));
                if b.len() == 1 {
                    b.push(Block::new(Kind::Text, ""));
                }
                self.disk = Disk::Text(t);
                Page::new(PageHead::default(), b)
            }
            end => {
                let t = disk::read(&p)?;
                self.form = Form::Code;
                let mut c = Block::new(Kind::Code, t.replace("\r\n", "\n").as_str());
                c.line.language = Some(end.to_string()).filter(|e| !e.is_empty());
                self.disk = Disk::Text(t);
                Page::new(PageHead::default(), vec![Block::new(Kind::Box, p.file_name().unwrap_or_default().to_string_lossy().as_ref()), c])
            }
        };
        if page.blocks.len() == 1 {
            let mut b = Block::new(Kind::Text, "");
            b.key = u64::MAX;
            page.blocks.push(Arc::new(b));
        }
        if self.page.blocks.is_empty() { self.page = page } else { self.page.take(page) }
        self.was = self.page.blocks.clone();
        if matches!(self.form, Form::Own) {
            self.before = self.tree();
            self.past = History::load(&p, None).unwrap_or_else(|_| History::new(&p.to_string_lossy(), None));
        }
        Ok(())
    }

    /// The page itself comes first, with its title.
    fn begin(&self, h: &PageHead, mut l: Vec<Block>) -> Vec<Block> {
        let title = h.head.title.clone().unwrap_or_default();
        let mut b = Block::new(Kind::Box, title.as_str());
        (b.line.level, b.line.tint) = (Some(0), h.tint);
        l.insert(0, b);
        l
    }

    fn head(&self) -> PageHead {
        let mut h = self.page.head.clone();
        let t = self.page.title();
        h.head.title = Some(t).filter(|t| !t.is_empty());
        h.tint = self.page.blocks.first().and_then(|b| b.line.tint);
        h
    }

    fn lines(&self) -> Vec<Value> {
        let v = |x: serde_json::Result<Value>| x.unwrap_or(Value::Null);
        let mut out = vec![v(serde_json::to_value(self.head()))];
        out.extend(self.page.blocks.iter().skip(1).map(|b| b.to_row().json()));
        out
    }

    fn tree(&self) -> Value {
        page_tree(&self.lines())
    }

    pub fn is_changed(&self) -> bool {
        self.page.version != self.saved
    }

    /// Whether somebody else has written the file since.
    pub fn is_old(&self) -> bool {
        self.path.as_deref().is_some_and(|p| stamp(p).is_some_and(|s| Some(s) != self.seen))
    }

    /// Takes in what somebody else has written.
    pub fn look_again(&mut self) -> Result<(), String> {
        let p = self.path.clone().ok_or("It has no file yet")?;
        if self.is_changed() {
            return self.save();
        }
        self.seen = stamp(&p);
        if self.form != Form::Shown {
            self.read()?;
        }
        self.saved = self.page.version;
        Ok(())
    }

    /// The folder that its addresses begin at.
    pub fn folder(&self) -> &Path {
        self.path.as_deref().and_then(Path::parent).unwrap_or(&self.home)
    }

    pub fn name(&self) -> Option<String> {
        self.path.as_deref().map(name_of)
    }

    /// Files that belong to it: those that lie beside its file.
    pub fn own_files(&self) -> Vec<String> {
        let dir = self.folder();
        let mut out: Vec<String> = vec![];
        for b in self.page.blocks.iter().filter(|b| b.kind == Kind::Embed) {
            let Some(a) = b.line.file.as_ref().and_then(Link::address) else { continue };
            if !a.contains(['/', '\\', ':']) && dir.join(a).is_file() && !out.iter().any(|o| o == a) {
                out.push(a.into());
            }
        }
        out
    }

    /// Where it belongs, after what is in it.
    fn place(&self) -> Result<PathBuf, String> {
        let stak = self.page.is_stak();
        let own = self.own_files();
        let (dir, stem) = match &self.path {
            None => (self.home.clone(), None),
            Some(p) if matches!(p.file_name().and_then(|n| n.to_str()), Some("_.stak" | "_.boxy")) => (p.parent().and_then(Path::parent).unwrap_or(Path::new("")).to_path_buf(), Some(name_of(p))),
            Some(p) => (p.parent().unwrap_or(Path::new("")).to_path_buf(), Some(name_of(p))),
        };
        let words = || self.page.blocks.iter().filter(|b| b.kind.is_text()).map(|b| if b.kind == Kind::Table { b.cells.iter().flatten().map(|c| c.text()).find(|t| !t.is_empty()).unwrap_or("") } else { b.text.text() }).find_map(file_name);
        // A box without words is called like what is in it.
        let shown = || self.page.blocks.iter().filter(|b| matches!(b.kind, Kind::Embed | Kind::Metal)).find_map(|b| match b.line.file.as_ref().and_then(Link::address) {
            Some(a) => match address::Address::read(a) { address::Address::Item(_) | address::Address::Web(_) => None, a => file_name(&metalcore::theme::pretty(&name_of(Path::new(a.name())))) },
            None => b.line.metal.as_ref().map(|_| "Controls".into()),
        });
        let stem = stem.or_else(|| file_name(&self.page.title())).or_else(words).or_else(shown).unwrap_or_else(|| if stak { "stak 1".into() } else { "box 1".into() });
        let folder = self.path.as_deref().is_some_and(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("_.")));
        let keep = |end: &str| {
            let same = dir.join(format!("{stem}{end}"));
            if self.path.as_deref() == Some(&same) || self.path.is_some() && !same.exists() { same } else { free(&dir, &stem, end) }
        };
        Ok(match (stak, own.len()) {
            (_, n) if n >= if stak { 1 } else { 2 } => {
                let at = if folder { dir.join(&stem) } else { let d = dir.join(&stem); if d.exists() { free(&dir, &stem, "") } else { d } };
                at.join(if stak { "_.stak" } else { "_.boxy" })
            }
            (true, _) => keep(".stak"),
            (false, 1) => dir.join(format!("{}.boxy", own[0])),
            _ => keep(".boxy"),
        })
    }

    /// Writes it down. A page that holds other things than before may become another file.
    pub fn save(&mut self) -> Result<(), String> {
        if self.dead {
            return Ok(());
        }
        if let Some(why) = &self.page.locked {
            return Err(why.clone());
        }
        if self.path.is_none() && self.page.is_empty() {
            return Ok(());
        }
        match self.form {
            Form::Markdown | Form::Code => return self.save_text(),
            Form::Shown if !self.is_changed() => return Ok(()),
            _ => {}
        }
        let to = self.place()?;
        let from = self.path.clone().filter(|_| self.form == Form::Own);
        let moves = from.as_deref().or(self.path.as_deref()).is_some_and(|p| p != to) || self.path.is_none();
        if moves {
            let (old, new) = (self.folder().to_path_buf(), to.parent().unwrap_or(Path::new("")).to_path_buf());
            std::fs::create_dir_all(&new).map_err(|e| format!("The folder {} can't be made: {e}", new.display()))?;
            if old != new {
                let own = self.own_files();
                for (i, f) in own.iter().enumerate() {
                    if let Err(e) = std::fs::rename(old.join(f), new.join(f)) {
                        // All or nothing: what is seen is what is saved.
                        own[..i].iter().for_each(|f| drop(std::fs::rename(new.join(f), old.join(f))));
                        let _ = std::fs::remove_dir(&new);
                        return Err(format!("{f} can't be moved, probably because a program has it open: {e}"));
                    }
                }
                // Its links are said from another folder now.
                self.page.everywhere(|b| crate::space::rebase(b, &old, &new));
            }
        }
        let head = self.head();
        let rows: Vec<Row<Line>> = self.page.blocks.iter().skip(1).filter(|b| !(b.key == u64::MAX && b.text.is_empty())).map(|b| b.to_row()).collect();
        let stak = ending(&to) == "stak";
        // Another kind of file begins anew.
        match &self.disk {
            Disk::Stak(_) if stak => {}
            Disk::Boxy(_) if !stak => {}
            _ if stak => self.disk = Disk::Stak(Lines::new(Stak(PageHead::default()), vec![])),
            _ => self.disk = Disk::Boxy(Lines::new(Boxy(PageHead::default()), vec![])),
        }
        let umodo = if stak { "stak/1" } else { "boxy/1" };
        let after = self.tree();
        if self.past.note(&self.before.clone(), &after, "user", "wrote", "").is_some() {
            self.past.renamed(&to.to_string_lossy());
            // The history goes first, so that the file is never ahead of it.
            if let Some(f) = from.as_deref().filter(|_| moves) {
                let _ = std::fs::rename(History::beside(f), History::beside(&to));
            }
            self.past.save(&to)?;
        }
        macro_rules! write {
            ($l:expr, $h:ident) => {{
                $l.head.data = Some($h(PageHead { head: umodo_formats::types::common::Head { umodo: umodo.into(), ..head.head.clone() }, ..head.clone() }));
                $l.rows = rows;
                let done = $l.save(&to)?;
                (done.joined, $l.rows.clone())
            }};
        }
        let (joined, rows) = match &mut self.disk {
            Disk::Stak(l) => write!(l, Stak),
            Disk::Boxy(l) => write!(l, Boxy),
            _ => unreachable!(),
        };
        if moves && let Some(f) = &from {
            let _ = std::fs::remove_file(f);
            // The folder goes with the last file in it.
            if f.file_name().is_some_and(|n| n.to_string_lossy().starts_with("_.")) {
                let _ = std::fs::remove_dir(f.parent().unwrap_or(Path::new("")));
            }
        }
        self.form = Form::Own;
        self.home = to.parent().map(Path::to_path_buf).unwrap_or_default();
        self.path = Some(to.clone());
        if joined {
            self.read()?;
        } else {
            // From now on, the lines are as they were written.
            let mut rows = rows.into_iter();
            for b in self.page.blocks.iter_mut().skip(1) {
                if b.key == u64::MAX && b.text.is_empty() {
                    continue;
                }
                if let Some(r) = rows.next() {
                    Arc::make_mut(b).row = Some(Arc::new(r));
                }
            }
        }
        self.before = self.tree();
        self.saved = self.page.version;
        self.seen = stamp(&to);
        Ok(())
    }

    fn save_text(&mut self) -> Result<(), String> {
        let p = self.path.clone().ok_or("It has no file yet")?;
        let Disk::Text(was) = &self.disk else { return Err("It was never read".into()) };
        let new = if self.form == Form::Markdown {
            md::write(&self.page.blocks[1..], &self.was)
        } else {
            let t = self.page.blocks.iter().find(|b| b.kind == Kind::Code).map(|b| b.text.text().to_string()).unwrap_or_default();
            if was.contains("\r\n") { t.replace('\n', "\r\n") } else { t }
        };
        if new != *was {
            // Somebody else wrote it meanwhile: what they wrote isn't lost.
            if disk::read(&p).is_ok_and(|t| t != *was) {
                let beside = free(self.folder(), &format!("{} (other changes)", name_of(&p)), &format!(".{}", ending(&p)));
                std::fs::copy(&p, beside).map_err(|e| e.to_string())?;
            }
            disk::write(&p, &new)?;
        }
        // The blocks know their letters again, and keep their keys.
        if self.form == Form::Markdown {
            let read = md::read(&new);
            let same = read.len() == self.page.blocks.len() - 1 && read.iter().zip(&self.page.blocks[1..]).all(|(a, b)| a.kind == b.kind && a.text == b.text);
            if same {
                for (b, r) in self.page.blocks.iter_mut().skip(1).zip(read) {
                    Arc::make_mut(b).raw = r.raw;
                }
            }
            self.was = self.page.blocks.clone();
        }
        self.disk = Disk::Text(new);
        self.saved = self.page.version;
        self.seen = stamp(&p);
        Ok(())
    }

    /// Its file or folder gets the name of its title. A title that can't be a name stays only a title.
    pub fn name_after_title(&mut self) -> Result<bool, String> {
        self.named = self.page.title();
        let (Some(p), Form::Own) = (self.path.clone(), self.form) else { return Ok(false) };
        let Some(name) = file_name(&self.page.title()) else { return Ok(false) };
        let folder = p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("_."));
        let was = name_of(&p);
        // The page of a file is named after the file.
        let companion = !folder && ending(&p) == "boxy" && Path::new(&*p.file_stem().unwrap_or_default()).extension().is_some_and(|_| p.with_extension("").is_file());
        if name == was || companion {
            return Ok(false);
        }
        let old = if folder { p.parent().unwrap().to_path_buf() } else { p.clone() };
        let dir = old.parent().unwrap_or(Path::new(""));
        let only_case = name.to_lowercase() == was.to_lowercase();
        let end = if folder { String::new() } else { format!(".{}", ending(&p)) };
        let new = if only_case { dir.join(format!("{name}{end}")) } else { free(dir, &name, &end) };
        std::fs::rename(&old, &new).map_err(|e| format!("{was} can't be renamed: {e}"))?;
        let to = if folder { new.join(p.file_name().unwrap()) } else { new };
        if !folder {
            let _ = std::fs::rename(History::beside(&old), History::beside(&to));
        }
        self.home = to.parent().map(Path::to_path_buf).unwrap_or_default();
        self.seen = stamp(&to);
        self.path = Some(to);
        Ok(true)
    }

    /// All that was done to it, the newest last.
    pub fn history(&self) -> &History {
        &self.past
    }

    /// Gives the page as it is now a name in its history.
    pub fn name_version(&mut self, name: &str) -> Result<(), String> {
        self.save()?;
        let p = self.path.clone().ok_or("It has no file yet")?;
        self.past.add(umodo_formats::types::track::Record { by: Some("user".into()), did: Some("named".into()), note: Some(name.into()), ..Default::default() });
        self.past.save(&p).map(|_| ())
    }

    /// Makes the page what it was after this step. That is a change like any other.
    pub fn bring_back(&mut self, seq: u64) {
        let old = self.as_it_was(seq);
        self.page.change("Bring back", Sel::default(), |p| {
            p.head = old.head;
            let keys: Vec<u64> = p.blocks.iter().map(|b| b.key).collect();
            p.blocks.clear();
            for (i, b) in old.blocks.into_iter().enumerate() {
                let mut b = (*b).clone();
                b.key = if i == 0 { keys[0] } else { 0 };
                p.put(usize::MAX, b);
            }
        });
    }

    /// The page as it was after this step.
    pub fn as_it_was(&self, seq: u64) -> Page {
        let (tree, _) = self.past.at(&self.before, seq);
        let lines = umodo_formats::history::page_lines(&tree);
        let mut head: PageHead = lines.first().and_then(|l| serde_json::from_value(l.clone()).ok()).unwrap_or_default();
        // Not the name that it has now.
        head.head.title.get_or_insert_default();
        let rows = lines.iter().skip(1).filter_map(|l| serde_json::from_value::<Line>(l.clone()).ok()).map(|l| Block::from_row(Row::new(l)));
        Page::new(head.clone(), self.begin(&head, rows.collect()))
    }
}
