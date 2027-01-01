//! Colors and writing, by what they are for. The theme says what they look like, and the core knows it.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeSet;
use std::sync::Mutex;

/// A color of the theme, of a hue, or one of its own. In messages it is a text: "accent", "hue:210", "#ff8800", "accent*0.5" for a
/// fainter one, "accent+panel@0.3" for one that goes that far to another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    of: Of,
    to: Option<(Of, f32)>,
    fade: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Of {
    /// As usual, or see-through where nothing is usual.
    Usual,
    Theme(&'static str),
    Hue(f32),
    Own([u8; 4]),
}

impl Default for Color {
    fn default() -> Color {
        Color::of(Of::Usual)
    }
}

impl Color {
    pub const TRANSPARENT: Color = Color::of(Of::Own([0; 4]));
    pub const BLACK: Color = Color::of(Of::Own([0, 0, 0, 255]));
    pub const WHITE: Color = Color::of(Of::Own([255; 4]));

    const fn of(of: Of) -> Color {
        Color { of, to: None, fade: 1.0 }
    }
    pub const fn named(name: &'static str) -> Color {
        Color::of(Of::Theme(name))
    }
    /// The one that tags and groups of this hue are tinted with.
    pub const fn hue(h: f32) -> Color {
        Color::of(Of::Hue(h))
    }
    pub const fn from_rgb(r: u8, g: u8, b: u8) -> Color {
        Color::of(Of::Own([r, g, b, 255]))
    }
    pub const fn from_rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
        Color::of(Of::Own([r, g, b, a]))
    }
    /// Less of it.
    pub fn faded(mut self, by: f32) -> Color {
        self.fade *= by;
        self
    }
    /// The same, as egui calls it.
    pub fn gamma_multiply(self, by: f32) -> Color {
        self.faded(by)
    }

    /// What it is for the one who draws: `theme` gives the colors by name, `hue` those of hues.
    pub fn resolve(&self, theme: impl Fn(&str) -> Option<[u8; 4]>, hue: impl Fn(f32) -> [u8; 4]) -> Option<[f32; 4]> {
        let one = |o: &Of| match o {
            Of::Usual => None,
            Of::Theme(n) => theme(n),
            Of::Hue(h) => Some(hue(*h)),
            Of::Own(c) => Some(*c),
        };
        let mut c = one(&self.of)?.map(|x| x as f32);
        if let Some((o, by)) = &self.to
            && let Some(b) = one(o)
        {
            c = std::array::from_fn(|i| c[i] + (b[i] as f32 - c[i]) * by);
        }
        c[3] *= self.fade;
        Some(c)
    }
}

/// Goes from `a` to `b` by `by`.
pub fn mix(a: Color, b: Color, by: f32) -> Color {
    Color { of: a.of, to: Some((b.of, by)), fade: a.fade + (b.fade - a.fade) * by }
}

impl std::fmt::Display for Of {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Of::Usual => Ok(()),
            Of::Theme(n) => f.write_str(n),
            Of::Hue(h) => write!(f, "hue:{h}"),
            Of::Own([r, g, b, 255]) => write!(f, "#{r:02x}{g:02x}{b:02x}"),
            Of::Own([r, g, b, a]) => write!(f, "#{r:02x}{g:02x}{b:02x}{a:02x}"),
        }
    }
}

impl std::fmt::Display for Color {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.of)?;
        if let Some((o, by)) = &self.to {
            write!(f, "+{o}@{by}")?;
        }
        if self.fade != 1.0 { write!(f, "*{}", self.fade) } else { Ok(()) }
    }
}

/// Names come again and again, and there are few of them.
fn known(name: &str) -> &'static str {
    static ALL: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let mut all = ALL.lock().unwrap();
    if let Some(n) = all.get(name) {
        return n;
    }
    if all.len() > 500 {
        return "text";
    }
    let n: &'static str = Box::leak(name.to_string().into_boxed_str());
    all.insert(n);
    n
}

impl std::str::FromStr for Of {
    type Err = ();
    fn from_str(s: &str) -> Result<Of, ()> {
        if s.is_empty() {
            return Ok(Of::Usual);
        }
        if let Some(h) = s.strip_prefix("hue:") {
            return h.parse().map(Of::Hue).map_err(drop);
        }
        let Some(x) = s.strip_prefix('#') else { return Ok(Of::Theme(known(s))) };
        let n = u32::from_str_radix(x, 16).map_err(drop)?;
        match x.len() {
            6 => Ok(Of::Own([(n >> 16) as u8, (n >> 8) as u8, n as u8, 255])),
            8 => Ok(Of::Own(n.to_be_bytes())),
            _ => Err(()),
        }
    }
}

