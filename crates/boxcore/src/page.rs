//! A page: boxes one below the other, read as one document. It is a list of blocks, as in its file, where a box is a line
//! too: the lines after it belong to it. The first block is the page itself, a box of level 0.

use crate::flat::Flat;
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;
use umodo_formats::doc::Row;
use umodo_formats::types::text::{Boxes, BoxesStacked, Line, PageHead, Rich, Slot};
use umodo_formats::types::metal::Layout;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Kind {
    Box,
    Title,
    #[default]
    Text,
    Bullet,
    Numbered,
    Quote,
    Code,
    Table,
    Divider,
    Metal,
    Panes,
    Embed,
    Wire,
    Empty,
    /// What Umodo doesn't know, or can't read. It stays as it is.
    Foreign,
}

impl Kind {
    /// The caret can go into it.
    pub fn is_text(self) -> bool {
        matches!(self, Kind::Box | Kind::Title | Kind::Text | Kind::Bullet | Kind::Numbered | Kind::Quote | Kind::Code | Kind::Table)
    }

    /// Lines of words, which go into one another.
    pub fn is_words(self) -> bool {
        self.is_text() && !matches!(self, Kind::Code | Kind::Table)
    }

    /// It shows nothing by itself.
    pub fn is_hidden(self) -> bool {
        matches!(self, Kind::Panes | Kind::Wire)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Block {
    pub key: u64,
    pub kind: Kind,
    /// Its words. Of a box and an embed, the title.
    pub text: Flat,
    /// Of a table.
    pub cells: Vec<Vec<Flat>>,
    /// All else that its line says.
    pub line: Line,
    /// The line as it was in the file.
    pub(crate) row: Option<Arc<Row<Line>>>,
    /// The same of a Markdown file, with the empty lines after it.
    pub raw: Option<Arc<str>>,
}

impl PartialEq for Block {
    fn eq(&self, o: &Block) -> bool {
        self.key == o.key && self.kind == o.kind && self.text == o.text && self.cells == o.cells && self.line == o.line
    }
}

impl Block {
    pub fn new(kind: Kind, text: impl Into<Flat>) -> Block {
        let mut b = Block { kind, text: text.into(), ..Default::default() };
        if matches!(kind, Kind::Box | Kind::Title | Kind::Bullet | Kind::Numbered) {
            b.line.level = Some(1);
        }
        b
    }

    pub fn level(&self) -> u32 {
        self.line.level.unwrap_or(1)
    }

    pub fn from_row(row: Row<Line>) -> Block {
        let Some(mut line) = row.data.clone() else {
            return Block { kind: Kind::Foreign, text: row.text().as_str().into(), row: Some(Arc::new(row)), ..Default::default() };
        };
        let mut b = Block::from_line(&mut line);
        b.line = line;
        b.row = Some(Arc::new(row));
        b
    }

    /// Takes the words out of a line.
    pub(crate) fn from_line(l: &mut Line) -> Block {
        let mut b = Block { kind: Kind::Foreign, ..Default::default() };
        // A line that is two things at once, or none that is known, stays as it is.
        if l.kinds().len() != 1 {
            b.text = l.plain().as_str().into();
            return b;
        }
        for (kind, r) in [(Kind::Box, &mut l.r#box), (Kind::Title, &mut l.title), (Kind::Text, &mut l.text), (Kind::Bullet, &mut l.bullet), (Kind::Numbered, &mut l.numbered), (Kind::Quote, &mut l.quote)] {
            if let Some(r) = r.take() {
                return Block { kind, text: Flat::from(&r), ..b };
            }
        }
        if let Some(c) = l.code.take() {
            return Block { kind: Kind::Code, text: c.as_str().into(), ..b };
        }
        if let Some(t) = l.table.take() {
            let most = t.iter().map(Vec::len).max().unwrap_or(0);
            let row = |r: &Vec<Rich>| (0..most).map(|i| r.get(i).map(Flat::from).unwrap_or_default()).collect();
            return Block { kind: Kind::Table, cells: t.iter().map(row).collect(), ..b };
        }
        if let Some(e) = l.embed.take() {
            return Block { kind: Kind::Embed, text: e.as_str().into(), ..b };
        }
        b.kind = match () {
            _ if l.divider.is_some() => Kind::Divider,
            _ if l.metal.is_some() => Kind::Metal,
            _ if l.panes.is_some() => Kind::Panes,
            _ if l.wire.is_some() => Kind::Wire,
            _ => Kind::Empty,
        };
        b
    }

    pub fn to_line(&self) -> Line {
        let mut l = self.line.clone();
        let rich = || Some(self.text.to_rich());
        match self.kind {
            Kind::Box => l.r#box = rich(),
            Kind::Title => l.title = rich(),
            Kind::Text => l.text = rich(),
            Kind::Bullet => l.bullet = rich(),
            Kind::Numbered => l.numbered = rich(),
            Kind::Quote => l.quote = rich(),
            Kind::Code => l.code = Some(self.text.text().into()),
            Kind::Table => l.table = Some(self.cells.iter().map(|r| r.iter().map(Flat::to_rich).collect()).collect()),
            Kind::Embed => l.embed = Some(self.text.text().into()),
            Kind::Divider => l.divider = Some(true),
            Kind::Empty => l.empty = Some(true),
            Kind::Metal | Kind::Panes | Kind::Wire | Kind::Foreign => {}
        }
        l
    }

    pub fn to_row(&self) -> Row<Line> {
        match &self.row {
            Some(r) => {
                let mut r = (**r).clone();
                if r.data.is_some() {
                    r.data = Some(self.to_line());
                }
                r
            }
            None => Row::new(self.to_line()),
        }
    }

    /// The words at a place: of the block, or of a cell.
    pub fn words(&self, cell: usize) -> Option<&Flat> {
        match self.kind {
            Kind::Table => {
                let n = self.cells.first()?.len().max(1);
                self.cells.get(cell / n)?.get(cell % n)
            }
            k if k.is_text() => Some(&self.text),
            _ => None,
        }
    }

    pub fn words_mut(&mut self, cell: usize) -> Option<&mut Flat> {
        match self.kind {
            Kind::Table => {
                let n = self.cells.first()?.len().max(1);
                self.cells.get_mut(cell / n)?.get_mut(cell % n)
            }
            k if k.is_text() => Some(&mut self.text),
            _ => None,
        }
    }

    pub fn cell_count(&self) -> usize {
        if self.kind == Kind::Table { self.cells.iter().map(Vec::len).sum() } else { 1 }
    }

    /// Another one like it, with these words: the next point of a list.
    fn next(&self, text: Flat) -> Block {
        let mut b = Block::new(self.kind, text);
        b.line.level = self.line.level;
        b.line.slot = self.line.slot.clone();
        b
    }
}

/// A place in a page: a letter of a block, or of a cell of a table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Spot {
    pub block: u64,
    pub cell: usize,
    pub at: usize,
}

impl Spot {
    pub fn new(block: u64, at: usize) -> Spot {
        Spot { block, cell: 0, at }
    }
}

/// What is selected. The caret is at `to`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sel {
    pub from: Spot,
    pub to: Spot,
}

impl From<Spot> for Sel {
    fn from(s: Spot) -> Sel {
        Sel { from: s, to: s }
    }
}

impl Sel {
    pub fn is_empty(&self) -> bool {
        self.from == self.to
    }
}

/// A box of a page, and which blocks are its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Boxed {
    pub key: u64,
    /// How deep it is: 0 is the page itself.
    pub level: u32,
    /// Its line and those that belong to it, without the boxes under it.
    pub own: Range<usize>,
    /// The end of the last box under it.
    pub end: usize,
    /// Which one of `boxes` it is under.
    pub parent: Option<usize>,
    /// 1.2.3
    pub number: Vec<usize>,
}

