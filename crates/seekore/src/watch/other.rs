//! Systems that don't say what has changed, or whose way isn't known here.

pub(super) use super::stop::Stop;
use super::{Kept, poll};

pub(super) fn keep(k: &Kept) -> Result<(), String> {
    poll(k)
}
