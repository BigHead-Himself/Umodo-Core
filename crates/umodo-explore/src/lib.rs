//! Explorer's Contents area, as a part that every app can use. The app brings items with infos (a [`Source`]) and what can
//! be done with them; searching, filtering, sorting, grouping, the trees at the left and all views come from here.

pub mod explorer;
pub mod host;
pub mod item;
pub mod panels;
pub mod pictures;
pub mod shelf;
pub mod source;
pub mod views;

pub use explorer::{Action, Did, Explorer, Look, commands, contexts};
pub use host::{Explores, Shared};
pub use item::{Fold, InfoKind, Item, Kind, Shown, say_step};
pub use panels::{area, sections};
pub use pictures::Pictures;
pub use shelf::{Saved, Shelf};
pub use source::{Ask, Finder, Found, Group, Listed, Source, Tree};
