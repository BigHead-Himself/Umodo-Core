//! What apps work with whose things have a time, a goal or a line of text that says them, without anything that is seen. What is
//! seen of it is in `parts::kit`.

pub mod clock;
mod goals;
mod items;
mod past;
mod period;
mod quick;

pub use clock::{at_day, day_of, day_start, local, micros, ms_of_day, real, wall};
pub use goals::Goal;
pub use items::{Items, Thing, moment};
pub use past::{Past, Records, Track};
pub use period::{Period, Scale};
pub use quick::{Every, Read, Word, read};
