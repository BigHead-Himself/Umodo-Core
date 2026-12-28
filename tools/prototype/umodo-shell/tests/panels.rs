//! Stage D: sections reordered by their headers, panel tabs dragged between
//! strips and to the opposite edge, a flying panel opened over the content,
//! the reel in rows and a crowded back, and all of it surviving a restart.

mod common;
use common::*;
use umodo_layout::{Edge, PanelOwner, PanelPlan, Strip, TabId, Workspace};
use umodo_shell::Shell;

/// The owner of the app panels of an open app.
fn app_panels(shell: &Shell, app: &str) -> PanelOwner {
    let (tab, _) = find_app(shell, app);
    let ws = &shell.session.ws;
    let frame = ws.areas.values().find_map(|a| a.stack.get(tab)).and_then(|t| t.frame).expect("the tab shows an app");
    PanelOwner::Frame(frame)
}

fn panel_plan(shell: &Shell, owner: PanelOwner, edge: Edge) -> PanelPlan {
    plan(shell).areas.iter().flat_map(|a| a.panels.iter()).find(|p| p.owner == owner && p.edge == edge).cloned().unwrap_or_else(|| panic!("no {edge:?} panel is drawn"))
}

fn panel_tab(shell: &Shell, owner: PanelOwner, title: &str) -> (TabId, Edge, Strip) {
    let set = shell.session.ws.panels(owner).expect("the app has panels");
    set.panels.iter().find_map(|p| p.stack.tabs.iter().find(|t| t.title == title).map(|t| (t.id, p.edge, t.strip))).unwrap_or_else(|| panic!("no panel tab is called {title}"))
}

fn section_titles(shell: &Shell, owner: PanelOwner, edge: Edge) -> Vec<String> {
    let panel = shell.session.ws.panels(owner).and_then(|s| s.get(edge)).expect("the panel exists");
    panel.stack.active_tab().expect("a panel has a tab").sections.iter().map(|s| s.title.clone()).collect()
}

#[test]
fn a_section_is_reordered_by_dragging_its_header() {
    let mut h = harness(shell());
    h.step();
    let owner = app_panels(h.state(), "explorer");
    assert_eq!(section_titles(h.state(), owner, Edge::Left), ["Favourites", "Drives", "Tags"]);
    let p = panel_plan(h.state(), owner, Edge::Left);
    let from = center(p.sections[0].header);
    // Onto the lower half of the last section.
    let to = egui::pos2(from.x, p.sections[2].body.bottom() - 10.0);
    drag_to(&mut h, from, to);
    shot(&mut h, "14-section-dragged");
    release(&mut h, to);
    assert_eq!(section_titles(h.state(), owner, Edge::Left), ["Drives", "Tags", "Favourites"]);

    // And up again by one place: dropped on the upper half of "Tags".
    let p = panel_plan(h.state(), owner, Edge::Left);
    let from = center(p.sections[2].header);
    let to = egui::pos2(from.x, p.sections[1].header.y + 4.0);
    drag(&mut h, from, to);
    assert_eq!(section_titles(h.state(), owner, Edge::Left), ["Drives", "Favourites", "Tags"]);
}

