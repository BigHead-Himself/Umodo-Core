//! markore: Markdown to blocks and back. Only what was changed is written anew: every other line keeps its letters.

use crate::flat::{Flat, Goes, Look, OBJECT, Thing};
use crate::page::{Block, Kind, checkbox};
use std::sync::Arc;
use umodo_formats::types::common::Link;
use umodo_formats::types::text::{Line, Style};

/// The marks around words, the longer ones first.
pub const MARKS: [(&str, Style); 7] = [
    ("**", Style::Bold),
    ("__", Style::Bold),
    ("~~", Style::Struck),
    ("==", Style::Marked),
    ("*", Style::Italic),
    ("_", Style::Italic),
    ("`", Style::Code),
];

/// A line of Markdown as text with looks.
pub fn inline(s: &str) -> Flat {
    let mut out = Flat::default();
    go(s, &Look::default(), &mut out);
    out
}

fn put(out: &mut Flat, s: &str, l: &Look) {
    let n = out.len();
    out.insert(n, s, Some(l.clone()));
}

fn go(s: &str, look: &Look, out: &mut Flat) {
    let mut plain = String::new();
    let mut i = 0;
    let mut last = ' ';
    while i < s.len() {
        let rest = &s[i..];
        let c = rest.chars().next().unwrap();
        let step = |out: &mut Flat, plain: &mut String| put(out, &std::mem::take(plain), look);
        if c == '\\' && rest[1..].starts_with(|c: char| c.is_ascii_punctuation()) {
            plain.push(rest[1..].chars().next().unwrap());
            i += 2;
            continue;
        }
        // [[Note|as it is called]], [text](where)
        if let Some(r) = rest.strip_prefix("[[")
            && let Some(end) = r.find("]]")
        {
            step(out, &mut plain);
            let (to, name) = r[..end].split_once('|').unwrap_or((&r[..end], &r[..end]));
            let (file, part) = to.split_once('#').map_or((to, None), |(a, b)| (a, Some(format!("title={b}"))));
            put(out, name, &Look { link: Some(Goes { to: Some(Link::At(format!("name:{file}"))).filter(|_| !file.is_empty()), part }), ..look.clone() });
            i += end + 4;
            last = ']';
            continue;
        }
        if c == '['
            && let Some(mid) = closing(rest, '[', ']')
            && rest[mid + 1..].starts_with('(')
            && let Some(end) = closing(&rest[mid + 1..], '(', ')')
        {
            step(out, &mut plain);
            let to = rest[mid + 2..mid + 1 + end].trim().trim_matches(['<', '>']);
            let to = to.split_once(" \"").map_or(to, |t| t.0);
            go(&rest[1..mid], &Look { link: Some(Goes { to: Some(Link::At(to.replace("%20", " "))), part: None }), ..look.clone() }, out);
            i += mid + 1 + end + 1;
            last = ')';
            continue;
        }
        if (rest.starts_with("https://") || rest.starts_with("http://")) && !last.is_alphanumeric() && look.link.is_none() {
            let end = rest.find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | ')')).unwrap_or(rest.len());
            let url = rest[..end].trim_end_matches(['.', ',', ';', ':', '!', '?']);
            step(out, &mut plain);
            put(out, url, &Look { link: Some(Goes { to: Some(Link::At(url.into())), part: None }), ..look.clone() });
            i += url.len();
            last = 'a';
            continue;
        }
        if c == '#' && last.is_whitespace() {
            let tag: String = rest[1..].chars().take_while(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '/')).collect();
            if tag.chars().any(|c| !c.is_ascii_digit()) {
                step(out, &mut plain);
                put(out, &tag, &Look { tag: true, ..look.clone() });
                i += 1 + tag.len();
                last = 'a';
                continue;
            }
        }
        if let Some(r) = rest.strip_prefix("<u>")
            && let Some(end) = r.find("</u>")
        {
            step(out, &mut plain);
            go(&r[..end], &Look { underlined: true, ..look.clone() }, out);
            i += end + 7;
            continue;
        }
        let mark = MARKS.iter().find(|m| rest.starts_with(m.0) && (!m.0.starts_with('_') || !last.is_alphanumeric()));
        if let Some((m, style)) = mark
            && let Some(end) = end_of(&rest[m.len()..], m)
        {
            step(out, &mut plain);
            let inner = &rest[m.len()..m.len() + end];
            let mut l = look.clone();
            l.set(*style, true);
            if *style == Style::Code { put(out, inner, &l) } else { go(inner, &l, out) }
            i += end + 2 * m.len();
            last = '*';
            continue;
        }
        plain.push(c);
        last = c;
        i += c.len_utf8();
    }
    put(out, &plain, look);
}

