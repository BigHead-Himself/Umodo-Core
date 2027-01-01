//! A box for code: line numbers, colors for the parts of the language, and the few things that everybody expects.

use egui::text::{CCursor, CCursorRange, LayoutJob, TextFormat};
use egui::{Color32, FontId, Id, Key, Modifiers, Rect, Ui, pos2, vec2};
use metalcore::*;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

pub struct Lang {
    pub title: &'static str,
    pub ends: &'static [&'static str],
    line: &'static [&'static str],
    block: Option<(&'static str, &'static str)>,
    quotes: &'static str,
    words: &'static str,
    tab: &'static str,
}

const LANGS: &[Lang] = &[
    Lang { title: "Python", ends: &["py", "pyw"], line: &["#"], block: None, quotes: "'\"", tab: "    ", words: "False None True and as assert async await break case class continue def del elif else except finally for from global if import in is lambda match nonlocal not or pass raise return try while with yield" },
    Lang { title: "JavaScript", ends: &["js", "mjs", "ts", "jsx", "tsx"], line: &["//"], block: Some(("/*", "*/")), quotes: "'\"`", tab: "  ", words: "async await break case catch class const continue default delete do else export extends false finally for from function if import in instanceof interface let new null of return static super switch this throw true try type typeof undefined var void while yield" },
    Lang { title: "JSON", ends: &["json", "jsonl", "udoo", "udoos", "umenu", "uwhen", "ukeys", "ulook", "uset", "seek", "uwork"], line: &[], block: None, quotes: "\"", tab: "  ", words: "true false null" },
    Lang { title: "PowerShell", ends: &["ps1"], line: &["#"], block: Some(("<#", "#>")), quotes: "'\"", tab: "    ", words: "begin break catch class continue do else elseif end finally for foreach function if in param process return switch throw trap try until using while" },
    Lang { title: "Batch", ends: &["cmd", "bat"], line: &["rem ", "REM ", "::"], block: None, quotes: "\"", tab: "    ", words: "call cd copy del do echo else endlocal exist exit for goto if in move not off on pause set setlocal shift start" },
    Lang { title: "AutoHotkey", ends: &["ahk"], line: &[";"], block: Some(("/*", "*/")), quotes: "'\"", tab: "    ", words: "and as break case catch class continue else extends false finally for global if in is loop not or return static super switch this throw true try unset until while" },
    Lang { title: "Shell", ends: &["sh"], line: &["#"], block: None, quotes: "'\"", tab: "  ", words: "case do done echo elif else esac exit export fi for function if in local read return set shift then trap until while" },
    Lang { title: "Ruby", ends: &["rb"], line: &["#"], block: None, quotes: "'\"", tab: "  ", words: "begin break case class def do else elsif end ensure false for if in module next nil not or puts raise require rescue return self then true unless until when while yield" },
    Lang { title: "Lua", ends: &["lua"], line: &["--"], block: Some(("--[[", "]]")), quotes: "'\"", tab: "  ", words: "and break do else elseif end false for function goto if in local nil not or repeat return then true until while" },
    Lang { title: "Rust", ends: &["rs"], line: &["//"], block: Some(("/*", "*/")), quotes: "\"", tab: "    ", words: "as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait true type unsafe use where while" },
    Lang { title: "Text", ends: &[], line: &[], block: None, quotes: "", tab: "    ", words: "" },
];

/// The language of a file, by its ending.
pub fn lang(end: &str) -> &'static Lang {
    let e = end.to_ascii_lowercase();
    LANGS.iter().find(|l| l.ends.contains(&e.as_str())).unwrap_or(&LANGS[LANGS.len() - 1])
}