#[test]
fn a_panel_tab_goes_to_the_opposite_edge_and_to_the_reel() {
    let mut h = harness(shell());
    h.step();
    let owner = app_panels(h.state(), "menus");
    let (tags, edge, strip) = panel_tab(h.state(), owner, "Tags");
    assert_eq!((edge, strip), (Edge::Right, Strip::Back));

    // To the left edge of the app, where it has no panel yet: one is made for the tab.
    let right = panel_plan(h.state(), owner, Edge::Right);
    let from = center(right.back.iter().find(|t| t.tab == tags).expect("the tab is drawn").rect);
    let (menus, _) = find_app(h.state(), "menus");
    let area = plan(h.state()).area(area_of(h.state(), menus)).expect("drawn").rect;
    let to = egui::pos2(area.x + 12.0, area.y + area.h * 0.6);
    drag_to(&mut h, from, to);
    shot(&mut h, "15-panel-tab-dragged-to-the-other-edge");
    release(&mut h, to);
    let (_, edge, _) = panel_tab(h.state(), owner, "Tags");
    assert_eq!(edge, Edge::Left);
    assert!(h.state().session.ws.panels(owner).and_then(|s| s.get(Edge::Left)).is_some_and(|p| p.open));

    // Back to the right panel, onto the place where its reel would be.
    h.step();
    let left = panel_plan(h.state(), owner, Edge::Left);
    // A panel with one tab shows no strips, so the tab is moved by command here.
    assert!(left.back.is_empty() && left.reel.is_empty());
    let right = panel_plan(h.state(), owner, Edge::Right);
    h.state_mut().perform(umodo_shell::Act::Cmd(umodo_layout::Command::TabMove {
        tabs: vec![tags],
        to: umodo_layout::TabTarget::Panel { owner, edge: Edge::Right, strip: Strip::Back, index: None },
    }));
    h.step();
    let right_now = panel_plan(h.state(), owner, Edge::Right);
    let from = center(right_now.back.iter().find(|t| t.tab == tags).expect("the tab is drawn").rect);
    let to = egui::pos2(right.body.x + 30.0, right.body.y + 8.0);
    drag_to(&mut h, from, to);
    shot(&mut h, "16-panel-tab-dragged-to-the-reel");
    release(&mut h, to);
    let (_, edge, strip) = panel_tab(h.state(), owner, "Tags");
    assert_eq!((edge, strip), (Edge::Right, Strip::Reel));
    h.step();
    shot(&mut h, "17-panel-with-reel-and-back");
}

/// The titles of the panel tabs that a strip shows, in order.
fn shown(shell: &Shell, owner: PanelOwner, tabs: &[umodo_layout::plan::TabRect]) -> Vec<String> {
    let set = shell.session.ws.panels(owner).expect("the app has panels");
    tabs.iter().filter_map(|t| set.panels.iter().find_map(|p| p.stack.get(t.tab)).map(|x| x.title.clone())).collect()
}

