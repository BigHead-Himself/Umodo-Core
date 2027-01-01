//! A place that things are drawn on by hand: its input goes to the app as it comes. And drawdoos, which the core draws the same way
//! wherever they are seen.

pub use crate::node::{Board, Drawing, Words};
use crate::node::{Did, Object};
use crate::say::Input;
use crate::ui::{Response, Ui};
use std::hash::Hash;

/// A board, in all the room there is. First the app takes its [`input`](Response::input), then it says what it
/// [`wants`](Response::wants), and [`fill`](Response::fill)s it.
pub fn board(ui: &mut Ui, label: impl Hash) -> Response {
    ui.put(label, Board::default())
}

impl Response {
    /// What was done on a board since the last time.
    pub fn input(&self) -> Vec<Input> {
        match self.ctx.did(self.id.0) {
            Some(Did::Input { all }) => all,
            _ => vec![],
        }
    }
    /// What a board hears from now on.
    pub fn wants(&self, b: Board) {
        if let Some(mut n) = self.node() {
            n.what = b.into();
        }
    }
}

/// A drawdoo. What is in it is said with the function.
pub fn drawing(ui: &mut Ui, label: impl Hash, d: Drawing, f: impl FnOnce(&mut Objects)) -> Response {
    ui.hold(label, d, |ui| f(&mut Objects(ui))).response
}

/// The objects of a drawdoo, the lowest first.
pub struct Objects<'a>(&'a mut Ui);

impl Objects<'_> {
    /// One as a file says it: `umodo_formats::types::draw::Object` as JSON. Its number stays the same as long as it is there.
    pub fn object(&mut self, id: u64, is: &Words) {
        self.0.put(id, Object { is: is.clone(), seed: id, line: vec![] });
    }
    /// One that is only being drawn: its curve so far, and how wide it is there.
    pub fn line(&mut self, id: u64, is: &Words, line: Vec<[f32; 3]>) {
        self.0.put(id, Object { is: is.clone(), seed: id, line });
    }
}