/// The text with its colors.
pub fn colored(t: &Theme, font: &FontId, s: &str, l: &Lang, wrap: f32) -> LayoutJob {
    let mut job = LayoutJob { text: String::with_capacity(s.len()), ..Default::default() };
    job.wrap.max_width = wrap;
    let (gray, green, orange, purple, blue, plain) = (t.c.muted, tone(t, 105.0), tone(t, 35.0), tone(t, 285.0), tone(t, 205.0), t.c.text);
    let mut put = |x: &str, c: Color32| job.append(x, 0.0, TextFormat { font_id: font.clone(), color: c, ..Default::default() });
    let mut rest = s;
    let mut start = true;
    while let Some(c) = rest.chars().next() {
        let take = if let Some((a, b)) = l.block.filter(|b| rest.starts_with(b.0)) {
            (rest[a.len()..].find(b).map_or(rest.len(), |n| n + a.len() + b.len()), gray)
        } else if l.line.iter().any(|m| rest.starts_with(m)) && (start || l.line[0] != "rem ") {
            (rest.find('\n').unwrap_or(rest.len()), gray)
        } else if l.quotes.contains(c) {
            let three = &rest[..rest.len().min(3)];
            if rest.is_char_boundary(3.min(rest.len())) && l.title == "Python" && (three == "\"\"\"" || three == "'''") {
                (rest[3..].find(three).map_or(rest.len(), |n| n + 6), green)
            } else {
                let mut skip = false;
                let n = rest.char_indices().skip(1).find(|(_, x)| {
                    let end = !skip && (*x == c || *x == '\n' && c != '`');
                    skip = !skip && *x == '\\' && l.title != "Batch" && l.title != "PowerShell";
                    end
                }).map_or(rest.len(), |(n, x)| if x == '\n' { n } else { n + x.len_utf8() });
                // The names in a JSON object.
                let name = l.title == "JSON" && rest[n..].trim_start().starts_with(':');
                (n, if name { blue } else { green })
            }
        } else if c.is_ascii_digit() {
            (rest.find(|x: char| !x.is_ascii_alphanumeric() && x != '.' && x != '_').unwrap_or(rest.len()), orange)
        } else if c.is_alphabetic() || c == '_' || c == '$' {
            let n = rest.char_indices().skip(1).find(|(_, x)| !x.is_alphanumeric() && *x != '_').map_or(rest.len(), |x| x.0);
            let w = &rest[..n];
            let word = l.words.split(' ').any(|k| k == w || !matches!(l.title, "Python" | "JavaScript" | "Rust") && k.eq_ignore_ascii_case(w));
            (n, if word { purple } else if rest[n..].starts_with('(') { blue } else { plain })
        } else {
            let n = rest.char_indices().skip(1).find(|(_, x)| x.is_alphanumeric() || *x == '_' || *x == '$' || l.quotes.contains(*x) || *x == '\n' || !l.line.is_empty() && "#/;:-<rR".contains(*x)).map_or(rest.len(), |x| x.0);
            (n, plain)
        };
        let n = take.0.max(c.len_utf8());
        put(&rest[..n], take.1);
        start = rest[..n].ends_with('\n') || start && rest[..n].trim().is_empty();
        rest = &rest[n..];
    }
    job
}

/// A color that can be read as text.
fn tone(t: &Theme, h: f32) -> Color32 {
    theme::mix(t.hue(h), t.c.text_strong, 0.35)
}

/// A line that something is said about.
pub struct Mark {
    pub line: usize,
    pub text: String,
    pub wrong: bool,
}

