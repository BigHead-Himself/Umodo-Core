//! metalcore: what Umodo's interface is made of.
//!
//! - [`theme`]: colors, shapes and fonts, from the built-in themes and from `.ulook` files.
//! - [`icons`] and [`fonts`].
//! - [`widgets`]: default metal, the controls and what holds them together.
//! - [`tiles`]: what tiling shows: bullets, edges, cuts.
//! - [`render`]: draws without a GPU.

pub mod files;
pub mod fingers;
pub mod fonts;
pub mod icons;
pub mod pan;
pub mod render;
pub mod theme;
pub mod tiles;
pub mod widgets;

/// Said in every picture by a widget that isn't one of egui's text fields but in which somebody writes.
pub fn writes(ctx: &egui::Context) {
    let now = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("umodo writes"), now));
}

/// Whether somebody writes: in a text field, or in such a widget in the picture that was just made.
pub fn is_writing(ctx: &egui::Context) -> bool {
    if ctx.text_edit_focused() {
        return true;
    }
    let now = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<u64>(egui::Id::unique("umodo writes"))).is_some_and(|n| n + 1 >= now)
}

/// Said in every picture by such a widget while it has the keyboard, but leaves all keys to the hotkeys.
pub fn leaves_keys(ctx: &egui::Context) {
    let now = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("umodo leaves keys"), now));
}

/// Whether the keys are for something that has the keyboard: a text, or a button that was gone to with Tab.
pub fn has_keys(ctx: &egui::Context) -> bool {
    let now = ctx.cumulative_pass_nr();
    ctx.egui_wants_keyboard_input() && !ctx.data(|d| d.get_temp::<u64>(egui::Id::unique("umodo leaves keys"))).is_some_and(|n| n + 1 >= now)
}

/// Whether the key left of 1 is held. The shell keeps it for itself, and says so to the apps.
pub fn vkc0(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp(egui::Id::unique("umodo vkc0"))).unwrap_or(false)
}

pub fn set_vkc0(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("umodo vkc0"), on));
}

pub use render::logo;
pub use theme::{Theme, th};
pub use widgets::*;
