//! What Idex shows in boxes besides text: pictures, tables, code and notes from files, and the icon of all else.

use crate::kit;
use boxcore::edit::{Lend, missing};
use boxcore::flat::Flat;
use boxcore::page::{Block, Kind};
use egui::{Color32, Rect, Ui, pos2, vec2};
use metalcore::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use umodo_core::core;

/// A file that a box shows, as it was read last.
enum Seen {
    Picture([f32; 2]),
    /// A table, code, a note: blocks that are drawn like those of a page.
    Text(Arc<boxcore::page::Page>),
    Other,
    Gone,
}

struct File {
    seen: Seen,
    time: Option<std::time::SystemTime>,
    looked: Instant,
}

/// Pictures and files of all pages.
#[derive(Default)]
pub struct Files(HashMap<PathBuf, File>);

impl Files {
    fn get(&mut self, p: &Path) -> &Seen {
        let time = |p: &Path| std::fs::metadata(p).ok().and_then(|m| m.modified().ok());
        let old = self.0.get(p).is_none_or(|f| f.looked.elapsed().as_secs_f32() > 1.0 && time(p) != f.time);
        if old {
            self.0.insert(p.into(), File { seen: read(p), time: time(p), looked: Instant::now() });
        }
        let f = self.0.get_mut(p).unwrap();
        if f.looked.elapsed().as_secs_f32() > 1.0 {
            f.looked = Instant::now();
        }
        &f.seen
    }
}

fn read(p: &Path) -> Seen {
    if !p.exists() {
        return Seen::Gone;
    }
    if umodo_core::pictures::is_picture(p) {
        return umodo_core::pictures::size(p).map_or(Seen::Other, Seen::Picture);
    }
    let end = boxcore::file::ending(p);
    if std::fs::metadata(p).is_ok_and(|m| m.len() > 400_000) {
        return Seen::Other;
    }
    if matches!(end.as_str(), "csv" | "tsv") {
        let Ok(t) = std::fs::read_to_string(p) else { return Seen::Other };
        let mut b = Block::new(Kind::Table, "");
        b.line.header = true;
        b.cells = csv(&t, if end == "tsv" { '\t' } else if t.lines().next().is_some_and(|l| l.contains(';') && !l.contains(',')) { ';' } else { ',' }).into_iter().take(200).collect();
        return Seen::Text(Arc::new(boxcore::page::Page::new(Default::default(), vec![Block::new(Kind::Box, ""), b])));
    }
    if end == "md" || boxcore::file::TEXTS.contains(&end.as_str()) {
        return boxcore::file::Doc::open(p).map_or(Seen::Other, |d| Seen::Text(Arc::new(d.page)));
    }
    Seen::Other
}

/// The rows of a table in a text, with quotes around cells that hold the sign between them.
pub fn csv(t: &str, by: char) -> Vec<Vec<Flat>> {
    let mut out: Vec<Vec<String>> = vec![vec![String::new()]];
    let mut quoted = false;
    let mut c = t.chars().peekable();
    while let Some(x) = c.next() {
        let cell = out.last_mut().unwrap().last_mut().unwrap();
        match x {
            '"' if quoted && c.peek() == Some(&'"') => { c.next(); cell.push('"') }
            '"' => quoted = !quoted,
            '\r' if !quoted => {}
            '\n' if !quoted => out.push(vec![String::new()]),
            x if x == by && !quoted => out.last_mut().unwrap().push(String::new()),
            x => cell.push(x),
        }
    }
    out.retain(|r| r.len() > 1 || !r[0].is_empty());
    let n = out.iter().map(Vec::len).max().unwrap_or(1);
    out.into_iter().map(|r| (0..n).map(|i| r.get(i).map(|s| s.as_str().into()).unwrap_or_default()).collect()).collect()
}

