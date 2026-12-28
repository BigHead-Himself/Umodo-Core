//! A little markdown, as tooltips, hints and descriptions use it: **strong**, *italic*, `code`, ~~struck~~, links, headings
//! and lists.

use crate::fonts;
use crate::theme::Theme;
use egui::{Color32, FontId, Stroke, TextFormat, text::LayoutJob};

#[derive(Clone, Copy, Default, PartialEq)]
struct Mark {
    strong: bool,
    italic: bool,
    code: bool,
    struck: bool,
    link: bool,
    head: u8,
}

fn format(t: &Theme, m: Mark, font: &FontId, c: Color32) -> TextFormat {
    let size = font.size * [1.0, 1.35, 1.2, 1.1][m.head.min(3) as usize];
    let family = if m.code {
        egui::FontFamily::Monospace
    } else if m.strong || m.head > 0 {
        fonts::strong()
    } else {
        font.family.clone()
    };
    let color = if m.link {
        t.c.minor_strong
    } else if m.code {
        t.c.accent_2_light
    } else if m.strong || m.head > 0 {
        t.c.text_strong
    } else {
        c
    };
    TextFormat {
        font_id: FontId::new(if m.code { size * 0.95 } else { size }, family),
        color,
        italics: m.italic,
        background: if m.code { t.c.inset.gamma_multiply(0.6) } else { Color32::TRANSPARENT },
        strikethrough: if m.struck { Stroke::new(1.0, color) } else { Stroke::NONE },
        ..Default::default()
    }
}

/// The text without its marks, and which mark is on which bytes of it.
fn inline(s: &str, base: Mark, out: &mut Vec<(String, Mark)>) {
    let b = s.as_bytes();
    let (mut m, mut from, mut i) = (base, 0, 0);
    let put = |out: &mut Vec<(String, Mark)>, a: usize, z: usize, m: Mark| {
        if a < z {
            out.push((s[a..z].to_string(), m));
        }
    };
    let closes = |i: usize, w: &str| s[i..].contains(w);
    while i < b.len() {
        if b[i] == b'\\' && i + 1 < b.len() && b[i + 1].is_ascii_punctuation() {
            put(out, from, i, m);
            from = i + 1;
            i += 2;
            continue;
        }
        if m.code && b[i] != b'`' {
            i += 1;
            continue;
        }
        let rest = &s[i..];
        let word = |c: Option<&u8>| c.is_some_and(|c| c.is_ascii_alphanumeric());
        let step = if rest.starts_with('`') && (m.code || closes(i + 1, "`")) {
            put(out, from, i, m);
            m.code = !m.code;
            1
        } else if rest.starts_with("**") && (m.strong != base.strong || closes(i + 2, "**")) {
            put(out, from, i, m);
            m.strong = !m.strong;
            2
        } else if rest.starts_with("~~") && (m.struck || closes(i + 2, "~~")) {
            put(out, from, i, m);
            m.struck = !m.struck;
            2
        } else if rest.starts_with(['*', '_']) && !rest.starts_with("**") && (m.italic && !word(b.get(i + 1)) || !m.italic && !(i > 0 && word(b.get(i - 1))) && word(b.get(i + 1)) && closes(i + 1, &rest[..1])) {
            put(out, from, i, m);
            m.italic = !m.italic;
            1
        } else if let Some((name, end)) = rest.strip_prefix('[').and_then(|r| {
            let a = r.find("](")?;
            let z = r[a..].find(')')?;
            (!r[..a].contains('\n')).then_some((&r[..a], i + 1 + a + z + 1))
        }) {
            put(out, from, i, m);
            out.push((name.to_string(), Mark { link: true, ..m }));
            from = end;
            i = end;
            continue;
        } else {
            i += rest.chars().next().map_or(1, char::len_utf8);
            continue;
        };
        i += step;
        from = i;
    }
    put(out, from, b.len(), m);
}

/// Lays a text with markdown out.
pub fn job(t: &Theme, text: &str, font: FontId, c: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mut fence = false;
    for (n, l) in text.lines().enumerate() {
        if l.trim_start().starts_with("```") {
            fence = !fence;
            continue;
        }
        let mut parts = vec![];
        if fence {
            parts.push((l.to_string(), Mark { code: true, ..Default::default() }));
        } else {
            let s = l.trim_start();
            let depth = l.len() - s.len();
            let head = s.bytes().take_while(|b| *b == b'#').count();
            if (1..=6).contains(&head) && s[head..].starts_with(' ') {
                inline(s[head..].trim(), Mark { head: head.min(3) as u8, ..Default::default() }, &mut parts);
            } else {
                let item = s.strip_prefix("- ").or(s.strip_prefix("* "));
                if let Some(x) = item {
                    parts.push((format!("{}•  ", " ".repeat(depth * 2)), Mark::default()));
                    inline(x, Mark::default(), &mut parts);
                } else {
                    inline(l, Mark::default(), &mut parts);
                }
            }
        }
        if n > 0 && !job.text.is_empty() {
            job.append("\n", 0.0, format(t, Mark::default(), &font, c));
        }
        for (s, m) in parts {
            job.append(&s, 0.0, format(t, m, &font, c));
        }
    }
    job
}

/// The text without its marks.
pub fn plain(text: &str) -> String {
    job(&Theme::dark(), text, FontId::proportional(12.0), Color32::WHITE).text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks() {
        assert_eq!(plain("**Bold** and *thin* and `a_b*c`"), "Bold and thin and a_b*c");
        assert_eq!(plain("snake_case_name 2*3*4"), "snake_case_name 2*3*4");
        assert_eq!(plain("## Title\n- one\n- two [here](https://x)"), "Title\n•  one\n•  two here");
        assert_eq!(plain("a ** b and `open"), "a ** b and `open");
        assert_eq!(plain("\\*not\\*"), "*not*");
        let mut v = vec![];
        inline("a **b** c", Mark::default(), &mut v);
        assert_eq!(v.iter().map(|p| (p.0.as_str(), p.1.strong)).collect::<Vec<_>>(), [("a ", false), ("b", true), (" c", false)]);
    }
}
