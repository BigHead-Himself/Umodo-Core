//! A workspace together with its catalogue and its undo history.

use crate::catalog::AppCatalog;
use crate::model::{LayoutError, Workspace};
use crate::ops::Command;

pub struct Session {
    pub ws: Workspace,
    pub catalog: AppCatalog,
    undo: Vec<Workspace>,
    redo: Vec<Workspace>,
    limit: usize,
}

impl Session {
    pub fn new(ws: Workspace, catalog: AppCatalog) -> Self {
        Session { ws, catalog, undo: Vec::new(), redo: Vec::new(), limit: 200 }
    }

    fn remember(&mut self, state: Workspace) {
        self.undo.push(state);
        if self.undo.len() > self.limit {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Runs a command. Changes to the layout can be undone.
    pub fn run(&mut self, cmd: Command) -> Result<(), LayoutError> {
        let before = self.ws.clone();
        self.ws.apply(&self.catalog, &cmd)?;
        if cmd.changes_layout() && before != self.ws {
            self.remember(before);
        }
        Ok(())
    }

    /// Runs a command without adding an undo step. For a drag that sends many
    /// small changes: call `checkpoint` once when the drag starts.
    pub fn run_quiet(&mut self, cmd: Command) -> Result<(), LayoutError> {
        self.ws.apply(&self.catalog, &cmd)
    }

    pub fn checkpoint(&mut self) {
        self.remember(self.ws.clone());
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        match self.undo.pop() {
            Some(prev) => {
                self.redo.push(std::mem::replace(&mut self.ws, prev));
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.redo.pop() {
            Some(next) => {
                self.undo.push(std::mem::replace(&mut self.ws, next));
                true
            }
            None => false,
        }
    }

    /// Back to the starter layout. Can be undone.
    pub fn reset(&mut self) {
        self.checkpoint();
        self.ws = Workspace::starter(&self.catalog);
    }
}
