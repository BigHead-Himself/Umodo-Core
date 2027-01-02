//! What the Explorer shows: all that the index has, and the things of the core's own apps, which aren't in it, in front of that.

use super::things::{self, Things};
use serde_json::Value;
use std::sync::Arc;
use std::ops::Range;
use umodo_core::core;
use umodo_core::finds::Finds;
pub use umodo_core::finds::{FILES, is_file_kind, is_picture, kind_of, look_of};
use umodo_explore::*;
use umodo_formats::time::Now;
use umodo_host::Waker;

/// Results of the index behind those that come first.
struct Behind {
    first: Arc<dyn Found>,
    rest: Arc<dyn Found>,
}

impl Found for Behind {
    fn total(&self) -> usize {
        self.first.total() + self.rest.total()
    }
    fn rows(&self, r: Range<usize>) -> Vec<Item> {
        let n = self.first.total();
        let mut l = if r.start < n { self.first.rows(r.start..r.end.min(n)) } else { vec![] };
        if r.end > n {
            l.extend(self.rest.rows(r.start.max(n) - n..r.end - n));
        }
        l
    }
    fn groups(&self) -> Arc<Vec<Group>> {
        if self.first.total() == 0 { self.rest.groups() } else { Default::default() }
    }
    fn trouble(&self) -> Option<String> {
        self.rest.trouble().or_else(|| self.first.trouble())
    }
    fn lacks(&self) -> Option<Lacks> {
        self.rest.lacks()
    }
    fn numbers(&self, info: &str, sum: bool) -> (Vec<f64>, usize) {
        let (mut a, b) = (self.first.numbers(info, sum), self.rest.numbers(info, sum));
        a.0.extend(b.0);
        (a.0, a.1 + b.1)
    }
    fn place(&self, id: &str) -> Option<usize> {
        self.first.place(id).or_else(|| self.rest.place(id).map(|n| n + self.first.total()))
    }
}

#[derive(Default)]
pub struct Everything {
    pub things: Things,
    finds: Option<Finds>,
    waker: Option<Waker>,
    hidden: bool,
}

impl Everything {
    pub fn start(&mut self, w: Waker) {
        self.finds = None;
        self.waker = Some(w.clone());
        self.things.start(w);
    }

    /// The index, once there is a core.
    fn finds(&mut self) -> &mut Finds {
        let (w, hidden) = (self.waker.clone(), self.hidden);
        self.finds.get_or_insert_with(|| {
            let mut f = Finds::all(core().clone(), w);
            f.hidden = hidden;
            f
        })
    }

    pub fn hide(&mut self, hidden: bool) {
        self.hidden = hidden;
        self.finds().hidden = hidden;
    }

    /// Ends the searches that nobody shows any more, but for so many.
    pub fn end(&mut self, but: usize) {
        if let Some(f) = &mut self.finds {
            f.end(but);
        }
    }

    /// The same without changing anything, for questions that leave no trace.
    pub fn now<T>(&self, f: impl FnOnce(&Finds) -> T) -> T {
        match &self.finds { Some(x) => f(x), None => f(&Finds::all(core().clone(), None)) }
    }
}

impl Source for Everything {
    fn kinds(&self) -> Vec<Kind> {
        let mut l = self.now(|f| f.kinds());
        let at = l.iter().position(|k| !matches!(k.group.as_str(), "Files")).unwrap_or(l.len());
        l.splice(at..at, things::KINDS.iter().map(|k| Kind::new(k.0, k.1, k.2, "Umodo")));
        l
    }

    fn infos(&self, kind: &str) -> Vec<InfoKind> {
        if things::app_of(kind).is_some() { self.things.infos(kind) } else { self.now(|f| f.infos(kind)) }
    }

    fn mark(&self) -> u64 {
        self.things.mark() + self.now(|f| f.mark())
    }

    fn find(&mut self, ask: &Ask, now: &Now) -> Arc<dyn Found> {
        // Only Umodo's own things are in contexts.
        if things::app_of(&ask.kind).is_some() || ask.kind.is_empty() && ask.tree == Tree::Contexts && !ask.at.is_empty() {
            return self.things.find(ask, now);
        }
        let rest = self.finds().find(ask, now);
        let words = ask.find.trim();
        // They come first, but only for words: nobody who looks at a folder asks for them.
        if ask.kind.is_empty() && !words.is_empty() && ask.at.is_empty() && !words.contains(['@', ':']) && ask.group.is_empty() {
            let first = self.things.find(&Ask { sort: vec![], ..ask.clone() }, now);
            return Arc::new(Behind { first, rest });
        }
        rest
    }