/// Where the bracket that is opened at the beginning is closed.
fn closing(s: &str, open: char, close: char) -> Option<usize> {
    let mut deep = 0;
    for (i, c) in s.char_indices() {
        if c == open {
            deep += 1;
        } else if c == close {
            deep -= 1;
            if deep == 0 {
                return Some(i);
            }
        } else if c == '\n' {
            return None;
        }
    }
    None
}

/// Where the words in a mark end. They can't begin or end with a space.
fn end_of(s: &str, m: &str) -> Option<usize> {
    if s.starts_with(char::is_whitespace) || s.starts_with(m) {
        return None;
    }
    let mut from = 0;
    while let Some(i) = s[from..].find(m) {
        let at = from + i;
        let fine = !s[..at].ends_with(char::is_whitespace) && (m.starts_with('`') || !s[..at].ends_with('\\'));
        // One star isn't half of two.
        let half = m.len() == 1 && m != "`" && (s[at + 1..].starts_with(m) || s[..at].ends_with(m));
        let word = m.starts_with('_') && s[at + m.len()..].starts_with(char::is_alphanumeric);
        if fine && !half && !word {
            return Some(at);
        }
        from = at + if half { 2 } else { m.len() };
        if from >= s.len() || !s.is_char_boundary(from) {
            return None;
        }
    }
    None
}

/// Text with looks as Markdown.
pub fn write_inline(f: &Flat) -> String {
    let mut out = String::new();
    let mut open: Vec<(Style, &str)> = vec![];
    let mut link: Option<Goes> = None;
    let mut things = f.things().iter();
    let mut chars = f.text().chars();
    let shut = |out: &mut String, link: &mut Option<Goes>| {
        if let Some(g) = link.take() {
            let to = g.to.as_ref().and_then(|t| t.address()).unwrap_or_default().to_string();
            if let Some(name) = to.strip_prefix("name:") {
                let from = out.rfind('\u{1}').unwrap_or(0);
                let said = out[from..].trim_start_matches('\u{1}').to_string();
                out.truncate(from);
                let whole = g.part.as_ref().map_or(name.to_string(), |p| format!("{name}#{}", p.trim_start_matches("title=")));
                out.push_str(&if said == whole { format!("[[{whole}]]") } else { format!("[[{whole}|{said}]]") });
            } else {
                let from = out.rfind('\u{1}').unwrap_or(0);
                let said = out[from..].trim_start_matches('\u{1}').to_string();
                out.truncate(from);
                let to = match (&g.part, to.is_empty()) {
                    (Some(p), true) => format!("#{}", p.trim_start_matches("title=").trim_start_matches("box=")),
                    _ => to,
                };
                out.push_str(&if said == to { said } else { format!("[{said}]({})", to.replace(' ', "%20")) });
            }
        }
    };
    for (n, l) in f.runs() {
        if link != l.link {
            while let Some((_, m)) = open.pop() { out.push_str(m) }
            shut(&mut out, &mut link);
            link = l.link.clone();
            if link.is_some() {
                out.push('\u{1}');
            }
        }
        while let Some((s, m)) = open.last().copied() {
            if open.iter().all(|o| l.has(o.0)) {
                break;
            }
            // Those that go on are opened again.
            let _ = s;
            out.push_str(m);
            open.pop();
        }
        for (m, e, s) in [("**", "**", Style::Bold), ("*", "*", Style::Italic), ("~~", "~~", Style::Struck), ("==", "==", Style::Marked), ("<u>", "</u>", Style::Underlined), ("`", "`", Style::Code)] {
            if l.has(s) && !open.iter().any(|o| o.0 == s) {
                out.push_str(m);
                open.push((s, e));
            }
        }
        if l.tag {
            out.push('#');
        }
        for c in chars.by_ref().take(*n) {
            if c != OBJECT {
                out.push(c);
                continue;
            }
            match things.next() {
                Some(Thing::Part(p)) => match &p.what {
                    Some((_, v)) if v.is_boolean() => out.push_str(if v == true { "[x]" } else { "[ ]" }),
                    _ => out.push_str(&p.more.title.clone().unwrap_or_default()),
                },
                Some(Thing::Note(r)) => { out.push_str(" ("); out.push_str(&r.plain()); out.push(')') }
                Some(Thing::Info(r)) => out.push_str(&r.plain()),
                None => {}
            }
        }
    }
    while let Some((_, m)) = open.pop() { out.push_str(m) }
    shut(&mut out, &mut link);
    out
}

