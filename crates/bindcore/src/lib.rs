//! Hotkeys, without anything of an operating system: which keys there are ([`code`]), which hotkeys there are and what the
//! user changed about them ([`table`]), in which contexts they hold ([`context`]), and what each key that goes down or up
//! does ([`matcher`]).

pub mod code;
pub mod context;
pub mod matcher;
pub mod table;

pub use code::{Code, PLACE};
pub use context::{SYSTEM, World, is_like};
pub use matcher::{Fire, Input, Matcher, Phase, Verdict};
pub use table::{Bound, Set, Table};