/// The text as code in all the room there is. `go`: this line (from 0) is brought into sight, with the caret in it.
pub fn edit(ui: &mut Ui, id: impl Hash + std::fmt::Debug, text: &mut String, end: &str, marks: &[Mark], go: Option<usize>) -> egui::Response {
    let t = th(ui);
    let l = lang(end);
    let id = Id::unique(("code", id));
    let r = ui.available_rect_before_wrap();
    ui.painter().rect_filled(r, t.round(), t.c.inset);
    let lines = text.lines().count().max(1) + usize::from(text.ends_with('\n'));
    let high = ui.fonts_mut(|f| f.row_height(&t.mono()));
    let side = 14.0 + high * 0.56 * (lines.to_string().len().max(2) as f32);
    let has = ui.memory(|m| m.has_focus(id));
    if has {
        keys(ui, id, text, l);
    }
    if let Some(n) = go {
        let at: usize = text.split('\n').take(n).map(|x| x.chars().count() + 1).sum();
        set(ui, id, at, at);
        ui.memory_mut(|m| m.request_focus(id));
    }
    metalcore::pan::inside(ui, egui::ScrollArea::both().id_salt(id).auto_shrink([false, false]).max_height(r.height())).show(ui, |ui| {
        let top = ui.cursor().min;
        let room = Rect::from_min_size(top + vec2(side, 0.0), vec2((r.width() - side - 10.0).max(200.0), f32::INFINITY));
        let before = text.clone();
        let f = ui.scope_builder(egui::UiBuilder::new().max_rect(room), |ui| {
            Field::new(text).id(id).bare().tab_types().font(t.mono()).lines(((r.height() / high) as usize).saturating_sub(1).max(4)).wide(room.width()).layouter(|ui: &Ui, s: &str, _| {
                let mut h = DefaultHasher::new();
                (s, end, t.c.text.to_array()).hash(&mut h);
                let key = Id::unique(("colored", h.finish()));
                if let Some(g) = ui.data(|d| d.get_temp::<Arc<egui::Galley>>(key)) {
                    return g;
                }
                let g = ui.ctx().fonts_mut(|f| f.layout_job(colored(&t, &t.mono(), s, l, f32::INFINITY)));
                let last = Id::unique(("colored", id));
                ui.data_mut(|d| {
                    if let Some(old) = d.get_temp::<Id>(last) {
                        d.remove::<Arc<egui::Galley>>(old);
                    }
                    d.insert_temp(last, key);
                    d.insert_temp(key, g.clone());
                });
                g
            }).show(ui)
        }).inner;
        // A new line begins where the one before it did.
        if *text != before && text.len() == before.len() + 1 && let Some(c) = f.caret && c > 0 && text.chars().nth(c - 1) == Some('\n') {
            let at = byte(text, c);
            let line = text[..at - 1].rsplit('\n').next().unwrap_or("");
            let mut space: String = line.chars().take_while(|x| x.is_whitespace()).collect();
            if line.trim_end().ends_with([':', '{', '(', '[']) {
                space += l.tab;
            }
            let n = c + space.chars().count();
            text.insert_str(at, &space);
            set(ui, id, n, n);
        }
        let clip = ui.clip_rect();
        let caret = f.caret.filter(|_| f.has_focus()).map(|c| text.chars().take(c).filter(|x| *x == '\n').count());
        let mut n = 0;
        let mut fresh = true;
        for row in &f.galley.rows {
            let y = f.at.y + row.pos.y;
            if fresh && y + high > clip.min.y && y < clip.max.y {
                let m = marks.iter().find(|m| m.line == n);
                if let Some(m) = m {
                    let c = if m.wrong { t.c.danger } else { t.c.accent };
                    ui.painter().rect_filled(Rect::from_min_max(pos2(clip.min.x, y), pos2(clip.max.x, y + high)), 0.0, c.gamma_multiply(0.13));
                    pop::tip_at(ui, Rect::from_min_size(pos2(top.x, y), vec2(side, high)), ("mark", n), &m.text);
                }
                let c = if m.is_some_and(|m| m.wrong) { t.c.danger_text } else if caret == Some(n) { t.c.text } else { t.c.faint };
                ui.painter().text(pos2(top.x + side - 8.0, y), egui::Align2::RIGHT_TOP, (n + 1).to_string(), t.mono(), c);
            }
            fresh = row.ends_with_newline;
            n += usize::from(fresh);
        }
        if go.is_some() {
            let y = f.at.y + high * go.unwrap_or(0) as f32;
            ui.scroll_to_rect(Rect::from_min_size(pos2(top.x, y), vec2(10.0, high)), Some(egui::Align::Center));
        }
        f.response
    }).inner
}

fn byte(s: &str, c: usize) -> usize {
    s.char_indices().nth(c).map_or(s.len(), |x| x.0)
}

fn set(ui: &Ui, id: Id, from: usize, to: usize) {
    let mut s = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
    s.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(from), CCursor::new(to))));
    s.store(ui.ctx(), id);
}

