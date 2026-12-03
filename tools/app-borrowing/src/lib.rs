//! Research tests for "Borrowing between apps" (2026-12-03): how far the
//! triangle contract of umodo-sdk stretches when one app borrows from
//! another. See README.md for what each test does and results/ for numbers.

pub mod apps;
pub mod link;
pub mod proto;
pub mod raster;
pub mod runner;
pub mod shell;
#[cfg(windows)]
pub mod shm;
