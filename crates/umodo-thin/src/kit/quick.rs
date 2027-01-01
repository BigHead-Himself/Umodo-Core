//! One line of plain words that becomes a thing: "Dentist Friday 15:00", "200 g of rice". What the app has understood of it is
//! below it while it is typed.

use egui::{Key, Ui, vec2};
use metalcore::widgets::flow::scroll_x;
use metalcore::{Btn, Field};
use umodo_sdk::kit::Word;

/// What its field is known by.
pub fn id(id: &str) -> egui::Id {
    egui::Id::unique(("quick", id))
}

#[derive(Default)]
pub struct Quick {
    pub text: String,
    /// The caret goes there with the next picture.
    pub focus: bool,
}

pub enum Added {
    /// What was typed.
    Text(String),
    /// One of those before.
    Again(usize),
}

impl Quick {
    /// The field, with what was understood of it below, and things that were added before.
    pub fn show(&mut self, ui: &mut Ui, id: &str, example: &str, words: &[Word], before: &[(String, String)]) -> Option<Added> {
        let mut out = None;
        ui.vertical(|ui| {
            let used = ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let w = ui.available_width() - 30.0;
                let f = Field::new(&mut self.text).id(self::id(id)).icon("plus").faint(example).wide(w).clear().focus(std::mem::take(&mut self.focus)).tip("Type it in plain words").show(ui);
                let go = ui.add(Btn::new("").icon("corner-down-left").tip("Add").hot("Enter")).clicked();
                if (go || f.entered) && !self.text.trim().is_empty() {
                    out = Some(Added::Text(std::mem::take(&mut self.text)));
                    self.focus = true;
                }
                f.has_focus() || f.lost_focus() && !ui.input(|i| i.key_pressed(Key::Escape))
            }).inner;
            // What is below doesn't move while the mouse is pressed on it.
            let key = ui.scope_id().with(("used", id));
            let held = ui.input(|i| i.pointer.any_down() || i.pointer.any_released());
            let used = ui.data_mut(|d| {
                let was = d.get_temp_mut_or_default::<bool>(key);
                *was = used || *was && held;
                *was
            });
            if !self.text.trim().is_empty() && !words.is_empty() {
                scroll_x(ui, ("words", id), |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(4.0, 2.0);
                        for w in words {
                            metalcore::show::chip(ui, &w.icon, &w.text, None);
                        }
                    });
                });
            } else if used && self.text.trim().is_empty() && !before.is_empty() {
                scroll_x(ui, ("before", id), |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(4.0, 2.0);
                        for (n, (icon, text)) in before.iter().enumerate() {
                            if ui.add(Btn::new(text.as_str()).icon(icon.as_str()).small().tip("Add it again")).clicked() {
                                out = Some(Added::Again(n));
                            }
                        }
                    });
                });
            }
        });
        out
    }
}
