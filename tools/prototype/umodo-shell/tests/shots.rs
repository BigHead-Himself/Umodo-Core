//! Renders the shell without a window and saves pictures to `target/shots`,
//! so that a person or an agent can look at what was drawn.

mod common;
use common::*;

#[test]
fn the_starter_layout_draws() {
    let mut harness = harness(shell());
    harness.run();
    shot(&mut harness, "01-starter");
    // Every part a person can act on has a name, and tests can find it by it.
    harness.check_accessibility();
    use egui_kittest::kittest::Queryable;
    assert!(harness.query_all_by_label("Hotkeys").count() >= 1, "the Hotkeys tab is found by its name");
    assert!(harness.query_all_by_label("Border between areas").count() >= 2);
}
