//! Tabs. One stack type serves app tabs (atb), internal tabs (itb) and panel
//! tabs (ptb). Pinned tabs always come first and keep their own order.

use crate::geom::Edge;
use crate::ids::TabId;
use serde::{Deserialize, Serialize};

pub trait Tab {
    fn id(&self) -> TabId;
    fn pinned(&self) -> bool;
    fn set_pinned(&mut self, pinned: bool);
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabStack<T> {
    pub tabs: Vec<T>,
    #[serde(default)]
    pub active: usize,
}

impl<T> Default for TabStack<T> {
    fn default() -> Self {
        TabStack { tabs: Vec::new(), active: 0 }
    }
}

impl<T: Tab> TabStack<T> {
    pub fn new(tabs: Vec<T>) -> Self {
        let mut stack = TabStack { tabs: Vec::new(), active: 0 };
        for tab in tabs {
            stack.insert(tab, None);
        }
        stack.active = 0;
        stack
    }

    pub fn len(&self) -> usize {
        self.tabs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tabs.is_empty()
    }

    pub fn index_of(&self, id: TabId) -> Option<usize> {
        self.tabs.iter().position(|t| t.id() == id)
    }

    pub fn get(&self, id: TabId) -> Option<&T> {
        self.tabs.iter().find(|t| t.id() == id)
    }

    pub fn get_mut(&mut self, id: TabId) -> Option<&mut T> {
        self.tabs.iter_mut().find(|t| t.id() == id)
    }

    pub fn active_tab(&self) -> Option<&T> {
        self.tabs.get(self.active)
    }

    pub fn active_id(&self) -> Option<TabId> {
        self.active_tab().map(|t| t.id())
    }

    pub fn pinned_count(&self) -> usize {
        self.tabs.iter().filter(|t| t.pinned()).count()
    }

    /// Inserts a tab and makes it the active one. The index is clamped to the
    /// tab's zone: pinned tabs first, the others after them.
    pub fn insert(&mut self, tab: T, index: Option<usize>) -> usize {
        let pinned = self.pinned_count();
        let (lo, hi) = if tab.pinned() { (0, pinned) } else { (pinned, self.tabs.len()) };
        let idx = index.unwrap_or(hi).clamp(lo, hi);
        self.tabs.insert(idx, tab);
        self.active = idx;
        idx
    }

    /// Removes a tab. If it was the active one, the tab that takes its place
    /// becomes active.
    pub fn remove(&mut self, id: TabId) -> Option<T> {
        let idx = self.index_of(id)?;
        let tab = self.tabs.remove(idx);
        if self.tabs.is_empty() {
            self.active = 0;
        } else if idx < self.active {
            self.active -= 1;
        } else if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
        }
        Some(tab)
    }

    pub fn activate(&mut self, id: TabId) -> bool {
        match self.index_of(id) {
            Some(i) => {
                self.active = i;
                true
            }
            None => false,
        }
    }

    fn keep_active<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let active = self.active_id();
        let out = f(self);
        if let Some(i) = active.and_then(|id| self.index_of(id)) {
            self.active = i;
        }
        out
    }

    /// Moves a tab to another position inside its zone.
    pub fn reorder(&mut self, id: TabId, index: usize) -> bool {
        self.keep_active(|s| match s.remove(id) {
            Some(tab) => {
                s.insert(tab, Some(index));
                true
            }
            None => false,
        })
    }

    /// Pins or unpins a tab. It lands at the border between the two zones.
    pub fn set_pinned(&mut self, id: TabId, pinned: bool) -> bool {
        self.keep_active(|s| match s.remove(id) {
            Some(mut tab) => {
                tab.set_pinned(pinned);
                let border = s.pinned_count();
                s.insert(tab, Some(border));
                true
            }
            None => false,
        })
    }

    pub fn check(&self) -> Result<(), String> {
        if !self.tabs.is_empty() && self.active >= self.tabs.len() {
            return Err(format!("active tab {} is out of range", self.active));
        }
        let pinned = self.pinned_count();
        if self.tabs.iter().take(pinned).any(|t| !t.pinned()) {
            return Err("a pinned tab comes after an unpinned one".into());
        }
        Ok(())
    }
}

/// Whether a tab bar is drawn. `Auto` hides it while there is a single tab.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Visibility {
    #[default]
    Auto,
    Shown,
    Hidden,
}

/// Where the tab bar of an area sits and how it behaves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabBar {
    #[serde(default = "top")]
    pub edge: Edge,
    #[serde(default)]
    pub show: Visibility,
    /// Rows of a horizontal bar before it starts scrolling.
    #[serde(default = "one")]
    pub max_rows: u8,
    /// First visible row (or first visible tab of a vertical bar).
    #[serde(default)]
    pub scroll: u16,
}

fn top() -> Edge {
    Edge::Top
}

fn one() -> u8 {
    1
}

impl Default for TabBar {
    fn default() -> Self {
        TabBar { edge: Edge::Top, show: Visibility::Auto, max_rows: 1, scroll: 0 }
    }
}

impl TabBar {
    pub fn visible(&self, tab_count: usize) -> bool {
        match self.show {
            Visibility::Auto => tab_count > 1,
            Visibility::Shown => true,
            Visibility::Hidden => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq)]
    struct T(u64, bool);

    impl Tab for T {
        fn id(&self) -> TabId {
            TabId(self.0)
        }
        fn pinned(&self) -> bool {
            self.1
        }
        fn set_pinned(&mut self, p: bool) {
            self.1 = p;
        }
    }

    fn ids(s: &TabStack<T>) -> Vec<u64> {
        s.tabs.iter().map(|t| t.0).collect()
    }

    #[test]
    fn pinned_tabs_stay_first() {
        let mut s = TabStack::new(vec![T(1, false), T(2, false), T(3, false)]);
        s.activate(TabId(2));
        s.set_pinned(TabId(3), true);
        assert_eq!(ids(&s), [3, 1, 2]);
        assert_eq!(s.active_id(), Some(TabId(2)));
        // An unpinned tab cannot be dragged in front of a pinned one.
        s.reorder(TabId(2), 0);
        assert_eq!(ids(&s), [3, 2, 1]);
        s.set_pinned(TabId(3), false);
        assert_eq!(ids(&s), [3, 2, 1]);
        s.check().unwrap();
    }

    #[test]
    fn removing_the_active_tab_activates_its_neighbour() {
        let mut s = TabStack::new(vec![T(1, false), T(2, false), T(3, false)]);
        s.activate(TabId(3));
        s.remove(TabId(3));
        assert_eq!(s.active_id(), Some(TabId(2)));
        s.remove(TabId(1));
        assert_eq!(s.active_id(), Some(TabId(2)));
    }
}
