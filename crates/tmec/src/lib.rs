//! ⋅tmec: the one tiling mechanic of Umodo, for menus, boxes and windows. This crate knows nothing about drawing.
//!
//! - `tiling`: a rectangle divided by nested splits, the tree that all levels are made of.
//! - `surface`: surfaces of groups, panes and slots, and what can be done with them (`Op`).
//! - `grips`: what one can take hold of on a surface (bullets, edges, borders), and the `Hand` that turns the mouse and
//!   the keyboard into `Op`s.
//! - `file`: the same trees in plain words, as in dm-json, umenus, staks and workspaces.
//! - `trial`: random hands on random surfaces, with checks after each step.
//!
//! `cargo run -p tmec --example try` opens the test program; `results` holds what came out of each round of tests.

pub mod file;
pub mod geom;
pub mod grips;
pub mod surface;
pub mod tiling;
#[doc(hidden)]
pub mod trial;

pub use geom::{Axis, Corner, Dir, Edge, Rect};
pub use grips::{Focus, Grip, Hand, Handle, Held, Key, Mouse, Scope, Tap};
pub use tiling::{Child, Node, Splitter, Tiling};
pub use surface::*;
