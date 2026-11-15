//! Shared by the tests that run the shell without a window.
#![allow(dead_code)]

use egui_kittest::Harness;
use umodo_layout::{AppCatalog, Session, Workspace};
use umodo_shell::Shell;

pub const SIZE: [f32; 2] = [1400.0, 860.0];

pub fn shell() -> Shell {
    let catalog = AppCatalog::from_yaml(include_str!("../../../../config/apps.yaml")).expect("the catalogue parses");
    Shell::new(Session::new(Workspace::starter(&catalog), catalog))
}

pub fn harness<'a>(shell: Shell) -> Harness<'a, Shell> {
    Harness::builder().with_size(SIZE).with_accessibility_check(false).wgpu().build_ui_state(|ui, shell: &mut Shell| shell.ui(ui), shell)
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

/// A click of the main button at a point of the window.
pub fn click(harness: &mut Harness<'_, Shell>, x: f32, y: f32) {
    let pos = egui::pos2(x, y);
    harness.hover_at(pos);
    harness.drag_at(pos);
    harness.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE });
    harness.step();
}
