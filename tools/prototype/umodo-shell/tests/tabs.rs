//! Stage C: tabs moved by dragging, and several tabs picked with Ctrl or Shift.

mod common;
use common::*;
use umodo_layout::{AreaId, Command, IareId, TabId, TabTarget};
use umodo_shell::{Act, Shell};

fn tabs_of(shell: &Shell, area: AreaId) -> Vec<TabId> {
    shell.session.ws.areas[&area].stack.tabs.iter().map(|t| t.id).collect()
}

/// The internal area of an app that shows a view of this kind.
fn iare_of(shell: &Shell, kind: &str) -> IareId {
    let ws = &shell.session.ws;
    *ws.iares.iter().find(|(_, ia)| ia.stack.tabs.iter().any(|t| t.kind.as_deref() == Some(kind))).map(|(id, _)| id).unwrap_or_else(|| panic!("no internal area shows {kind}"))
}

fn internal_tabs(shell: &Shell, iare: IareId) -> Vec<TabId> {
    shell.session.ws.iares[&iare].stack.tabs.iter().map(|t| t.id).collect()
}

#[test]
fn a_tab_is_reordered_by_dragging_it_along_its_bar() {
    let mut h = harness(shell());
    h.step();
    let (notes, _) = find_app(h.state(), "notes");
    let (hotkeys, _) = find_app(h.state(), "hotkeys");
    let area = area_of(h.state(), notes);
    assert_eq!(tabs_of(h.state(), area), [notes, hotkeys]);

    let from = center(tab_rect(h.state(), notes));
    let over = tab_rect(h.state(), hotkeys);
    drag(&mut h, from, egui::pos2(over.right() - 8.0, from.y));
    assert_eq!(tabs_of(h.state(), area), [hotkeys, notes]);

    // And back again, dropped on the left half of the first tab.
    let from = center(tab_rect(h.state(), notes));
    let over = tab_rect(h.state(), hotkeys);
    drag(&mut h, from, egui::pos2(over.x + 8.0, from.y));
    assert_eq!(tabs_of(h.state(), area), [notes, hotkeys]);
    assert!(!h.state().dragging_tabs());
}

#[test]
fn a_tab_dropped_in_the_middle_of_another_area_joins_its_tabs() {
    let mut h = harness(shell());
    h.step();
    let (hotkeys, _) = find_app(h.state(), "hotkeys");
    let (explorer, _) = find_app(h.state(), "explorer");
    let target = area_of(h.state(), explorer);
    let from = center(tab_rect(h.state(), hotkeys));
    let to = center(plan(h.state()).area(target).expect("the area is drawn").rect);
    drag_to(&mut h, from, to);
    assert!(h.state().dragging_tabs());
    shot(&mut h, "07-tab-dragged-over-the-middle");
    release(&mut h, to);
    assert_eq!(tabs_of(h.state(), target), [explorer, hotkeys]);
    assert_eq!(h.state().session.ws.focus.expect("focus").area, target);
}

#[test]
fn a_tab_dropped_near_an_edge_splits_the_area() {
    let mut h = harness(shell());
    h.step();
    let (notes, _) = find_app(h.state(), "notes");
    let (menus, _) = find_app(h.state(), "menus");
    let target = area_of(h.state(), menus);
    let before = h.state().session.ws.areas.len();
    let rect = plan(h.state()).area(target).expect("the area is drawn").rect;
    let from = center(tab_rect(h.state(), notes));
    let to = egui::pos2(rect.x + 30.0, rect.y + rect.h / 2.0);
    drag_to(&mut h, from, to);
    shot(&mut h, "08-tab-dragged-over-an-edge");
    release(&mut h, to);

    let shell = h.state();
    assert_eq!(shell.session.ws.areas.len(), before + 1);
    let new = area_of(shell, notes);
    assert_ne!(new, target);
    assert_eq!(tabs_of(shell, new), [notes]);
    let plan = plan(shell);
    let (new_rect, old_rect) = (plan.area(new).expect("drawn").rect, plan.area(target).expect("drawn").rect);
    assert!(new_rect.right() <= old_rect.x, "the new area lies to the left of the one it was split from");
    h.step();
    shot(&mut h, "09-after-the-split");
}