impl From<Line> for Block {
    fn from(mut l: Line) -> Block {
        let mut b = Block::from_line(&mut l);
        b.line = l;
        b
    }
}

struct Step {
    what: String,
    head: PageHead,
    blocks: Vec<Arc<Block>>,
    sel: Sel,
    /// Typing on is the same step.
    group: Option<(u64, Instant)>,
}

#[derive(Default)]
pub struct Page {
    /// What the first line says. Its title is the text of the first block.
    pub head: PageHead,
    pub blocks: Vec<Arc<Block>>,
    /// Another number after each change.
    pub version: u64,
    /// Why it can't be changed.
    pub locked: Option<String>,
    undo: Vec<Step>,
    redo: Vec<Step>,
    next: u64,
}

/// How many pages there were so far. No two of them have the same keys, since a canvas shows the lines of many side by side.
static PAGES: AtomicU64 = AtomicU64::new(0);

impl Page {
    /// A page with these blocks. The first one has to be the page itself.
    pub fn new(head: PageHead, blocks: Vec<Block>) -> Page {
        let mut p = Page { head, version: 1, next: (PAGES.fetch_add(1, Ordering::Relaxed) << 32) + 1, ..Default::default() };
        let mut blocks: Vec<Arc<Block>> = blocks.into_iter().map(|b| Arc::new(p.named(b))).collect();
        if blocks.first().is_none_or(|b| b.kind != Kind::Box) {
            let title = p.head.head.title.clone().unwrap_or_default();
            blocks.insert(0, Arc::new(p.named(Block::new(Kind::Box, title.as_str()))));
        }
        Arc::make_mut(&mut blocks[0]).line.level = Some(0);
        p.blocks = blocks;
        p.mend();
        p
    }

    fn named(&mut self, mut b: Block) -> Block {
        if b.key == 0 {
            b.key = self.next;
            self.next += 1;
        }
        b
    }

    /// Other blocks take the place of these, such as when the file was changed by somebody else. Those that are the same keep
    /// their keys, so that nothing jumps.
    pub fn take(&mut self, new: Page) {
        let was = self.blocks.clone();
        let mut old = was.iter();
        let mut blocks = vec![];
        for b in &new.blocks {
            let same = |o: &Arc<Block>| o.kind == b.kind && o.text == b.text && o.cells == b.cells && o.line == b.line;
            let mut ahead = old.clone();
            let found = ahead.by_ref().take(200).find(|o| same(o)).map(|o| o.key);
            if found.is_some() {
                old = ahead;
            }
            let mut b = (**b).clone();
            b.key = found.unwrap_or(0);
            blocks.push(Arc::new(self.named(b)));
        }
        self.keep("Changed elsewhere", None, Sel::default());
        (self.blocks, self.head) = (blocks, new.head);
        self.version += 1;
    }

    pub fn index(&self, key: u64) -> Option<usize> {
        self.blocks.iter().position(|b| b.key == key)
    }

    pub fn get(&self, key: u64) -> Option<&Arc<Block>> {
        self.blocks.iter().find(|b| b.key == key)
    }

    pub fn title(&self) -> String {
        self.blocks.first().map(|b| b.text.text().to_string()).unwrap_or_default()
    }

    /// Whether it has more than the one box that it is itself.
    pub fn is_stak(&self) -> bool {
        self.blocks.iter().skip(1).any(|b| b.kind == Kind::Box)
    }

    pub fn is_empty(&self) -> bool {
        self.blocks.iter().all(|b| b.kind != Kind::Embed && b.kind != Kind::Divider && b.text.is_empty() && b.cells.is_empty() && b.line.metal.is_none())
    }

    /// The boxes, in reading order. A level that is skipped closes up.
    pub fn boxes(&self) -> Vec<Boxed> {
        let mut out: Vec<Boxed> = vec![];
        // The box of each level that is open here.
        let mut open: Vec<usize> = vec![];
        for (i, b) in self.blocks.iter().enumerate() {
            if b.kind != Kind::Box {
                continue;
            }
            let level = if i == 0 { 0 } else { (b.level().max(1) as usize).min(open.len()) };
            for o in open.drain(level..) {
                out[o].end = i;
            }
            if let Some(last) = out.last_mut() {
                last.own.end = i;
            }
            let parent = open.last().copied();
            let mut number = parent.map(|p| out[p].number.clone()).unwrap_or_default();
            if parent.is_some() {
                number.push(1 + out.iter().filter(|o| o.parent == parent).count());
            }
            open.push(out.len());
            out.push(Boxed { key: b.key, level: level as u32, own: i..self.blocks.len(), end: self.blocks.len(), parent, number });
        }
        out
    }

    /// The box that a block is in.
    pub fn box_of(&self, key: u64) -> Option<u64> {
        let i = self.index(key)?;
        self.blocks[..=i].iter().rev().find(|b| b.kind == Kind::Box).map(|b| b.key)
    }

    // ---- Places.

    pub fn first(&self) -> Spot {
        let b = self.blocks.iter().find(|b| b.kind.is_text() && (b.kind != Kind::Box || !b.text.is_empty())).or(self.blocks.first());
        b.map_or(Spot::default(), |b| Spot::new(b.key, 0))
    }

    pub fn last(&self) -> Spot {
        self.blocks.iter().rev().find(|b| !b.kind.is_hidden()).map_or(Spot::default(), |b| self.end_of(b))
    }

    fn end_of(&self, b: &Block) -> Spot {
        let cell = b.cell_count().saturating_sub(1);
        Spot { block: b.key, cell, at: b.words(cell).map_or(0, Flat::len) }
    }

    /// A place that is really there.
    pub fn clamp(&self, s: Spot) -> Spot {
        let Some(b) = self.get(s.block) else { return self.last() };
        let cell = s.cell.min(b.cell_count().saturating_sub(1));
        Spot { cell, at: s.at.min(b.words(cell).map_or(0, Flat::len)), ..s }
    }

    fn order(&self, s: Spot) -> (usize, usize, usize) {
        (self.index(s.block).unwrap_or(0), s.cell, s.at)
    }

    /// From the first to the last place.
    pub fn ordered(&self, s: Sel) -> (Spot, Spot) {
        if self.order(s.from) <= self.order(s.to) { (s.from, s.to) } else { (s.to, s.from) }
    }

    /// The next place, or the one before.
    pub fn step(&self, s: Spot, forth: bool, word: bool) -> Spot {
        let Some(i) = self.index(s.block) else { return s };
        let b = &self.blocks[i];
        let words = b.words(s.cell);
        let n = words.map_or(0, Flat::len);
        if forth && s.at < n {
            return Spot { at: if word { words.unwrap().word_right(s.at) } else { s.at + 1 }, ..s };
        }
        if !forth && s.at > 0 {
            return Spot { at: if word { words.unwrap().word_left(s.at) } else { s.at - 1 }, ..s };
        }
        if forth && s.cell + 1 < b.cell_count() {
            return Spot { cell: s.cell + 1, at: 0, ..s };
        }
        if !forth && s.cell > 0 {
            return Spot { cell: s.cell - 1, at: b.words(s.cell - 1).map_or(0, Flat::len), ..s };
        }
        let there = |b: &&Arc<Block>| !b.kind.is_hidden();
        let next = if forth { self.blocks[i + 1..].iter().find(there) } else { self.blocks[..i].iter().rev().find(there) };
        match next {
            Some(b) if forth => Spot::new(b.key, 0),
            Some(b) => self.end_of(b),
            None => s,
        }
    }

