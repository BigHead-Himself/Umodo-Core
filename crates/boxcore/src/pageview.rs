//! A page: its boxes one below the other, or beside each other, read as one document.

use crate::draw;
use crate::guest::{self, Asked, Guest};
use crate::edit::{Editor, Lend, Out};
use crate::page::{Boxed, Do, Kind, Page, Spot};
use crate::slide::{self, Pose, Shapes};
use crate::tile::Tiler;
use egui::{Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use metalcore::theme::{Theme, mix, th};
use metalcore::*;
use std::collections::HashMap;
use umodo_formats::types::metal::{Inner, Layout};
use umodo_formats::types::canvas::Pages;
use umodo_formats::types::look::Fonts;
use umodo_formats::types::text::{Boxes, PageHead};

/// How boxes look on a page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    /// Their titles look like those of a document.
    #[default]
    Titles,
    /// Each is a panel with a header.
    Panels,
}

impl Style {
    pub const ALL: [(Style, &'static str, &'static str); 2] = [(Style::Titles, "titles", "Titles"), (Style::Panels, "panels", "Panels")];
    /// The name that files say.
    pub fn word(self) -> &'static str {
        Self::ALL.iter().find(|s| s.0 == self).unwrap().1
    }

    pub fn of(name: Option<&str>) -> Style {
        Self::ALL.iter().find(|s| Some(s.1) == name).map_or(Style::Titles, |s| s.0)
    }
}

/// How a page looks: what it says itself, and for the rest what its space says.
pub fn worn(own: &PageHead, all: &Pages) -> Pages {
    let (a, b) = (own.fonts.clone().unwrap_or_default(), all.fonts.clone().unwrap_or_default());
    let f = Fonts { text: a.text.or(b.text), title: a.title.or(b.title), mono: a.mono.or(b.mono), small: a.small.or(b.small), ..Default::default() };
    Pages { theme: own.theme.clone().or(all.theme.clone()), fonts: (f != Fonts::default()).then_some(f), width: own.width.or(all.width), ..Default::default() }
}

/// What was done to a box with its header.
#[derive(Clone, Debug, PartialEq)]
pub enum BoxDid {
    Dive(u64),
    Slide(u64),
    Menu(u64),
    /// It is dragged: another one takes it in, or it is let go somewhere.
    Dragged(u64),
    Active(u64),
    /// One that is only there for now.
    Guest(String, Asked),
}

#[derive(Default)]
pub struct PageView {
    pub edit: Editor,
    /// Boxes that are folded away, or open although they are so at first.
    pub folded: HashMap<u64, bool>,
    /// The one that was clicked last.
    pub active: Option<u64>,
    pub selected: Vec<u64>,
    /// Numbers on boxes: 1.2.3
    pub numbers: bool,
    /// How wide the text is, if the page doesn't say it.
    pub wide: f32,
    /// How the pages of its space look that don't say so themselves.
    pub usual: Pages,
    /// Only this box and what is under it is shown.
    pub only: Option<u64>,
    /// Go there with the next picture.
    pub to: Option<u64>,
    /// Which box is where, on the screen.
    pub at: Vec<(u64, Rect)>,
    /// The same with all that it takes to move them to a canvas, and how high the whole page is.
    pub poses: Vec<Pose>,
    pub high: f32,
    drag: Option<u64>,
    drop: Option<(u64, Where)>,
    pub scroll: f32,
    /// Where it is to be scrolled to.
    pub scroll_to: Option<f32>,
    /// Boxes that aren't part of the page, each in a row to itself, and the one to go to with the next picture.
    pub guests: Vec<Guest>,
    pub to_guest: Option<String>,
    /// The box that is nearest to the middle of what is seen.
    pub near: Option<u64>,
    /// Bullets and edges, of the boxes and of what is right under the title.
    pub tiler: Tiler,
    pub first: Tiler,
    /// The mouse is where the boxes are, and not on what lies right under the title.
    below: bool,
    /// What a box has around its lines.
    frames: HashMap<u64, [f32; 4]>,
    /// How high boxes are that lie beside higher ones, and how high they are by what is in them.
    tall: HashMap<u64, f32>,
    real: HashMap<u64, f32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Where {
    Before,
    After,
    Under,
}

const PAD: f32 = 12.0;
const GAP: f32 = crate::tile::GAP;

impl PageView {
    pub fn is_folded(&self, p: &Page, key: u64) -> bool {
        let first = || p.get(key).is_some_and(|b| b.line.fold == Some(umodo_formats::types::metal::Fold::Closed));
        self.folded.get(&key).copied().unwrap_or_else(first)
    }