#[test]
fn the_reel_shows_rows_of_tabs_and_a_crowded_back_scrolls() {
    let mut h = harness(shell());
    h.step();
    let owner = app_panels(h.state(), "hotkeys");
    let at = center(panel_plan(h.state(), owner, Edge::Right).handle);
    click(&mut h, at.x, at.y);
    let p = panel_plan(h.state(), owner, Edge::Right);
    assert!(p.open);
    // Seven tabs in the reel, two to a row: four rows, of which one shows.
    assert_eq!((p.reel_per_line, p.reel_total, p.reel_visible, p.reel_scroll), (2, 4, 1, 0));
    assert_eq!(shown(h.state(), owner, &p.reel), ["Global", "Browser"]);

    // The wheel moves the reel one row at a time, and not past its last row.
    wheel(&mut h, center(p.reel_rect), -1.0);
    let p = panel_plan(h.state(), owner, Edge::Right);
    assert_eq!(shown(h.state(), owner, &p.reel), ["Editor", "Terminal"]);
    for _ in 0..5 {
        wheel(&mut h, center(p.reel_rect), -1.0);
    }
    let p = panel_plan(h.state(), owner, Edge::Right);
    assert_eq!((p.reel_scroll, shown(h.state(), owner, &p.reel)), (3, vec!["Office".to_string()]));

    // Scrolling made no undo step: one undo closes the panel again.
    h.state_mut().perform(umodo_shell::Act::Named("layout.undo".into()));
    h.step();
    assert!(!panel_plan(h.state(), owner, Edge::Right).open);
    h.state_mut().perform(umodo_shell::Act::Named("layout.redo".into()));
    h.step();

    // Dragging the divider down by two rows shows three rows: the last three.
    let tab_h = h.state().theme.metrics.tab_h;
    let p = panel_plan(h.state(), owner, Edge::Right);
    let from = center(p.reel_divider);
    drag(&mut h, from, from + egui::vec2(0.0, 2.0 * tab_h));
    let p = panel_plan(h.state(), owner, Edge::Right);
    assert_eq!((p.reel_visible, p.reel_scroll), (3, 1));
    assert_eq!(shown(h.state(), owner, &p.reel), ["Editor", "Terminal", "Games", "Media", "Office"]);
    assert!(p.sections.first().is_some_and(|s| s.header.y >= p.reel_divider.bottom()), "the sections begin under the reel");
    h.step();
    shot(&mut h, "22-reel-in-rows");

    // Esc while the divider is dragged puts the rows back.
    let from = center(p.reel_divider);
    drag_to(&mut h, from, from - egui::vec2(0.0, 2.0 * tab_h));
    assert_eq!(panel_plan(h.state(), owner, Edge::Right).reel_visible, 1);
    h.key_press(egui::Key::Escape);
    h.step();
    release(&mut h, from);
    assert_eq!(panel_plan(h.state(), owner, Edge::Right).reel_visible, 3);

    // All the tabs in the back: more than fit, so the wheel scrolls it smoothly.
    let ws = &h.state().session.ws;
    let all_reel: Vec<TabId> = ws.panels(owner).and_then(|s| s.get(Edge::Right)).map(|x| x.stack.tabs.iter().filter(|t| t.strip == Strip::Reel).map(|t| t.id).collect()).unwrap_or_default();
    h.state_mut().perform(umodo_shell::Act::Cmd(umodo_layout::Command::TabMove {
        tabs: all_reel,
        to: umodo_layout::TabTarget::Panel { owner, edge: Edge::Right, strip: Strip::Back, index: None },
    }));
    h.step();
    let p = panel_plan(h.state(), owner, Edge::Right);
    assert!(p.reel.is_empty() && p.back_max_scroll > 0.0, "eight tabs do not fit along the back");
    assert_eq!(p.back[0].rect.y, p.back_rect.y);
    wheel(&mut h, center(p.back_rect), -1.0);
    let q = panel_plan(h.state(), owner, Edge::Right);
    assert!(q.back_scroll > 0.0 && q.back_scroll < h.state().theme.metrics.ptab_len, "the back moves by less than a tab: {}", q.back_scroll);
    assert_eq!(q.back[0].rect.y, q.back_rect.y - q.back_scroll, "the first tab is cut off at the top");
    for _ in 0..40 {
        wheel(&mut h, center(p.back_rect), -1.0);
    }
    let q = panel_plan(h.state(), owner, Edge::Right);
    assert_eq!(q.back_scroll, q.back_max_scroll);
    let last = q.back.last().expect("a tab shows");
    assert!((last.rect.bottom() - q.back_rect.bottom()).abs() < 0.01, "scrolled to its end, the back shows its last tab whole");
    assert_eq!(shown(h.state(), owner, &q.back).last().map(String::as_str), Some("Office"));
    h.step();
    shot(&mut h, "23-back-scrolled");

    // The rows, the scroll of the reel and of the back come back from the file.
    let ws = &h.state().session.ws;
    let back = Workspace::from_yaml(&ws.to_yaml().expect("the workspace can be written")).expect("and read");
    assert_eq!(&back, ws);
}

#[test]
fn a_flying_panel_opens_over_the_content_and_panels_survive_a_restart() {
    let mut h = harness(shell());
    h.step();
    let owner = app_panels(h.state(), "explorer");
    let files_before = content_of(h.state(), "files");
    let bottom = panel_plan(h.state(), owner, Edge::Bottom);
    assert!(!bottom.open && bottom.flying);
    let at = center(bottom.handle);
    click(&mut h, at.x, at.y);
    let bottom = panel_plan(h.state(), owner, Edge::Bottom);
    assert!(bottom.open);
    assert_eq!(content_of(h.state(), "files"), files_before, "a flying panel leaves the content as it is");
    assert!(bottom.rect.intersects(&files_before), "and lies over it");
    h.step();
    shot(&mut h, "18-flying-panel-open");

    // Dragging the handle sizes the panel.
    let from = center(bottom.handle);
    drag(&mut h, from, egui::pos2(from.x, from.y - 60.0));
    let taller = panel_plan(h.state(), owner, Edge::Bottom);
    assert!(taller.rect.h > bottom.rect.h + 40.0);

    // What was changed comes back from the file.
    let ws = &h.state().session.ws;
    let text = ws.to_yaml().expect("the workspace can be written");
    let back = Workspace::from_yaml(&text).expect("and read");
    assert_eq!(&back, ws);
    assert!(back.panels(owner).and_then(|s| s.get(Edge::Bottom)).is_some_and(|p| p.open));
}
