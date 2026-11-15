//! Shared by the tests that run the shell without a window.
#![allow(dead_code)]

use egui_kittest::Harness;
use umodo_layout::{AppCatalog, AreaId, InstanceId, Rect, Session, TabId, WindowPlan, Workspace, plan_window};
use umodo_shell::Shell;

pub const SIZE: [f32; 2] = [1400.0, 860.0];

pub fn shell() -> Shell {
    let catalog = AppCatalog::from_yaml(include_str!("../../../../config/apps.yaml")).expect("the catalogue parses");
    Shell::new(Session::new(Workspace::starter(&catalog), catalog))
}

pub fn harness<'a>(shell: Shell) -> Harness<'a, Shell> {
    Harness::builder().with_size(SIZE).with_accessibility_check(false).wgpu().build_ui_state(|ui, shell: &mut Shell| shell.ui(ui), shell)
}

/// A harness that draws the first window only. With several windows the
/// others would be drawn as boxes floating over the first, in the way.
pub fn harness_first_window<'a>(shell: Shell) -> Harness<'a, Shell> {
    Harness::builder().with_size(SIZE).with_accessibility_check(false).wgpu().build_ui_state(
        |ui, shell: &mut Shell| {
            let first = shell.session.ws.windows[0].id;
            shell.show_window(ui, first);
        },
        shell,
    )
}

/// Saves what the shell last drew to `target/shots/<name>.png`.
pub fn shot(harness: &mut Harness<'_, Shell>, name: &str) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/shots");
    std::fs::create_dir_all(&dir).expect("the shots folder can be made");
    let image = harness.render().expect("the frame renders");
    image.save(dir.join(format!("{name}.png"))).expect("the picture can be saved");
}

/// Draws frames until `done` holds, for at most about five seconds.
pub fn wait_until(harness: &mut Harness<'_, Shell>, what: &str, done: impl Fn(&Shell) -> bool) {
    for _ in 0..500 {
        harness.step();
        if done(harness.state()) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("gave up waiting until {what}");
}

fn button(pos: egui::Pos2, button: egui::PointerButton, pressed: bool, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::PointerButton { pos, button, pressed, modifiers }
}

/// A click of the main button at a point of the window.
pub fn click(harness: &mut Harness<'_, Shell>, x: f32, y: f32) {
    click_with(harness, egui::pos2(x, y), egui::PointerButton::Primary, egui::Modifiers::NONE);
}

/// A click of any button, with keys such as Ctrl or Shift held.
pub fn click_with(harness: &mut Harness<'_, Shell>, pos: egui::Pos2, which: egui::PointerButton, modifiers: egui::Modifiers) {
    harness.event(egui::Event::ModifiersChanged(modifiers));
    harness.hover_at(pos);
    harness.event(button(pos, which, true, modifiers));
    harness.event(button(pos, which, false, modifiers));
    harness.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    harness.step();
}

/// Ctrl as the shell reads it on every system.
pub fn ctrl() -> egui::Modifiers {
    egui::Modifiers::CTRL | egui::Modifiers::COMMAND
}

/// Turns the mouse wheel over `at` by `notches`: positive away from the user.
pub fn wheel(harness: &mut Harness<'_, Shell>, at: egui::Pos2, notches: f32) {
    harness.hover_at(at);
    harness.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: egui::vec2(0.0, notches), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE });
    harness.step();
}

/// Presses the main button at `from` and moves the pointer to `to`, holding it.
pub fn drag_to(harness: &mut Harness<'_, Shell>, from: egui::Pos2, to: egui::Pos2) {
    harness.hover_at(from);
    harness.drag_at(from);
    harness.hover_at(from + (to - from) * 0.5);
    harness.hover_at(to);
    harness.step();
}

/// Lets the main button go at `at`.
pub fn release(harness: &mut Harness<'_, Shell>, at: egui::Pos2) {
    harness.event(button(at, egui::PointerButton::Primary, false, egui::Modifiers::NONE));
    harness.step();
}

/// Presses at `from`, moves to `to` and lets go there.
pub fn drag(harness: &mut Harness<'_, Shell>, from: egui::Pos2, to: egui::Pos2) {
    drag_to(harness, from, to);
    release(harness, to);
}

pub fn center(r: Rect) -> egui::Pos2 {
    let (x, y) = r.center();
    egui::pos2(x, y)
}

/// The first window as the shell lays it out in the harness. (The harness
/// leaves a margin around what it draws, so the rectangle is asked for.)
pub fn plan(shell: &Shell) -> WindowPlan {
    let ws = &shell.session.ws;
    let rect = shell.window_rect(ws.windows[0].id).unwrap_or(Rect::new(0.0, 0.0, SIZE[0], SIZE[1]));
    plan_window(ws, &ws.windows[0], rect, &shell.theme.metrics)
}

/// Where a tab of an app bar or an internal bar is drawn.
pub fn tab_rect(shell: &Shell, tab: TabId) -> Rect {
    let plan = plan(shell);
    let app_bars = plan.areas.iter().filter_map(|a| a.bar.as_ref());
    let internal_bars = plan.areas.iter().flat_map(|a| a.frame.iter().flat_map(|f| f.iares.iter().filter_map(|i| i.bar.as_ref())));
    app_bars.chain(internal_bars).flat_map(|b| b.tabs.iter()).find(|t| t.tab == tab).map(|t| t.rect).unwrap_or_else(|| panic!("tab {tab} is not drawn"))
}

/// The app tab and the instance of the first open app with this id.
pub fn find_app(shell: &Shell, app: &str) -> (TabId, InstanceId) {
    let ws = &shell.session.ws;
    ws.areas
        .values()
        .flat_map(|a| a.stack.tabs.iter())
        .find_map(|t| {
            let frame = t.frame?;
            (ws.app_of_frame(frame) == Some(app)).then(|| (t.id, ws.instance_of_frame(frame).expect("a frame has an instance")))
        })
        .unwrap_or_else(|| panic!("the app {app} is not open"))
}

/// The area whose tabs include this one.
pub fn area_of(shell: &Shell, tab: TabId) -> AreaId {
    let ws = &shell.session.ws;
    *ws.areas.iter().find(|(_, a)| a.stack.get(tab).is_some()).map(|(id, _)| id).unwrap_or_else(|| panic!("tab {tab} is in no area"))
}

/// The rectangle that the first view of this kind fills.
pub fn content_of(shell: &Shell, kind: &str) -> Rect {
    let ws = &shell.session.ws;
    plan(shell)
        .areas
        .iter()
        .flat_map(|a| a.frame.iter().flat_map(|f| f.iares.iter()))
        .find(|i| ws.iares[&i.iare].stack.get(i.tab).is_some_and(|t| t.kind.as_deref() == Some(kind)))
        .map(|i| i.content)
        .unwrap_or_else(|| panic!("no view of kind {kind} is shown"))
}