fn is_rule(l: &str) -> bool {
    let t: String = l.chars().filter(|c| !c.is_whitespace()).collect();
    t.len() >= 3 && (t.chars().all(|c| c == '-') || t.chars().all(|c| c == '*') || t.chars().all(|c| c == '_'))
}

/// The point of a list: how far in, its number, and its text.
fn point(l: &str) -> Option<(usize, Option<u32>, &str)> {
    let t = l.trim_start_matches([' ', '\t']);
    let deep = l[..l.len() - t.len()].chars().map(|c| if c == '\t' { 4 } else { 1 }).sum();
    if let Some(r) = t.strip_prefix("- ").or(t.strip_prefix("* ")).or(t.strip_prefix("+ ")).or((t == "-").then_some("")) {
        return Some((deep, None, r));
    }
    let n = t.bytes().take_while(u8::is_ascii_digit).count();
    let r = t[n..].strip_prefix(". ").or(t[n..].strip_prefix(") "))?;
    (1..10).contains(&n).then(|| (deep, t[..n].parse().ok(), r))
}

fn cells(l: &str) -> Vec<String> {
    let t = l.trim().trim_start_matches('|');
    let t = t.strip_suffix('|').filter(|x| !x.ends_with('\\')).unwrap_or(t);
    let mut out = vec![String::new()];
    let mut c = t.chars().peekable();
    let mut code = false;
    while let Some(x) = c.next() {
        match x {
            '\\' if c.peek() == Some(&'|') => { c.next(); out.last_mut().unwrap().push('|') }
            '|' if !code => out.push(String::new()),
            _ => { if x == '`' { code = !code } out.last_mut().unwrap().push(x) }
        }
    }
    out.iter().map(|s| s.trim().to_string()).collect()
}

fn is_dashes(l: &str) -> bool {
    let c = cells(l);
    l.contains('-') && l.contains('|') && c.iter().all(|c| !c.is_empty() && c.trim_matches(':').chars().all(|c| c == '-') && c.contains('-'))
}

/// A picture or a file that a line consists of: ![[x.png|300]], ![alt](x.png)
fn embed(l: &str) -> Option<Block> {
    let t = l.trim();
    if let Some(x) = t.strip_prefix("![[").and_then(|t| t.strip_suffix("]]")).filter(|t| !t.contains("]]")) {
        let (file, more) = x.split_once('|').unwrap_or((x, ""));
        let (file, part) = file.split_once('#').map_or((file, None), |(a, b)| (a, Some(format!("title={b}"))));
        let mut b = Block::new(Kind::Embed, file.rsplit('/').next().unwrap_or(file));
        b.line = Line { file: Some(Link::At(format!("name:{file}"))), part, ..Default::default() };
        // How wide it is, as Obsidian writes it. A picture that is as high keeps its shape.
        if let Ok(n) = more.split('x').next().unwrap_or("").parse::<f64>() {
            b.line.widths = vec![n];
        }
        return Some(b);
    }
    let r = t.strip_prefix("![")?;
    let mid = closing(&t[1..], '[', ']')?;
    let to = t[mid + 2..].strip_prefix('(')?.strip_suffix(')')?;
    let mut b = Block::new(Kind::Embed, &r[..mid - 1]);
    let to = to.trim().trim_matches(['<', '>']).replace("%20", " ");
    if to.starts_with("http") { b.line.web = Some(to) } else { b.line.file = Some(Link::At(to)) }
    Some(b)
}

