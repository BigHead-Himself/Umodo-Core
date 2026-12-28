//! The look of the shell, read from `config/theme.yaml`. No colour or size
//! is written in the code.

use egui::Color32;
use egui::ecolor::HsvaGamma;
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
    pub igap: Hex,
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
    pub hover_value: f32,
    pub active_value: f32,
    pub launcher_hue: f32,
    pub rounding: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Placeholder {
    pub saturation: f32,
    pub value: f32,
}

/// Which way rotated tab text reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VerticalText {
    /// Bottom to top, as in Blender.
    Up,
    /// Top to bottom.
    Down,
}

/// Sizes used while tabs are dragged.
#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct DragLook {
    /// The share of an area's smaller side, along each edge, where a dropped
    /// tab splits the area; and the least and most that band may measure.
    pub band: f32,
    pub band_min: f32,
    pub band_max: f32,
    /// The band along an edge that stands for a panel that is closed or not there yet.
    pub panel_band: f32,
    /// The boxes that stand for windows, the space between them, and their
    /// distance from the bottom of the window.
    pub box_w: f32,
    pub box_h: f32,
    pub box_gap: f32,
    pub box_lift: f32,
}

impl Default for DragLook {
    fn default() -> Self {
        DragLook { band: 0.3, band_min: 36.0, band_max: 160.0, panel_band: 40.0, box_w: 132.0, box_h: 30.0, box_gap: 6.0, box_lift: 14.0 }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Theme {
    pub colors: Colors,
    pub tabs: TabLook,
    pub placeholder: Placeholder,
    pub vertical_text: VerticalText,
    pub font_size: f32,
    #[serde(default)]
    pub drag: DragLook,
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
        self.hue(hue, if active { self.tabs.active_value } else { self.tabs.value })
    }

    /// A colour of the given hue (0 to 360) with the saturation of the tabs.
    /// `value` is perceptual brightness, 0 to 1.
    pub fn hue(&self, hue: f32, value: f32) -> Color32 {
        self.tint(hue, self.tabs.saturation, value)
    }

    pub fn tint(&self, hue: f32, saturation: f32, value: f32) -> Color32 {
        HsvaGamma { h: hue.rem_euclid(360.0) / 360.0, s: saturation, v: value, a: 1.0 }.into()
    }

    /// The stand-in drawn where an app without code would draw.
    pub fn placeholder(&self, hue: f32) -> Color32 {
        self.tint(hue, self.placeholder.saturation, self.placeholder.value)
    }

    /// Mint for the app level, purple for the internal level.
    pub fn accent(&self, internal: bool) -> Color32 {
        if internal { self.colors.purple.0 } else { self.colors.mint.0 }
    }

    pub fn font(&self) -> egui::FontId {
        egui::FontId::proportional(self.font_size)
    }
}
