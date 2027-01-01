//! The fonts: Inter for text, JetBrains Mono for code, and the icons. Characters that none of them has come from the system,
//! and a theme may name fonts of the system instead of the built-in ones.

use egui::{Context, FontData, FontDefinitions, FontFamily, FontTweak, Id};
use epaint::text::{FontInsert, FontPriority, InsertFontFamily, VariationCoords};
use std::collections::HashMap;
use std::sync::Arc;
use umodo_formats::types::look::Fonts;

const INTER: &[u8] = include_bytes!("../assets/Inter.ttf");
const MONO: &[u8] = include_bytes!("../assets/JetBrainsMono.ttf");
const ICONS: &[u8] = include_bytes!("../assets/lucide.ttf");

/// The family of text that stands out from the rest of its line.
pub fn strong() -> FontFamily {
    FontFamily::Name("strong".into())
}

/// The family of titles.
pub fn title() -> FontFamily {
    FontFamily::Name("title".into())
}

/// The family of code that stands out.
pub fn mono_strong() -> FontFamily {
    FontFamily::Name("mono-strong".into())
}

/// What a theme says about a font: "Segoe UI Semibold 16", or several names, separated by commas.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wanted {
    /// The families, and how thick each is, from 100 to 900.
    pub names: Vec<(String, Option<f32>)>,
    pub size: Option<f32>,
}

const WEIGHTS: &[(&str, f32)] = &[
    ("thin", 100.0),
    ("extralight", 200.0),
    ("light", 300.0),
    ("semilight", 350.0),
    ("regular", 400.0),
    ("medium", 500.0),
    ("semibold", 600.0),
    ("bold", 700.0),
    ("extrabold", 800.0),
    ("black", 900.0),
];

impl Wanted {
    pub fn read(s: &str) -> Wanted {
        let mut out = Wanted::default();
        for part in s.split(',') {
            let mut words: Vec<&str> = part.split_whitespace().collect();
            if let Some(n) = words.last().and_then(|w| w.parse::<f32>().ok()) {
                out.size = Some(n);
                words.pop();
            }
            let weight = words.last().and_then(|w| WEIGHTS.iter().find(|x| w.eq_ignore_ascii_case(x.0))).map(|x| x.1);
            if weight.is_some() {
                words.pop();
            }
            if !words.is_empty() {
                out.names.push((words.join(" "), weight));
            }
        }
        out
    }
}

fn built_in(name: &str) -> Option<&'static [u8]> {
    match name.to_lowercase().as_str() {
        "inter" => Some(INTER),
        "jetbrains mono" => Some(MONO),
        _ => None,
    }
}

fn data(bytes: std::borrow::Cow<'static, [u8]>, index: u32, weight: f32, size: Option<f32>) -> FontData {
    let mut coords = VariationCoords::new([(b"wght", weight)]);
    if let Some(s) = size {
        coords.push(b"opsz", s);
    }
    let mut d = match bytes {
        std::borrow::Cow::Borrowed(b) => FontData::from_static(b),
        std::borrow::Cow::Owned(b) => FontData::from_owned(b),
    };
    d.index = index;
    d.tweak = FontTweak { coords, ..Default::default() };
    d
}

/// The first of the wanted fonts that there is.
fn load(wanted: &Option<String>, usual: &str, weight: f32, opsz: Option<f32>) -> FontData {
    for (name, w) in Wanted::read(wanted.as_deref().unwrap_or("")).names {
        let w = w.unwrap_or(weight);
        if let Some(b) = built_in(&name) {
            return data(b.into(), 0, w, opsz);
        }
        if let Some((b, i)) = system(&name, w) {
            return data(b.into(), i, w, None);
        }
    }
    data(built_in(usual).unwrap().into(), 0, weight, opsz)
}

#[cfg(all(feature = "system-fonts", not(target_family = "wasm")))]
fn system(name: &str, weight: f32) -> Option<(Vec<u8>, u32)> {
    use fontique::{Collection, CollectionOptions, FontStyle, FontWeight, FontWidth};
    let mut all = Collection::new(CollectionOptions { shared: false, system_fonts: true });
    let family = all.family_by_name(name)?;
    let font = family.match_font(FontWidth::NORMAL, FontStyle::Normal, FontWeight::new(weight), false)?;
    Some((font.load(None)?.data().to_vec(), font.index()))
}

#[cfg(not(all(feature = "system-fonts", not(target_family = "wasm"))))]
fn system(_: &str, _: f32) -> Option<(Vec<u8>, u32)> {
    None
}

