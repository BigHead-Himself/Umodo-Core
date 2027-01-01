//! Themes: the colors, shapes and fonts that everything is drawn with. A theme file (`.ulook`) says only what is different
//! from the theme that it starts from, and what follows from its few main colors is worked out from them.

use crate::fonts;
use egui::{Color32, Context, CornerRadius, FontFamily, FontId, Id, Margin, Stroke, TextStyle, Ui, vec2};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::sync::Arc;
use umodo_formats::types::look::{Fonts, Looks, Scheme};

const fn hex(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

macro_rules! palette {
    ($($name:ident $key:literal $dark:literal $light:literal;)*) => {
        /// The colors, by what they are for. See `formats/look.md`.
        #[derive(Clone, Debug, PartialEq)]
        pub struct Palette { $(pub $name: Color32,)* }

        impl Palette {
            pub fn dark() -> Palette {
                Palette { $($name: hex($dark),)* }
            }
            pub fn light() -> Palette {
                Palette { $($name: hex($light),)* }
            }
            pub fn get(&self, key: &str) -> Option<Color32> {
                match key { $($key => Some(self.$name),)* _ => None }
            }
            pub fn set(&mut self, key: &str, c: Color32) -> bool {
                match key { $($key => self.$name = c,)* _ => return false }
                true
            }
            pub const NAMES: &'static [&'static str] = &[$($key,)*];
        }
    };
}

palette! {
    bg "bg" 0x0a0c10 0xe7eaf0;
    main "main" 0x06080a 0xe9ecf1;
    panel "panel" 0x151921 0xf9fbff;
    raised "raised" 0x1b1f28 0xffffff;
    raised_2 "raised-2" 0x272c39 0xe9edf4;
    inset "inset" 0x0e1016 0xffffff;
    inset_2 "inset-2" 0x080a0d 0xf0f2f7;
    hover "hover" 0x343b4c 0xdbe1ec;
    row_hover "row-hover" 0x20252f 0xeaeef6;
    border "border" 0x2e3442 0xccd3df;
    border_strong "border-strong" 0x4b5468 0x9aa5b8;
    text "text" 0xe4e7ee 0x1d2430;
    text_2 "text-2" 0xb4bac8 0x465064;
    text_strong "text-strong" 0xf6f8fc 0x0b101a;
    muted "muted" 0x8e95a4 0x6c768a;
    faint "faint" 0x697081 0x929bad;
    accent "accent" 0x00f2aa 0x00805c;
    accent_2 "accent-2" 0xb692ff 0x7a4ee0;
    accent_light "accent-light" 0x7df8d1 0x006b4c;
    accent_2_light "accent-2-light" 0xd3beff 0x5b32bd;
    accent_ink "accent-ink" 0x04261b 0xffffff;
    on_accent "on-accent" 0x04261b 0xffffff;
    minor "minor" 0x389cff 0x1677d8;
    minor_strong "minor-strong" 0x7dbeff 0x0a5cb0;
    minor_dim "minor-dim" 0x1f4d7d 0xb9d8f8;
    danger "danger" 0xff5c5c 0xd33434;
    danger_text "danger-text" 0xff8f8f 0xb01f1f;
    ok "ok" 0x5ad282 0x1f9a4c;
    star "star" 0xffc846 0xe09a00;
    star_off "star-off" 0x434a5b 0xc3cad8;
    support "support" 0xff6f91 0xd8436a;
    support_text "support-text" 0x2a0712 0xffffff;
    support_light "support-light" 0xffa6bb 0xb52c51;
    progress "progress" 0x389cff 0x1677d8;
    done "done" 0x00f2aa 0x00a877;
    folder "folder" 0xf0b95a 0xc98a1b;
    scroll_thumb "scroll-thumb" 0x3f4759 0xb7c0d0;
    scroll_thumb_hover "scroll-thumb-hover" 0x5e6880 0x909cb2;
    switch_track "switch-track" 0x343b4c 0xc3cad8;
    switch_knob "switch-knob" 0xd9dde6 0xffffff;
    ink "ink" 0x12151c 0xffffff;
    chip_ink "chip-ink" 0xe4e7ee 0x1d2430;
    shade "shade" 0x000000 0x2a3344;
    backdrop "backdrop" 0x05060a 0x39404e;
    glow_color "glow-color" 0x00f2aa 0x00a877;
    tooltip "tooltip" 0x1f1738 0xf5f1ff;
    tooltip_border "tooltip-border" 0x00f2aa 0x00a877;
    app "app" 0x00f2aa 0x00a877;
    app_line "app-line" 0x00a876 0x00c48a;
    app_bar "app-bar" 0x0f3a30 0xc6eadf;
    app_panel "app-panel" 0x0b2a23 0xdcf3ec;
    inner "inner" 0xb692ff 0x7a4ee0;
    inner_line "inner-line" 0x7860a8 0xa384ee;
    inner_bar "inner-bar" 0x2a1f4d 0xdcd0fa;
    inner_panel "inner-panel" 0x1f1738 0xebe4fd;
    block "box" 0x389cff 0x1677d8;
    block_line "box-line" 0x2567a8 0x6cb0f2;
}

