//! Stage D: sections reordered by their headers, panel tabs dragged between
//! strips and to the opposite edge, a flying panel opened over the content,
//! and all of it surviving a restart.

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