    /// The blocks that a selection touches.
    pub fn touched(&self, s: Sel) -> Range<usize> {
        let (a, b) = self.ordered(s);
        self.index(a.block).unwrap_or(0)..self.index(b.block).map_or(0, |i| i + 1)
    }

    /// What of a cell is selected.
    pub fn selected(&self, s: Sel, block: usize, cell: usize) -> Option<Range<usize>> {
        if s.is_empty() {
            return None;
        }
        let (a, b) = self.ordered(s);
        let (a, b) = (self.order(a), self.order(b));
        let here = (block, cell);
        if here < (a.0, a.1) || here > (b.0, b.1) {
            return None;
        }
        let n = self.blocks.get(block)?.words(cell).map_or(0, Flat::len);
        Some(if here == (a.0, a.1) { a.2 } else { 0 }..if here == (b.0, b.1) { b.2 } else { n })
    }

    // ---- Back and forth.

    fn keep(&mut self, what: &str, group: Option<u64>, sel: Sel) {
        let now = Instant::now();
        self.redo.clear();
        if let (Some(g), Some(last)) = (group, self.undo.last_mut())
            && let Some((block, at)) = &mut last.group
            && *block == g
            && now.duration_since(*at).as_secs_f32() < 1.5
            && last.what == what
        {
            *at = now;
            return;
        }
        self.undo.push(Step { what: what.into(), head: self.head.clone(), blocks: self.blocks.clone(), sel, group: group.map(|g| (g, now)) });
        if self.undo.len() > 500 {
            self.undo.remove(0);
        }
    }

    /// Takes the last change back, or makes it again: what it was, and what was selected then.
    pub fn go_back(&mut self, forth: bool, sel: Sel) -> Option<(String, Sel)> {
        let s = if forth { self.redo.pop() } else { self.undo.pop() }?;
        let now = Step { what: s.what.clone(), head: std::mem::replace(&mut self.head, s.head), blocks: std::mem::replace(&mut self.blocks, s.blocks), sel, group: None };
        if forth { self.undo.push(now) } else { self.redo.push(now) }
        self.version += 1;
        Some((s.what, s.sel))
    }

    /// How many steps there are to take back.
    pub fn steps(&self) -> usize {
        self.undo.len()
    }

    pub fn can_go_back(&self) -> Option<&str> {
        self.undo.last().map(|s| s.what.as_str())
    }

    pub fn can_go_forth(&self) -> Option<&str> {
        self.redo.last().map(|s| s.what.as_str())
    }

    /// Changes something that has no command of its own.
    pub fn change(&mut self, what: &str, sel: Sel, f: impl FnOnce(&mut Page)) {
        if self.locked.is_some() {
            return;
        }
        self.keep(what, None, sel);
        f(self);
        self.mend();
        self.version += 1;
    }

    pub fn set(&mut self, key: u64, what: &str, sel: Sel, f: impl FnOnce(&mut Block)) {
        let Some(i) = self.index(key) else { return };
        self.change(what, sel, |p| f(p.at(i)));
    }

    /// The same for a value that is set again and again, as while a slider is dragged: one step for all of it. `group` stands
    /// for what is set.
    pub fn slide(&mut self, key: u64, what: &str, group: u64, sel: Sel, f: impl FnOnce(&mut Block)) {
        let Some(i) = self.index(key).filter(|_| self.locked.is_none()) else { return };
        self.keep(what, Some(group ^ key), sel);
        f(self.at(i));
        self.mend();
        self.version += 1;
    }

    /// The same for what isn't in one line. `group` stands for what is set.
    pub fn slides(&mut self, what: &str, group: u64, f: impl FnOnce(&mut Page)) {
        if self.locked.is_some() {
            return;
        }
        self.keep(what, Some(group), Sel::default());
        f(self);
        self.mend();
        self.version += 1;
    }

    /// The ID of a line, which gets one if it has none. That is no step, since nobody sees it.
    pub fn id_of(&mut self, key: u64, taken: impl Fn(&str) -> bool) -> Option<String> {
        let b = self.get(key)?;
        if let Some(id) = &b.line.id {
            return Some(id.clone());
        }
        if self.locked.is_some() {
            return None;
        }
        let id = umodo_formats::ids::short(4, |s| taken(s) || self.blocks.iter().any(|b| b.line.id.as_deref() == Some(s)));
        self.everywhere(|b| if b.key == key { b.line.id = Some(id.clone()) });
        self.version += 1;
        Some(id)
    }

    /// The text of a box goes below that of another one, and what was under it too. Its title becomes a line.
    pub fn merge_into(&mut self, key: u64, into: u64) {
        let boxes = self.boxes();
        let (Some(a), Some(b)) = (boxes.iter().find(|b| b.key == key), boxes.iter().find(|b| b.key == into)) else { return };
        if a.level == 0 || key == into {
            return;
        }
        let (own, end, at, level) = (a.own.clone(), a.end, b.own.end, b.level);
        let up = a.level;
        self.change("Merge", Sel::default(), |p| {
            for i in own.end..end {
                if p.blocks[i].kind == Kind::Box {
                    let l = p.blocks[i].level().saturating_sub(up) + level;
                    p.at(i).line.level = Some(l.max(1));
                }
            }
            let mut l: Vec<Arc<Block>> = p.blocks.drain(own.clone()).collect();
            let title = Arc::make_mut(&mut l[0]);
            if title.text.is_empty() {
                l.remove(0);
            } else {
                (title.kind, title.line) = (Kind::Title, Line { level: Some(1), ..Default::default() });
            }
            let at = if at > own.start { at - own.len() } else { at };
            p.blocks.splice(at..at, l);
        });
    }

    /// Changes all lines, also those of steps that can be taken back, without a step of its own.
    pub(crate) fn everywhere(&mut self, f: impl Fn(&mut Block)) {
        let mut done: std::collections::HashMap<*const Block, Arc<Block>> = Default::default();
        let steps = self.undo.iter_mut().chain(self.redo.iter_mut()).map(|s| &mut s.blocks);
        for b in std::iter::once(&mut self.blocks).chain(steps).flatten() {
            let was = Arc::as_ptr(b);
            let new = done.entry(was).or_insert_with(|| {
                let mut n = (**b).clone();
                f(&mut n);
                if n == **b { b.clone() } else { Arc::new(n) }
            });
            *b = new.clone();
        }
    }

    pub(crate) fn at(&mut self, i: usize) -> &mut Block {
        Arc::make_mut(&mut self.blocks[i])
    }

    /// Puts a line there. Only inside of [`Page::change`], so that it can be taken back.
    pub fn put(&mut self, i: usize, b: Block) -> u64 {
        let b = self.named(b);
        let key = b.key;
        self.blocks.insert(i.min(self.blocks.len()), Arc::new(b));
        key
    }