/// The blocks of a Markdown text, each with the letters that it was written in.
pub fn read(text: &str) -> Vec<Block> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let bare = |i: usize| lines.get(i).map(|l| l.trim_end_matches(['\n', '\r']));
    let mut out: Vec<Block> = vec![];
    let mut i = 0;
    let foreign = |t: &str| Block { kind: Kind::Foreign, text: t.trim_end().into(), ..Default::default() };
    // How far in the points of this list are.
    let mut deep: Vec<usize> = vec![];
    while i < lines.len() {
        let from = i;
        let l = bare(i).unwrap();
        let t = l.trim_start();
        let mut b = if i == 0 && l == "---" && (1..lines.len()).any(|j| bare(j) == Some("---")) {
            i = (1..lines.len()).find(|j| bare(*j) == Some("---")).unwrap() + 1;
            foreign(&lines[from..i].concat())
        } else if t.is_empty() {
            // Empty lines at the beginning belong to nothing before them.
            i += 1;
            foreign("")
        } else if let Some(fence) = ["```", "~~~"].into_iter().find(|f| t.starts_with(f)) {
            i += 1;
            while bare(i).is_some_and(|l| !l.trim_start().starts_with(fence)) {
                i += 1;
            }
            let code: String = lines[from + 1..i].concat();
            i = (i + 1).min(lines.len());
            let mut b = Block::new(Kind::Code, code.trim_end_matches(['\n', '\r']));
            b.line.language = Some(t.trim_start_matches(['`', '~']).trim().to_string()).filter(|l| !l.is_empty());
            b
        } else if t.starts_with('#') && t.trim_start_matches('#').starts_with(' ') && t.len() - t.trim_start_matches('#').len() <= 6 {
            i += 1;
            let r = t.trim_start_matches('#');
            let mut b = Block::new(Kind::Title, inline(r.trim()));
            b.line.level = Some((t.len() - r.len()) as u32);
            b
        } else if is_rule(l) && point(l).is_none_or(|p| is_rule(p.2) || l.trim().len() < 3 || !l.contains(char::is_alphanumeric)) {
            i += 1;
            Block::new(Kind::Divider, "")
        } else if let Some((d, n, r)) = point(l) {
            i += 1;
            if !matches!(out.last().map(|b| b.kind), Some(Kind::Bullet | Kind::Numbered)) {
                deep.clear();
            }
            while deep.last().is_some_and(|x| *x > d) {
                deep.pop();
            }
            if deep.last().is_none_or(|x| *x < d) {
                deep.push(d);
            }
            let mut b = Block::new(if n.is_some() { Kind::Numbered } else { Kind::Bullet }, "");
            b.line.level = Some(deep.len() as u32);
            let tick = [("[ ] ", false), ("[x] ", true), ("[X] ", true)].into_iter().find_map(|(m, on)| Some((r.strip_prefix(m)?, on)));
            b.text = match tick {
                Some((r, on)) => { let mut f = checkbox(on); f.insert(1, " ", None); f.append(inline(r)); f }
                None => inline(r),
            };
            let first = out.last().is_none_or(|o| o.kind != Kind::Numbered || o.level() < b.level());
            b.line.start = n.filter(|n| first && *n != 1);
            // Lines that go on below it, further in.
            while bare(i).is_some_and(|l| l.starts_with([' ', '\t']) && !l.trim().is_empty() && point(l).is_none() && !l.trim_start().starts_with("```")) {
                let f = inline(bare(i).unwrap().trim());
                let n = b.text.len();
                b.text.insert(n, "\n", None);
                b.text.append(f);
                i += 1;
            }
            b
        } else if t.starts_with('>') {
            while bare(i).is_some_and(|l| l.trim_start().starts_with('>')) {
                i += 1;
            }
            let q: Vec<&str> = lines[from..i].iter().map(|l| l.trim_start().trim_start_matches('>').trim_end_matches(['\n', '\r'])).map(|l| l.strip_prefix(' ').unwrap_or(l)).collect();
            Block::new(Kind::Quote, inline(&q.join("\n")))
        } else if l.contains('|') && bare(i + 1).is_some_and(is_dashes) {
            i += 2;
            while bare(i).is_some_and(|l| l.contains('|') && !l.trim().is_empty()) {
                i += 1;
            }
            let mut b = Block::new(Kind::Table, "");
            b.line.header = true;
            let rows: Vec<Vec<String>> = lines[from..i].iter().enumerate().filter(|x| x.0 != 1).map(|(_, l)| cells(l)).collect();
            let most = rows.iter().map(Vec::len).max().unwrap_or(1);
            b.cells = rows.iter().map(|r| (0..most).map(|c| r.get(c).map(|c| inline(&c.replace("<br>", "\n"))).unwrap_or_default()).collect()).collect();
            b
        } else if let Some(b) = embed(l) {
            i += 1;
            b
        } else if t.starts_with("<!--") || t.starts_with("%%") {
            let end = if t.starts_with("%%") { "%%" } else { "-->" };
            i += 1;
            if !t[2..].contains(end) {
                while i < lines.len() && !lines[i - 1].contains(end) || i == from + 1 && i < lines.len() && !t[2..].contains(end) && !lines[i].contains(end) {
                    i += 1;
                }
                if i < lines.len() && !lines[i - 1].contains(end) {
                    i += 1;
                }
            }
            foreign(&lines[from..i].concat())
        } else {
            i += 1;
            while bare(i).is_some_and(|l| {
                let t = l.trim_start();
                !t.is_empty() && !t.starts_with("```") && !t.starts_with("~~~") && !t.starts_with('>') && !(t.starts_with('#') && t.trim_start_matches('#').starts_with(' ')) && point(l).is_none() && !is_rule(l) && embed(l).is_none() && !(l.contains('|') && bare(i + 1).is_some_and(is_dashes))
            }) {
                i += 1;
            }
            let p: Vec<&str> = lines[from..i].iter().map(|l| l.trim_end_matches(['\n', '\r']).trim_end()).collect();
            Block::new(Kind::Text, inline(&p.join("\n")))
        };
        while i < lines.len() && bare(i).is_some_and(|l| l.trim().is_empty()) {
            i += 1;
        }
        b.raw = Some(lines[from..i].concat().into());
        out.push(b);
    }
    out
}

