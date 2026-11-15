//! Renders the shell without a window and saves pictures to `target/shots`,
//! so that a person or an agent can look at what was drawn.

mod common;
use common::*;

#[test]
fn the_starter_layout_draws() {
    let mut harness = harness(shell());
    harness.run();
    shot(&mut harness, "01-starter");
}
