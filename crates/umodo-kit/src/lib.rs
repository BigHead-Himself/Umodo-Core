//! What the main apps of Umodo share. They are programs of their own, so everything they know comes from the core's
//! services: things that aren't files ([`Items`]) and what happened ([`Past`]). Besides, the strips and rows that several of
//! them have.

pub mod clock;
pub mod goals;
pub mod items;
pub mod past;
pub mod period;
pub mod quick;
pub mod rows;
pub mod stack;
pub mod timed;

pub use clock::{at_day, day_of, day_start, local, micros, ms_of_day, real, wall};
pub use goals::{Goal, goal_bars};
pub use items::{Items, Thing};
pub use past::Past;
pub use period::{Period, Scale, strip};
pub use quick::{Quick, Read, Word};
pub use rows::{Cell, Rows};
pub use stack::{Head, stack};
pub use timed::Timed;