impl std::str::FromStr for Color {
    type Err = ();
    fn from_str(s: &str) -> Result<Color, ()> {
        let (s, fade) = s.split_once('*').map_or((s, 1.0), |(a, b)| (a, b.parse().unwrap_or(1.0)));
        let (s, to) = match s.split_once('+') {
            Some((a, b)) => {
                let (b, by) = b.split_once('@').ok_or(())?;
                (a, Some((b.parse()?, by.parse().map_err(drop)?)))
            }
            None => (s, None),
        };
        Ok(Color { of: s.parse()?, to, fade })
    }
}

impl Serialize for Color {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Color, D::Error> {
        // One that can't be read is as usual.
        Ok(String::deserialize(d)?.parse().unwrap_or_default())
    }
}

/// A kind of writing, and another size than it has in the theme.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Font {
    #[serde(rename = "of")]
    pub style: Style,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<f32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Style {
    #[default]
    Text,
    Small,
    StrongSmall,
    Strong,
    Title,
    Mono,
    #[serde(other)]
    Other,
}

impl Font {
    pub const fn new(style: Style) -> Font {
        Font { style, size: None }
    }
    pub fn size(mut self, points: f32) -> Font {
        self.size = Some(points);
        self
    }
}

macro_rules! palette {
    ($($name:ident $key:literal)*) => {
        /// The colors of the theme, by what they are for.
        pub struct Palette { $(pub $name: Color,)* }
        static THEME: Theme = Theme { c: Palette { $($name: Color::named($key),)* } };
        /// Their names.
        pub const NAMES: &[&str] = &[$($key,)*];
    };
}

palette! {
    bg "bg" main "main" panel "panel" raised "raised" raised_2 "raised-2" inset "inset" inset_2 "inset-2" hover "hover" row_hover "row-hover"
    border "border" border_strong "border-strong" text "text" text_2 "text-2" text_strong "text-strong" muted "muted" faint "faint"
    accent "accent" accent_2 "accent-2" accent_light "accent-light" accent_2_light "accent-2-light" accent_ink "accent-ink" on_accent "on-accent"
    minor "minor" minor_strong "minor-strong" minor_dim "minor-dim" danger "danger" danger_text "danger-text" ok "ok" star "star" star_off "star-off"
    support "support" support_text "support-text" support_light "support-light"
    progress "progress" done "done" folder "folder" ink "ink" chip_ink "chip-ink" shade "shade" backdrop "backdrop"
    app "app" app_line "app-line" app_bar "app-bar" app_panel "app-panel" inner "inner" inner_line "inner-line" inner_bar "inner-bar" inner_panel "inner-panel"
    block "box" block_line "box-line"
}

/// What an app knows of the theme: names.
pub struct Theme {
    pub c: Palette,
}

/// The theme.
pub fn theme() -> &'static Theme {
    &THEME
}

impl Theme {
    pub fn hue(&self, h: f32) -> Color {
        Color::hue(h)
    }
    pub fn font(&self) -> Font {
        Font::new(Style::Text)
    }
    pub fn small(&self) -> Font {
        Font::new(Style::Small)
    }
    pub fn strong_small(&self) -> Font {
        Font::new(Style::StrongSmall)
    }
    pub fn strong(&self) -> Font {
        Font::new(Style::Strong)
    }
    pub fn title(&self) -> Font {
        Font::new(Style::Title)
    }
    pub fn mono(&self) -> Font {
        Font::new(Style::Mono)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_color_is_a_short_text() {
        let t = theme();
        for (c, s) in [(t.c.accent, "accent"), (t.hue(210.0).faded(0.5), "hue:210*0.5"), (mix(t.c.accent_2, Color::from_rgb(255, 136, 0), 0.25), "accent-2+#ff8800@0.25"), (Color::default(), ""), (Color::from_rgba(1, 2, 3, 4), "#01020304")] {
            assert_eq!(c.to_string(), s);
            assert_eq!(s.parse::<Color>().unwrap(), c);
        }
        assert!("#12".parse::<Color>().is_err());
        let c = mix(t.c.text, Color::BLACK, 0.5).faded(0.5).resolve(|n| (n == "text").then_some([200, 100, 0, 255]), |_| [0; 4]);
        assert_eq!(c, Some([100.0, 50.0, 0.0, 127.5]));
    }
}
