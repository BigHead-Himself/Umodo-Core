//! Draws a menu into a picture on the processor with Skia, as the menu
//! engine note plans: the window shows the picture, and the rectangles of
//! the items say what the pointer is over. Colours and sizes come from
//! `config/menu-style.yaml`.

use serde::Deserialize;
use skia_safe::{BlurStyle, Color, Font, FontMgr, FontStyle, ImageInfo, MaskFilter, Paint, PaintStyle, RRect, Rect, Typeface, font::Edging, surfaces};

/// A colour as "#rrggbb" or "#rrggbbaa".
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba(pub [u8; 4]);

impl<'de> Deserialize<'de> for Rgba {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        let hex = s.trim_start_matches('#');
        let byte = |i: usize| u8::from_str_radix(hex.get(i..i + 2).unwrap_or("ff"), 16).map_err(serde::de::Error::custom);
        if hex.len() != 6 && hex.len() != 8 {
            return Err(serde::de::Error::custom(format!("\"{s}\" is not a colour like #rrggbb")));
        }
        Ok(Rgba([byte(0)?, byte(2)?, byte(4)?, if hex.len() == 8 { byte(6)? } else { 255 }]))
    }
}

impl Rgba {
    fn color(self) -> Color {
        let [r, g, b, a] = self.0;
        Color::from_argb(a, r, g, b)
    }
}

/// How menus look. Sizes are in points at 100% scaling.
#[derive(Clone, Debug, Deserialize)]
pub struct Style {
    pub font: String,
    pub text_size: f32,
    pub title_size: f32,
    pub background: Rgba,
    pub border: Rgba,
    pub text: Rgba,
    pub dim: Rgba,
    pub accent: Rgba,
    pub key_back: Rgba,
    pub mark: Rgba,
    pub shadow: Rgba,
    pub rounding: f32,
    pub item_h: f32,
    pub pad: f32,
    pub min_w: f32,
    pub max_w: f32,
    /// Room left around the menu for its shadow.
    pub margin: f32,
}

impl Style {
    pub fn from_yaml(text: &str) -> Result<Style, String> {
        serde_norway::from_str(text).map_err(|e| e.to_string())
    }

    /// The style in `config/menu-style.yaml`, built into the program.
    pub fn builtin() -> Style {
        Style::from_yaml(include_str!("../../../config/menu-style.yaml")).expect("the built-in menu style is valid")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// The key that chooses the item, shown in a box before its label.
    pub key: char,
    pub label: String,
    pub enabled: bool,
}

/// What a menu shows at one moment.
#[derive(Clone, Debug, Default)]
pub struct MenuView {
    pub title: String,
    pub subtitle: String,
    pub items: Vec<Item>,
    /// The item marked from the keyboard.
    pub mark: Option<usize>,
    /// The item under the pointer.
    pub hover: Option<usize>,
    /// A line under the items: a doo's output, or what went wrong.
    pub note: Option<String>,
    /// Pixels per point of the screen the menu is on.
    pub scale: f32,
}

/// A drawn menu: premultiplied pixels in the order the screen wants them
/// (blue, green, red, alpha on Windows), row after row.
#[derive(Clone, Debug)]
pub struct Picture {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u8>,
    /// Where each item is, in pixels of the picture: x, y, width, height.
    pub items: Vec<[f32; 4]>,
    /// Where the menu itself begins inside the picture (after the shadow's margin).
    pub panel: [f32; 4],
}

impl Picture {
    /// The picture as the bytes of a PNG file, to look at it.
    pub fn png(&self) -> Option<Vec<u8>> {
        let info = ImageInfo::new_n32_premul((self.width, self.height), None);
        let mut pixels = self.pixels.clone();
        let pixmap = skia_safe::Pixmap::new(&info, &mut pixels, self.width as usize * 4)?;
        let mut out = Vec::new();
        skia_safe::png_encoder::encode(&pixmap, &mut out, &skia_safe::png_encoder::Options::default()).then_some(out)
    }

    /// The item at a point of the picture.
    pub fn item_at(&self, x: f32, y: f32) -> Option<usize> {
        self.items.iter().position(|r| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3])
    }
}

