//! The look of the shell, read from `config/theme.yaml`. No colour or size
//! is written in the code.

use egui::Color32;
use egui::ecolor::Hsva;
use serde::Deserialize;
use umodo_layout::Metrics;

/// A colour written as `#rrggbb` or `#rrggbbaa`.
#[derive(Clone, Copy, Debug)]
pub struct Hex(pub Color32);

impl<'de> Deserialize<'de> for Hex {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        parse_hex(&s).map(Hex).ok_or_else(|| serde::de::Error::custom(format!("\"{s}\" is not a colour like #rrggbb or #rrggbbaa")))
    }
}

fn parse_hex(s: &str) -> Option<Color32> {
    let s = s.strip_prefix('#')?;
    let v = u32::from_str_radix(s, 16).ok()?;
    match s.len() {
        6 => Some(Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)),
        8 => Some(Color32::from_rgba_unmultiplied((v >> 24) as u8, (v >> 16) as u8, (v >> 8) as u8, v as u8)),
        _ => None,
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Colors {
    pub window: Hex,
    pub area: Hex,
    pub content: Hex,
    pub bar: Hex,
    pub ibar: Hex,
    pub panel: Hex,
    pub ipanel: Hex,
    pub strip: Hex,
    pub istrip: Hex,
    pub section: Hex,
    pub text: Hex,
    pub dim: Hex,
    pub faint: Hex,
    pub mint: Hex,
    pub purple: Hex,
    pub danger: Hex,
    pub veil: Hex,
}

#[derive(Clone, Debug, Deserialize)]
pub struct TabLook {
    pub saturation: f32,
    pub value: f32,
    pub active_value: f32,
    pub launcher_hue: f32,
    pub rounding: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Theme {
    pub colors: Colors,
    pub tabs: TabLook,
    pub font_size: f32,
    pub metrics: Metrics,
}

impl Theme {
    pub fn from_yaml(text: &str) -> Result<Self, String> {
        serde_norway::from_str(text).map_err(|e| e.to_string())
    }

    /// The theme that ships with the shell.
    pub fn builtin() -> Self {
        Self::from_yaml(include_str!("../../../config/theme.yaml")).expect("the built-in theme is valid")
    }

    /// The colour of a tab: hue from the app or the badge, the rest from the theme.
    pub fn tab(&self, hue: f32, active: bool) -> Color32 {
        let value = if active { self.tabs.active_value } else { self.tabs.value };
        Hsva::new(hue.rem_euclid(360.0) / 360.0, self.tabs.saturation, value, 1.0).into()
    }

    pub fn hue(&self, hue: f32, value: f32) -> Color32 {
        Hsva::new(hue.rem_euclid(360.0) / 360.0, self.tabs.saturation, value, 1.0).into()
    }

    /// Mint for the app level, purple for the internal level.
    pub fn accent(&self, internal: bool) -> Color32 {
        if internal { self.colors.purple.0 } else { self.colors.mint.0 }
    }

    pub fn font(&self) -> egui::FontId {
        egui::FontId::proportional(self.font_size)
    }
}