/// Lends to the boxes of one page.
pub struct Lent<'a> {
    pub files: &'a mut Files,
    /// The folder that addresses begin at.
    pub at: PathBuf,
    /// By the file and the box that shows it.
    pub editors: &'a mut HashMap<u64, boxcore::edit::Editor>,
    /// The area that shows the boxes. Without one, parts of apps in them only say what they are.
    pub area: Option<u64>,
    /// Parts of apps that are to be opened by themselves.
    pub opens: Vec<super::parts::Shown>,
    /// The box that an area has jumped into, and the area.
    pub came: Option<(String, u64)>,
    /// The parts of apps that follow others, by what the shell calls them.
    pub follows: HashMap<String, Vec<String>>,
    /// Doos and controls. Without them, in a box within a box, they only say what they are.
    pub nodes: Option<&'a mut super::nodes::Nodes>,
    /// On a canvas, a file that is alone in its box fills it.
    pub canvas: bool,
}

/// One number for a file and a box.
fn key_of(p: &Path, key: u64) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    (p, key).hash(&mut h);
    h.finish()
}

impl<'a> Lent<'a> {
    pub fn new(files: &'a mut Files, at: &Path, editors: &'a mut HashMap<u64, boxcore::edit::Editor>) -> Lent<'a> {
        Lent { files, at: at.into(), editors, area: None, opens: vec![], came: None, follows: HashMap::new(), nodes: None, canvas: false }
    }
}

impl Lent<'_> {
    pub fn path(&self, b: &Block) -> Option<PathBuf> {
        let a = b.line.file.as_ref()?.address()?.to_string();
        if let Some(n) = a.strip_prefix("name:") {
            return find(&self.at, n);
        }
        umodo_formats::address::Address::read(&a).path(&self.at, &places).map(|p| boxcore::file::same_page(&p).unwrap_or(p))
    }
}

/// Folders that addresses can begin with on every device.
pub fn places(n: &str) -> Option<PathBuf> {
    let h = &core().home;
    match n {
        "profile" => Some(h.stuff()),
        "umodo" => Some(h.root.clone()),
        _ => None,
    }
}

/// A file by its name alone, as notes of Obsidian name others: near by first, then anywhere in the index.
pub fn find(at: &Path, name: &str) -> Option<PathBuf> {
    let ends = if Path::new(name).extension().is_some_and(|e| e.len() < 6) { vec![name.to_string()] } else { vec![format!("{name}.md"), format!("{name}.boxy"), format!("{name}.stak"), name.to_string()] };
    for n in &ends {
        if let Some(p) = at.ancestors().take(6).map(|a| a.join(n)).find(|p| p.is_file()) {
            return Some(p);
        }
    }
    let x = core().index()?;
    let last = name.rsplit('/').next().unwrap_or(name);
    let page = x.search(format!("name:\"{last}\"").as_str(), 0..8);
    page.rows.iter().filter_map(|r| r.file.as_ref()).map(|f| PathBuf::from(&f.path)).find(|p| ends.iter().any(|n| p.to_string_lossy().replace('\\', "/").to_lowercase().ends_with(&n.to_lowercase())))
}