    fn trees(&self) -> Vec<Tree> {
        vec![Tree::Folders, Tree::Tags, Tree::Contexts]
    }

    fn below(&mut self, tree: Tree, path: &str) -> Vec<Fold> {
        if tree == Tree::Contexts { self.things.below(tree, path) } else { self.finds().below(tree, path) }
    }

    fn right_in(&mut self, ask: &Ask, most: usize, now: &Now) -> (Vec<Item>, usize) {
        let a = Ask { levels: Some(0), group: vec![], ..ask.clone() };
        if things::app_of(&a.kind).is_some() || a.kind.is_empty() && a.tree == Tree::Contexts {
            return self.things.right_in(&a, most, now);
        }
        self.finds().right_in(&a, most, now)
    }

    fn follow(&mut self, tree: Tree, places: &[String]) -> Option<Box<dyn Fn() -> bool>> {
        self.finds().follow(tree, places)
    }

    fn values(&mut self, ask: &Ask, info: &str) -> Vec<(Value, usize)> {
        if things::app_of(&ask.kind).is_some() { self.things.values(ask, info) } else { self.finds().values(ask, info) }
    }

    fn get(&self, id: &str) -> Option<Item> {
        self.things.get(id).or_else(|| self.now(|f| f.get(id)))
    }

    fn linked(&self, id: &str) -> Vec<(Relation, Item)> {
        if self.things.get(id).is_some() { vec![] } else { self.now(|f| f.linked(id)) }
    }

    fn links(&self, l: &[Item]) -> Vec<Link> {
        self.now(|f| f.links(l))
    }

    fn takes_infos(&self, kind: &str) -> bool {
        things::app_of(kind).is_none() && self.now(|f| f.takes_infos(kind))
    }

    fn period(&self, kind: &str) -> Option<String> {
        if things::app_of(kind).is_some() { None } else { self.now(|f| f.period(kind)) }
    }

    fn usual(&self, kind: &str) -> Option<String> {
        self.now(|f| f.usual(kind))
    }

    fn acts(&self, kind: &str) -> (Vec<Action>, Vec<String>) {
        self.now(|f| f.acts(kind))
    }

    fn ties(&self, kind: &str) -> Vec<(Relation, String)> {
        self.now(|f| f.ties(kind))
    }
}

/// One source for all areas of the app.
#[derive(Clone, Default)]
pub struct All(pub std::rc::Rc<std::cell::RefCell<Everything>>);

impl Source for All {
    fn kinds(&self) -> Vec<Kind> {
        self.0.borrow().kinds()
    }
    fn infos(&self, kind: &str) -> Vec<InfoKind> {
        self.0.borrow().infos(kind)
    }
    fn mark(&self) -> u64 {
        self.0.borrow().mark()
    }
    fn find(&mut self, ask: &Ask, now: &Now) -> Arc<dyn Found> {
        self.0.borrow_mut().find(ask, now)
    }
    fn trees(&self) -> Vec<Tree> {
        self.0.borrow().trees()
    }
    fn below(&mut self, tree: Tree, path: &str) -> Vec<Fold> {
        self.0.borrow_mut().below(tree, path)
    }
    fn right_in(&mut self, ask: &Ask, most: usize, now: &Now) -> (Vec<Item>, usize) {
        self.0.borrow_mut().right_in(ask, most, now)
    }
    fn follow(&mut self, tree: Tree, places: &[String]) -> Option<Box<dyn Fn() -> bool>> {
        self.0.borrow_mut().follow(tree, places)
    }
    fn values(&mut self, ask: &Ask, info: &str) -> Vec<(Value, usize)> {
        self.0.borrow_mut().values(ask, info)
    }
    fn twin(&self) -> Option<Box<dyn Source>> {
        Some(Box::new(self.clone()))
    }
    fn get(&self, id: &str) -> Option<Item> {
        self.0.borrow().get(id)
    }
    fn linked(&self, id: &str) -> Vec<(Relation, Item)> {
        self.0.borrow().linked(id)
    }
    fn links(&self, l: &[Item]) -> Vec<Link> {
        self.0.borrow().links(l)
    }
    fn takes_infos(&self, kind: &str) -> bool {
        self.0.borrow().takes_infos(kind)
    }
    fn period(&self, kind: &str) -> Option<String> {
        self.0.borrow().period(kind)
    }
    fn usual(&self, kind: &str) -> Option<String> {
        self.0.borrow().usual(kind)
    }
    fn acts(&self, kind: &str) -> (Vec<Action>, Vec<String>) {
        self.0.borrow().acts(kind)
    }
    fn ties(&self, kind: &str) -> Vec<(Relation, String)> {
        self.0.borrow().ties(kind)
    }
}