    /// Is tiling mode on?
    pub fn is_tiled(&self) -> bool {
        self.tiler.hand.bullets || self.first.hand.bullets
    }

    /// Gives all slots of the active pane the same width, or as much room as what is in each needs. `first`: the active box is the
    /// page itself, so that it is about what lies right under the title. In tiling mode, the mouse says which one it is.
    pub fn size(&mut self, first: bool, sizing: tmec::Sizing) {
        let first = if self.is_tiled() { !self.below } else { first };
        if first { self.first.sizes = Some(sizing) } else { self.tiler.sizes = Some(sizing) }
    }

    /// Shows the page in all the room there is.
    pub fn show(&mut self, ui: &mut Ui, id: Id, p: &mut Page, lend: &mut dyn Lend) -> (Vec<Out>, Vec<BoxDid>) {
        let t = th(ui);
        let (mut out, mut did) = (vec![], vec![]);
        self.edit.only_read |= p.locked.is_some();
        self.edit.still = self.is_tiled();
        self.edit.keys(ui, p);
        self.edit.begin();
        self.edit.wanted = self.to;
        let boxes = p.boxes();
        if self.active.is_none_or(|a| !boxes.iter().any(|b| b.key == a)) {
            self.active = boxes.first().map(|b| b.key);
        }
        self.at.clear();
        self.poses.clear();
        let look = worn(&p.head, &self.usual);
        let style = Style::of(look.theme.as_deref());
        self.edit.wear(look.fonts.as_ref().map(|f| fonts::faces(ui.ctx(), f)).unwrap_or_default());
        let room = ui.available_rect_before_wrap();
        let mut taken = false;
        let mut area = egui::ScrollArea::vertical().id_salt(id).auto_shrink(false);
        if let Some(y) = self.scroll_to.take() {
            area = area.vertical_scroll_offset(y);
        }
        let o = area.show(ui, |ui| {
            let ground = Editor::ground(ui, id.with("text"), room);
            let r = ui.max_rect();
            let usual = if self.wide > 0.0 { self.wide } else { 760.0 };
            let wide = look.width.map_or(usual, |w| w as f32).min(r.width() - 28.0).max(120.0);
            let x = r.min.x + ((r.width() - wide) / 2.0).max(14.0);
            let top = ui.cursor().min.y;
            let mut y = top + 18.0;
            let first = match self.only.and_then(|k| boxes.iter().position(|b| b.key == k)) {
                Some(i) => i,
                None => 0,
            };
            let end = boxes[first].end;
            let root = boxes[first].clone();
            self.edit.lift = root.level;
            // The page itself: its title, and what is right under it.
            y += self.root(ui, &t, p, &root, first == 0, pos2(x, y), wide, lend, &mut taken, &mut out);
            let kids: Vec<Boxed> = boxes.iter().skip(first + 1).filter(|b| b.own.start < end).cloned().collect();
            let mut cx = Draw { boxes: &kids, style, t: &t, lend, taken: &mut taken, out: &mut out, did: &mut did, inside: false, tall: HashMap::new(), shown: vec![], to: None };
            let from = pos2(x, y);
            y = self.boxes(ui, &mut cx, p, p.head.boxes.clone().as_ref(), from, wide);
            // Those that belong to no box of the page are at its end.
            y += self.guests_at(ui, &mut cx, None, pos2(x, y), wide);
            let to = cx.to.take();
            // Room to click into below the last line.
            let end = y + (room.height() * 0.4).max(60.0);
            ui.allocate_rect(Rect::from_min_max(pos2(r.min.x, top), pos2(r.max.x, end)), Sense::hover());
            self.edit.end(ui);
            if let Some(r) = to {
                self.to_guest = None;
                ui.scroll_to_rect_animation(r.expand2(vec2(0.0, 14.0)), Some(egui::Align::Center), egui::style::ScrollAnimation::none());
            }
            let mid = room.center();
            self.near = self.at.iter().filter(|a| a.0 != root.key).min_by(|a, b| (a.1.center().y - mid.y).abs().total_cmp(&(b.1.center().y - mid.y).abs())).map(|a| a.0);
            // A box, or a title in one. If that is folded away, its box.
            let at = |k: u64| self.at.iter().find(|a| a.0 == k).map(|a| a.1);
            if let Some(k) = self.to.take()
                && let Some(r) = at(k).or_else(|| self.edit.place(k)).or_else(|| at(p.box_of(k)?))
            {
                ui.scroll_to_rect(Rect::from_min_size(r.min - vec2(0.0, 12.0), vec2(1.0, room.height() * 0.8)), Some(egui::Align::Min));
            }
            self.drop_box(ui, p, &t);
            // One tap on Shift shows the bullets of all.
            let on = self.tiler.hand.bullets && self.first.hand.bullets;
            let shut: Vec<u64> = kids.iter().map(|b| b.key).filter(|k| self.is_folded(p, *k)).collect();
            let below = ui.input(|i| i.pointer.latest_pos()).is_some_and(|m| m.y >= from.y - GAP) && !kids.is_empty();
            self.below = below;
            for i in 0..2 {
                let one = if i == 0 { &mut self.first } else { &mut self.tiler };
                if (i == 1) != below && !one.is_busy() || i == 1 && kids.is_empty() {
                    continue;
                }
                one.hand.bullets &= (i == 1) == below;
                let shut = |k: u64| shut.contains(&k);
                let top = self.at.iter().find(|a| a.0 == root.key).map_or(from, |a| a.1.left_bottom());
                let q = crate::tile::Where {
                    kind: tmec::Kind::Page,
                    boxes: if i == 0 { std::slice::from_ref(&root) } else { &kids },
                    origin: if i == 0 { top } else { from },
                    z: 1.0,
                    wide,
                    frames: &self.frames,
                    shut: &shut,
                    room: room.intersect(ui.clip_rect()),
                };
                one.run(ui, p, &mut self.edit, q, &mut taken);
            }
            if on {
                // The mouse goes from one to the other, and what was done with a bullet ends it for both.
                let still = if below { self.tiler.hand.bullets } else { self.first.hand.bullets };
                (self.first.hand.bullets, self.tiler.hand.bullets) = (still, still);
            }
            let below = ui.input(|i| i.pointer.interact_pos()).is_some_and(|m| m.y > y + 4.0) && ui.input(|i| i.pointer.primary_pressed()) && ui.rect_contains_pointer(room);
            self.edit.mouse(ui, p, id.with("text"), &ground, taken, &mut out);
            if below && !taken && !self.edit.only_read {
                self.below(ui, p);
            }
        });
        self.scroll = o.state.clamped_offset().y;
        self.high = o.content_size.y;
        if self.edit.focus && let Some(b) = p.box_of(self.edit.sel.to.block) && self.active != Some(b) {
            self.active = Some(b);
            did.push(BoxDid::Active(b));
        }
        (out, did)
    }