impl Lend for Lent<'_> {
    fn from(&mut self, folder: &Path) {
        if self.at != folder {
            self.at = folder.into();
        }
    }

    fn mark(&mut self, b: &Block) -> u64 {
        let at = &self.at;
        self.nodes.as_mut().map_or(0, |n| n.mark(b, at))
    }

    fn ends(&mut self, b: &Block) -> bool {
        let at = &self.at;
        self.nodes.as_mut().is_some_and(|n| n.of(b, at).is_some())
    }

    fn under(&mut self, ui: &mut Ui) {
        if let Some(n) = &mut self.nodes {
            n.hand.under = Some(ui.painter().add(egui::Shape::Noop));
        }
    }

    fn mine(&self, l: &umodo_formats::types::canvas::Line) -> bool {
        self.nodes.as_ref().is_some_and(|n| n.is_drawn(l))
    }

    fn wide(&mut self, b: &Block) -> f32 {
        if self.ends(b) {
            return if b.kind == Kind::Metal { 260.0 } else { 290.0 };
        }
        let Some(p) = self.path(b) else { return 240.0 };
        match self.files.get(&p) {
            Seen::Picture([w, h]) => (*w).min(300.0).max(if h > w { 170.0 } else { 220.0 }),
            Seen::Text(page) => if page.blocks.iter().any(|b| b.kind == Kind::Table) { 360.0 } else { 340.0 },
            _ => 220.0,
        }
    }

    fn parts(&mut self, ui: &mut Ui, id: &str, parts: &umodo_formats::types::metal::Tiles<umodo_formats::types::work::Ui>, r: Rect, z: f32, still: bool) -> bool {
        self.shell(ui, id, parts, r, z, still)
    }

    fn screen(&mut self, ui: &mut Ui, id: &str, file: &Path, r: Rect, z: f32, still: bool) -> bool {
        let Some(area) = self.area.filter(|_| core().app("drawdoo").is_some()) else {
            if !id.is_empty() {
                missing(ui, r, "pencil", "Drawdoo", "This app isn't here. What was drawn comes back with it.");
            }
            return false;
        };
        // All over the canvas, which says where it looks.
        let room = ui.clip_rect();
        let at = (room.min - r.min) / z;
        let mut state = serde_json::json!({ "path": file, "layer": true });
        if id.is_empty() {
            state["on"] = "canvas".into();
        }
        umodo_host::embed(ui, umodo_host::Embed { area, key: format!("screen {id}/0"), app: "drawdoo".into(), kind: "board".into(), section: String::new(), follows: vec![], state, rect: room, clip: room, scale: 1.0, still, faint: false, from: 0, whole: serde_json::Value::Null, at: 0, eye: Some([at.x as f64, at.y as f64, z as f64]) });
        !still && ui.rect_contains_pointer(room)
    }

    fn over_screen(&self) -> bool {
        core().app("drawdoo").is_some_and(|m| m.commands.iter().any(|c| c.name == "canvas"))
    }

    fn height(&mut self, ui: &mut Ui, b: &Block, wide: f32) -> f32 {
        let (at, canvas) = (&self.at, self.canvas);
        if let Some(h) = self.nodes.as_mut().and_then(|n| n.height(ui, b, at, wide, canvas)) {
            return h;
        }
        if b.kind == Kind::Metal {
            return 40.0;
        }
        if b.line.ui.is_some() {
            return 340.0;
        }
        let Some(p) = self.path(b) else { return 64.0 };
        match self.files.get(&p) {
            Seen::Picture([w, h]) => {
                let shown = b.line.widths.first().map_or(*w, |x| *x as f32).min(wide);
                (shown * h / w.max(1.0)).min(620.0)
            }
            Seen::Text(page) => {
                let page = page.clone();
                // As high as what is in it, up to a point.
                let ty = boxcore::draw::Type::new(&th(ui));
                let mut h = 34.0;
                for x in page.blocks.iter().skip(1).take(60) {
                    h += match x.kind {
                        Kind::Table => x.cells.len() as f32 * (ty.text.size * 1.42 + 8.0) + 6.0,
                        k if k.is_text() => boxcore::draw::lay(ui, boxcore::draw::job(&th(ui), &ty, k, x.level(), &x.text, wide - 24.0)).size().y + 7.0,
                        _ => 20.0,
                    };
                }
                h.clamp(48.0, 360.0)
            }
            _ => 64.0,
        }
    }

    fn draw(&mut self, ui: &mut Ui, b: &Block, r: Rect, z: f32, active: bool) -> bool {
        let t = th(ui);
        if let Some(n) = &mut self.nodes {
            if let Some(over) = n.draw(ui, b, &self.at, r, z, self.canvas) {
                return over;
            }
        }
        if b.kind == Kind::Metal {
            missing(ui, r, "sliders-horizontal", "Controls", "");
            return false;
        }
        if let Some(u) = &b.line.ui {
            ui.painter().rect(r, t.round(), t.c.panel, egui::Stroke::new(1.0, t.c.border), egui::StrokeKind::Inside);
            return self.shell(ui, &format!("line {}", b.key), &umodo_formats::types::metal::Tiles::Slot(u.clone()), r.shrink(2.0 * z), z, false);
        }
        let Some(p) = self.path(b) else {
            missing(ui, r, "file", b.text.text(), "It isn't there. It comes back with its file.");
            return false;
        };
        let title = p.file_name().unwrap_or_default().to_string_lossy().to_string();
        match self.files.get(&p) {
            Seen::Gone => missing(ui, r, "file-question", &title, "The file isn't there. It comes back with it."),
            Seen::Picture([w, h]) => {
                let s = (r.width() / w).min(r.height() / h);
                let wide = b.line.widths.first().map_or(*w, |x| *x as f32) * z;
                let s = s.min(wide / w);
                let q = Rect::from_min_size(r.min, vec2(w * s, h * s));
                match kit::texture(ui, &p.to_string_lossy(), 1400.0) {
                    Some(x) => { ui.painter().add(egui::epaint::RectShape::filled(q, t.round(), Color32::WHITE).with_texture(x.id(), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)))); }
                    None => { ui.painter().rect_filled(q, t.round(), t.c.inset); }
                }
            }
            Seen::Text(page) => {
                let page = page.clone();
                ui.painter().rect(r, t.round(), t.c.inset.gamma_multiply(0.6), egui::Stroke::new(1.0, t.c.border), egui::StrokeKind::Inside);
                let head = Rect::from_min_size(r.min, vec2(r.width(), 26.0 * z));
                icons::paint_in(ui.painter(), Rect::from_center_size(head.left_center() + vec2(15.0 * z, 0.0), vec2(14.0, 14.0) * z), if boxcore::file::ending(&p) == "csv" { "table" } else { "file-text" }, t.c.muted);
                let g = metalcore::draw::line(ui, &title, egui::FontId::new(t.small().size * z, t.small().family), t.c.text_2, r.width() - 40.0 * z);
                ui.painter().galley(pos2(head.min.x + 28.0 * z, head.center().y - g.size().y / 2.0), g, t.c.text_2);
                let inner = Rect::from_min_max(pos2(r.min.x + 10.0 * z, head.max.y), r.max - vec2(6.0, 4.0) * z);
                let ed = self.editors.entry(key_of(&p, b.key)).or_default();
                ed.only_read = true;
                ed.begin();
                let clip = ui.clip_rect();
                let all = page.boxes();
                let mut none = Files::default();
                let mut two = HashMap::new();
                let mut lend = Lent::new(&mut none, p.parent().unwrap_or(Path::new("")), &mut two);
                ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                    ui.set_clip_rect(clip.intersect(inner));
                    ed.body(ui, &page, &all[0], inner.min, inner.width() / z, z, &mut lend, &mut false, &mut vec![]);
                });
            }
            Seen::Other => {
                ui.painter().rect(r, t.round(), t.c.inset.gamma_multiply(0.6), egui::Stroke::new(1.0, t.c.border), egui::StrokeKind::Inside);
                let s = (r.height() - 20.0 * z).min(40.0 * z);
                let q = Rect::from_min_size(r.min + vec2(12.0, 10.0) * z, vec2(s, s));
                match core().sys.icon(&p, s as u32).and_then(|_| kit::texture(ui, &p.to_string_lossy(), s)) {
                    Some(x) => { ui.painter().image(x.id(), q, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE); }
                    None => icons::paint_in(ui.painter(), q, "file", t.c.muted),
                }
                let g = metalcore::draw::line(ui, &title, egui::FontId::new(t.font().size * z, t.font().family), t.c.text, r.width() - s - 40.0 * z);
                ui.painter().galley(pos2(q.max.x + 10.0 * z, r.center().y - g.size().y / 2.0), g, t.c.text);
            }
        }
        let _ = active;
        false
    }
}
