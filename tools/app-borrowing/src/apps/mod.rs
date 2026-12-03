//! Stand-ins for Umodo apps, with just enough behaviour for the tests.
//!
//! - `explorer`: lends its Contents area (`explorer.contents`), configured by
//!   the borrower, with a `selection` output.
//! - `notes`: an editor (`notes.document`, takes a `document` input) and a
//!   read-only rendering of a note (`notes.render`) that follows the file on disk.
//! - `ideator`: a canvas (`ideator.canvas`) whose boxes embed other apps' views.
//! - `curator`: video (`curator.video`), timeline (`curator.timeline`) and
//!   effects (`curator.effects`) views over one engine.
//! - `drawdoo`: a see-through drawing layer (`drawdoo.layer`) with a `stroke` output.

pub mod curator;
pub mod drawdoo;
pub mod explorer;
pub mod ideator;
pub mod notes;

use crate::link::AppLink;

/// The manifest: which kinds of view each app offers. Read before any app code runs.
pub fn kinds_of(name: &str) -> &'static [&'static str] {
    match name {
        "explorer" => &["explorer.contents"],
        "notes" | "notes-shared" => &["notes.document", "notes.render"],
        "ideator" => &["ideator.canvas"],
        "curator" => &["curator.video", "curator.timeline", "curator.effects"],
        "drawdoo" => &["drawdoo.layer"],
        _ => &[],
    }
}

pub fn run_named(name: &str, link: AppLink) {
    use crate::runner::run;
    match name {
        "explorer" => run(explorer::Explorer::default(), link),
        "notes" => run(notes::Notes::new(false), link),
        "notes-shared" => run(notes::Notes::new(true), link),
        "ideator" => run(ideator::Ideator::default(), link),
        "curator" => run(curator::Curator::new(), link),
        "drawdoo" => run(drawdoo::Drawdoo::default(), link),
        other => eprintln!("no app called {other}"),
    }
}