/// The names of all fonts there are, those that are built in first.
pub fn families() -> Vec<String> {
    let mut l: Vec<String> = vec![];
    #[cfg(all(feature = "system-fonts", not(target_family = "wasm")))]
    {
        let mut all = fontique::Collection::new(fontique::CollectionOptions { shared: false, system_fonts: true });
        l = all.family_names().map(str::to_string).filter(|n| !n.starts_with(['.', '@'])).collect();
        l.sort_by_key(|n| n.to_lowercase());
        l.dedup();
    }
    l.retain(|n| built_in(n).is_none());
    l.splice(0..0, ["Inter".to_string(), "JetBrains Mono".to_string()]);
    l
}

pub fn definitions(f: &Fonts) -> FontDefinitions {
    let mut d = FontDefinitions::empty();
    let title_wanted = f.title.clone().or_else(|| f.text.clone());
    for (name, font) in [
        ("text", load(&f.text, "Inter", 430.0, Some(14.0))),
        ("strong", load(&f.text, "Inter", 640.0, Some(14.0))),
        ("title", load(&title_wanted, "Inter", 650.0, Some(20.0))),
        ("mono", load(&f.mono, "JetBrains Mono", 420.0, None)),
        ("mono-strong", load(&f.mono, "JetBrains Mono", 700.0, None)),
        ("icons", FontData::from_static(ICONS)),
    ] {
        d.font_data.insert(name.into(), Arc::new(font));
    }
    for (family, names) in [
        (FontFamily::Proportional, ["text", "icons"]),
        (strong(), ["strong", "icons"]),
        (title(), ["title", "icons"]),
        (FontFamily::Monospace, ["mono", "icons"]),
        (mono_strong(), ["mono-strong", "icons"]),
        (FontFamily::Name(crate::icons::FAMILY.into()), ["icons", "text"]),
    ] {
        d.families.insert(family, names.map(String::from).to_vec());
    }
    d
}

/// Other fonts for the text of a page than those of everything else.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Faces {
    pub text: Option<FontFamily>,
    /// For words that stand out.
    pub strong: Option<FontFamily>,
    pub title: Option<FontFamily>,
    pub mono: Option<FontFamily>,
    /// How large text, titles and code are, in points of the screen.
    pub sizes: [Option<f32>; 3],
}

/// What a page says about its fonts. Those that this context doesn't have yet are there with the next picture.
pub fn faces(ctx: &Context, f: &Fonts) -> Faces {
    let one = |role: &str, wanted: &Option<String>, usual: &str, weight: f32| {
        let said = Wanted::read(wanted.as_deref()?);
        let first = said.names.first()?;
        let name = format!("{role}: {} {}", first.0, first.1.unwrap_or(weight));
        let family = FontFamily::Name(name.as_str().into());
        if ctx.fonts(|v| v.definitions().families.contains_key(&family)) {
            return Some(family);
        }
        // Finding it takes a while, so it is asked for once.
        let (key, now) = (Id::unique("fonts that are on their way"), ctx.cumulative_pass_nr());
        let asked: bool = ctx.data_mut(|d| {
            let l = d.get_temp_mut_or_default::<HashMap<String, u64>>(key);
            let old = l.get(&name).is_some_and(|n| now < n + 4);
            if !old {
                l.insert(name.clone(), now);
            }
            old
        });
        if !asked {
            ctx.add_font(FontInsert::new(&name, load(wanted, usual, weight, None), vec![InsertFontFamily { family, priority: FontPriority::Highest }]));
        }
        ctx.request_repaint();
        None
    };
    let title = f.title.clone().filter(|s| !Wanted::read(s).names.is_empty()).or_else(|| f.text.clone());
    // Files count in points of print.
    let size = |s: &Option<String>| s.as_deref().and_then(|s| Wanted::read(s).size).map(|n| n.clamp(4.0, 60.0) / 0.75);
    Faces {
        text: one("text", &f.text, "Inter", 430.0),
        strong: one("strong", &f.text, "Inter", 640.0),
        title: one("title", &title, "Inter", 650.0),
        mono: one("mono", &f.mono, "JetBrains Mono", 420.0),
        sizes: [size(&f.text), size(&f.title), size(&f.mono)],
    }
}

pub fn install(ctx: &Context, f: &Fonts) {
    ctx.set_fonts(definitions(f));
    #[cfg(all(feature = "system-fonts", not(target_family = "wasm")))]
    {
        // Finding the system's fonts takes a while and is done once, in the background.
        static SYSTEM: std::sync::OnceLock<Arc<egui_system_font_provider::SystemFontProvider>> = std::sync::OnceLock::new();
        ctx.set_font_providers(vec![SYSTEM.get_or_init(|| Arc::new(egui_system_font_provider::SystemFontProvider::new())).clone()]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn said_in_a_theme() {
        let w = Wanted::read("Cascadia Code, Consolas Semibold 10.5");
        assert_eq!(w.names, [("Cascadia Code".into(), None), ("Consolas".into(), Some(600.0))]);
        assert_eq!(w.size, Some(10.5));
        assert_eq!(Wanted::read("").names, []);
        assert_eq!(definitions(&Fonts::default()).families.len(), 6);
    }
}
