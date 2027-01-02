//! Boxes as one sees and edits them: their blocks one below the other, the caret, what is selected, and the keys. The same
//! code draws them on a page and on a canvas, there at another scale.

use crate::draw::{self, Type};
use crate::flat::{Flat, Goes, Look, Thing};
use crate::md;
use crate::page::{Block, Boxed, Do, Kind, Page, Sel, Spot, TableDo};
use egui::text::CCursor;
use egui::{Event, Galley, Id, Key, Modifiers, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use metalcore::fonts::Faces;
use metalcore::theme::{Theme, mix, th};
use metalcore::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use umodo_formats::types::metal::{Inner, Layout, Sizes, Tiles};
use umodo_formats::types::text::{Slot, Style};

/// Whoever shows boxes lends what isn't text: pictures, tables, parts of apps.
pub trait Lend {
    /// How high this is at that width, at its real size.
    fn height(&mut self, ui: &mut Ui, b: &Block, wide: f32) -> f32;
    /// Another number whenever this may have another height although its line is the same, such as when something else came out
    /// of a doo.
    fn mark(&mut self, _b: &Block) -> u64 {
        0
    }
    /// Draws it. True: it was used, so a click there isn't one on the page.
    fn draw(&mut self, ui: &mut Ui, b: &Block, r: Rect, z: f32, active: bool) -> bool;
    /// From now on, addresses begin at this folder: another page is drawn.
    fn from(&mut self, _folder: &std::path::Path) {}
    /// How wide it likes to be, alone in its box.
    fn wide(&mut self, _b: &Block) -> f32 {
        300.0
    }
    /// It has inputs at the left edge of its box and outputs at the right one, where wires of their own begin.
    fn ends(&mut self, _b: &Block) -> bool {
        false
    }
    /// What lies above the ground of a canvas and its lines, but under all boxes: wires between what is lent.
    fn under(&mut self, _ui: &mut Ui) {}
    /// Whether a line of a canvas is drawn by whoever lends.
    fn mine(&self, _l: &umodo_formats::types::canvas::Line) -> bool {
        false
    }
    /// Parts of apps in a box of a canvas that has no file. Still: the mouse is for the canvas now. True: the mouse is over one.
    fn parts(&mut self, ui: &mut Ui, id: &str, _parts: &Tiles<umodo_formats::types::work::Ui>, r: Rect, _z: f32, _still: bool) -> bool {
        missing(ui, r, "panels-top-left", id, "The app that this belongs to isn't here.");
        false
    }
    /// What was drawn over the screen, which is `r` here, and beyond its edges: the file of a drawdoo. It is drawn all over the
    /// canvas. Without an `id`, it is what is drawn on the canvas itself, which begins at the corner of `r`. Still: nobody draws
    /// there now. True: the mouse is over it, and for it.
    fn screen(&mut self, ui: &mut Ui, id: &str, _file: &std::path::Path, r: Rect, _z: f32, _still: bool) -> bool {
        missing(ui, r, "pencil", id, "Drawdoo isn't here.");
        false
    }
    /// Whether one can draw over the screen itself here.
    fn over_screen(&self) -> bool {
        false
    }
}

/// What came of it that the page can't do itself.
#[derive(Clone, Debug, PartialEq)]
pub enum Out {
    /// A link was clicked, and whether Ctrl was held.
    Follow(Goes, bool),
    Tag(String),
    /// A button in a text: its block, the cell of a table, and the number of the thing in it.
    Press(u64, usize, usize),
    /// An empty slot asks for something: "picture", "file", "area", "app", "draw".
    Fill(u64, &'static str),
    /// Something that isn't text was opened with two clicks.
    Open(u64),
    /// A click with the right mouse button, at the block of the caret.
    Menu(u64),
}

struct Placed {
    block: u64,
    cell: usize,
    /// What a click has to hit.
    rect: Rect,
    at: Pos2,
    z: f32,
    galley: Option<Arc<Galley>>,
}

/// Where something can be dropped.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum At {
    Below(u64),
    Beside(u64, bool),
}

#[derive(Default)]
pub struct Editor {
    pub sel: Sel,
    /// The keys go into the text.
    pub focus: bool,
    /// How the next letter looks, if that was chosen without a selection.
    pub look: Option<Look>,
    /// The words that are searched light up.
    pub marks: Vec<(Spot, usize)>,
    /// Scroll to the caret.
    pub reveal: bool,
    /// The block under the mouse.
    pub over: Option<u64>,
    pub only_read: bool,
    /// Tiling mode is on. The keys are for that, and nothing is typed into the text until it is over.
    pub still: bool,
    /// How far below the upper edge of its box the text begins, on a canvas.
    pub top: f32,
    /// Titles of boxes are small: there is no page around them.
    pub small: bool,
    /// By how many levels titles are larger than they are written: in a box that is shown by itself.
    pub lift: u32,
    /// All of it changes its size with every picture: on the way from a canvas (0) to a page (1). Then titles do so too.
    /// This is how large the title of the box is now, and how far it is.
    pub moving: bool,
    pub grown: Option<(f32, f32)>,
    /// How high the title of the box was that was drawn last, at its real size.
    pub headed: f32,
    /// A line whose place is asked for: it is drawn although it is far from what is in sight.
    pub wanted: Option<u64>,
    goal: Option<f32>,
    /// Where the box that is drawn now begins in `placed`.
    from: usize,
    /// The slots that were drawn: the first line in each, how wide it is, and how high.
    pub slots: Vec<(u64, f32, f32)>,
    /// How high the highest slot of an even column is, by its box and its first slot.
    tall: HashMap<(u64, String), f32>,
    placed: Vec<Placed>,
    last: Vec<Placed>,
    since: f64,
    clicks: (f64, u32, Pos2),
    drag: bool,
    /// A press or a click in the text has just given it the keyboard.
    pub took: bool,
    /// A button on the text was pressed or clicked: whoever writes goes on writing.
    pub keep: bool,
    /// How high blocks are, at this width, as long as they are the same.
    high: HashMap<(u64, usize), (usize, u32, f32)>,
    /// The fonts of the page, where they aren't the usual ones.
    faces: Faces,
}

/// What was copied last, to paste it as what it was.
static CLIP: Mutex<(String, Vec<Block>)> = Mutex::new((String::new(), vec![]));

const GAP: f32 = crate::tile::GAP;

impl Editor {
    /// Takes other fonts for the text. True: they aren't the same as before.
    pub fn wear(&mut self, f: Faces) -> bool {
        if self.faces == f {
            return false;
        }
        self.faces = f;
        self.high.clear();
        true
    }

    pub fn ty(&self, t: &Theme) -> Type {
        Type::with(t, &self.faces)
    }

    /// The level that a title looks like.
    fn level(&self, k: Kind, l: u32) -> u32 {
        match k {
            Kind::Box if self.small => (l + 2).min(4),
            Kind::Box => l.saturating_sub(self.lift),
            Kind::Title => l.saturating_sub(self.lift).max(1),
            _ => l,
        }
    }

    pub fn go(&mut self, s: impl Into<Sel>, now: f64) {
        self.sel = s.into();
        self.look = None;
        self.since = now;
        self.goal = None;
    }

    /// How the text at the caret looks.
    pub fn looks(&self, p: &Page) -> Look {
        if let Some(l) = &self.look {
            return l.clone();
        }
        let (a, b) = p.ordered(self.sel);
        let at = if a == b { a.at } else { a.at + 1 };
        p.get(a.block).and_then(|x| x.words(a.cell).map(|w| w.look_at(at.min(w.len())))).unwrap_or_default()
    }

    pub fn does(&mut self, p: &mut Page, what: Do, now: f64) {
        if self.only_read {
            return;
        }
        let s = p.does(self.sel, what);
        self.go(s, now);
        self.reveal = true;
    }

    pub fn toggle(&mut self, p: &mut Page, s: Style, now: f64) {
        let on = !self.looks(p).has(s);
        if self.sel.is_empty() {
            let mut l = self.looks(p);
            l.set(s, on);
            self.look = Some(l);
        } else {
            let was = self.sel;
            self.does(p, Do::Look(Box::new(move |l| l.set(s, on))), now);
            self.sel = was;
        }
    }

    pub fn copy(&self, ui: &Ui, p: &Page) {
        let l = p.copy(self.sel);
        if l.is_empty() {
            return;
        }
        let t = md::export(&l, 0);
        ui.ctx().copy_text(t.clone());
        *CLIP.lock().unwrap() = (t, l);
    }

    pub fn paste(&mut self, p: &mut Page, t: &str, now: f64) {
        let clean = t.replace("\r\n", "\n");
        let clip = CLIP.lock().unwrap();
        let l = if clip.0 == clean && !clip.1.is_empty() {
            clip.1.clone()
        } else if !self.sel.is_empty() && (clean.starts_with("http://") || clean.starts_with("https://")) && !clean.contains(char::is_whitespace) {
            // A link over words belongs to them.
            drop(clip);
            let g = Goes { to: Some(clean.as_str().into()), part: None };
            return self.does(p, Do::Look(Box::new(move |l| l.link = Some(g.clone()))), now);
        } else {
            let mut l = md::read(&clean);
            l.iter_mut().for_each(|b| b.raw = None);
            l.retain(|b| b.kind != Kind::Foreign || !b.text.is_empty());
            l
        };
        self.does(p, Do::Paste(l), now);
    }

    // ---- Keys.

    /// What was typed. Has to come before the page is drawn, so that every letter shows at once.
    pub fn keys(&mut self, ui: &Ui, p: &mut Page) {
        if !self.focus {
            return;
        }
        if self.still {
            return metalcore::leaves_keys(ui.ctx());
        }
        metalcore::writes(ui.ctx());
        let now = ui.input(|i| i.time);
        for e in ui.input(|i| i.events.clone()) {
            match e {
                Event::Text(t) if !ui.input(|i| i.modifiers.ctrl && !i.modifiers.alt) => {
                    let look = self.look.take();
                    self.does(p, Do::Type(t, look), now);
                    if let Some(s) = p.habits(self.sel.to) {
                        self.go(s, now);
                    }
                }
                Event::Ime(egui::ImeEvent::Commit(t)) => self.does(p, Do::Type(t, None), now),
                Event::Copy => self.copy(ui, p),
                Event::Cut => {
                    self.copy(ui, p);
                    self.does(p, Do::Remove, now);
                }
                Event::Paste(t) => self.paste(p, &t, now),
                Event::Key { key, pressed: true, modifiers, .. } => self.key(p, key, modifiers, now),
                _ => {}
            }
        }
    }

    fn key(&mut self, p: &mut Page, key: Key, m: Modifiers, now: f64) {
        let word = m.ctrl;
        let kind = p.get(self.sel.to.block).map(|b| b.kind).unwrap_or_default();
        match key {
            Key::ArrowLeft | Key::ArrowRight if !m.alt => {
                let forth = key == Key::ArrowRight;
                let to = if !m.shift && !self.sel.is_empty() && !word {
                    let (a, b) = p.ordered(self.sel);
                    if forth { b } else { a }
                } else {
                    p.step(self.sel.to, forth, word)
                };
                self.move_to(to, m.shift, now);
            }
            Key::ArrowUp | Key::ArrowDown if !m.alt && !m.ctrl => {
                let (to, x) = self.vertical(p, key == Key::ArrowDown);
                self.move_to(to, m.shift, now);
                self.goal = x;
            }
            Key::Home | Key::End => {
                let to = if m.ctrl { if key == Key::Home { p.first() } else { p.last() } } else { self.row_end(self.sel.to, key == Key::End) };
                self.move_to(to, m.shift, now);
            }
            Key::PageUp | Key::PageDown => {
                for _ in 0..20 {
                    let (to, x) = self.vertical(p, key == Key::PageDown);
                    self.move_to(to, m.shift, now);
                    self.goal = x;
                }
            }
            Key::A if m.ctrl => {
                self.sel = Sel { from: p.first(), to: p.last() };
            }
            Key::Enter if !m.ctrl && !m.alt => self.does(p, Do::Enter { soft: m.shift }, now),
            Key::Backspace => self.does(p, Do::Back { word }, now),
            Key::Delete => self.does(p, Do::Delete { word }, now),
            Key::Tab if !m.ctrl => match kind {
                Kind::Bullet | Kind::Numbered => self.does(p, Do::Indent(if m.shift { -1 } else { 1 }), now),
                Kind::Table => {
                    let s = self.sel.to;
                    let n = p.get(s.block).map_or(1, |b| b.cell_count());
                    if !m.shift && s.cell + 1 >= n {
                        self.does(p, Do::Table(TableDo::Row { after: true }), now);
                        let width = p.get(s.block).and_then(|b| b.cells.first().map(Vec::len)).unwrap_or(1);
                        self.sel = Spot { cell: self.sel.to.cell / width * width, at: 0, ..s }.into();
                    } else {
                        let cell = if m.shift { s.cell.saturating_sub(1) } else { s.cell + 1 };
                        let all = p.get(s.block).and_then(|b| b.words(cell)).map_or(0, Flat::len);
                        self.sel = Sel { from: Spot { cell, at: 0, ..s }, to: Spot { cell, at: all, ..s } };
                    }
                }
                Kind::Box => self.does(p, Do::BoxLevel(if m.shift { -1 } else { 1 }), now),
                Kind::Code => self.does(p, Do::Type("    ".into(), None), now),
                _ if !m.shift => self.does(p, Do::Type("\t".into(), None), now),
                _ => {}
            },
            _ => {}
        }
    }

    fn move_to(&mut self, to: Spot, keep: bool, now: f64) {
        let s = if keep { Sel { from: self.sel.from, to } } else { to.into() };
        self.go(s, now);
        self.reveal = true;
    }

    fn row_end(&self, s: Spot, end: bool) -> Spot {
        let Some(g) = self.last.iter().find(|x| x.block == s.block && x.cell == s.cell).and_then(|x| x.galley.as_ref()) else { return s };
        let c = CCursor::new(s.at);
        Spot { at: if end { g.cursor_end_of_row(&c) } else { g.cursor_begin_of_row(&c) }.index.0, ..s }
    }

    /// One line up or down, below the place where it began.
    fn vertical(&self, p: &Page, down: bool) -> (Spot, Option<f32>) {
        let s = self.sel.to;
        let Some(i) = self.last.iter().position(|x| x.block == s.block && x.cell == s.cell) else { return (p.step(s, down, false), None) };
        let me = &self.last[i];
        let here = me.galley.as_ref().map_or(Rect::from_min_size(me.rect.min, vec2(0.0, me.rect.height())), |g| draw::caret(g, me.at, me.z, s.at));
        let x = self.goal.unwrap_or(here.center().x);
        if let Some(g) = &me.galley {
            let c = CCursor::new(s.at);
            let to = if down { g.cursor_down_one_row(&c, Some((x - me.at.x) / me.z)) } else { g.cursor_up_one_row(&c, Some((x - me.at.x) / me.z)) }.0;
            let row = |c: CCursor| g.layout_from_cursor(c).row;
            if row(to) != row(c) {
                return (Spot { at: to.index.0, ..s }, Some(x));
            }
        }
        // The nearest one below or above, and of those that are as near, the one that the caret is in the way of.
        let next = self
            .last
            .iter()
            .filter(|o| if down { o.rect.min.y >= me.rect.max.y - 2.0 } else { o.rect.max.y <= me.rect.min.y + 2.0 })
            .min_by_key(|o| {
                let y = if down { o.rect.min.y - me.rect.max.y } else { me.rect.min.y - o.rect.max.y };
                let side = (o.rect.min.x - x).max(x - o.rect.max.x).max(0.0);
                (y + side) as i64
            });
        let Some(o) = next else { return (if down { p.last() } else { p.first() }, Some(x)) };
        let at = o.galley.as_ref().map_or(0, |g| draw::letter(g, o.at, o.z, pos2(x, if down { o.at.y + 1.0 } else { o.at.y + g.size().y * o.z - 1.0 })));
        (Spot { block: o.block, cell: o.cell, at }, Some(x))
    }

    // ---- The mouse.

    /// The place in the text that is nearest.
    fn nearest(&self, at: Pos2) -> Option<Spot> {
        let d = |r: &Rect| r.distance_sq_to_pos(at);
        let o = self.placed[self.from..].iter().min_by(|a, b| d(&a.rect).total_cmp(&d(&b.rect)))?;
        Some(Spot { block: o.block, cell: o.cell, at: o.galley.as_ref().map_or(0, |g| draw::letter(g, o.at, o.z, at)) })
    }

    /// What is drawn from here on belongs to another box of a canvas.
    pub fn mark(&mut self) {
        self.from = self.placed.len();
    }

    /// The surface that the text lies on, in the room of the page or of the box on a canvas. It comes before all that is drawn,
    /// so that the buttons, pictures and parts of apps on it get their own clicks.
    pub fn ground(ui: &Ui, id: Id, r: Rect) -> Response {
        let resp = ui.interact(r, id, Sense::click_and_drag());
        metalcore::fingers::held_first(&resp);
        resp
    }

    /// Clicks and drags on the text, after all is drawn. `resp`: its [`Editor::ground`]. `id`: who has the keyboard then.
    pub fn mouse(&mut self, ui: &Ui, p: &mut Page, id: Id, resp: &Response, taken: bool, out: &mut Vec<Out>) {
        let (now, at, shift, ctrl) = ui.input(|i| (i.time, i.pointer.interact_pos(), i.modifiers.shift, i.modifiers.ctrl));
        let t = th(ui);
        let ty = self.ty(&t);
        let at = at.unwrap_or_default();
        let hit = self.placed[self.from..].iter().find(|o| o.rect.contains(at));
        if resp.hovered() {
            self.over = hit.map(|o| o.block);
        }
        // A box to tick, a link, a button.
        let mut thing = None;
        let mut goes = None;
        if let Some(o) = hit.filter(|_| resp.hovered())
            && let (Some(g), Some(w)) = (&o.galley, p.get(o.block).and_then(|b| b.words(o.cell)))
        {
            thing = draw::places(&t, &ty, w, g, o.at, o.z).into_iter().find(|x| x.1.contains(at)).map(|x| (o.block, o.cell, x.0));
            let i = draw::letter(g, o.at, o.z, at);
            let there = |i: usize| draw::caret(g, o.at, o.z, i).x_range().expand(14.0 * o.z).contains(at.x);
            goes = w.link_at(i).or_else(|| w.link_at(i.checked_sub(1)?)).map(|l| l.1).filter(|_| there(i));
            if goes.is_none() && there(i) && w.look_at(i).tag {
                let r = w.word_at(i);
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                if resp.clicked() && ctrl {
                    out.push(Out::Tag(w.slice(r).text().into()));
                }
            }
        }
        if resp.hovered() && !taken {
            ui.ctx().set_cursor_icon(if thing.is_some() || goes.is_some() { egui::CursorIcon::PointingHand } else if hit.is_some_and(|o| o.galley.is_none()) { egui::CursorIcon::Default } else { egui::CursorIcon::Text });
            if let Some(g) = &goes {
                let to = g.to.as_ref().and_then(|t| t.address()).unwrap_or("").trim_start_matches("name:").to_string();
                let part = g.part.as_ref().map_or(String::new(), |p| format!(" {p}"));
                resp.clone().show_tooltip_text(format!("{to}{part}"));
            }
            if let Some((b, c, n)) = thing
                && let Some(Thing::Note(r)) = p.get(b).and_then(|b| b.words(c)).and_then(|w| w.things().get(n))
            {
                resp.clone().show_tooltip_text(r.plain());
            }
        }
        if std::mem::take(&mut self.keep) && self.focus {
            ui.memory_mut(|m| m.request_focus(id));
            self.took = true;
        }
        if taken {
            return;
        }
        let pressed = resp.contains_pointer() && ui.input(|i| i.pointer.primary_pressed());
        // The click that ends the press takes the keyboard from all that it isn't on, too.
        self.took |= resp.clicked() || resp.secondary_clicked();
        if pressed {
            ui.memory_mut(|m| m.request_focus(id));
            self.took = true;
            if thing.is_some() || goes.is_some() && !shift {
                self.drag = false;
            } else if let Some(s) = self.nearest(at) {
                let near = now - self.clicks.0 < 0.4 && self.clicks.2.distance(at) < 6.0;
                self.clicks = (now, if near { self.clicks.1 + 1 } else { 1 }, at);
                let w = p.get(s.block).and_then(|b| b.words(s.cell));
                let sel = match (self.clicks.1, w) {
                    (2, Some(w)) => { let r = w.word_at(s.at.min(w.len().saturating_sub(1))); Sel { from: Spot { at: r.start, ..s }, to: Spot { at: r.end, ..s } } }
                    (3.., Some(w)) => Sel { from: Spot { at: 0, ..s }, to: Spot { at: w.len(), ..s } },
                    (2.., None) => { out.push(Out::Open(s.block)); s.into() }
                    _ if shift => Sel { from: self.sel.from, to: s },
                    _ => s.into(),
                };
                self.go(sel, now);
                self.drag = self.clicks.1 == 1;
            }
        }
        if resp.secondary_clicked() {
            ui.memory_mut(|m| m.request_focus(id));
            if let Some(s) = self.nearest(at) {
                // What is selected stays so if the click is on it.
                let on = p.index(s.block).and_then(|i| p.selected(self.sel, i, s.cell)).is_some_and(|r| r.contains(&s.at) || r.end == s.at) && !self.sel.is_empty();
                if !on {
                    self.go(s, now);
                }
                out.push(Out::Menu(s.block));
            }
        }
        if resp.dragged_by(egui::PointerButton::Primary) && self.drag
            && let Some(s) = self.nearest(at)
        {
            self.sel.to = s;
            self.since = now;
            // Near the edge of what is in sight, the page moves along.
            let clip = ui.clip_rect();
            let by = if at.y < clip.min.y + 20.0 { at.y - clip.min.y - 20.0 } else if at.y > clip.max.y - 20.0 { at.y - clip.max.y + 20.0 } else { 0.0 };
            if by != 0.0 {
                ui.scroll_with_delta(vec2(0.0, -by * 0.4));
                ui.ctx().request_repaint();
            }
        }
        if resp.clicked() {
            if let Some((b, c, n)) = thing {
                let tick = p.get(b).and_then(|x| x.words(c)).and_then(|w| w.things().get(n)).is_some_and(|x| matches!(x, Thing::Part(p) if draw::is_tick(p)));
                if tick && !self.only_read {
                    p.set(b, "Tick", self.sel, |x| {
                        if let Some(Thing::Part(q)) = x.words_mut(c).and_then(|w| w.thing_mut(n)) {
                            let on = q.what.as_ref().is_some_and(|w| w.1 == true);
                            q.what.as_mut().unwrap().1 = (!on).into();
                        }
                    });
                } else if !tick {
                    out.push(Out::Press(b, c, n));
                }
            } else if let Some(g) = goes.filter(|_| !shift) {
                out.push(Out::Follow(g, ctrl));
            }
        }
        self.focus = ui.memory(|m| m.has_focus(id));
        if self.focus {
            ui.memory_mut(|m| m.set_focus_lock_filter(id, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: false }));
        }
    }

    // ---- Drawing.

    /// Has to be called before the first box is drawn.
    pub fn begin(&mut self) {
        self.slots.clear();
        self.last = std::mem::take(&mut self.placed);
        self.from = 0;
        self.over = None;
    }

    /// Where a line lies that was drawn since `begin`.
    pub fn place(&self, block: u64) -> Option<Rect> {
        self.placed.iter().find(|o| o.block == block).map(|o| o.rect)
    }

    /// The caret, for the program that shows suggestions of Chinese and other scripts beside it, and for scrolling to it.
    pub fn end(&mut self, ui: &Ui) {
        let Some(o) = self.placed.iter().find(|o| o.block == self.sel.to.block && o.cell == self.sel.to.cell) else { return };
        let r = o.galley.as_ref().map_or(o.rect, |g| draw::caret(g, o.at, o.z, self.sel.to.at));
        if std::mem::take(&mut self.reveal) {
            ui.scroll_to_rect(r.expand2(vec2(0.0, 40.0)), None);
        }
        if self.focus && !self.still {
            ui.ctx().output_mut(|o| o.ime = Some(egui::output::IMEOutput { purpose: egui::IMEPurpose::Normal, rect: r, cursor_rect: r, should_interrupt_composition: false }));
        }
    }

    fn text(&mut self, ui: &mut Ui, t: &Theme, ty: &Type, p: &Page, i: usize, cell: usize, f: &Flat, at: Pos2, wide: f32, z: f32) -> f32 {
        let b = &p.blocks[i];
        // On its way a title is written as at its end, and stretched.
        let by = self.grown.filter(|_| matches!(b.kind, Kind::Box | Kind::Title)).map_or(1.0, |(size, k)| {
            let full = ty.of(b.kind, self.level(b.kind, b.level())).size.max(1.0);
            if b.kind == Kind::Box { size / full } else { egui::lerp(ty.of(b.kind, b.level()).size..=full, k) / full }
        });
        let (wide, z) = (wide / by, z * by);
        let job = if b.kind == Kind::Code { crate::code::colored(t, &ty.mono, f.text(), crate::code::lang(b.line.language.as_deref().unwrap_or("")), wide) } else { draw::job(t, ty, b.kind, self.level(b.kind, b.level()), f, wide) };
        let g = draw::lay(ui, job);
        let size = g.size() * z;
        let r = Rect::from_min_size(at, vec2(wide * z, size.y));
        if ui.is_rect_visible(r) {
            let painter = ui.painter().clone();
            for (s, n) in self.marks.iter().filter(|m| m.0.block == b.key && m.0.cell == cell) {
                draw::light(&painter, &g, at, z, s.at..s.at + n, t.hue(48.0).gamma_multiply(0.35));
            }
            if let Some(s) = p.selected(self.sel, i, cell) {
                draw::light(&painter, &g, at, z, s, t.c.accent.gamma_multiply(if self.focus { 0.45 } else { 0.25 }));
            }
            if self.moving { draw::paint_soon(ui, &painter, at, z, &g) } else { draw::paint(ui, &painter, at, z, &g) }
            let mouse = ui.input(|i| i.pointer.hover_pos());
            for (n, q) in draw::places(t, ty, f, &g, at, z) {
                draw::thing(ui, &painter, t, ty, &f.things()[n], n, q, z, mouse.is_some_and(|m| q.contains(m)));
            }
            if self.focus && !self.only_read && !self.still && self.sel.to.block == b.key && self.sel.to.cell == cell {
                let time = ui.input(|i| i.time) - self.since;
                if time % 1.06 < 0.53 {
                    let c = draw::caret(&g, at, z, self.sel.to.at);
                    painter.rect_filled(Rect::from_min_size(pos2(c.min.x - 0.5, c.min.y + 1.0), vec2((1.6 * z).max(1.2), c.height() - 2.0)), 0.0, t.c.text_strong);
                }
                ui.ctx().request_repaint_after_secs((0.53 - time % 0.53) as f32 + 0.01);
            }
        }
        self.placed.push(Placed { block: b.key, cell, rect: r, at, z, galley: Some(g) });
        size.y
    }

    /// Draws one block, and says how high it is.
    #[allow(clippy::too_many_arguments)]
    fn block(&mut self, ui: &mut Ui, t: &Theme, ty: &Type, p: &Page, i: usize, number: usize, at: Pos2, wide: f32, z: f32, lend: &mut dyn Lend, taken: &mut bool, out: &mut Vec<Out>) -> f32 {
        let b = p.blocks[i].clone();
        // Far from what is in sight, it only needs its height. What others draw can change while its line stays the same.
        let mark = if matches!(b.kind, Kind::Embed | Kind::Metal) { lend.mark(&b) as usize } else { 0 };
        let k = (Arc::as_ptr(&p.blocks[i]) as usize ^ mark, wide.to_bits());
        if let Some((a, w, h)) = self.high.get(&(b.key, 0))
            && (*a, *w) == k
        {
            let clip = ui.clip_rect().expand(200.0);
            let near = b.key == self.sel.to.block || self.wanted == Some(b.key);
            if !near && (at.y + h * z < clip.min.y || at.y > clip.max.y) {
                return h * z;
            }
        }
        let painter = ui.painter().clone();
        let left = draw::inset(&b);
        let h = match b.kind {
            Kind::Table => self.table(ui, t, ty, p, i, at, wide, z),
            Kind::Bullet | Kind::Numbered => {
                let h = self.text(ui, t, ty, p, i, 0, &b.text, at + vec2(left * z, 0.0), wide - left, z);
                let line = ty.text.size * 1.42 * z;
                let tick = b.text.text().starts_with(crate::flat::OBJECT);
                if b.kind == Kind::Numbered {
                    let g = draw::lay(ui, egui::text::LayoutJob::simple_singleline(format!("{number}."), egui::FontId::new(ty.text.size * z, ty.text.family.clone()), t.c.text_2));
                    painter.galley(at + vec2((left - 5.0) * z - g.size().x, (line - g.size().y) / 2.0), g, t.c.text_2);
                } else if !tick {
                    let c = at + vec2((left - 10.0) * z, line / 2.0);
                    match b.level() % 3 {
                        1 => painter.circle_filled(c, 2.3 * z, t.c.text_2),
                        2 => painter.circle_stroke(c, 2.3 * z, Stroke::new(1.0, t.c.text_2)),
                        _ => painter.rect_filled(Rect::from_center_size(c, vec2(4.0, 4.0) * z), 0.0, t.c.text_2),
                    };
                }
                h
            }
            Kind::Quote => {
                let mut h = self.text(ui, t, ty, p, i, 0, &b.text, at + vec2(left * z, 0.0), wide - left, z);
                if let Some(by) = &b.line.by {
                    let g = draw::lay(ui, egui::text::LayoutJob::simple(format!("— {by}"), egui::FontId::new(ty.small * z, ty.text.family.clone()), t.c.muted, (wide - left) * z));
                    let q = g.size().y;
                    painter.galley(at + vec2(left * z, h), g, t.c.muted);
                    h += q;
                }
                painter.rect_filled(Rect::from_min_size(at + vec2(2.0 * z, 0.0), vec2(3.0 * z, h)), 1.5 * z, t.c.accent.gamma_multiply(0.7));
                h
            }
            Kind::Code => {
                let spot = painter.add(egui::Shape::Noop);
                let h = self.text(ui, t, ty, p, i, 0, &b.text, at + vec2(left, 8.0) * z, wide - 2.0 * left, z) + 16.0 * z;
                let r = Rect::from_min_size(at, vec2(wide * z, h));
                painter.set(spot, egui::epaint::RectShape::new(r, 5.0 * z, t.c.inset, Stroke::new(1.0, t.c.border), StrokeKind::Inside));
                if let Some(l) = &b.line.language {
                    let g = draw::lay(ui, egui::text::LayoutJob::simple_singleline(l.clone(), egui::FontId::new(ty.small * z, ty.text.family.clone()), t.c.faint));
                    painter.galley(pos2(r.max.x - g.size().x - 8.0 * z, r.min.y + 4.0 * z), g, t.c.faint);
                }
                h
            }
            Kind::Divider => {
                let r = Rect::from_min_size(at, vec2(wide * z, 14.0 * z));
                painter.hline(r.x_range(), r.center().y, Stroke::new(1.0, t.c.border_strong));
                self.solid(ui, t, &b, r, z);
                r.height()
            }
            Kind::Embed | Kind::Metal => {
                let h = b.line.height.map_or_else(|| lend.height(ui, &b, wide), |h| h as f32) * z;
                let r = Rect::from_min_size(at, vec2(wide * z, h));
                if ui.is_rect_visible(r) {
                    let active = self.sel.is_empty() && self.sel.to.block == b.key;
                    if lend.draw(ui, &b, r, z, active) {
                        *taken = true;
                        if b.line.ui.is_some() && ui.input(|i| i.pointer.any_pressed()) {
                            self.go(Spot::new(b.key, 0), ui.input(|i| i.time));
                        }
                    }
                }
                // A node has a frame of its own.
                if self.focus || !lend.ends(&b) {
                    self.solid(ui, t, &b, r, z);
                } else {
                    self.placed.push(Placed { block: b.key, cell: 0, rect: r, at: r.min, z, galley: None });
                }
                h
            }
            Kind::Empty => {
                let r = Rect::from_min_size(at, vec2(wide * z, 76.0 * z));
                painter.rect(r, 5.0 * z, t.c.inset.gamma_multiply(0.5), Stroke::new(1.0, t.c.border), StrokeKind::Inside);
                if z > 0.75 && !self.only_read {
                    const FILL: [(&str, &str, &str); 6] = [("text", "text", "Text"), ("table", "table", "Table"), ("picture", "image", "Picture"), ("code", "code", "Code"), ("file", "file", "Any file"), ("area", "panels-top-left", "Part of an app")];
                    let w = 30.0;
                    let n = ((wide - 12.0) / w).floor().clamp(1.0, 6.0) as usize;
                    let from = r.center() - vec2(n as f32 * w / 2.0, w / 2.0);
                    for (j, (what, icon, tip)) in FILL.iter().take(n).enumerate() {
                        let q = Rect::from_min_size(from + vec2(j as f32 * w, 0.0), vec2(w - 4.0, w - 4.0));
                        let resp = ui.interact(q, Id::unique(("fill", b.key, j)), Sense::click());
                        icons::paint_in(&painter, q.shrink(5.0), icon, if resp.hovered() { t.c.text_strong } else { t.c.muted });
                        *taken |= resp.hovered();
                        if resp.clicked() {
                            out.push(Out::Fill(b.key, what));
                        }
                        resp.tip(*tip);
                    }
                }
                self.solid(ui, t, &b, r, z);
                r.height()
            }
            Kind::Panes | Kind::Wire => 0.0,
            _ => self.text(ui, t, ty, p, i, 0, &b.text, at, wide, z),
        };
        self.high.insert((b.key, 0), (k.0, k.1, h / z));
        h
    }

    /// Something that isn't text can be selected as a whole.
    fn solid(&mut self, ui: &Ui, t: &Theme, b: &Block, r: Rect, z: f32) {
        if self.sel.to.block == b.key && self.sel.is_empty() {
            ui.painter().rect_stroke(r.expand(1.0), 5.0 * z, Stroke::new(1.5, if self.focus { t.c.accent } else { t.c.border_strong }), StrokeKind::Outside);
        }
        self.placed.push(Placed { block: b.key, cell: 0, rect: r, at: r.min, z, galley: None });
    }

    fn table(&mut self, ui: &mut Ui, t: &Theme, ty: &Type, p: &Page, i: usize, at: Pos2, wide: f32, z: f32) -> f32 {
        let b = p.blocks[i].clone();
        let n = b.cells.first().map_or(1, Vec::len).max(1);
        // As wide as what is in them, as long as there is room.
        let shares: Vec<f32> = if b.line.widths.len() == n {
            let sum: f64 = b.line.widths.iter().sum();
            b.line.widths.iter().map(|w| (w / sum) as f32 * wide).collect()
        } else {
            let natural = natural(ui, t, ty, &b);
            if natural.iter().sum::<f32>() <= wide { natural } else { narrowed(&natural, wide) }
        };
        let all: f32 = shares.iter().sum();
        let painter = ui.painter().clone();
        let mut y = at.y;
        for (r, row) in b.cells.iter().enumerate() {
            let spot = painter.add(egui::Shape::Noop);
            let mut x = at.x;
            let mut high = ty.text.size * 1.42 * z;
            let first = self.placed.len();
            for (c, f) in row.iter().enumerate() {
                let head = r == 0 && b.line.header;
                let shown = if head { let mut f = f.clone(); f.change(0..f.len(), |l| l.bold = true); f } else { f.clone() };
                let h = self.text(ui, t, ty, p, i, r * n + c, &shown, pos2(x + PAD * z, y + 4.0 * z), shares[c] - 2.0 * PAD, z);
                high = high.max(h);
                x += shares[c] * z;
            }
            high += 8.0 * z;
            for (c, o) in self.placed[first..].iter_mut().enumerate() {
                let from = at.x + shares[..c].iter().sum::<f32>() * z;
                o.rect = Rect::from_min_size(pos2(from, y), vec2(shares[c] * z, high));
            }
            let q = Rect::from_min_size(pos2(at.x, y), vec2(all * z, high));
            let ground = if r == 0 && b.line.header { t.c.raised } else if r % 2 == 0 { mix(t.c.inset, t.c.raised, 0.3).gamma_multiply(0.4) } else { egui::Color32::TRANSPARENT };
            painter.set(spot, egui::epaint::RectShape::filled(q, 0.0, ground));
            y += high;
            painter.hline(q.x_range(), y, Stroke::new(1.0, t.c.border));
        }
        let mut x = at.x;
        for w in std::iter::once(&0.0).chain(&shares) {
            x += w * z;
            painter.vline(x, at.y..=y, Stroke::new(1.0, t.c.border));
        }
        painter.hline(at.x..=x, at.y, Stroke::new(1.0, t.c.border));
        y - at.y
    }

    /// The lines of a box below its title. How high they are.
    #[allow(clippy::too_many_arguments)]
    pub fn body(&mut self, ui: &mut Ui, p: &Page, b: &Boxed, at: Pos2, wide: f32, z: f32, lend: &mut dyn Lend, taken: &mut bool, out: &mut Vec<Out>) -> f32 {
        let t = th(ui);
        let ty = self.ty(&t);
        let lines: Vec<usize> = (b.own.start + 1..b.own.end).collect();
        let mut y = at.y;
        let mut last: Option<Kind> = None;
        let mut numbers: Vec<usize> = vec![];
        // Text that follows each other is one slot, and so is anything else.
        let mut run: Option<(u64, f32)> = None;
        let mut any = false;
        for i in &lines {
            let x = &p.blocks[*i];
            if x.kind == Kind::Panes {
                if let Some((k, from)) = run.take() {
                    self.slots.push((k, wide, (y - from) / z));
                }
                if let Some(tiles) = x.line.panes.clone() {
                    y += if any { GAP * z } else { 0.0 };
                    let mut cx = Slots { p, b, z, lend, taken, out };
                    y += self.tiles(ui, &t, &ty, &mut cx, &tiles, pos2(at.x, y), wide);
                    any = true;
                }
                last = None;
                continue;
            }
            if x.kind.is_hidden() || x.line.slot.is_some() {
                continue;
            }
            if !x.kind.is_words() || run.is_none() {
                if let Some((k, from)) = run.take() {
                    self.slots.push((k, wide, (y - from) / z));
                }
                y += if any { GAP * z } else { 0.0 };
                last = None;
            }
            y += space(last, x.kind) * z;
            let n = count(&mut numbers, x);
            let from = y;
            y += self.block(ui, &t, &ty, p, *i, n, pos2(at.x, y), wide, z, lend, taken, out);
            if x.kind.is_words() {
                run.get_or_insert((x.key, from));
            } else {
                self.slots.push((x.key, wide, (y - from) / z));
            }
            any = true;
            last = Some(x.kind);
        }
        if let Some((k, from)) = run {
            self.slots.push((k, wide, (y - from) / z));
        }
        y - at.y
    }

    #[allow(clippy::too_many_arguments)]
    fn tiles(&mut self, ui: &mut Ui, t: &Theme, ty: &Type, cx: &mut Slots, l: &Tiles<Slot>, at: Pos2, wide: f32) -> f32 {
        const SIDE: f32 = GAP;
        let z = cx.z;
        let parts = |n: usize, shares: &[f64]| -> Vec<f32> {
            let room = wide - SIDE * (n as f32 - 1.0);
            let sum: f64 = shares.iter().sum();
            (0..n).map(|i| if shares.len() == n && sum > 0.0 { (shares[i] / sum) as f32 * room } else { room / n as f32 }).collect()
        };
        match l.way() {
            Err(s) => self.slot(ui, t, ty, cx, s, at, wide),
            Ok(w) => {
                let across = matches!(w.word, "row" | "beside");
                let n = match &w.inner { Inner::Panes(x) => x.len(), Inner::Slots(x) => x.len() };
                // Too narrow for all of them: one below the other.
                let across = across && wide / n.max(1) as f32 > 90.0;
                let widths = match l {
                    _ if !across => vec![wide; n],
                    Tiles::Row(r) if r.sizes == Some(Sizes::Fit) => {
                        let (asks, room): (Vec<f32>, f32) = (r.row.iter().map(|s| self.asks(ui, t, ty, cx, s)).collect(), wide - SIDE * (n as f32 - 1.0));
                        let sum: f32 = asks.iter().sum();
                        if sum <= room { asks.iter().map(|w| w / sum * room).collect() } else { narrowed(&asks, room) }
                    }
                    _ => parts(n, w.shares),
                };
                // All slots of an even column are as high as the highest was in the last picture.
                let even = match l {
                    Tiles::Column(c) if c.sizes == Some(Sizes::Even) => c.column.first().and_then(|s| if let Slot::Named(s) = s { Some((cx.b.key, s.clone())) } else { None }),
                    _ => None,
                };
                let tall = even.as_ref().and_then(|k| self.tall.get(k)).copied().unwrap_or(0.0);
                let mut most = 0.0f32;
                let (mut x, mut y, mut high) = (at.x, at.y, 0.0f32);
                for i in 0..n {
                    let here = pos2(x, y);
                    let h = match &w.inner {
                        Inner::Panes(l) => self.tiles(ui, t, ty, cx, &l[i], here, widths[i]),
                        Inner::Slots(s) => self.slot(ui, t, ty, cx, &s[i], here, widths[i]),
                    };
                    most = most.max(h / z);
                    let h = h.max(tall * z);
                    if across {
                        x += (widths[i] + SIDE) * z;
                        high = high.max(h);
                    } else {
                        y += h + GAP * z;
                        high = y - at.y - GAP * z;
                    }
                }
                if let Some(k) = even.filter(|_| (most - tall).abs() > 0.5) {
                    self.tall.insert(k, most);
                    ui.ctx().request_repaint();
                }
                high
            }
        }
    }

    /// How wide a slot would be if only what is in it counted.
    fn asks(&self, ui: &Ui, t: &Theme, ty: &Type, cx: &Slots, s: &Slot) -> f32 {
        // What has no width of its own, as a picture, a file or an app, and an empty slot with its buttons.
        const USUAL: f32 = 300.0;
        const NOTHING: f32 = 120.0;
        let Slot::Named(name) = s else { return NOTHING };
        let one = |b: &Block| match b.kind {
            Kind::Table => natural(ui, t, ty, b).iter().sum(),
            Kind::Empty => NOTHING,
            Kind::Divider => 0.0,
            k if k.is_words() => {
                let left = draw::inset(b);
                // Letters aren't exactly as wide at every size.
                draw::lay(ui, draw::job(t, ty, k, self.level(k, b.level()), &b.text, f32::INFINITY)).size().x * 1.05 + if k == Kind::Code { 2.0 * left } else { left } + 2.0
            }
            _ => USUAL,
        };
        let own = (cx.b.own.start + 1..cx.b.own.end).map(|i| &cx.p.blocks[i]).filter(|x| x.line.slot.as_ref() == Some(name) && !x.kind.is_hidden());
        own.map(|b| one(b)).fold(40.0, f32::max)
    }

    #[allow(clippy::too_many_arguments)]
    fn slot(&mut self, ui: &mut Ui, t: &Theme, ty: &Type, cx: &mut Slots, s: &Slot, at: Pos2, wide: f32) -> f32 {
        let Slot::Named(name) = s else { return 0.0 };
        let mut y = at.y;
        let mut last = None;
        let mut first = None;
        let mut numbers = vec![];
        for i in cx.b.own.start + 1..cx.b.own.end {
            let x = &cx.p.blocks[i];
            if x.line.slot.as_ref() != Some(name) || x.kind.is_hidden() {
                continue;
            }
            y += space(last, x.kind) * cx.z;
            let n = count(&mut numbers, x);
            y += self.block(ui, t, ty, cx.p, i, n, pos2(at.x, y), wide, cx.z, cx.lend, cx.taken, cx.out);
            last = Some(x.kind);
            first.get_or_insert(x.key);
        }
        if let Some(k) = first {
            self.slots.push((k, wide, (y - at.y) / cx.z));
        }
        y - at.y
    }

    /// How large the title of a box at this level is written.
    pub fn title_size(&self, t: &Theme, level: u32) -> f32 {
        self.ty(t).of(Kind::Box, self.level(Kind::Box, level)).size.max(1.0)
    }

    /// The title of a box, as text.
    pub fn title(&mut self, ui: &mut Ui, p: &Page, b: &Boxed, at: Pos2, wide: f32, z: f32) -> f32 {
        let t = th(ui);
        let ty = self.ty(&t);
        let x = p.blocks[b.own.start].clone();
        let h = self.text(ui, &t, &ty, p, b.own.start, 0, &x.text, at, wide, z);
        self.headed = h / z;
        if x.text.is_empty() && self.sel.to.block == x.key && self.focus {
            let g = draw::lay(ui, draw::job(&t, &ty, Kind::Box, self.level(Kind::Box, b.level), &"Title".into(), wide));
            draw::paint(ui, &ui.painter().clone().with_clip_rect(ui.clip_rect()), at, z, &faded(ui, &g, t.c.faint));
        }
        h
    }
}