/// A block as Markdown, without what is after it. `number`: of a point of a numbered list.
pub fn write_block(b: &Block, number: usize) -> String {
    let deep = "    ".repeat(b.level().saturating_sub(1) as usize);
    let words = write_inline(&b.text);
    match b.kind {
        Kind::Box | Kind::Title => format!("{} {}", "#".repeat(b.level().clamp(1, 6) as usize), words.replace('\n', " ")),
        Kind::Bullet => format!("{deep}- {}", words.replace('\n', &format!("\n{deep}  "))),
        Kind::Numbered => format!("{deep}{number}. {}", words.replace('\n', &format!("\n{deep}   "))),
        Kind::Quote => format!("> {}", words.replace('\n', "\n> ")),
        Kind::Code => format!("```{}\n{}\n```", b.line.language.as_deref().unwrap_or(""), b.text.text()),
        Kind::Divider => "---".into(),
        Kind::Table => {
            let row = |r: &Vec<Flat>| format!("| {} |", r.iter().map(|c| write_inline(c).replace('|', "\\|").replace('\n', "<br>")).collect::<Vec<_>>().join(" | "));
            let mut l: Vec<String> = b.cells.iter().map(row).collect();
            let n = b.cells.first().map_or(1, Vec::len);
            l.insert(1.min(l.len()), format!("|{}", " --- |".repeat(n)));
            l.join("\n")
        }
        Kind::Embed => {
            let to = b.line.file.as_ref().and_then(|f| f.address()).or(b.line.web.as_deref()).unwrap_or("").to_string();
            match to.strip_prefix("name:") {
                Some(n) => format!("![[{n}{}{}]]", b.line.part.as_ref().map_or(String::new(), |p| format!("#{}", p.trim_start_matches("title="))), b.line.widths.first().map_or(String::new(), |w| format!("|{w}"))),
                None if to.is_empty() => format!("*{}*", b.text.text()),
                None => format!("![{}]({})", b.text.text(), to.replace(' ', "%20")),
            }
        }
        Kind::Foreign | Kind::Text => words,
        Kind::Metal | Kind::Panes | Kind::Wire | Kind::Empty => String::new(),
    }
}