thread_local! {
    static FACES: std::cell::RefCell<Vec<(String, Typeface)>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn typeface(family: &str) -> Typeface {
    FACES.with(|faces| {
        if let Some((_, tf)) = faces.borrow().iter().find(|(f, _)| f == family) {
            return tf.clone();
        }
        let mgr = FontMgr::new();
        let tf = mgr
            .match_family_style(family, FontStyle::normal())
            .or_else(|| mgr.legacy_make_typeface(None, FontStyle::normal()))
            .expect("the system has a font");
        faces.borrow_mut().push((family.to_string(), tf.clone()));
        tf
    })
}

fn font(style: &Style, size: f32) -> Font {
    let mut f = Font::from_typeface(typeface(&style.font), size);
    f.set_edging(Edging::AntiAlias);
    f.set_subpixel(true);
    f
}

fn fill(c: Rgba) -> Paint {
    let mut p = Paint::default();
    p.set_color(c.color());
    p.set_anti_alias(true);
    p
}

/// Text cut to fit `width`, with an ellipsis where it was cut.
fn fit(font: &Font, text: &str, width: f32) -> String {
    if font.measure_str(text, None).0 <= width {
        return text.to_string();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let s: String = chars.iter().collect::<String>() + "…";
        if font.measure_str(&s, None).0 <= width {
            return s;
        }
    }
    String::new()
}

/// Lays the menu out and draws it.
pub fn menu(view: &MenuView, style: &Style) -> Picture {
    let s = view.scale.max(0.5);
    let text = font(style, style.text_size * s);
    let title = font(style, style.title_size * s);
    let (pad, item_h, margin) = (style.pad * s, style.item_h * s, style.margin * s);
    let key_w = item_h - 2.0 * pad;
    // As wide as the widest line wants, within the limits of the style.
    let mut want = title.measure_str(&view.title, None).0.max(text.measure_str(&view.subtitle, None).0);
    for it in &view.items {
        want = want.max(key_w + pad + text.measure_str(&it.label, None).0);
    }
    if let Some(n) = &view.note {
        want = want.max(text.measure_str(n, None).0);
    }
    let inner_w = want.clamp(style.min_w * s - 4.0 * pad, style.max_w * s - 4.0 * pad);
    let panel_w = inner_w + 4.0 * pad;
    let head_h = style.title_size * s * 1.5 + style.text_size * s * 1.4 + pad;
    let note_h = if view.note.is_some() { item_h + pad } else { 0.0 };
    let panel_h = pad + head_h + pad + view.items.len() as f32 * item_h + note_h + pad;
    let (w, h) = ((panel_w + 2.0 * margin).ceil() as i32, (panel_h + 2.0 * margin).ceil() as i32);

    let mut surface = surfaces::raster_n32_premul((w, h)).expect("a picture of this size can be made");
    let canvas = surface.canvas();
    canvas.clear(Color::TRANSPARENT);
    let panel = Rect::from_xywh(margin, margin, panel_w, panel_h);
    let round = style.rounding * s;
    // The shadow, then the menu over it.
    let mut shadow = fill(style.shadow);
    shadow.set_mask_filter(MaskFilter::blur(BlurStyle::Normal, margin * 0.4, None));
    canvas.draw_rrect(RRect::new_rect_xy(panel.with_offset((0.0, 2.0 * s)), round, round), &shadow);
    canvas.draw_rrect(RRect::new_rect_xy(panel, round, round), &fill(style.background));
    let mut border = fill(style.border);
    border.set_style(PaintStyle::Stroke);
    border.set_stroke_width(s);
    canvas.draw_rrect(RRect::new_rect_xy(panel.with_inset((0.5 * s, 0.5 * s)), round, round), &border);

    let baseline = |f: &Font, top: f32, height: f32| {
        let (_, m) = f.metrics();
        top + height / 2.0 - (m.ascent + m.descent) / 2.0
    };
    let x0 = margin + 2.0 * pad;
    let mut y = margin + pad;
    let title_h = style.title_size * s * 1.5;
    canvas.draw_str(fit(&title, &view.title, inner_w), (x0, baseline(&title, y, title_h)), &title, &fill(style.text));
    y += title_h;
    let sub_h = style.text_size * s * 1.4;
    canvas.draw_str(fit(&text, &view.subtitle, inner_w), (x0, baseline(&text, y, sub_h)), &text, &fill(style.dim));
    y += sub_h + pad;
    canvas.draw_line((margin + pad, y), (margin + panel_w - pad, y), &fill(style.border));
    y += pad;

    let mut items = Vec::new();
    for (i, it) in view.items.iter().enumerate() {
        let row = Rect::from_xywh(margin + pad, y, panel_w - 2.0 * pad, item_h);
        items.push([row.left, row.top, row.width(), row.height()]);
        if view.mark == Some(i) || view.hover == Some(i) {
            let mut c = style.mark;
            if view.mark != Some(i) {
                c.0[3] /= 2;
            }
            canvas.draw_rrect(RRect::new_rect_xy(row, round * 0.6, round * 0.6), &fill(c));
        }
        // The key that chooses the item, in a small box.
        let key_box = Rect::from_xywh(x0, y + pad, key_w, key_w);
        canvas.draw_rrect(RRect::new_rect_xy(key_box, 3.0 * s, 3.0 * s), &fill(style.key_back));
        let key = it.key.to_ascii_uppercase().to_string();
        let kw = text.measure_str(&key, None).0;
        let key_color = if it.enabled { style.accent } else { style.dim };
        canvas.draw_str(&key, (key_box.center_x() - kw / 2.0, baseline(&text, key_box.top, key_box.height())), &text, &fill(key_color));
        let label_x = x0 + key_w + pad;
        let label = fit(&text, &it.label, inner_w - key_w - pad);
        canvas.draw_str(&label, (label_x, baseline(&text, y, item_h)), &text, &fill(if it.enabled { style.text } else { style.dim }));
        y += item_h;
    }
    if let Some(note) = &view.note {
        y += pad;
        canvas.draw_str(fit(&text, note, inner_w), (x0, baseline(&text, y, item_h)), &text, &fill(style.accent));
    }

    let info = ImageInfo::new_n32_premul((w, h), None);
    let row_bytes = w as usize * 4;
    let mut pixels = vec![0u8; row_bytes * h as usize];
    assert!(surface.read_pixels(&info, &mut pixels, row_bytes, (0, 0)), "the picture can be read");
    Picture { width: w, height: h, pixels, items, panel: [panel.left, panel.top, panel.width(), panel.height()] }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(scale: f32) -> MenuView {
        MenuView {
            title: "Notepad".into(),
            subtitle: "notepad.exe".into(),
            items: vec![
                Item { key: 'a', label: "Window title in capitals".into(), enabled: true },
                Item { key: 's', label: "Type the date".into(), enabled: true },
            ],
            mark: Some(0),
            hover: None,
            note: Some("NOTEPAD".into()),
            scale,
        }
    }

    #[test]
    fn a_menu_is_drawn_with_its_items_where_the_pointer_finds_them() {
        let style = Style::builtin();
        let pic = menu(&view(1.0), &style);
        assert_eq!(pic.pixels.len(), (pic.width * pic.height * 4) as usize);
        assert_eq!(pic.items.len(), 2);
        // The corners are see-through, the middle of the menu is not.
        assert_eq!(pic.pixels[3], 0, "the top left corner lies in the margin");
        let (cx, cy) = ((pic.panel[0] + 20.0) as usize, (pic.panel[1] + 10.0) as usize);
        assert_eq!(pic.pixels[(cy * pic.width as usize + cx) * 4 + 3], 255);
        let [x, y, w, h] = pic.items[1];
        assert_eq!(pic.item_at(x + w / 2.0, y + h / 2.0), Some(1));
        assert_eq!(pic.item_at(1.0, 1.0), None);
        // At 150% everything is half as large again.
        let big = menu(&view(1.5), &style);
        assert!((big.items[0][3] / pic.items[0][3] - 1.5).abs() < 0.01);
    }
}