/// At the sides of what is in a cell.
const PAD: f32 = 7.0;

/// How wide the columns of a table are by what is in them.
fn natural(ui: &Ui, t: &Theme, ty: &Type, b: &Block) -> Vec<f32> {
    let one = |f: &Flat| draw::lay(ui, draw::job(t, ty, Kind::Text, 1, f, f32::INFINITY)).size().x;
    let of = |c: usize| {
        let head = b.cells.first().filter(|_| b.line.header).map_or(0.0, |r| { let mut f = r[c].clone(); f.change(0..f.len(), |l| l.bold = true); one(&f) });
        // Letters aren't exactly as wide at every size.
        b.cells.iter().take(60).map(|r| one(&r[c])).fold(head, f32::max).max(30.0) * 1.05 + 2.0 * PAD + 2.0
    };
    (0..b.cells.first().map_or(1, Vec::len).max(1)).map(of).collect()
}

/// For those that don't all have as much room as they ask for: the narrow ones have it, and the others share what is left.
fn narrowed(asks: &[f32], room: f32) -> Vec<f32> {
    let fair = room / asks.len() as f32;
    let (small, large): (f32, f32) = asks.iter().fold((0.0, 0.0), |a, w| if *w <= fair { (a.0 + w, a.1) } else { (a.0, a.1 + w.sqrt()) });
    asks.iter().map(|w| if *w <= fair { *w } else { (room - small) * w.sqrt() / large }).collect()
}

