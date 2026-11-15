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

/// Presses a key with Alt held, as the shortcuts of `config/keys.yaml` are pressed.
fn alt(h: &mut egui_kittest::Harness<'_, umodo_shell::Shell>, key: egui::Key) {
    h.key_press_modifiers(egui::Modifiers::ALT, key);
    h.step();
}

fn press(h: &mut egui_kittest::Harness<'_, umodo_shell::Shell>, key: egui::Key) {
    h.key_press(key);
    h.step();
}

/// The key shown beside an item of the open menu.
fn key_of(h: &egui_kittest::Harness<'_, umodo_shell::Shell>, label: &str) -> egui::Key {
    let menu = h.state().menu().expect("a menu is open");
    menu.key_of(label).unwrap_or_else(|| panic!("the open menu has no item \"{label}\" that can be chosen"))
}

#[test]
fn menus_are_worked_with_the_left_hand() {
    let mut h = harness(shell());
    h.step();
    let areas = h.state().session.ws.areas.len();

    // Alt+A: the area menu. Every item has a key of the left hand.
    alt(&mut h, egui::Key::A);
    let menu = h.state().menu().expect("the area menu is open");
    let left_hand = "12345QWERTASDFGZXCVB";
    for item in menu.items.iter().filter(|i| i.act.is_some() && i.enabled) {
        let key = item.key.unwrap_or_else(|| panic!("\"{}\" has no key", item.label));
        assert!(left_hand.contains(key.name()), "\"{}\" got {}, which is not a left-hand key", item.label, key.name());
    }
    h.step();
    shot(&mut h, "19-area-menu-opened-by-key");
    let key = key_of(&h, "Vertical Split");
    press(&mut h, key);
    assert!(h.state().menu().is_none(), "choosing closes the menu");
    assert_eq!(h.state().session.ws.areas.len(), areas + 1);

    // Join by direction: the new area, which has the focus, grows back over the one it was split from.
    alt(&mut h, egui::Key::A);
    let key = key_of(&h, "Join Left");
    press(&mut h, key);
    assert_eq!(h.state().session.ws.areas.len(), areas);

    // Alt+Q: the corner menu. Tab moves the mark, Space chooses: the second
    // item that can be chosen is the horizontal split.
    alt(&mut h, egui::Key::Q);
    press(&mut h, egui::Key::Tab);
    press(&mut h, egui::Key::Space);
    assert!(h.state().menu().is_none());
    assert_eq!(h.state().session.ws.areas.len(), areas + 1);

    // Esc closes a menu and changes nothing.
    let before = h.state().session.ws.clone();
    alt(&mut h, egui::Key::G);
    assert!(h.state().menu().is_some(), "the app switcher is open");
    press(&mut h, egui::Key::Escape);
    assert!(h.state().menu().is_none());
    assert_eq!(h.state().session.ws, before);

    // A menu item can open another menu, and that one a box to type in:
    // the rows of the tab bar.
    alt(&mut h, egui::Key::A);
    let key = key_of(&h, "Tab Bar...");
    press(&mut h, key);
    let key = key_of(&h, "Define Max Rows...");
    press(&mut h, key);
    assert!(h.state().asking());
    h.step();
    h.event(egui::Event::Text("3".into()));
    h.step();
    shot(&mut h, "20-rows-asked-in-a-box");
    press(&mut h, egui::Key::Enter);
    assert!(!h.state().asking());
    let focused = h.state().session.ws.focus.expect("focus").area;
    assert_eq!(h.state().session.ws.areas[&focused].bar.max_rows, 3);
}

#[test]
fn a_tab_is_sent_to_another_window_from_its_menu() {
    let mut shell = shell();
    shell.perform(umodo_shell::Act::Cmd(umodo_layout::Command::WindowNew));
    let mut h = harness_first_window(shell);
    h.step();
    let first = h.state().session.ws.focus.expect("focus").area;
    let tab = h.state().session.ws.areas[&first].stack.active_id().expect("a tab");
    let second = h.state().session.ws.windows[1].id;
    alt(&mut h, egui::Key::T);
    let key = key_of(&h, "Window 2");
    press(&mut h, key);
    let ws = &h.state().session.ws;
    assert_eq!(ws.window_of_area(area_of(h.state(), tab)), Some(second));
}