#[test]
fn a_tab_dragged_out_of_the_window_gets_a_window_of_its_own() {
    let mut h = harness(shell());
    h.step();
    let (hotkeys, _) = find_app(h.state(), "hotkeys");
    let from = center(tab_rect(h.state(), hotkeys));
    drag(&mut h, from, egui::pos2(SIZE[0] + 90.0, 300.0));
    let ws = &h.state().session.ws;
    assert_eq!(ws.windows.len(), 2);
    let area = area_of(h.state(), hotkeys);
    assert_eq!(ws.window_of_area(area), Some(ws.windows[1].id));
}

#[test]
fn a_tab_dropped_on_a_window_box_goes_to_that_window() {
    let mut shell = shell();
    let focus = shell.session.ws.focus;
    shell.perform(Act::Cmd(Command::WindowNew));
    // Opening a window must not have moved the focus for this test to mean something.
    assert_eq!(shell.session.ws.focus, focus);
    let mut h = harness_first_window(shell);
    h.step();
    let (notes, _) = find_app(h.state(), "notes");
    let (first, second) = (h.state().session.ws.windows[0].id, h.state().session.ws.windows[1].id);
    let rect = plan(h.state()).rect;
    let boxes = umodo_shell::drag::window_boxes(&h.state().session.ws, &h.state().theme, first, rect);
    let (_, target, name) = boxes.iter().find(|(to, _, _)| *to == TabTarget::Window { window: second }).expect("the other window has a box");
    assert_eq!(name, "Window 2");
    let from = center(tab_rect(h.state(), notes));
    drag_to(&mut h, from, center(*target));
    shot(&mut h, "10-tab-dragged-over-a-window-box");
    release(&mut h, center(*target));
    let ws = &h.state().session.ws;
    assert_eq!(ws.window_of_area(area_of(h.state(), notes)), Some(second));
}

#[test]
fn ctrl_and_shift_pick_several_tabs_and_they_move_together() {
    let mut shell = shell();
    let (notes, _) = find_app(&shell, "notes");
    let (hotkeys, _) = find_app(&shell, "hotkeys");
    let source = area_of(&shell, notes);
    shell.perform(Act::Cmd(Command::AppOpen { app: "doos".into(), area: source, tab: None }));
    let (doos, _) = find_app(&shell, "doos");
    let mut h = harness(shell);
    h.step();
    assert_eq!(tabs_of(h.state(), source), [notes, hotkeys, doos]);

    // Ctrl: the tab in front (Doos) and the one clicked.
    let at = center(tab_rect(h.state(), notes));
    click_with(&mut h, at, egui::PointerButton::Primary, ctrl());
    assert_eq!(h.state().selected_tabs(), [doos, notes]);
    // Ctrl again takes it out.
    click_with(&mut h, at, egui::PointerButton::Primary, ctrl());
    assert_eq!(h.state().selected_tabs(), [doos]);
    // A plain click ends the selection and brings the tab to the front.
    click(&mut h, at.x, at.y);
    assert!(h.state().selected_tabs().is_empty());
    assert_eq!(h.state().session.ws.areas[&source].stack.active_id(), Some(notes));
    // Shift: from the last tab clicked to this one.
    let at = center(tab_rect(h.state(), hotkeys));
    click_with(&mut h, at, egui::PointerButton::Primary, egui::Modifiers::SHIFT);
    assert_eq!(h.state().selected_tabs(), [notes, hotkeys]);
    h.step();
    shot(&mut h, "11-two-tabs-selected");

    // Dragging one of them takes both.
    let (explorer, _) = find_app(h.state(), "explorer");
    let target = area_of(h.state(), explorer);
    let to = center(plan(h.state()).area(target).expect("drawn").rect);
    drag(&mut h, at, to);
    assert_eq!(tabs_of(h.state(), target), [explorer, notes, hotkeys]);
    assert_eq!(tabs_of(h.state(), source), [doos]);
    assert!(h.state().selected_tabs().is_empty());
}