    /// Brings in order what a change can have broken: slots that nobody names any more, names that are there twice, boxes
    /// without an ID.
    pub(crate) fn mend(&mut self) {
        let mut ids: Vec<String> = vec![];
        let mut slots: Vec<String> = vec![];
        // Those of embeds and controls. A copy has none until a wire goes to it.
        let mut others: Vec<String> = vec![];
        for i in 0..self.blocks.len() {
            let b = &self.blocks[i];
            if b.kind == Kind::Box {
                slots.clear();
                if i > 0 {
                    if let Some(id) = b.line.id.clone().filter(|id| !ids.contains(id)) {
                        ids.push(id);
                    } else {
                        let id = umodo_formats::ids::short(4, |s| ids.iter().any(|i| i == s) || self.blocks.iter().any(|b| b.line.id.as_deref() == Some(s)));
                        ids.push(id.clone());
                        self.at(i).line.id = Some(id);
                    }
                }
                continue;
            }
            if let Some(id) = &b.line.id {
                if others.contains(id) {
                    self.at(i).line.id = None;
                } else {
                    others.push(id.clone());
                }
            }
            let b = &self.blocks[i];
            if let Some(p) = &b.line.panes {
                slots.extend(p.slots().into_iter().filter_map(|(_, s)| if let Slot::Named(n) = s { Some(n.clone()) } else { None }));
            }
            if b.line.slot.as_ref().is_some_and(|s| !slots.contains(s)) {
                self.at(i).line.slot = None;
            }
        }
        if let Some(l) = &self.head.boxes {
            let now = crate::tile::mended(l, &ids);
            if self.head.boxes != now {
                self.head.boxes = now;
            }
        }
    }

    /// Puts lines where others were, once boxes, panes or slots lie in another way. `lie`: how the boxes in there lie.
    pub fn laid(&mut self, what: &str, group: Option<u64>, sel: Sel, range: Range<usize>, lines: Vec<Block>, lie: Option<Option<Boxes>>) {
        if self.locked.is_some() {
            return;
        }
        self.keep(what, group.map(|g| u64::MAX / 2 + g), sel);
        if let Some(l) = lie {
            // What is said about other boxes stays.
            let ids = |all: &mut dyn Iterator<Item = &Block>| -> Vec<String> { all.filter(|b| b.kind == Kind::Box).filter_map(|b| b.line.id.clone()).collect() };
            let gone = ids(&mut self.blocks[range.clone()].iter().map(|b| &**b));
            let rows = |l: Option<Boxes>| match l {
                Some(Boxes::Stacked(x)) => x.stacked,
                Some(l) => vec![l],
                None => vec![],
            };
            let mut all = rows(l);
            all.extend(rows(self.head.boxes.take()).into_iter().filter(|r| !r.slots().iter().any(|(_, id)| gone.contains(id))));
            self.head.boxes = (!all.is_empty()).then(|| Boxes::Stacked(BoxesStacked { stacked: all }));
        }
        let lines: Vec<Arc<Block>> = lines.into_iter().map(|b| Arc::new(self.named(b))).collect();
        self.blocks.splice(range, lines);
        self.mend();
        self.version += 1;
    }

    // ---- Changes.

    /// Does something at the place that is selected, and says what is selected then.
    pub fn does(&mut self, sel: Sel, what: Do) -> Sel {
        if self.locked.is_some() {
            return sel;
        }
        let sel = Sel { from: self.clamp(sel.from), to: self.clamp(sel.to) };
        let (name, group) = what.name(sel);
        self.keep(name, group, sel);
        let before = self.blocks.clone();
        let mut out = self.go(sel, what);
        self.mend();
        if self.blocks.len() == before.len() && self.blocks.iter().zip(&before).all(|(a, b)| Arc::ptr_eq(a, b) || a == b) {
            // Nothing came of it. A step of typing is the one before then.
            if group.is_none() {
                self.undo.pop();
            }
            self.blocks = before;
        } else {
            self.version += 1;
        }
        out = Sel { from: self.clamp(out.from), to: self.clamp(out.to) };
        out
    }

