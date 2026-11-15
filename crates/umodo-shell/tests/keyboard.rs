//! Stage F: split, move, close and restore without the mouse. The actions
//! are run by name, as the keys of `config/keys.yaml` run them.

mod common;
use common::*;

#[test]
fn split_move_close_and_restore_by_named_actions() {
    let mut h = harness(shell());
    h.step();
    let start = h.state().session.ws.clone();
    let areas = start.areas.len();
    let first = start.focus.expect("something is focused").area;
    let tab = start.areas[&first].stack.active_id().expect("the area has a tab");

    // Split: a new area appears to the right and takes the focus.
    h.state_mut().named("split.vertical");
    h.step();
    let ws = h.state().session.ws.clone();
    assert_eq!(ws.areas.len(), areas + 1);
    let new = ws.focus.expect("focus").area;
    assert_ne!(new, first);

    // Move: back to the first area, then send its tab to the right.
    h.state_mut().named("focus.left");
    h.step();
    assert_eq!(h.state().session.ws.focus.expect("focus").area, first);
    h.state_mut().named("tab.move.right");
    h.step();
    let ws = h.state().session.ws.clone();
    assert!(ws.areas[&new].stack.get(tab).is_some(), "the tab moved into the new area");
    assert_eq!(ws.focus.expect("focus").area, new);

    // Close it, then restore everything with undo.
    h.state_mut().named("tab.close");
    h.step();
    assert!(h.state().session.ws.areas[&new].stack.get(tab).is_none());
    for _ in 0..3 {
        h.state_mut().named("layout.undo");
    }
    h.step();
    assert_eq!(h.state().session.ws.areas.len(), areas);
    shot(&mut h, "06-after-undo");
}
