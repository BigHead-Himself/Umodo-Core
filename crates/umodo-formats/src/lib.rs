//! Every file format and syntax of Umodo.
//!
//! The rules that all of them follow are in `formats/README.md`.

pub mod address;
pub mod arrange;
pub mod disk;
pub mod doc;
pub mod docs;
pub mod fold;
pub mod formula;
pub mod history;
pub mod ids;
pub mod infos;
pub mod json;
pub mod keys;
pub mod md;
pub mod merge;
pub mod pattern;
pub mod query;
pub mod registry;
pub mod schema;
pub mod time;
pub mod tracks;
pub mod types;
pub mod value;
pub mod versions;
pub mod words;

/// The examples in the README are compiled with the tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