    fn go(&mut self, sel: Sel, what: Do) -> Sel {
        let sel = if !sel.is_empty() && matches!(what, Do::Type(..) | Do::Enter { .. } | Do::Back { .. } | Do::Delete { .. } | Do::Paste(_) | Do::Divide) { self.remove(sel).into() } else { sel };
        let gone = !matches!(what, Do::Back { .. } | Do::Delete { .. });
        let s = sel.to;
        let Some(i) = self.index(s.block) else { return sel };
        match what {
            Do::Type(t, look) => self.types(s, &t, look).into(),
            Do::Enter { soft } => self.enter(s, soft).into(),
            _ if !gone && !self.undo.last().is_some_and(|u| u.sel.is_empty()) => sel,
            Do::Back { word } => self.back(s, word).into(),
            Do::Delete { word } => self.delete(s, word).into(),
            Do::Remove => self.remove(sel).into(),
            Do::Paste(l) => self.paste(s, l).into(),
            Do::Turn(kind, level) => {
                for i in self.touched(sel) {
                    let b = &self.blocks[i];
                    if i == 0 || !b.kind.is_text() || matches!(b.kind, Kind::Table | Kind::Box) {
                        continue;
                    }
                    let b = self.at(i);
                    b.line = Line { slot: b.line.slot.clone(), ..Default::default() };
                    b.kind = kind;
                    if kind == Kind::Code {
                        b.text = b.text.text().into();
                    }
                    if matches!(kind, Kind::Title | Kind::Bullet | Kind::Numbered) {
                        b.line.level = Some(level.max(1));
                    }
                }
                sel
            }
            Do::Indent(by) => {
                for i in self.touched(sel) {
                    if matches!(self.blocks[i].kind, Kind::Bullet | Kind::Numbered) {
                        let l = self.blocks[i].level() as i32 + by;
                        // One level below what is above it is as far as it goes.
                        let above = self.blocks[..i].last().filter(|b| matches!(b.kind, Kind::Bullet | Kind::Numbered)).map_or(0, |b| b.level() as i32);
                        self.at(i).line.level = Some(l.clamp(1, (above + 1).min(9)) as u32);
                    }
                }
                sel
            }
            Do::Look(f) => {
                for i in self.touched(sel) {
                    for c in 0..self.blocks[i].cell_count() {
                        if let Some(r) = self.selected(sel, i, c)
                            && self.blocks[i].kind != Kind::Code
                        {
                            self.at(i).words_mut(c).into_iter().for_each(|w| w.change(r.clone(), &f));
                        }
                    }
                }
                sel
            }
            Do::Divide => {
                let place = self.boxes().into_iter().find(|b| b.own.contains(&i)).unwrap();
                let level = self.level_after(&place);
                let mut new = Block::new(Kind::Box, "");
                let mut at = i + 1;
                match self.blocks[i].kind {
                    // A title in the text becomes the title of the box.
                    Kind::Title if s.at == 0 => {
                        new.text = self.blocks[i].text.clone();
                        self.blocks.remove(i);
                        at = i;
                    }
                    k if k.is_words() && k != Kind::Box => {
                        let rest = self.at(i).text.split_off(s.at);
                        let b = self.blocks[i].next(rest);
                        if self.blocks[i].text.is_empty() {
                            self.blocks.remove(i);
                            at = i;
                        }
                        if !b.text.is_empty() || self.blocks.get(at).is_none_or(|b| b.kind == Kind::Box) {
                            self.put(at, b);
                        }
                    }
                    _ => {}
                }
                new.line.level = Some(level);
                Spot::new(self.put(at, new), 0).into()
            }
            Do::NewBox(b) => {
                let boxes = self.boxes();
                let place = boxes.iter().find(|x| x.own.contains(&i)).unwrap();
                let mut b = *b;
                b.kind = Kind::Box;
                b.line.level = Some(self.level_after(place));
                let k = self.put(place.own.end, b);
                Spot::new(k, 0).into()
            }
            Do::RemoveBox => {
                let b = self.boxes().into_iter().find(|b| b.own.contains(&i)).unwrap();
                if b.level > 0 {
                    // The boxes under it go up, so that nothing goes with it that isn't seen in it.
                    for j in b.own.end..b.end {
                        if self.blocks[j].kind == Kind::Box {
                            let l = self.blocks[j].level();
                            self.at(j).line.level = Some(l.saturating_sub(1).max(1));
                        }
                    }
                    self.blocks.drain(b.own.clone());
                    let near = self.blocks.get(b.own.start).or(self.blocks.last()).map_or(0, |b| b.key);
                    return Spot::new(near, 0).into();
                }
                sel
            }
            Do::MoveBox { up } => {
                let boxes = self.boxes();
                let me = boxes.iter().position(|b| b.own.contains(&i)).unwrap();
                let sib: Vec<usize> = (0..boxes.len()).filter(|j| boxes[*j].parent == boxes[me].parent).collect();
                let at = sib.iter().position(|j| *j == me).unwrap();
                let other = if up { at.checked_sub(1) } else { Some(at + 1) }.and_then(|a| sib.get(a));
                if let (Some(o), true) = (other, boxes[me].level > 0) {
                    let (a, b) = if up { (&boxes[*o], &boxes[me]) } else { (&boxes[me], &boxes[*o]) };
                    self.blocks[a.own.start..b.end].rotate_left(a.end - a.own.start);
                }
                sel
            }
            Do::BoxLevel(by) => {
                let boxes = self.boxes();
                let me = boxes.iter().find(|b| b.own.contains(&i)).unwrap();
                let all = me.own.start..me.end;
                if by > 0 {
                    // Into the one before it, if there is one beside it.
                    if boxes.iter().any(|b| b.parent == me.parent && b.own.start < me.own.start && b.level > 0) {
                        self.shift(all, 1);
                    }
                } else if me.level > 1 {
                    // Out of its parent, behind the others that are in it: they keep theirs.
                    let end = boxes[me.parent.unwrap()].end;
                    self.shift(all.clone(), -1);
                    self.blocks[all.start..end].rotate_left(all.end - all.start);
                }
                sel
            }
            Do::Under { parent, at } => {
                // A box with all that is under it goes below another one, as its child number `at`.
                let boxes = self.boxes();
                let me = boxes.iter().find(|b| b.own.contains(&i)).unwrap();
                let Some(to) = boxes.iter().find(|b| b.key == parent) else { return sel };
                if me.level == 0 || (me.own.start..me.end).contains(&to.own.start) {
                    return sel;
                }
                let n = boxes.iter().position(|b| b.key == parent);
                let kids: Vec<&Boxed> = boxes.iter().filter(|b| b.parent == n && b.key != me.key).collect();
                let place = kids.get(at).map_or(kids.last().map_or(to.own.end, |k| k.end), |k| k.own.start);
                let by = to.level as i32 + 1 - me.level as i32;
                let all = me.own.start..me.end;
                self.shift(all.clone(), by);
                let l: Vec<_> = self.blocks.drain(all.clone()).collect();
                let place = if place >= all.end { place - l.len() } else { place };
                self.blocks.splice(place..place, l);
                sel
            }
            Do::Table(t) => self.table(s, t).into(),
            Do::Insert(l) => self.inserts(i, l, false),
            Do::Alone(b) => self.inserts(i, vec![*b], true),
        }
    }

    /// Things that aren't text, below the block of the caret. An empty line makes room.
    fn inserts(&mut self, i: usize, l: Vec<Block>, alone: bool) -> Sel {
        let slot = self.blocks[i].line.slot.clone();
        let empty = self.blocks[i].kind == Kind::Text && self.blocks[i].text.is_empty();
        let mut at = if empty { self.blocks.remove(i); i } else { i + 1 };
        let mut last = 0;
        for mut b in l {
            b.line.slot = b.line.slot.or(slot.clone().filter(|_| b.kind.is_words()));
            last = self.put(at, b);
            at += 1;
        }
        if !alone && self.blocks.get(at).is_none_or(|b| b.kind == Kind::Box) && !self.blocks[at - 1].kind.is_text() {
            self.put(at, Block::new(Kind::Text, ""));
        }
        Spot::new(last, 0).into()
    }

    fn shift(&mut self, r: Range<usize>, by: i32) {
        for j in r {
            if self.blocks[j].kind == Kind::Box {
                let l = self.blocks[j].level() as i32 + by;
                self.at(j).line.level = Some(l.max(1) as u32);
            }
        }
    }

    /// The level of a box that comes right after the lines of this one, so that no other box gets another parent.
    fn level_after(&self, b: &Boxed) -> u32 {
        if b.level == 0 || b.end > b.own.end { b.level + 1 } else { b.level }
    }

    fn types(&mut self, s: Spot, t: &str, look: Option<crate::flat::Look>) -> Spot {
        let Some(i) = self.index(s.block) else { return s };
        let t = t.replace('\r', "");
        if !self.blocks[i].kind.is_text() {
            let mut b = Block::new(Kind::Text, t.as_str());
            b.line.slot = self.blocks[i].line.slot.clone().filter(|_| self.blocks[i].kind == Kind::Empty);
            let n = b.text.len();
            if self.blocks[i].kind == Kind::Empty {
                self.blocks.remove(i);
                return Spot::new(self.put(i, b), n);
            }
            return Spot::new(self.put(i + 1, b), n);
        }
        let code = self.blocks[i].kind == Kind::Code;
        let n = self.at(i).words_mut(s.cell).map_or(0, |w| w.insert(s.at, &t, if code { Some(Default::default()) } else { look }));
        Spot { at: s.at + n, ..s }
    }