/// Goes from `a` to `b` by `t`.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()), m(a.a(), b.a()))
}

/// How light a color looks, from 0 to 1.
pub fn light(c: Color32) -> f32 {
    let f = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
}

/// The contrast of two colors as the accessibility guidelines count it, from 1 to 21. Text needs 4.5, large text 3.
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The color of a hue from 0 to 360, a saturation and a value from 0 to 100, as in a color picker.
pub fn hsv(h: f32, s: f32, v: f32) -> Color32 {
    let (h, s, v) = (h.rem_euclid(360.0) / 60.0, (s / 100.0).clamp(0.0, 1.0), (v / 100.0).clamp(0.0, 1.0));
    let f = h - h.floor();
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    let (r, g, b) = match h as u32 % 6 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    let u = |x: f32| (x * 255.0).round() as u8;
    Color32::from_rgb(u(r), u(g), u(b))
}

/// The hue, saturation and value of a color, as [`hsv`] takes them.
pub fn to_hsv(c: Color32) -> (f32, f32, f32) {
    let [r, g, b] = [c.r(), c.g(), c.b()].map(|v| v as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (h, if max == 0.0 { 0.0 } else { d / max * 100.0 }, max * 100.0)
}

/// "#rrggbb" or "#rrggbbaa".
pub fn parse(s: &str) -> Option<Color32> {
    let h = s.trim().strip_prefix('#')?;
    if !h.is_ascii() {
        return None;
    }
    let n = |i: usize| u8::from_str_radix(h.get(i * 2..i * 2 + 2)?, 16).ok();
    match h.len() {
        6 => Some(Color32::from_rgb(n(0)?, n(1)?, n(2)?)),
        8 => Some(Color32::from_rgba_unmultiplied(n(0)?, n(1)?, n(2)?, n(3)?)),
        3 => {
            let d = |i: usize| u8::from_str_radix(h.get(i..i + 1)?, 16).ok().map(|v| v * 17);
            Some(Color32::from_rgb(d(0)?, d(1)?, d(2)?))
        }
        _ => None,
    }
}

pub fn write(c: Color32) -> String {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    if a == 255 { format!("#{r:02x}{g:02x}{b:02x}") } else { format!("#{r:02x}{g:02x}{b:02x}{a:02x}") }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub round: f32,
    pub border: f32,
    pub bevel: f32,
    pub glow: f32,
    pub shadow: f32,
    pub solid: f32,
    pub room: f32,
    pub tint: f32,
}

impl Default for Shape {
    fn default() -> Self {
        Shape { round: 5.0, border: 1.0, bevel: 0.25, glow: 0.35, shadow: 0.45, solid: 1.0, room: 1.0, tint: 0.35 }
    }
}

/// How large the four kinds of text are.
#[derive(Clone, Debug, PartialEq)]
pub struct Sizes {
    pub text: f32,
    pub title: f32,
    pub mono: f32,
    pub small: f32,
    /// How much larger or smaller all of it is shown than the theme says: 1 but in boxes of a canvas and the like.
    pub zoom: f32,
}

impl Default for Sizes {
    fn default() -> Self {
        Sizes { text: 13.0, title: 17.0, mono: 12.5, small: 11.5, zoom: 1.0 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub name: String,
    pub dark: bool,
    pub c: Palette,
    pub shape: Shape,
    pub size: Sizes,
    pub fonts: Fonts,
    pub parts: BTreeMap<String, Map<String, Value>>,
    pub places: BTreeMap<String, Map<String, Value>>,
    /// Colors that the theme has on top, for its own parts: "my:warm".
    pub more: BTreeMap<String, Color32>,
}

impl Default for Theme {
    fn default() -> Self {
        Theme::dark()
    }
}

impl Theme {
    pub fn dark() -> Theme {
        Theme { name: "Umodo dark".into(), dark: true, c: Palette::dark(), shape: Shape::default(), size: Sizes::default(), fonts: Fonts::default(), parts: BTreeMap::new(), places: BTreeMap::new(), more: BTreeMap::new() }
    }

    pub fn light() -> Theme {
        let shape = Shape { shadow: 0.22, glow: 0.15, ..Shape::default() };
        Theme { name: "Umodo light".into(), dark: false, c: Palette::light(), shape, ..Theme::dark() }
    }

    /// The built-in one with this name, as a theme file names the one that it starts from.
    pub fn built_in(name: &str) -> Option<Theme> {
        match name.trim_end_matches(".ulook").to_lowercase().replace(' ', "-").as_str() {
            "umodo-dark" | "dark-umodo" | "dark" => Some(Theme::dark()),
            "umodo-light" | "light-umodo" | "light" => Some(Theme::light()),
            _ => None,
        }
    }

    /// A theme from its file and what it starts from. `base` finds another theme file by its name.
    pub fn from_file(t: &umodo_formats::types::look::Theme, base: &dyn Fn(&str) -> Option<Theme>) -> Theme {
        let start = t.base.as_deref().and_then(|b| Theme::built_in(b).or_else(|| base(b)));
        let mut me = start.unwrap_or_else(|| if t.scheme == Some(Scheme::Light) { Theme::light() } else { Theme::dark() });
        if let Some(s) = t.scheme {
            me.dark = s == Scheme::Dark;
        }
        if let Some(name) = t.head.title.clone() {
            me.name = name;
        }
        me.with(&t.look)
    }

    /// The same theme with these changes.
    pub fn with(mut self, l: &Looks) -> Theme {
        let before = self.c.clone();
        let mut set: Vec<&str> = vec![];
        // Names of other colors come after those that say a color themselves.
        for round in 0..2 {
            for (k, v) in &l.colors {
                let c = if round == 0 { parse(&v.0) } else if parse(&v.0).is_none() { self.c.get(&v.0) } else { None };
                if let Some(c) = c {
                    if self.c.set(k, c) {
                        set.push(k);
                    } else if k.contains(':') {
                        self.more.insert(k.clone(), c);
                    }
                }
            }
        }
        self.follow(&before, &set);
        let s = &l.shape;
        for (to, from) in [
            (&mut self.shape.round, s.round),
            (&mut self.shape.border, s.border),
            (&mut self.shape.bevel, s.bevel),
            (&mut self.shape.glow, s.glow),
            (&mut self.shape.shadow, s.shadow),
            (&mut self.shape.solid, s.solid),
            (&mut self.shape.room, s.room),
            (&mut self.shape.tint, s.tint),
        ] {
            if let Some(v) = from {
                *to = v as f32;
            }
        }
        for (to, size, from) in [
            (&mut self.fonts.text, &mut self.size.text, &l.fonts.text),
            (&mut self.fonts.title, &mut self.size.title, &l.fonts.title),
            (&mut self.fonts.mono, &mut self.size.mono, &l.fonts.mono),
            (&mut self.fonts.small, &mut self.size.small, &l.fonts.small),
        ] {
            if let Some(f) = from {
                *to = Some(f.clone());
                if let Some(n) = fonts::Wanted::read(f).size {
                    // Files count in points of print, as word processors do.
                    *size = (n * 4.0 / 3.0).clamp(7.0, 40.0);
                }
            }
        }
        for (into, from) in [(&mut self.parts, &l.parts), (&mut self.places, &l.places)] {
            for (k, v) in from {
                into.entry(k.clone()).or_default().extend(v.iter().map(|(a, b)| (a.clone(), b.clone())));
            }
        }
        self
    }

    /// Colors that weren't set, but whose main color was, keep standing to it as they did.
    fn follow(&mut self, before: &Palette, set: &[&str]) {
        let far = if self.dark { Color32::WHITE } else { Color32::BLACK };
        let near = if self.dark { Color32::BLACK } else { Color32::WHITE };
        let c = |k: &str, p: &Palette| match k {
            "far" => far,
            "near" => near,
            k => p.get(k).unwrap(),
        };
        // What it is, and the two between which it lies, and where.
        let rules: &[(&str, &str, &str, f32)] = &[
            ("main", "bg", if self.dark { "near" } else { "text" }, if self.dark { 0.4 } else { 0.0 }),
            ("panel", "bg", "text", 0.05),
            ("raised", "panel", "text", 0.05),
            ("raised-2", "raised", "text", 0.07),
            ("inset", "panel", "near", 0.25),
            ("inset-2", "bg", "near", 0.25),
            ("hover", "raised", "text", 0.13),
            ("row-hover", "raised", "text", 0.03),
            ("border", "raised", "text", 0.11),
            ("border-strong", "raised", "text", 0.27),
            ("text-2", "text", "panel", 0.25),
            ("text-strong", "text", "far", 0.6),
            ("muted", "text", "panel", 0.42),
            ("faint", "text", "panel", 0.54),
            ("accent-light", "accent", "far", if self.dark { 0.5 } else { 0.3 }),
            ("accent-2-light", "accent-2", "far", if self.dark { 0.4 } else { 0.3 }),
            ("done", "accent", "accent", 0.0),
            ("glow-color", "accent", "accent", 0.0),
            ("on-accent", "accent", "near", 0.85),
            ("accent-ink", "on-accent", "on-accent", 0.0),
            ("app", "accent", "accent", 0.0),
            ("app-line", "accent", "bg", 0.33),
            ("app-bar", "bg", "accent", 0.2),
            ("app-panel", "bg", "accent", 0.13),
            ("inner", "accent-2", "accent-2", 0.0),
            ("inner-line", "accent-2", "bg", 0.36),
            ("inner-bar", "bg", "accent-2", 0.21),
            ("inner-panel", "bg", "accent-2", 0.13),
            ("tooltip", "inner-panel", "inner-panel", 0.0),
            ("tooltip-border", "accent", "accent", 0.0),
            ("scroll-thumb", "raised", "text", 0.18),
            ("scroll-thumb-hover", "raised", "text", 0.34),
            ("switch-track", "hover", "hover", 0.0),
            ("switch-knob", "text", "text", 0.0),
            ("chip-ink", "text", "text", 0.0),
            ("ink", "panel", "panel", 0.0),
            ("danger-text", "danger", "far", 0.3),
            ("minor-strong", "minor", "far", 0.35),
            ("minor-dim", "minor", "bg", 0.6),
            ("progress", "minor", "minor", 0.0),
            ("star-off", "raised", "text", 0.2),
        ];
        for (what, a, b, t) in rules {
            let moved = |k: &str| !matches!(k, "far" | "near") && c(k, before) != c(k, &self.c);
            if !set.contains(what) && (moved(a) || moved(b)) {
                let new = mix(c(a, &self.c), c(b, &self.c), *t);
                self.c.set(what, new);
            }
        }
        // What stands on the main color can always be read.
        if !set.contains(&"on-accent") && contrast(self.c.on_accent, self.c.accent) < 4.5 {
            let (light, dark) = (Color32::WHITE, mix(self.c.accent, Color32::BLACK, 0.88));
            self.c.on_accent = if contrast(light, self.c.accent) >= contrast(dark, self.c.accent) { light } else { dark };
            if !set.contains(&"accent-ink") {
                self.c.accent_ink = self.c.on_accent;
            }
        }
    }

    /// A color that a file says: "#rrggbb", or the name of one of the theme's.
    pub fn color(&self, s: &str) -> Option<Color32> {
        parse(s).or_else(|| self.c.get(s)).or_else(|| self.more.get(s).copied())
    }

    /// What this theme says about a part ("progress") or a place ("explorer/contents").
    pub fn said(&self, of: &str, key: &str) -> Option<&Value> {
        self.parts.get(of).or_else(|| self.places.get(of))?.get(key)
    }

    pub fn said_color(&self, of: &str, key: &str) -> Option<Color32> {
        self.color(self.said(of, key)?.as_str()?)
    }

    /// The height of a row with controls in it.
    pub fn row(&self) -> f32 {
        ((self.size.text * 2.03) * self.shape.room.clamp(0.7, 1.8)).round()
    }

    pub fn gap(&self) -> f32 {
        (4.0 * self.shape.room.clamp(0.5, 2.0)).round()
    }

    pub fn round(&self) -> CornerRadius {
        CornerRadius::same(self.shape.round.clamp(0.0, 40.0) as u8)
    }

    /// The corners of a kind of control, which can have its own.
    pub fn round_of(&self, part: &str) -> CornerRadius {
        match self.said(part, "round").and_then(Value::as_f64) {
            Some(r) => CornerRadius::same(r.clamp(0.0, 40.0) as u8),
            None => self.round(),
        }
    }

    pub fn round_small(&self) -> CornerRadius {
        CornerRadius::same((self.shape.round * 0.6).clamp(0.0, 20.0).round() as u8)
    }

    /// The color of a hue, as tags and groups are tinted with it.
    pub fn hue(&self, h: f32) -> Color32 {
        if self.dark { hsv(h, 48.0, 62.0) } else { hsv(h, 38.0, 90.0) }
    }

    /// A surface with a hue.
    pub fn tinted(&self, surface: Color32, h: f32) -> Color32 {
        mix(surface, self.hue(h), self.shape.tint.clamp(0.0, 1.0) * 0.55)
    }

    pub fn font(&self) -> FontId {
        FontId::proportional(self.size.text)
    }

    pub fn small(&self) -> FontId {
        FontId::proportional(self.size.small)
    }

    pub fn strong_small(&self) -> FontId {
        FontId { size: self.size.small, ..self.strong() }
    }
    pub fn strong(&self) -> FontId {
        FontId::new(self.size.text, fonts::strong())
    }

    pub fn title(&self) -> FontId {
        FontId::new(self.size.title, fonts::title())
    }

    pub fn mono(&self) -> FontId {
        FontId::monospace(self.size.mono)
    }

    /// The one that this context draws with.
    pub fn of(ctx: &Context) -> Arc<Theme> {
        ctx.data(|d| d.get_temp::<Arc<Theme>>(Id::NULL)).unwrap_or_else(|| Arc::new(Theme::dark()))
    }

    /// The same theme for what is shown so much larger or smaller, such as a box of a canvas that is seen from far away. What
    /// pops up out of it has its usual size.
    pub fn sized(&self, k: f32) -> Arc<Theme> {
        let mut n = self.clone();
        let s = &mut n.size;
        (s.text, s.title, s.mono, s.small, s.zoom) = (s.text * k, s.title * k, s.mono * k, s.small * k, s.zoom * k);
        n.shape.round *= k;
        Arc::new(n)
    }

    /// Draws something with this theme, whatever the rest is drawn with. Only the fonts stay as they are.
    pub fn within<R>(self: &Arc<Theme>, ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R {
        let ctx = ui.ctx().clone();
        let old = Theme::of(&ctx);
        ctx.data_mut(|d| d.insert_temp(Id::NULL, self.clone()));
        let r = ui
            .scope(|ui| {
                let mut s = (**ui.style()).clone();
                self.style(&mut s);
                ui.set_style(s);
                f(ui)
            })
            .inner;
        ctx.data_mut(|d| d.insert_temp(Id::NULL, old));
        r
    }

    /// Takes it for everything that this context draws from now on. Fonts are loaded again only if others are wanted.
    pub fn apply(self: &Arc<Theme>, ctx: &Context) {
        let old = ctx.data(|d| d.get_temp::<Arc<Theme>>(Id::NULL));
        if old.as_ref().is_some_and(|o| Arc::ptr_eq(o, self)) {
            return;
        }
        if old.is_none_or(|o| o.fonts != self.fonts) {
            fonts::install(ctx, &self.fonts);
        }
        ctx.data_mut(|d| d.insert_temp(Id::NULL, self.clone()));
        ctx.add_plugin(crate::pan::Pan::default());
        ctx.options_mut(|o| {
            o.theme_preference = if self.dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light };
            o.zoom_with_keyboard = false;
        });
        let touch = crate::fingers::are_used(ctx);
        ctx.all_styles_mut(|s| {
            self.style(s);
            if touch {
                crate::fingers::style(s);
            }
        });
    }

    fn style(&self, s: &mut egui::Style) {
        let c = &self.c;
        s.text_styles = [
            (TextStyle::Body, self.font()),
            (TextStyle::Button, self.font()),
            (TextStyle::Small, self.small()),
            (TextStyle::Heading, self.title()),
            (TextStyle::Monospace, self.mono()),
        ]
        .into();
        // Tooltips are how one learns what things do, so they come at once, also while the mouse is still moving.
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
        s.interaction.tooltip_grace_time = 0.3;
        s.interaction.selectable_labels = false;
        s.interaction.interact_radius = 3.0;
        s.explanation_tooltips = false;
        s.animation_time = MOVES;
        let gap = self.gap();
        s.spacing.item_spacing = vec2(gap, gap);
        s.spacing.button_padding = vec2(8.0, 3.0);
        s.spacing.interact_size = vec2(self.row(), self.row());
        s.spacing.icon_width = 15.0;
        s.spacing.icon_width_inner = 9.0;
        s.spacing.indent = 16.0;
        s.spacing.menu_margin = Margin::same(4);
        s.spacing.window_margin = Margin::same(8);
        s.spacing.tooltip_width = 380.0;
        s.spacing.scroll = egui::style::ScrollStyle { bar_width: 9.0, floating_allocated_width: 0.0, ..egui::style::ScrollStyle::floating() };
        let v = &mut s.visuals;
        *v = if self.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        v.override_text_color = None;
        v.window_fill = c.panel;
        v.panel_fill = c.panel;
        v.window_stroke = Stroke::new(self.shape.border, c.border_strong);
        v.window_corner_radius = CornerRadius::same((self.shape.round * 1.4).round() as u8);
        v.menu_corner_radius = CornerRadius::same((self.shape.round * 1.2).round() as u8);
        let shade = Color32::from_black_alpha((self.shape.shadow.clamp(0.0, 1.0) * 255.0) as u8);
        v.window_shadow = egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: shade };
        v.popup_shadow = egui::Shadow { offset: [0, 4], blur: 12, spread: 0, color: shade };
        v.extreme_bg_color = c.inset;
        v.text_edit_bg_color = Some(c.inset);
        v.faint_bg_color = c.row_hover;
        v.code_bg_color = c.inset;
        v.hyperlink_color = c.minor_strong;
        v.error_fg_color = c.danger_text;
        v.warn_fg_color = c.star;
        v.weak_text_color = Some(c.muted);
        v.selection.bg_fill = mix(c.panel, c.accent, if self.dark { 0.32 } else { 0.35 });
        v.selection.stroke = Stroke::new(1.0, c.accent_light);
        v.text_cursor.stroke = Stroke::new(1.6, c.accent);
        v.slider_trailing_fill = true;
        for (w, fill, line, text) in [
            (&mut v.widgets.noninteractive, c.panel, c.border, c.text),
            (&mut v.widgets.inactive, c.raised_2, c.border, c.text),
            (&mut v.widgets.hovered, c.hover, c.border_strong, c.text_strong),
            (&mut v.widgets.active, mix(c.hover, c.accent, 0.25), c.accent, c.text_strong),
            (&mut v.widgets.open, c.hover, c.border_strong, c.text_strong),
        ] {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = Stroke::new(self.shape.border, line);
            w.fg_stroke = Stroke::new(1.2, text);
            w.corner_radius = self.round();
            w.expansion = 0.0;
        }
    }
}

/// Nothing moves by itself: everything is at once where it goes to.
pub fn is_still(ctx: &Context) -> bool {
    ctx.global_style().animation_time <= 0.0
}

/// Turns movements off, or on again. Has to come after a theme was applied, which turns them on.
pub fn keep_still(ctx: &Context, still: bool) {
    ctx.all_styles_mut(|s| s.animation_time = if still { 0.0 } else { MOVES });
}

/// How long small movements take, such as those of a switch.
const MOVES: f32 = 0.08;

/// The theme that a `Ui` is drawn with.
pub fn th(ui: &Ui) -> Arc<Theme> {
    Theme::of(ui.ctx())
}

/// The family that the text of a style is in.
pub fn family(name: &str) -> FontFamily {
    FontFamily::Name(name.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use umodo_formats::doc::File;
    use umodo_formats::types::look::Theme as Saved;

    #[test]
    fn colors() {
        for h in [0.0, 37.0, 120.0, 233.0, 359.0] {
            let (a, b, c) = to_hsv(hsv(h, 60.0, 80.0));
            assert!((a - h).abs() < 1.5 && (b - 60.0).abs() < 1.0 && (c - 80.0).abs() < 1.0, "{a} {b} {c}");
        }
        assert_eq!(write(parse("#0f1020").unwrap()), "#0f1020");
        assert_eq!(parse("#fff"), Some(Color32::WHITE));
        assert_eq!(parse("#ü12345"), None);
        // The names that files may use are those that exist.
        let known: Vec<_> = umodo_formats::types::look::COLORS.iter().map(|c| c.0).collect();
        assert_eq!(known, Palette::NAMES);
    }

    #[test]
    fn text_can_be_read() {
        for t in [Theme::dark(), Theme::light()] {
            let c = &t.c;
            for (a, b, least) in [
                (c.text, c.panel, 7.0),
                (c.text, c.raised_2, 7.0),
                (c.text_2, c.panel, 4.5),
                (c.muted, c.panel, 4.0),
                (c.on_accent, c.accent, 3.0),
                (c.accent_light, c.panel, 4.5),
                (c.accent_2_light, c.panel, 4.5),
                (c.danger_text, c.panel, 4.5),
                (c.text, c.tooltip, 7.0),
                (c.text, c.app_bar, 7.0),
                (c.text, c.inner_bar, 7.0),
            ] {
                assert!(contrast(a, b) >= least, "{}: {} on {} is {:.1}", t.name, write(a), write(b), contrast(a, b));
            }
        }
    }

    #[test]
    fn a_file_changes_what_follows() {
        let text = include_str!("../../../formats/examples/Mint night.ulook");
        let f = File::<Saved>::read(text).unwrap();
        let t = Theme::from_file(&f.data, &|_| None);
        assert_eq!(t.name, "Mint night");
        assert_eq!(write(t.c.accent), "#6ee7c5");
        assert_eq!(t.c.done, t.c.accent);
        assert_eq!(t.shape.round, 10.0);
        assert!(contrast(t.c.text, t.c.raised_2) > 7.0);
        // Neither set nor following from what was.
        assert_eq!(t.c.star, Theme::dark().c.star);
        assert_ne!(t.c.app_bar, Theme::dark().c.app_bar);
        assert_eq!(t.said_color("explorer/contents", "active-icon"), Some(Color32::from_rgb(255, 0, 0)));
    }
}

/// "last-opened" as people read it: "Last opened".
pub fn pretty(name: &str) -> String {
    let s = name.replace(['-', '_'], " ");
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}
