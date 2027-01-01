//! What hotkeys of the type "drag" begin: it lasts until their key is let go.

use crate::core::Core;
use crate::sys::strokes_held;
use bindcore::{Code, Table};
use serde_json::{Map, Value, json};
use std::sync::Arc;
use std::thread::JoinHandle;
use umodo_formats::types::run::Does;

/// Keys that are still down, and go up in this order.
type Up = Vec<(Code, bool)>;

enum Begun {
    Done(Up),
    /// It takes longer, and has a thread of its own.
    Runs(JoinHandle<Up>),
}

struct Last {
    of: Arc<Table>,
    n: usize,
    with: Map<String, Value>,
    begun: Begun,
}

/// All that lasts now, for a thread that runs hotkeys.
pub struct Lasts {
    core: Arc<Core>,
    all: Vec<Last>,
}

impl Lasts {
    pub fn new(core: &Arc<Core>) -> Lasts {
        Lasts { core: core.clone(), all: vec![] }
    }

    /// The key of a hotkey went down.
    pub fn begin(&mut self, of: &Arc<Table>, n: usize, with: Map<String, Value>) {
        self.end(of, n);
        let Some(h) = of.all.get(n) else { return };
        let begun = match h.hotkey.does.clone() {
            // Something only happens when it is let go.
            None => Begun::Done(vec![]),
            Some(does) => {
                let (core, d, w) = (self.core.clone(), does.clone(), with.clone());
                let begin = move || core.begin(&d, &w).unwrap_or_else(|e| { core.went_wrong(&d, &e); vec![] });
                if does.is_typed() { Begun::Done(begin()) } else { Begun::Runs(std::thread::spawn(begin)) }
            }
        };
        self.all.push(Last { of: of.clone(), n, with, begun });
    }

    /// It went up.
    pub fn end(&mut self, of: &Arc<Table>, n: usize) {
        if let Some(at) = self.all.iter().position(|l| Arc::ptr_eq(&l.of, of) && l.n == n) {
            self.over(at);
        }
    }

    fn over(&mut self, at: usize) {
        let l = self.all.remove(at);
        let after = l.of.all[l.n].hotkey.does_after.clone();
        let core = self.core.clone();
        let end = move |up: Up| {
            if !up.is_empty() {
                core.sys.replay(&up);
            }
            if let Some(d) = after {
                core.run_in_order(&d, l.with);
            }
        };
        match l.begun {
            Begun::Done(up) => end(up),
            // What comes after it waits for it.
            Begun::Runs(t) => drop(std::thread::spawn(move || end(t.join().unwrap_or_default()))),
        }
    }
}

impl Drop for Lasts {
    /// No key stays down once nobody listens any more.
    fn drop(&mut self) {
        while !self.all.is_empty() {
            self.over(0);
        }
    }
}

impl Core {
    /// Runs it. The last keys that it presses stay down: these are the ones that have to go up in the end.
    fn begin(self: &Arc<Self>, d: &Does, with: &Map<String, Value>) -> Result<Up, String> {
        match d {
            Does::Several(l) if let Some((last, l)) = l.split_last() => {
                let mut all = with.clone();
                for d in l {
                    all.extend(self.run_now(d, &all)?);
                }
                self.begin(last, &all)
            }
            Does::With(c) if let Some(k) = c.keys() => {
                let k = self.filled(&json!(k), &self.given(c, with));
                let [now, up] = strokes_held(&*self.sys, k.as_str().unwrap_or(""))?;
                self.sys.keys(&now);
                Ok(up)
            }
            d => self.run_now(d, with).map(|_| vec![]),
        }
    }
}