#[test]
fn esc_calls_a_drag_off() {
    let mut h = harness(shell());
    h.step();
    let (hotkeys, _) = find_app(h.state(), "hotkeys");
    let (explorer, _) = find_app(h.state(), "explorer");
    let before = h.state().session.ws.clone();
    let from = center(tab_rect(h.state(), hotkeys));
    let to = center(plan(h.state()).area(area_of(h.state(), explorer)).expect("drawn").rect);
    drag_to(&mut h, from, to);
    assert!(h.state().dragging_tabs());
    h.key_press(egui::Key::Escape);
    h.step();
    assert!(!h.state().dragging_tabs());
    release(&mut h, to);
    assert_eq!(h.state().session.ws, before);
}

#[test]
fn an_internal_tab_moves_inside_its_app_and_not_into_another() {
    let mut shell = shell();
    let editor = iare_of(&shell, "editor");
    let item = iare_of(&shell, "item");
    // A second editor tab makes the internal tab bar appear.
    shell.perform(Act::Cmd(Command::ITabNew { iare: editor }));
    let tabs = internal_tabs(&shell, editor);
    assert_eq!(tabs.len(), 2);
    let moved = tabs[1];
    let mut h = harness(shell);
    h.step();

    let from = center(tab_rect(h.state(), moved));
    let to = center(plan(h.state()).iare(item).expect("drawn").1.rect);
    drag_to(&mut h, from, to);
    shot(&mut h, "12-internal-tab-dragged");
    release(&mut h, to);
    assert_eq!(internal_tabs(h.state(), item).len(), 2);
    assert!(internal_tabs(h.state(), item).contains(&moved));
    assert_eq!(internal_tabs(h.state(), editor).len(), 1);

    // The bar of this narrow area shows one tab at a time; the one that
    // arrived is in front, so the bar has moved along to show it.
    h.step();
    h.step();

    // Over an internal area of another app the drop is refused, and nothing changes.
    let before = h.state().session.ws.clone();
    let from = center(tab_rect(h.state(), moved));
    let to = center(content_of(h.state(), "files"));
    drag_to(&mut h, from, to);
    shot(&mut h, "13-internal-tab-refused");
    release(&mut h, to);
    assert_eq!(h.state().session.ws, before);
}

/// Stage E: what was arranged across two windows is drawn again after a restart.
#[test]
fn two_windows_are_drawn_again_after_a_restart() {
    let mut first = shell();
    let (hotkeys, _) = find_app(&first, "hotkeys");
    first.perform(Act::Cmd(Command::TabMove { tabs: vec![hotkeys], to: TabTarget::NewWindow }));
    let second = first.session.ws.windows[1].id;
    first.perform(Act::Cmd(Command::WindowPlace { window: second, pos: None, size: Some([700.0, 420.0]) }));
    let text = first.session.ws.to_yaml().expect("the workspace can be written");

    // The restart: a new shell reads the file.
    let catalog = umodo_layout::AppCatalog::from_yaml(include_str!("../../../config/apps.yaml")).expect("the catalogue parses");
    let ws = umodo_layout::Workspace::from_yaml(&text).expect("the workspace can be read");
    ws.check(Some(&catalog)).expect("it is whole");
    let restarted = Shell::new(umodo_layout::Session::new(ws, catalog));
    let mut h = harness(restarted);
    h.step();
    h.step();
    let shell = h.state();
    assert_eq!(shell.session.ws, first.session.ws);
    // Both windows were drawn. (Without a real screen the second one is a box inside the first.)
    assert!(shell.window_rect(shell.session.ws.windows[0].id).is_some());
    assert!(shell.window_rect(second).is_some());
    shot(&mut h, "21-two-windows-after-a-restart");
}