    fn enter(&mut self, s: Spot, soft: bool) -> Spot {
        let Some(i) = self.index(s.block) else { return s };
        let b = self.blocks[i].clone();
        match b.kind {
            Kind::Table => {
                let n = b.cells.first().map_or(1, Vec::len).max(1);
                if s.cell + n >= b.cell_count() {
                    self.at(i).cells.push(vec![Flat::default(); n]);
                }
                Spot { cell: s.cell + n, at: 0, ..s }
            }
            Kind::Code => {
                // The next line begins below the first letter of this one.
                let upto: String = b.text.text().chars().take(s.at).collect();
                let line = upto.rsplit('\n').next().unwrap_or("");
                let lead: String = line.chars().take_while(|c| *c == ' ' || *c == '\t').collect();
                self.types(s, &format!("\n{lead}"), None)
            }
            k if !k.is_text() => {
                let mut t = Block::new(Kind::Text, "");
                t.line.slot = b.line.slot.clone().filter(|_| b.kind == Kind::Empty);
                Spot::new(self.put(i + 1, t), 0)
            }
            _ if soft && b.kind != Kind::Box => self.types(s, "\n", None),
            Kind::Text if b.text.text().starts_with("```") && s.at == b.text.len() => {
                let lang = b.text.text().trim_start_matches('`').trim().to_string();
                let x = self.at(i);
                (x.kind, x.text) = (Kind::Code, Flat::default());
                x.line.language = Some(lang).filter(|l| !l.is_empty());
                Spot { at: 0, ..s }
            }
            Kind::Bullet | Kind::Numbered | Kind::Quote if words_of(&b.text).is_empty() => {
                if b.kind != Kind::Quote && b.level() > 1 {
                    self.at(i).line.level = Some(b.level() - 1);
                } else {
                    let x = self.at(i);
                    (x.kind, x.text, x.line) = (Kind::Text, Flat::default(), Line { slot: b.line.slot.clone(), ..Default::default() });
                }
                Spot { at: 0, ..s }
            }
            Kind::Box | Kind::Title if s.at == 0 && !b.text.is_empty() && i > 0 => {
                let mut t = Block::new(Kind::Text, "");
                t.line.slot = b.line.slot.clone();
                self.put(i, t);
                s
            }
            // The empty line that waits below a title is the one to write in.
            Kind::Box | Kind::Title if s.at == b.text.len() && let Some(below) = self.blocks.get(i + 1).filter(|n| n.kind == Kind::Text && n.text.is_empty() && n.line.slot == b.line.slot) => Spot::new(below.key, 0),
            _ => {
                let rest = self.at(i).text.split_off(s.at);
                let mut new = b.next(rest);
                if matches!(b.kind, Kind::Box | Kind::Title) {
                    new.kind = Kind::Text;
                    new.line.level = None;
                }
                let mut at = 0;
                // The next point of a list to tick off has a box to tick too.
                if let Some(crate::flat::Thing::Part(p)) = b.text.things().first().filter(|_| b.text.text().starts_with(crate::flat::OBJECT))
                    && b.kind == Kind::Bullet
                    && p.what.as_ref().is_some_and(|w| w.1.is_boolean())
                {
                    let mut p = p.clone();
                    p.what.as_mut().unwrap().1 = false.into();
                    p.more = Default::default();
                    let mut f = Flat::default();
                    f.push_thing(crate::flat::Thing::Part(p), Default::default());
                    f.insert(1, " ", None);
                    f.append(new.text);
                    new.text = f;
                    at = 2;
                }
                Spot::new(self.put(i + 1, new), at)
            }
        }
    }

    fn back(&mut self, s: Spot, word: bool) -> Spot {
        let Some(i) = self.index(s.block) else { return s };
        if s.at > 0 {
            let from = self.step(s, false, word);
            self.at(i).words_mut(s.cell).into_iter().for_each(|w| w.remove(from.at..s.at));
            return from;
        }
        let b = self.blocks[i].clone();
        if b.kind == Kind::Table {
            return if s.cell > 0 { self.step(s, false, false) } else { s };
        }
        if !b.kind.is_text() {
            return self.drop_solid(i);
        }
        match b.kind {
            Kind::Box if i == 0 => return s,
            Kind::Box => {
                // It goes into the one above. Its title stays, as a title in the text.
                if b.text.is_empty() {
                    self.blocks.remove(i);
                    let above = self.blocks[..i].iter().rev().find(|b| b.kind.is_text());
                    return above.map_or(s, |b| self.end_of(b));
                }
                let x = self.at(i);
                (x.kind, x.line, x.row) = (Kind::Title, Line { level: Some(1), ..Default::default() }, None);
                return s;
            }
            Kind::Bullet | Kind::Numbered | Kind::Quote | Kind::Title => {
                let x = self.at(i);
                (x.kind, x.line) = (Kind::Text, Line { slot: b.line.slot.clone(), ..Default::default() });
                return s;
            }
            Kind::Code if b.text.is_empty() => {
                let x = self.at(i);
                (x.kind, x.line) = (Kind::Text, Line { slot: b.line.slot.clone(), ..Default::default() });
                return s;
            }
            _ => {}
        }
        let Some(j) = (0..i).rev().find(|j| !self.blocks[*j].kind.is_hidden()) else { return s };
        let above = self.blocks[j].clone();
        if above.kind.is_words() && b.kind.is_words() {
            let at = above.text.len();
            self.at(j).text.append(b.text.clone());
            self.blocks.remove(i);
            return Spot::new(above.key, at);
        }
        if b.text.is_empty() && b.kind == Kind::Text {
            self.blocks.remove(i);
        }
        self.end_of(&above)
    }

    fn delete(&mut self, s: Spot, word: bool) -> Spot {
        let Some(i) = self.index(s.block) else { return s };
        let b = &self.blocks[i];
        let n = b.words(s.cell).map_or(0, Flat::len);
        if s.at < n {
            let to = self.step(s, true, word);
            self.at(i).words_mut(s.cell).into_iter().for_each(|w| w.remove(s.at..to.at));
            return s;
        }
        if !b.kind.is_text() {
            return self.drop_solid(i);
        }
        if !b.kind.is_words() {
            return s;
        }
        let Some(j) = (i + 1..self.blocks.len()).find(|j| !self.blocks[*j].kind.is_hidden()) else { return s };
        let next = self.blocks[j].clone();
        if next.kind.is_words() {
            self.at(i).text.append(next.text.clone());
            self.blocks.remove(j);
            return s;
        }
        if b.text.is_empty() && b.kind == Kind::Text {
            self.blocks.remove(i);
            return Spot::new(next.key, 0);
        }
        if next.kind.is_text() { s } else { Spot::new(next.key, 0) }
    }

    /// Takes a picture or the like out.
    fn drop_solid(&mut self, i: usize) -> Spot {
        let b = self.blocks.remove(i);
        // Its slot stays, and waits for something else.
        if b.line.slot.is_some() && b.kind != Kind::Empty {
            let mut e = Block::new(Kind::Empty, "");
            e.line.slot = b.line.slot.clone();
            return Spot::new(self.put(i, e), 0);
        }
        let near = self.blocks[..i].iter().rev().find(|b| !b.kind.is_hidden()).cloned();
        match near {
            Some(b) if b.kind.is_words() && b.kind != Kind::Box => self.end_of(&b),
            _ => match self.blocks.get(i).filter(|b| b.kind.is_words() && b.kind != Kind::Box) {
                Some(b) => Spot::new(b.key, 0),
                None => Spot::new(self.put(i, Block::new(Kind::Text, "")), 0),
            },
        }
    }

