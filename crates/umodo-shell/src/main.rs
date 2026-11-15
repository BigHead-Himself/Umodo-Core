//! Umodo, prototype shell: one window per workspace window, with the layout
//! kept in a YAML file between runs.

use umodo_layout::{AppCatalog, Session, Workspace};
use umodo_shell::Shell;

struct App {
    shell: Shell,
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.shell.ui(ui);
        // Save between gestures, not during them.
        if !ui.ctx().input(|i| i.pointer.any_down()) {
            self.shell.save();
        }
    }

    fn on_exit(&mut self) {
        self.shell.save();
    }
}

fn main() -> eframe::Result {
    let catalog = AppCatalog::from_yaml(include_str!("../../../config/apps.yaml")).expect("the built-in catalogue is valid");
    let fresh = std::env::args().any(|a| a == "--fresh");
    let path = dirs::config_dir().map(|d| d.join("Umodo").join("prototype").join("workspace.yaml"));
    let loaded = path
        .as_ref()
        .filter(|_| !fresh)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|text| Workspace::from_yaml(&text).ok())
        .filter(|ws| ws.check(Some(&catalog)).is_ok());
    let ws = loaded.unwrap_or_else(|| Workspace::starter(&catalog));
    let mut shell = Shell::new(Session::new(ws, catalog));
    shell.save_path = path;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("Umodo").with_inner_size([1400.0, 860.0]),
        ..Default::default()
    };
    eframe::run_native("Umodo", options, Box::new(|_cc| Ok(Box::new(App { shell }))))
}