/// Tab moves lines in and out, and Ctrl+Slash turns them into comments and back.
fn keys(ui: &mut Ui, id: Id, text: &mut String, l: &Lang) {
    let (tab, back, slash) = ui.input_mut(|i| (i.consume_key(Modifiers::NONE, Key::Tab), i.consume_key(Modifiers::SHIFT, Key::Tab), i.consume_key(Modifiers::CTRL, Key::Slash)));
    if !tab && !back && !slash {
        return;
    }
    let Some(r) = egui::TextEdit::load_state(ui.ctx(), id).and_then(|s| s.cursor.char_range()) else { return };
    let [a, b] = [r.primary.index, r.secondary.index].map(usize::from);
    let (a, b) = (a.min(b), a.max(b));
    if tab && a == b {
        text.insert_str(byte(text, a), l.tab);
        let n = a + l.tab.chars().count();
        return set(ui, id, n, n);
    }
    let first = text.chars().take(a).filter(|c| *c == '\n').count();
    let last = text.chars().take(b).filter(|c| *c == '\n').count();
    let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    let mark = l.line.first().map(|m| if m.ends_with(' ') { m.to_string() } else { format!("{m} ") });
    let off = mark.as_ref().is_some_and(|m| lines[first..=last].iter().filter(|x| !x.trim().is_empty()).all(|x| x.trim_start().starts_with(m.trim_end())));
    for x in &mut lines[first..=last] {
        let at = x.len() - x.trim_start().len();
        if tab {
            x.insert_str(0, l.tab);
        } else if back {
            let n = x.chars().take(l.tab.len()).take_while(|c| *c == ' ').count().max(usize::from(x.starts_with('\t')));
            x.drain(..n);
        } else if let Some(m) = &mark && !x.trim().is_empty() {
            if off {
                let n = if x[at..].starts_with(m.as_str()) { m.len() } else { m.trim_end().len() };
                x.drain(at..at + n);
            } else {
                x.insert_str(at, m);
            }
        }
    }
    let from: usize = lines.iter().take(first).map(|x| x.chars().count() + 1).sum();
    let to = from + lines[first..=last].iter().map(|x| x.chars().count() + 1).sum::<usize>() - 1;
    *text = lines.join("\n");
    if a == b { set(ui, id, to, to) } else { set(ui, id, from, to) }
}

/// The line that an error speaks of, from 0: `line 12`, `rename.py:12:`.
pub fn line_of(said: &str, file: &str) -> Option<usize> {
    let number = |s: &str| s.trim_start().split(|c: char| !c.is_ascii_digit()).next().and_then(|n| n.parse::<usize>().ok()).filter(|n| *n > 0).map(|n| n - 1);
    if let Some((_, r)) = said.rsplit_once(&format!("{file}:")) && let Some(n) = number(r) {
        return Some(n);
    }
    let low = said.to_ascii_lowercase();
    ["line:", "line ", "line: ", "zeile ", "char:"].iter().find_map(|w| low.rsplit_once(w).and_then(|(_, r)| number(r)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_of_the_text_is_lost() {
        let t = Theme::dark();
        for (end, s) in [
            ("py", "import os # é\ndef f(x):\n    \"\"\"what\"\"\"\n    return 'it\\'s' + \"open\n"),
            ("json", "{\"a\": 1.5, \"b\": [true, null, \"ü\"]}"),
            ("js", "/* not closed\nlet a = `x\ny`"),
            ("ps1", "# a\n$x = Get-Item \"C:\\\"\n<# b #> if ($x) { }"),
            ("cmd", "rem hi\r\necho \"%PATH%\"\n:: x"),
            ("ahk", "; c\nF1::MsgBox \"hi\""),
            ("", "just ä text"),
        ] {
            assert_eq!(colored(&t, &t.mono(), s, lang(end), 100.0).text, s, "{end}");
        }
    }

    #[test]
    fn errors_say_their_line() {
        assert_eq!(line_of("  File \"a.py\", line 12, in <module>", "a.py"), Some(11));
        assert_eq!(line_of("C:\\x\\resize.js:7\n  throw", "resize.js"), Some(6));
        assert_eq!(line_of("nothing", "a"), None);
    }
}