    /// Takes out what is selected.
    fn remove(&mut self, sel: Sel) -> Spot {
        let (a, b) = self.ordered(sel);
        let (Some(i), Some(j)) = (self.index(a.block), self.index(b.block)) else { return a };
        if sel.is_empty() {
            return a;
        }
        if i == j {
            let x = self.at(i);
            if a.cell == b.cell {
                x.words_mut(a.cell).into_iter().for_each(|w| w.remove(a.at..b.at));
            } else {
                for c in a.cell..=b.cell {
                    let Some(w) = x.words_mut(c) else { continue };
                    let n = w.len();
                    w.remove(if c == a.cell { a.at } else { 0 }..if c == b.cell { b.at } else { n });
                }
            }
            return a;
        }
        let (first, last) = (self.blocks[i].clone(), self.blocks[j].clone());
        let rest = last.kind.is_words().then(|| last.text.slice(b.at..last.text.len()));
        // What stays of a table or of code stays where it is.
        let keeps_last = match last.kind {
            Kind::Code => { self.at(j).text.remove(0..b.at); true }
            Kind::Table => { for c in 0..=b.cell { let n = if c == b.cell { b.at } else { usize::MAX }; self.at(j).words_mut(c).into_iter().for_each(|w| w.remove(0..n.min(w.len()))); } true }
            _ => false,
        };
        self.blocks.drain(i + 1..if keeps_last { j } else { j + 1 });
        match first.kind {
            k if k.is_words() => {
                let x = self.at(i);
                x.text.split_off(a.at);
                rest.into_iter().for_each(|r| x.text.append(r));
                a
            }
            Kind::Code => { self.at(i).text.split_off(a.at); if let Some(r) = rest.filter(|r| !r.is_empty()) { self.put(i + 1, Block { text: r, ..Block::new(Kind::Text, "") }); } a }
            Kind::Table => {
                for c in a.cell..first.cell_count() { let from = if c == a.cell { a.at } else { 0 }; self.at(i).words_mut(c).into_iter().for_each(|w| { w.split_off(from.min(w.len())); }); }
                if let Some(r) = rest.filter(|r| !r.is_empty()) { self.put(i + 1, Block { text: r, ..Block::new(Kind::Text, "") }); }
                a
            }
            _ => {
                self.blocks.remove(i);
                let mut t = Block::new(Kind::Text, "");
                t.text = rest.unwrap_or_default();
                Spot::new(self.put(i, t), 0)
            }
        }
    }

    fn paste(&mut self, s: Spot, mut l: Vec<Block>) -> Spot {
        let Some(i) = self.index(s.block) else { return s };
        l.iter_mut().for_each(|b| b.key = 0);
        let here = self.blocks[i].clone();
        if l.is_empty() {
            return s;
        }
        if l.len() == 1 && l[0].kind.is_words() && here.kind.is_text() {
            let f = std::mem::take(&mut l[0].text);
            let n = f.len();
            if here.kind == Kind::Text && here.text.is_empty() && l[0].kind != Kind::Box {
                // Alone in its line, it is what it was.
                let x = self.at(i);
                (x.kind, x.line, x.text) = (l[0].kind, Line { slot: here.line.slot.clone(), ..l[0].line.clone() }, f);
                return Spot { at: n, ..s };
            }
            let f = if here.kind == Kind::Code { Flat::from(f.text()) } else { f };
            self.at(i).words_mut(s.cell).into_iter().for_each(|w| w.insert_flat(s.at, f.clone()));
            return Spot { at: s.at + n, ..s };
        }
        if matches!(here.kind, Kind::Code | Kind::Table) {
            let t = l.iter().map(|b| b.text.text()).collect::<Vec<_>>().join(if here.kind == Kind::Code { "\n" } else { " " });
            return self.types(s, &t, None);
        }
        let mut at = i + 1;
        let mut tail = None;
        if here.kind.is_words() {
            tail = Some(self.at(i).text.split_off(s.at)).filter(|t| !t.is_empty());
            if l[0].kind == Kind::Text {
                let f = l.remove(0).text;
                self.at(i).text.append(f);
            } else if self.blocks[i].text.is_empty() && here.kind == Kind::Text {
                self.blocks.remove(i);
                at = i;
            }
        }
        let mut end = s;
        for b in l {
            let k = self.put(at, b);
            end = self.end_of(&self.blocks[at].clone());
            end.block = k;
            at += 1;
        }
        if let Some(t) = tail {
            match self.blocks.get(at - 1) {
                Some(b) if b.kind.is_words() => self.at(at - 1).text.append(t),
                _ => { self.put(at, Block { text: t, ..Block::new(Kind::Text, "") }); }
            }
        }
        end
    }

    fn table(&mut self, s: Spot, t: TableDo) -> Spot {
        let Some(i) = self.index(s.block).filter(|i| self.blocks[*i].kind == Kind::Table) else { return s };
        let x = self.at(i);
        let n = x.cells.first().map_or(1, Vec::len).max(1);
        let (row, col) = (s.cell / n, s.cell % n);
        let cell = |r: usize, c: usize, n: usize| Spot { cell: r * n + c, at: 0, ..s };
        match t {
            TableDo::Row { after } => {
                let r = row + usize::from(after);
                x.cells.insert(r, vec![Flat::default(); n]);
                cell(r, col, n)
            }
            TableDo::Column { after } => {
                let c = col + usize::from(after);
                x.cells.iter_mut().for_each(|r| r.insert(c.min(r.len()), Flat::default()));
                if x.line.widths.len() == n {
                    x.line.widths.clear();
                }
                cell(row, c, n + 1)
            }
            TableDo::RemoveRow if x.cells.len() > 1 => {
                x.cells.remove(row);
                cell(row.min(x.cells.len() - 1), col, n)
            }
            TableDo::RemoveColumn if n > 1 => {
                x.cells.iter_mut().for_each(|r| { r.remove(col); });
                x.line.widths.clear();
                cell(row, col.min(n - 2), n - 1)
            }
            TableDo::Header => {
                x.line.header = !x.line.header;
                s
            }
            _ => self.drop_solid(i),
        }
    }

    /// What is selected, as blocks.
    pub fn copy(&self, sel: Sel) -> Vec<Block> {
        let mut out = vec![];
        for i in self.touched(sel) {
            let mut b = (*self.blocks[i]).clone();
            if b.kind.is_words() || b.kind == Kind::Code {
                let Some(r) = self.selected(sel, i, 0) else { continue };
                if r.is_empty() && !b.text.is_empty() {
                    continue;
                }
                // Part of a line is only text.
                if r.len() < b.text.len() && b.kind != Kind::Code {
                    b = Block::new(Kind::Text, b.text.slice(r));
                } else {
                    b.text = b.text.slice(r);
                }
            }
            (b.key, b.row, b.raw) = (0, None, None);
            out.push(b);
        }
        out
    }

