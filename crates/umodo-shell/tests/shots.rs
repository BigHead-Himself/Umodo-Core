//! Renders the shell without a window and saves pictures to `target/shots`,
//! so that a person or an agent can look at what was drawn.

use egui_kittest::Harness;
use umodo_layout::{AppCatalog, Session, Workspace};
use umodo_shell::Shell;

fn shell() -> Shell {
    let catalog = AppCatalog::from_yaml(include_str!("../../../config/apps.yaml")).expect("the catalogue parses");
    Shell::new(Session::new(Workspace::starter(&catalog), catalog))
}

fn harness<'a>(shell: Shell) -> Harness<'a, Shell> {
    Harness::builder().with_size([1400.0, 860.0]).with_accessibility_check(false).wgpu().build_ui_state(|ui, shell: &mut Shell| shell.ui(ui), shell)
}

fn shot(harness: &mut Harness<'_, Shell>, name: &str) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/shots");
    std::fs::create_dir_all(&dir).expect("the shots folder can be made");
    let image = harness.render().expect("the frame renders");
    image.save(dir.join(format!("{name}.png"))).expect("the picture can be saved");
}

#[test]
fn the_starter_layout_draws() {
    let mut harness = harness(shell());
    harness.run();
    shot(&mut harness, "01-starter");
}