/// Blocks as Markdown. Those that weren't changed since `was` keep their letters.
pub fn write(blocks: &[Arc<Block>], was: &[Arc<Block>]) -> String {
    let mut out = String::new();
    // The number of the last point on each level.
    let mut numbers: Vec<usize> = vec![];
    for (i, b) in blocks.iter().enumerate() {
        let level = b.level().max(1) as usize;
        if b.kind == Kind::Numbered {
            numbers.resize(level, 0);
            numbers[level - 1] = if numbers[level - 1] == 0 { b.line.start.unwrap_or(1) as usize } else { numbers[level - 1] + 1 };
        } else if b.kind == Kind::Bullet {
            numbers.truncate(level);
        } else {
            numbers.clear();
        }
        let same = was.iter().find(|w| w.key == b.key).filter(|w| w.raw.is_some());
        if let Some(w) = same.filter(|w| ***w == **b) {
            let raw = w.raw.as_deref().unwrap();
            if !out.is_empty() && !out.ends_with('\n') && !raw.is_empty() {
                out.push('\n');
            }
            out.push_str(raw);
            continue;
        }
        if b.kind.is_hidden() || matches!(b.kind, Kind::Metal | Kind::Empty) {
            continue;
        }
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        // A new block needs an empty line before it, unless both are points of a list.
        let list = |b: &Block| matches!(b.kind, Kind::Bullet | Kind::Numbered);
        if i > 0 && !out.is_empty() && !out.ends_with("\n\n") && !(list(b) && list(&blocks[i - 1])) && same.is_none() {
            out.push('\n');
        }
        out.push_str(&write_block(b, numbers.last().copied().unwrap_or(1)));
        match same.and_then(|w| w.raw.as_deref()) {
            // As many empty lines after it as there were.
            Some(r) => out.push_str(&r[r.trim_end_matches(['\n', '\r', ' ', '\t']).len()..]),
            None => out.push('\n'),
        }
    }
    out
}

/// What is selected or a whole page as Markdown, for the clipboard and other programs. Boxes are titles there.
pub fn export(blocks: &[Block], from_level: u32) -> String {
    let l: Vec<Arc<Block>> = blocks
        .iter()
        .filter(|b| !(b.kind == Kind::Box && b.text.is_empty()))
        .map(|b| {
            let mut b = b.clone();
            b.key = 0;
            b.raw = None;
            if b.kind == Kind::Box {
                b.line.level = Some(b.level() + from_level);
            }
            Arc::new(b)
        })
        .collect();
    write(&l, &[]).trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTE: &str = "---\ntags: [a, b]\n---\n\n# One **two**\nText with *some* `code`,\nand a [link](https://x.y/z) or [[Note#Part|name]].\n\n- a\n- b\n    - [ ] c\n    - [x] d\n1. x\n2. y\n\n> said\n> so\n\n```rust\nfn main() {}\n\n```\n\n| a | b |\n|---|---|\n| 1 | x \\| y |\n\n![[pic.png|300]]\n![alt](some%20pic.png)\n\n***\n<!-- a\nremark -->\nlast #tag/x no#tag";

    #[test]
    fn keeps_every_letter() {
        let b: Vec<Arc<Block>> = read(NOTE).into_iter().enumerate().map(|(i, mut b)| { b.key = i as u64 + 1; Arc::new(b) }).collect();
        assert_eq!(write(&b, &b), NOTE);
        let kinds: Vec<Kind> = b.iter().map(|b| b.kind).collect();
        use Kind::*;
        assert_eq!(kinds, [Foreign, Title, Text, Bullet, Bullet, Bullet, Bullet, Numbered, Numbered, Quote, Code, Table, Embed, Embed, Divider, Foreign, Text]);
        assert_eq!(b[5].level(), 2);
        assert_eq!(b[11].cells[1][1].text(), "x | y");
        assert!(b[16].text.runs().iter().filter(|r| r.1.tag).count() == 1);
        // One of them is changed: only its line is another one.
        let mut c = b.clone();
        Arc::make_mut(&mut c[4]).text.insert(1, "!", None);
        assert_eq!(write(&c, &b), NOTE.replace("- b\n", "- b!\n"));
    }

    #[test]
    fn looks_there_and_back() {
        for s in ["a **b *c* d** e", "[a **b**](x.md) c", "[[N]] and [[N|m]]", "`a*b*` ~~x~~ ==y== <u>z</u>", "2 * 3 * 4 and snake_case_name", "see https://a.b/c, ok"] {
            assert_eq!(write_inline(&inline(s)), s, "{:?}", inline(s));
        }
    }
}