/// The same text in one color.
fn faded(ui: &Ui, g: &Galley, c: egui::Color32) -> Arc<Galley> {
    let mut j = (*g.job).clone();
    j.sections.iter_mut().for_each(|s| s.format.color = c);
    draw::lay(ui, j)
}

struct Slots<'a> {
    p: &'a Page,
    b: &'a Boxed,
    z: f32,
    lend: &'a mut dyn Lend,
    taken: &'a mut bool,
    out: &'a mut Vec<Out>,
}

/// The space between two blocks.
fn space(last: Option<Kind>, now: Kind) -> f32 {
    let list = |k: Kind| matches!(k, Kind::Bullet | Kind::Numbered);
    match (last, now) {
        (None, _) => 0.0,
        (Some(a), b) if list(a) && list(b) => 1.0,
        (_, Kind::Title) => 12.0,
        (Some(Kind::Title), _) => 3.0,
        _ => 6.0,
    }
}

/// The number of a point in its list.
fn count(numbers: &mut Vec<usize>, b: &Block) -> usize {
    let l = b.level().max(1) as usize;
    match b.kind {
        Kind::Numbered => {
            let new = numbers.len() < l || numbers[l - 1] == 0;
            numbers.resize(l, 0);
            numbers[l - 1] = if new { b.line.start.unwrap_or(1) as usize } else { numbers[l - 1] + 1 };
            numbers[l - 1]
        }
        Kind::Bullet => { numbers.truncate(l); 0 }
        _ => { numbers.clear(); 0 }
    }
}

/// Shown where a file or an app is missing.
pub fn missing(ui: &mut Ui, r: Rect, icon: &str, title: &str, text: &str) {
    let t = th(ui);
    ui.painter().rect(r, t.round(), t.c.inset, Stroke::new(1.0, t.c.border), StrokeKind::Inside);
    ui.scope_builder(egui::UiBuilder::new().max_rect(r.shrink(6.0)), |ui| {
        ui.set_clip_rect(r.intersect(ui.clip_rect()));
        if r.height() > 110.0 { show::nothing(ui, icon, title, text) } else { ui.ent(icon, title); }
    });
}