    /// What typing leads to, as in Markdown: "- " begins a list. None: nothing.
    pub fn habits(&mut self, s: Spot) -> Option<Spot> {
        let i = self.index(s.block)?;
        let b = self.blocks[i].clone();
        if !b.kind.is_words() || self.locked.is_some() {
            return None;
        }
        let upto: String = b.text.text().chars().take(s.at).collect();
        let n = s.at;
        let turn = |p: &mut Page, kind, level: Option<u32>, cut: usize| {
            let x = p.at(i);
            x.text.remove(0..cut);
            x.kind = kind;
            x.line.level = level;
            Spot { at: s.at - cut, ..s }
        };
        let step = |p: &mut Page, what: &str| p.keep(what, None, s.into());
        if b.kind == Kind::Text {
            let hashes = upto.chars().take_while(|c| *c == '#').count();
            if (1..=6).contains(&hashes) && upto.len() == hashes + 1 && upto.ends_with(' ') {
                let place = self.boxes().into_iter().find(|x| x.own.contains(&i)).unwrap();
                let title = place.own.start;
                if title + 1 == i && place.end == i + 1 && self.blocks[title].text.is_empty() {
                    // Nothing else is in the box, and it has no title: that is what is meant.
                    step(self, "Title");
                    let mut text = std::mem::take(&mut self.at(i).text);
                    text.remove(0..n);
                    self.at(title).text = text;
                    self.version += 1;
                    return Some(Spot::new(place.key, 0));
                }
                step(self, "New box");
                let out = turn(self, Kind::Box, Some((hashes as u32).min(place.level + 1)), n);
                self.at(i).line.slot = None;
                self.mend();
                self.version += 1;
                return Some(out);
            }
            let list = match upto.as_str() {
                "- " | "* " | "• " => Some((Kind::Bullet, Some(1))),
                "> " => Some((Kind::Quote, None)),
                s if s.len() > 2 && s.len() < 6 && (s.ends_with(". ") || s.ends_with(") ")) && s[..s.len() - 2].bytes().all(|c| c.is_ascii_digit()) => Some((Kind::Numbered, Some(1))),
                _ => None,
            };
            if let Some((kind, level)) = list {
                step(self, if kind == Kind::Quote { "Quote" } else { "List" });
                let out = turn(self, kind, level, n);
                if kind == Kind::Numbered {
                    let first: u32 = upto.trim_end_matches(['.', ')', ' ']).parse().unwrap_or(1);
                    self.at(i).line.start = Some(first).filter(|f| *f != 1);
                }
                self.version += 1;
                return Some(out);
            }
            if b.text.text() == "---" {
                step(self, "Divider");
                let x = self.at(i);
                (x.kind, x.text) = (Kind::Divider, Flat::default());
                let k = self.put(i + 1, Block::new(Kind::Text, ""));
                self.version += 1;
                return Some(Spot::new(k, 0));
            }
        }
        if matches!(upto.as_str(), "[] " | "[ ] " | "[x] ") && matches!(b.kind, Kind::Text | Kind::Bullet) {
            step(self, "Checkbox");
            let on = upto.contains('x');
            let level = Some(b.level());
            turn(self, Kind::Bullet, level, n);
            let mut f = checkbox(on);
            f.insert(1, " ", None);
            self.at(i).text.insert_flat(0, f);
            self.version += 1;
            return Some(Spot { at: 2, ..s });
        }
        // **strong**, and so on: the marks go, and what is between them looks so.
        for (mark, style) in crate::md::MARKS {
            let Some(inner) = upto.strip_suffix(mark) else { continue };
            let Some(from) = inner.rfind(mark) else { continue };
            let word = &inner[from + mark.len()..];
            // A star alone could be half of two.
            let double = mark.len() == 1 && (inner.ends_with(mark) || inner[..from].ends_with(mark));
            let before = inner[..from].chars().last();
            if word.is_empty() || double || word.starts_with(' ') || word.ends_with(' ') || before.is_some_and(char::is_alphanumeric) {
                continue;
            }
            let (from, m) = (inner[..from].chars().count(), mark.chars().count());
            if b.text.has(from..n, umodo_formats::types::text::Style::Code) {
                continue;
            }
            step(self, "Format");
            let x = self.at(i);
            x.text.remove(n - m..n);
            x.text.remove(from..from + m);
            x.text.change(from..n - 2 * m, |l| l.set(style, true));
            self.version += 1;
            return Some(Spot { at: n - 2 * m, ..s });
        }
        None
    }

    /// Where a text is in it.
    pub fn find(&self, what: &str, exact: umodo_formats::fold::Exact, words: bool) -> Vec<(Spot, usize)> {
        let mut out = vec![];
        let what = umodo_formats::fold::fold_as(what, exact);
        if what.is_empty() {
            return out;
        }
        for b in &self.blocks {
            for cell in 0..b.cell_count() {
                let Some(w) = b.words(cell) else { continue };
                // Folding can change how long a text is, so letter by letter.
                let c: Vec<String> = w.text().chars().map(|c| umodo_formats::fold::fold_as(c.encode_utf8(&mut [0; 4]), exact)).collect();
                let mut i = 0;
                while i < c.len() {
                    let (mut left, mut j) = (what.as_str(), i);
                    while !left.is_empty() && j < c.len() && !c[j].is_empty() && left.starts_with(c[j].as_str()) {
                        left = &left[c[j].len()..];
                        j += 1;
                    }
                    let letter = |k: Option<usize>| k.and_then(|k| c.get(k)).is_some_and(|c| c.chars().all(char::is_alphanumeric) && !c.is_empty());
                    if left.is_empty() && (!words || !letter(i.checked_sub(1)) && !letter(Some(j))) {
                        out.push((Spot { block: b.key, cell, at: i }, j - i));
                        i = j;
                    } else {
                        i += 1;
                    }
                }
            }
        }
        out
    }

    pub fn word_count(&self, sel: Option<Sel>) -> usize {
        let count = |t: &str| t.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).count();
        match sel.filter(|s| !s.is_empty()) {
            Some(s) => self.copy(s).iter().map(|b| count(b.text.text()) + b.cells.iter().flatten().map(|c| count(c.text())).sum::<usize>()).sum(),
            None => self.blocks.iter().filter(|b| b.kind.is_text()).map(|b| count(b.text.text()) + b.cells.iter().flatten().map(|c| count(c.text())).sum::<usize>()).sum(),
        }
    }
}

/// A box to tick.
pub fn checkbox(on: bool) -> Flat {
    let mut f = Flat::default();
    f.push_thing(crate::flat::Thing::Part(Box::new(umodo_formats::types::metal::Part { what: Some((umodo_formats::types::metal::Control::Checkbox, on.into())), more: Default::default() })), Default::default());
    f
}

/// Its text without what isn't text.
fn words_of(f: &Flat) -> String {
    f.text().replace(crate::flat::OBJECT, "").trim().to_string()
}

pub enum TableDo {
    Row { after: bool },
    Column { after: bool },
    RemoveRow,
    RemoveColumn,
    Header,
    Remove,
}

/// What can be done to a page.
pub enum Do {
    Type(String, Option<crate::flat::Look>),
    /// `soft`: a new line in the same paragraph.
    Enter { soft: bool },
    Back { word: bool },
    Delete { word: bool },
    Remove,
    Paste(Vec<Block>),
    /// The lines become another kind.
    Turn(Kind, u32),
    /// Points of a list go in or out.
    Indent(i32),
    Look(Box<dyn Fn(&mut crate::flat::Look)>),
    /// What follows the caret becomes a new box.
    Divide,
    /// A new box after the one that has the caret.
    NewBox(Box<Block>),
    RemoveBox,
    MoveBox { up: bool },
    /// Out of its parent, or into the box before it.
    BoxLevel(i32),
    /// The box becomes the child number `at` of another one.
    Under { parent: u64, at: usize },
    Table(TableDo),
    /// Pictures and other things, below the caret.
    Insert(Vec<Block>),
    /// The same with one thing, without a line after it to write on.
    Alone(Box<Block>),
}

impl Do {
    /// How it is called, and in which block the next one like it is the same step.
    fn name(&self, s: Sel) -> (&'static str, Option<u64>) {
        let same = s.is_empty().then_some(s.to.block);
        match self {
            Do::Type(t, _) if t.chars().count() < 3 => ("Typing", same),
            Do::Type(..) | Do::Paste(_) => ("Paste", None),
            Do::Enter { .. } => ("New line", None),
            Do::Back { .. } | Do::Delete { .. } => ("Deleting", same),
            Do::Remove => ("Cut", None),
            Do::Turn(..) => ("Kind of line", None),
            Do::Indent(_) => ("Indent", None),
            Do::Look(_) => ("Format", None),
            Do::Divide => ("Divide", None),
            Do::NewBox(_) => ("New box", None),
            Do::RemoveBox => ("Delete box", None),
            Do::MoveBox { .. } | Do::Under { .. } => ("Move box", None),
            Do::BoxLevel(_) => ("Level of a box", None),
            Do::Table(_) => ("Table", None),
            Do::Insert(_) | Do::Alone(_) => ("Insert", None),
        }
    }
}