    /// A click below everything goes on with the text.
    fn below(&mut self, ui: &Ui, p: &mut Page) {
        let now = ui.input(|i| i.time);
        let last = p.blocks.last().cloned();
        match last {
            Some(b) if b.kind == Kind::Text => self.edit.go(p.last(), now),
            Some(b) => {
                let s = Spot::new(b.key, b.text.len()).into();
                self.edit.sel = s;
                let mut new = None;
                p.change("New line", s, |p| new = Some(p.put(usize::MAX, crate::page::Block::new(Kind::Text, ""))));
                if let Some(k) = new {
                    self.edit.go(Spot::new(k, 0), now);
                }
            }
            None => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn root(&mut self, ui: &mut Ui, t: &Theme, p: &Page, b: &Boxed, whole: bool, at: Pos2, wide: f32, lend: &mut dyn Lend, taken: &mut bool, out: &mut Vec<Out>) -> f32 {
        let mut y = at.y;
        let from = slide::drawn(ui);
        let x = &p.blocks[b.own.start];
        // A page without a title only shows the room for one while there is nothing else.
        if !x.text.is_empty() || !whole || p.blocks.len() < 3 || self.edit.sel.to.block == b.key {
            let h = self.edit.title(ui, p, b, pos2(at.x, y), wide, 1.0);
            if x.text.is_empty() && !(self.edit.focus && self.edit.sel.to.block == b.key) {
                let g = draw::lay(ui, draw::job(t, &self.edit.ty(t), Kind::Box, 0, &"Title".into(), wide));
                ui.painter().add(egui::epaint::TextShape::new(pos2(at.x, y), g, t.c.faint).with_override_text_color(t.c.faint));
            }
            y += h + 10.0;
        }
        self.at.push((b.key, Rect::from_min_size(at, vec2(wide, y - at.y))));
        let head = y;
        if b.own.len() > 1 {
            y += self.edit.body(ui, p, b, pos2(at.x, y), wide, 1.0, lend, taken, out) + GAP;
        }
        let none = egui::Color32::TRANSPARENT;
        self.poses.push(Pose {
            key: b.key,
            r: Rect::from_min_max(at, pos2(at.x + wide, y)),
            z: 1.0,
            title: egui::Vec2::ZERO,
            gap: 10.0,
            side: 0.0,
            top: 0.0,
            size: self.edit.title_size(t, x.level()),
            file: (b.own.len() == 2).then(|| Rect::from_min_max(pos2(at.x, head), pos2(at.x + wide, y - GAP))),
            down: 0.0,
            open: true,
            there: true,
            ground: none,
            edge: none,
            head: none,
            round: 0.0,
            shadow: false,
            shapes: Shapes { all: from..slide::drawn(ui), ..Default::default() },
        });
        y - at.y
    }

    /// The boxes as they lie: those that the page names, and below them all others.
    fn boxes(&mut self, ui: &mut Ui, cx: &mut Draw, p: &Page, lie: Option<&Boxes>, at: Pos2, wide: f32) -> f32 {
        let mut done: Vec<u64> = vec![];
        let mut y = at.y;
        if let Some(l) = lie.filter(|_| self.only.is_none()) {
            y += self.lie(ui, cx, p, l, pos2(at.x, y), wide, &mut done);
            for k in done.clone() {
                y += self.guests_at(ui, cx, Some(k), pos2(at.x, y), wide);
            }
        }
        let mut hidden = 0..0;
        for b in cx.boxes {
            if done.contains(&b.key) || hidden.contains(&b.own.start) {
                continue;
            }
            y += self.one(ui, cx, p, b, pos2(at.x, y), wide) + GAP;
            y += self.guests_at(ui, cx, Some(b.key), pos2(at.x, y), wide);
            if self.is_folded(p, b.key) {
                hidden = b.own.start..b.end;
            }
        }
        let now = std::mem::take(&mut cx.tall);
        if now.len() != self.tall.len() || now.iter().any(|(k, h)| self.tall.get(k).is_none_or(|x| (x - h).abs() > 0.5)) {
            self.tall = now;
            ui.ctx().request_discard("boxes beside each other have other heights");
        }
        y
    }

    /// The guests below a box. None: all that are left.
    fn guests_at(&mut self, ui: &mut Ui, cx: &mut Draw, below: Option<u64>, at: Pos2, wide: f32) -> f32 {
        if self.guests.is_empty() || self.only.is_some() {
            return 0.0;
        }
        let mut y = 0.0;
        for g in std::mem::take(&mut self.guests) {
            if !cx.shown.contains(&g.name) && (below.is_none() || g.after == below) {
                let r = Rect::from_min_size(at + vec2(0.0, y), vec2(wide, g.size.y.max(80.0)));
                if let Some(a) = guest::show(ui, cx.lend, &g, r, 1.0, false, cx.taken) {
                    cx.did.push(BoxDid::Guest(g.name.clone(), a));
                }
                if self.to_guest.as_ref() == Some(&g.name) {
                    cx.to = Some(r);
                }
                cx.shown.push(g.name.clone());
                y += r.height() + GAP;
            }
            self.guests.push(g);
        }
        y
    }

    /// How high a part of the page is by what is in it.
    fn natural(&self, boxes: &[Boxed], p: &Page, l: &Boxes) -> f32 {
        match l {
            Boxes::One(id) => boxes.iter().find(|b| p.blocks[b.own.start].line.id.as_ref() == Some(id)).and_then(|b| self.real.get(&b.key)).copied().unwrap_or(0.0),
            Boxes::Beside(x) => x.beside.iter().map(|l| self.natural(boxes, p, l)).fold(0.0, f32::max),
            Boxes::Stacked(x) => x.stacked.iter().map(|l| self.natural(boxes, p, l)).sum::<f32>() + GAP * (x.stacked.len() as f32 - 1.0),
        }
    }

    /// Gives it all of a height: those on top of each other share it as their contents do.
    fn stretch(&self, boxes: &[Boxed], p: &Page, l: &Boxes, high: f32, out: &mut HashMap<u64, f32>) {
        match l {
            Boxes::One(id) => {
                if let Some(b) = boxes.iter().find(|b| p.blocks[b.own.start].line.id.as_ref() == Some(id)) {
                    out.insert(b.key, high);
                }
            }
            Boxes::Beside(x) => x.beside.iter().for_each(|l| self.stretch(boxes, p, l, high, out)),
            Boxes::Stacked(x) => {
                let all: Vec<f32> = x.stacked.iter().map(|l| self.natural(boxes, p, l)).collect();
                let k = (high - GAP * (all.len() as f32 - 1.0)) / all.iter().sum::<f32>().max(1.0);
                x.stacked.iter().zip(all).for_each(|(l, h)| self.stretch(boxes, p, l, h * k, out));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn lie(&mut self, ui: &mut Ui, cx: &mut Draw, p: &Page, l: &Boxes, at: Pos2, wide: f32, done: &mut Vec<u64>) -> f32 {
        match l.way() {
            Err(id) => {
                let Some(b) = cx.boxes.iter().find(|b| p.blocks[b.own.start].line.id.as_deref() == Some(id)) else { return 0.0 };
                if done.contains(&b.key) {
                    return 0.0;
                }
                done.push(b.key);
                let h = self.one(ui, cx, p, b, at, wide);
                h.max(self.tall.get(&b.key).copied().unwrap_or(0.0)) + GAP
            }
            Ok(w) => {
                let Inner::Panes(l) = &w.inner else { return 0.0 };
                let n = l.len().max(1);
                let beside = w.word == "beside" && wide / n as f32 > 180.0;
                if !beside {
                    let mut y = 0.0;
                    for x in l.iter() {
                        let n = done.len();
                        y += self.lie(ui, cx, p, x, at + vec2(0.0, y), wide, done);
                        let inside = cx.inside;
                        for k in done[n..].to_vec().into_iter().filter(|_| !inside) {
                            y += self.guests_at(ui, cx, Some(k), at + vec2(0.0, y), wide);
                        }
                    }
                    return y;
                }
                let inside = std::mem::replace(&mut cx.inside, true);
                let room = wide - GAP * (n as f32 - 1.0);
                let sum: f64 = w.shares.iter().sum();
                let mut x = at.x;
                let mut high = 0.0f32;
                for (i, b) in l.iter().enumerate() {
                    let q = if w.shares.len() == n && sum > 0.0 { (w.shares[i] / sum) as f32 * room } else { room / n as f32 };
                    high = high.max(self.lie(ui, cx, p, b, pos2(x, at.y), q, done));
                    x += q + GAP;
                }
                cx.inside = inside;
                if !inside {
                    // All of them are as high as the highest.
                    high = l.iter().map(|b| self.natural(cx.boxes, p, b)).fold(0.0, f32::max) + GAP;
                    l.iter().for_each(|b| self.stretch(cx.boxes, p, b, high - GAP, &mut cx.tall));
                }
                high
            }
        }
    }

    /// One box with its edge, its header and its lines.
    fn one(&mut self, ui: &mut Ui, cx: &mut Draw, p: &Page, b: &Boxed, at: Pos2, wide: f32) -> f32 {
        let t = cx.t;
        let x = p.blocks[b.own.start].clone();
        let folded = self.is_folded(p, b.key);
        let panels = cx.style == Style::Panels;
        let id = Id::unique(("box", b.key));
        let first = slide::drawn(ui);
        let spot = ui.painter().add(egui::Shape::Noop);
        let head = ui.painter().add(egui::Shape::Noop);
        let was = ui.ctx().data(|d| d.get_temp::<Rect>(id));
        let mouse = ui.input(|i| i.pointer.hover_pos());
        let over = was.is_some_and(|r| mouse.is_some_and(|m| r.contains(m))) && ui.rect_contains_pointer(ui.clip_rect());
        let active = self.active == Some(b.key);
        let named = !x.text.is_empty() || self.edit.sel.to.block == b.key;
        let left = at.x + PAD;
        let mut y = at.y + if named { 7.0 } else { PAD };
        let mut inner = wide - 2.0 * PAD;
        let tools = 118.0f32.min(inner * 0.5);
        let number = if self.numbers { b.number.iter().map(usize::to_string).collect::<Vec<_>>().join(".") } else { String::new() };
        let mut from = left;
        let counted = slide::drawn(ui);
        if named && !number.is_empty() {
            let r = metalcore::draw::line(ui, &number, t.small(), t.c.faint, 80.0);
            let w = r.size().x + 8.0;
            ui.painter().galley(pos2(left, y + 6.0), r, t.c.faint);
            from += w;
        }
        let counted = counted..slide::drawn(ui);
        if named {
            let h = self.edit.title(ui, p, b, pos2(from, y), inner - (from - left) - if over { tools } else { 0.0 }, 1.0);
            y += h + 4.0;
        }
        let top = Rect::from_min_max(at, pos2(at.x + wide, if named { y } else { at.y + PAD }));
        if named && panels {
            let r = t.round();
            ui.painter().set(head, egui::epaint::RectShape::filled(top.shrink(1.0), egui::CornerRadius { sw: 0, se: 0, ..r }, t.c.raised));
        }
        if named {
            y += if panels { 8.0 } else { 2.0 };
        }
        let body = y;
        let mut more = slide::drawn(ui);
        if !folded && b.own.len() > 1 {
            inner = inner.max(60.0);
            y += self.edit.body(ui, p, b, pos2(left, y), inner, 1.0, cx.lend, cx.taken, cx.out);
            more = slide::drawn(ui);
        } else if folded {
            let n = p.blocks[b.own.start + 1..b.end].iter().map(|b| b.text.text().split_whitespace().count()).sum::<usize>();
            let g = metalcore::draw::line(ui, &format!("{n} words folded away"), t.small(), t.c.faint, inner);
            y += g.size().y;
            ui.painter().galley(pos2(left, y - g.size().y), g, t.c.faint);
        }
        let r = Rect::from_min_max(at, pos2(at.x + wide, y + if named || b.own.len() > 1 { PAD - 2.0 } else { 20.0 }));
        let real = r.height();
        self.real.insert(b.key, real);
        self.frames.insert(b.key, [PAD, body - at.y, PAD, r.max.y - y]);
        let r = r.with_max_y(r.max.y.max(at.y + self.tall.get(&b.key).copied().unwrap_or(0.0)));
        // Deeper ones are a little darker, and every box has an edge that can be seen.
        let tint = x.line.tint.map(|h| h as f32);
        let ground = if panels { mix(t.c.panel, t.c.inset, 0.25 * (b.level.min(4) as f32 - 1.0)) } else { t.c.panel.gamma_multiply(0.0) };
        let ground = tint.map_or(ground, |h| t.tinted(t.c.panel, h));
        let edge = if active && self.edit.focus { mix(t.c.border_strong, t.c.accent, 0.6) } else if over { t.c.border_strong } else { t.c.border };
        ui.painter().set(spot, egui::epaint::RectShape::new(r, t.round(), ground, Stroke::new(1.0, edge), StrokeKind::Inside));
        if self.selected.contains(&b.key) {
            ui.painter().rect_stroke(r.expand(1.0), t.round(), Stroke::new(1.5, t.c.accent), StrokeKind::Outside);
        }
        ui.ctx().data_mut(|d| d.insert_temp(id, r));
        self.at.push((b.key, r));
        self.tools(ui, cx, p, b, r, top, over, folded);
        let head = if panels && named { t.c.raised } else { egui::Color32::TRANSPARENT };
        let end = slide::drawn(ui);
        self.poses.push(Pose {
            key: b.key,
            r,
            z: 1.0,
            title: vec2(from - at.x, 7.0),
            gap: 4.0 + if panels { 8.0 } else { 2.0 },
            side: PAD,
            top: PAD,
            size: self.edit.title_size(t, x.level()),
            file: (b.own.len() == 2 && !folded).then(|| Rect::from_min_max(pos2(left, body), pos2(left + inner, y))),
            down: 0.0,
            open: !folded,
            there: true,
            ground,
            edge,
            head,
            round: t.round().nw as f32,
            shadow: false,
            shapes: Shapes { all: first..end, sign: 0..0, more: [counted, more..end] },
        });
        real
    }

    /// What the header offers while the mouse is over the box.
    #[allow(clippy::too_many_arguments)]
    fn tools(&mut self, ui: &mut Ui, cx: &mut Draw, p: &Page, b: &Boxed, r: Rect, top: Rect, over: bool, folded: bool) {
        let t = cx.t;
        // A strip to take hold of it.
        let strip = Rect::from_min_size(r.min, vec2(r.width(), 7.0));
        let g = ui.interact(strip, Id::unique(("grab", b.key)), Sense::click_and_drag());
        if g.hovered() || g.dragged() {
            *cx.taken = true;
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            ui.painter().rect_filled(Rect::from_center_size(strip.center_top() + vec2(0.0, 3.0), vec2(46.0, 4.0)), 2.0, t.c.accent);
        }
        if g.clicked() {
            self.active = Some(b.key);
            self.selected = if ui.input(|i| i.modifiers.ctrl) { let mut s = std::mem::take(&mut self.selected); if s.contains(&b.key) { s.retain(|k| *k != b.key) } else { s.push(b.key) } s } else { vec![b.key] };
            self.edit.sel = Spot::new(b.key, 0).into();
            cx.did.push(BoxDid::Active(b.key));
        }
        if g.drag_started() && !self.edit.only_read {
            self.drag = Some(b.key);
        }
        if g.secondary_clicked() {
            cx.did.push(BoxDid::Menu(b.key));
        }
        if !over && self.active != Some(b.key) {
            return;
        }
        let mut x = r.max.x - 8.0;
        let y = top.min.y + 9.0;
        let mut all: Vec<(&str, &str)> = vec![("ellipsis", "More actions"), ("log-in", "Dive in"), ("shapes", "Slide to the canvas")];
        if !self.edit.only_read {
            all.extend([("chevron-right", "Into the box before it (Alt+Shift+Right)"), ("chevron-left", "Out of its parent (Alt+Shift+Left)")]);
        }
        all.push(if folded { ("chevron-down", "Open") } else { ("chevron-up", "Fold away") });
        for (icon, tip) in all {
            let q = Rect::from_min_size(pos2(x - 19.0, y), vec2(18.0, 18.0));
            x -= 19.0;
            if x < r.min.x + r.width() * 0.4 {
                break;
            }
            let resp = ui.interact(q, Id::unique(("tool", b.key, icon)), Sense::click());
            if !over && !resp.hovered() {
                continue;
            }
            *cx.taken |= resp.hovered();
            if resp.hovered() {
                ui.painter().rect_filled(q, t.round_small(), t.c.raised_2);
                self.edit.keep |= ui.input(|i| i.pointer.any_pressed() || i.pointer.any_click());
            }
            icons::paint_in(ui.painter(), q.shrink(2.5), icon, if resp.hovered() { t.c.text_strong } else { t.c.muted });
            if resp.clicked() {
                self.active = Some(b.key);
                match icon {
                    "chevron-up" | "chevron-down" => { self.folded.insert(b.key, !folded); }
                    "chevron-left" | "chevron-right" => cx.did.push(BoxDid::Menu(if icon == "chevron-left" { LEVEL_OUT } else { LEVEL_IN })),
                    "log-in" => cx.did.push(BoxDid::Dive(b.key)),
                    "shapes" => cx.did.push(BoxDid::Slide(b.key)),
                    _ => cx.did.push(BoxDid::Menu(b.key)),
                }
            }
            resp.tip(tip);
        }
        let _ = p;
    }

    /// A box that is dragged shows where it would go, and goes there.
    fn drop_box(&mut self, ui: &Ui, p: &mut Page, t: &Theme) {
        let Some(me) = self.drag else { return };
        let Some(m) = ui.input(|i| i.pointer.interact_pos()) else { return };
        let all = p.boxes();
        let mine = all.iter().find(|b| b.key == me).map(|b| b.own.start..b.end).unwrap_or(0..0);
        let near = self.at.iter().filter(|a| all.iter().any(|b| b.key == a.0 && b.level > 0 && !mine.contains(&b.own.start))).min_by(|a, b| a.1.distance_sq_to_pos(m).total_cmp(&b.1.distance_sq_to_pos(m)));
        self.drop = near.map(|(k, r)| {
            let part = (m.y - r.min.y) / r.height().max(1.0);
            let w = if m.x > r.min.x + r.width() * 0.35 && part > 0.4 { Where::Under } else if part < 0.5 { Where::Before } else { Where::After };
            (*k, w)
        });
        if let Some((k, w)) = self.drop
            && let Some((_, r)) = self.at.iter().find(|a| a.0 == k)
        {
            let s = Stroke::new(3.0, t.c.accent);
            match w {
                Where::Before => ui.painter().hline(r.x_range(), r.min.y - 6.0, s),
                Where::After => ui.painter().hline(r.x_range(), r.max.y + 6.0, s),
                Where::Under => ui.painter().hline(r.min.x + 36.0..=r.max.x, r.max.y + 6.0, s),
            };
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        if ui.input(|i| i.pointer.any_released()) {
            self.drag = None;
            if let Some((k, w)) = self.drop.take()
                && let Some(i) = all.iter().position(|b| b.key == k)
            {
                let sel = Spot::new(me, 0).into();
                let (parent, at) = match w {
                    Where::Under => (k, usize::MAX),
                    _ => {
                        let up = all[i].parent.unwrap_or(0);
                        let kids: Vec<u64> = all.iter().filter(|b| b.parent == Some(up) && b.key != me).map(|b| b.key).collect();
                        let n = kids.iter().position(|x| *x == k).unwrap_or(0);
                        (all[up].key, n + usize::from(w == Where::After))
                    }
                };
                p.does(sel, Do::Under { parent, at });
            }
        }
    }
}

/// Stand for the arrows in a header, which have no box of their own to name: they are about the active one.
pub const LEVEL_OUT: u64 = u64::MAX - 1;
pub const LEVEL_IN: u64 = u64::MAX - 2;

struct Draw<'a> {
    boxes: &'a [Boxed],
    style: Style,
    t: &'a Theme,
    lend: &'a mut dyn Lend,
    taken: &'a mut bool,
    out: &'a mut Vec<Out>,
    did: &'a mut Vec<BoxDid>,
    /// Whether it is in a row of boxes, and how high those are.
    inside: bool,
    tall: HashMap<u64, f32>,
    /// Guests that have their place, and where the page goes to.
    shown: Vec<String>,
    to: Option<Rect>,
}
