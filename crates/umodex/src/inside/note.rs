//! Notes in Markdown, as Obsidian writes them: their headings, which Umodo calls titles, what they link to, tags and
//! properties.

use super::{open, put, text};
use rustc_hash::FxHashSet;
use serde_json::{Value as Json, json};
use std::io::Read;
use umodo_formats::types::info::Act;

/// So much of a note is looked at, and so many headings and links are kept: some files with this extension are no notes, but
/// whole books or lists that a program has written.
const MOST: u64 = 4 << 20;
const HEADINGS: usize = 1000;
const LINKS: usize = 1000;

pub fn file(path: &str, _: &str, a: &mut Act) -> Result<(), String> {
    let mut b = vec![];
    open(path)?.take(MOST).read_to_end(&mut b).map_err(|e| e.to_string())?;
    read(&umodo_formats::disk::decode(&b).unwrap_or_else(|_| String::from_utf8_lossy(&b).into_owned()), a);
    Ok(())
}

/// The headings of a Markdown file, each with those above it, what it links to, its tags and its properties, as Obsidian
/// writes them.
pub fn read(text: &str, a: &mut Act) {
    let text = text.trim_start_matches('\u{feff}');
    let (front, body) = split_front(text);
    let mut tags: Vec<String> = vec![];
    let mut links: Vec<String> = vec![];
    front.lines().for_each(|l| links_in(l, &mut links));
    for (k, v) in properties(front) {
        let k = k.trim().to_string();
        match k.to_lowercase().as_str() {
            "tags" | "tag" => {
                let l = v.into_iter().filter_map(|v| v.as_str().map(str::to_string));
                tags.extend(l.flat_map(|t| t.split([',', ' ']).map(|t| t.trim_start_matches('#').to_string()).collect::<Vec<_>>()).filter(|t| !t.is_empty()));
            }
            _ => put(a, &k, v),
        }
    }
    let mut above: Vec<(usize, String)> = vec![];
    let mut headings: Vec<Json> = vec![];
    let mut fence: Option<(char, usize)> = None;
    let (mut in_list, mut after_empty) = (false, true);
    for l in body.lines() {
        let t = l.trim_start();
        let was_empty = std::mem::replace(&mut after_empty, t.is_empty());
        if t.is_empty() {
            continue;
        }
        let sign = t.chars().next().unwrap_or(' ');
        let many = t.chars().take_while(|c| *c == sign).count();
        if matches!(sign, '`' | '~') && many >= 3 {
            match fence {
                None if sign == '~' || !t[many..].contains('`') => fence = Some((sign, many)),
                Some((s, n)) if s == sign && many >= n && t[many..].trim().is_empty() => fence = None,
                _ => {}
            }
            continue;
        }
        if fence.is_some() {
            continue;
        }
        let deep = l.starts_with('\t') || l.len() - t.len() >= 4;
        let point = t.trim_start_matches(|c: char| c.is_ascii_digit());
        if t.starts_with(['-', '*', '+']) && t[1..].starts_with([' ', '\t']) || point.len() < t.len() && point.starts_with([')', '.']) {
            in_list = true;
        } else if !deep && was_empty {
            in_list = false;
        }
        if deep && !in_list {
            // Code too.
            continue;
        }
        if t.contains('[') && links.len() < LINKS {
            links_in(l, &mut links);
        }
        if sign == '#' && l.len() - t.len() < 4 && t[many..].starts_with([' ', '\t']) {
            in_list &= t.len() < l.len();
            let title = plain(t[many..].trim().trim_end_matches('#').trim_end());
            above.retain(|x| x.0 < many);
            if !title.is_empty() && headings.len() < HEADINGS {
                above.push((many, title));
                headings.push(above.iter().map(|x| x.1.as_str()).collect::<Vec<_>>().join("; ").into());
            }
            continue;
        }
        if t.contains('#') {
            in_line(l, &mut tags);
        }
    }
    put(a, "titles", headings);
    let mut seen = FxHashSet::default();
    links.retain(|t| seen.insert(t.to_lowercase()));
    put(a, "links-to", links.into_iter().take(LINKS).map(Json::String).collect());
    let mut seen = FxHashSet::default();
    tags.retain(|t| seen.insert(t.to_lowercase()));
    if !tags.is_empty() {
        a.add.put("tag", tags);
    }
}

/// `a #tag in a line`, but none in `code`, and `#1` is none.
fn in_line(l: &str, out: &mut Vec<String>) {
    let mut code = false;
    let mut before = ' ';
    let mut i = 0;
    while let Some(c) = l[i..].chars().next() {
        i += c.len_utf8();
        if c == '`' {
            code = !code;
        } else if c == '#' && !code && before.is_whitespace() {
            let t: String = l[i..].chars().take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '/')).collect();
            let t = t.trim_end_matches('/');
            if t.chars().any(|c| !c.is_numeric()) {
                out.push(t.to_string());
            }
        }
        before = c;
    }
}

/// What a line links to: `[[Note]]`, `[[Folder/Note#Heading|other words]]`, `[words](../Folder/A%20note.md)`, and pictures that
/// are shown there. Addresses in the web are none of it, nor what stands in `code`.
fn links_in(l: &str, out: &mut Vec<String>) {
    // Without the part of it that is meant.
    let whole = |s: &str| s.split(['#', '^']).next().unwrap_or("").trim().to_string();
    let mut code = false;
    let mut rest = l;
    while let Some(c) = rest.chars().next() {
        if c == '`' {
            code = !code;
        } else if !code {
            if let Some((to, after)) = rest.strip_prefix("[[").and_then(|r| r.split_once("]]")) {
                // In a table, the line between the two has a sign before it.
                let to = whole(to.split('|').next().unwrap_or("").trim_end_matches('\\'));
                if !to.is_empty() {
                    out.push(to);
                }
                rest = after;
                continue;
            }
            if let Some((to, after)) = rest.strip_prefix("](").and_then(|r| until(r, '(', ')')) {
                // `<a b.md>`, or `a.md "what it is"`.
                let to = to.trim();
                let to = to.strip_prefix('<').map_or_else(|| to.split_whitespace().next(), |r| r.split('>').next()).unwrap_or("");
                // "https:", "mailto:", but not "C:".
                let web = to.split_once(':').is_some_and(|x| x.0.len() > 1 && x.0.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')));
                let to = if web || to.starts_with("//") { String::new() } else { whole(&spelled_out(to)) };
                if !to.is_empty() {
                    out.push(to.replace('\\', "/"));
                }
                rest = after;
                continue;
            }
        }
        rest = &rest[c.len_utf8()..];
    }
}

/// `A%20note.md` is "A note.md".
fn spelled_out(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), Vec::with_capacity(s.len()), 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}

/// A heading as it is read: without signs for bold, links and pictures.
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        if let Some((to, after)) = rest.strip_prefix("[[").and_then(|r| r.split_once("]]")) {
            out.push_str(to.rsplit('|').next().unwrap_or(to));
            rest = after;
            continue;
        }
        // `[text](address)`, `![picture](address)`, `[text][name]`, also in one another.
        let link = rest.strip_prefix('!').unwrap_or(rest).strip_prefix('[').and_then(|r| {
            let (name, after) = until(r, '[', ']')?;
            let after = match after.chars().next()? {
                '(' => until(&after[1..], '(', ')')?.1,
                '[' => until(&after[1..], '[', ']')?.1,
                _ => return None,
            };
            Some((name, after))
        });
        if let Some((name, after)) = link {
            out.push_str(&plain(name));
            rest = after;
        } else if let Some(r) = ["**", "==", "~~", "`"].iter().find_map(|m| rest.strip_prefix(m)) {
            rest = r;
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What stands before the bracket that closes one that was opened already, and what stands after it.
fn until(s: &str, open: char, close: char) -> Option<(&str, &str)> {
    let mut deep = 0;
    for (i, c) in s.char_indices() {
        if c == open {
            deep += 1;
        } else if c == close {
            if deep == 0 {
                return Some((&s[..i], &s[i + c.len_utf8()..]));
            }
            deep -= 1;
        }
    }
    None
}

/// What stands between two lines `---` at the beginning.
fn split_front(text: &str) -> (&str, &str) {
    let Some(rest) = text.strip_prefix("---").and_then(|r| r.trim_start_matches([' ', '\t']).strip_prefix(['\n', '\r'])) else { return ("", text) };
    let rest = rest.strip_prefix('\n').unwrap_or(rest);
    let mut at = 0;
    for l in rest.split_inclusive('\n') {
        if matches!(l.trim_end(), "---" | "...") {
            return (&rest[..at], &rest[at + l.len()..]);
        }
        at += l.len();
    }
    ("", text)
}

/// The properties of a note: `key: value`, `key: [a, b]`, and lists with a line for each value. What is written with more
/// art than that is left out.
fn properties(front: &str) -> Vec<(String, Vec<Json>)> {
    let mut out: Vec<(String, Vec<Json>)> = vec![];
    let lines: Vec<&str> = front.lines().collect();
    let mut i = 0;
    let deep = |l: &str| l.len() - l.trim_start().len();
    while i < lines.len() {
        let l = lines[i];
        i += 1;
        if deep(l) > 0 || l.trim().is_empty() || l.starts_with(['#', '-']) {
            continue;
        }
        let Some((key, value)) = key_of(l) else { continue };
        // All that belongs to it: what is written further to the right, and lists right below.
        let from = i;
        while i < lines.len() && (lines[i].trim().is_empty() || deep(lines[i]) > 0 || lines[i].starts_with("- ") || lines[i] == "-") {
            i += 1;
        }
        let below = &lines[from..i];
        let value = value.trim();
        let l: Vec<Json> = match value.chars().next() {
            Some('|' | '>') if value.len() <= 2 => {
                let l: Vec<&str> = below.iter().map(|l| l.trim()).collect();
                let s = l.join(if value.starts_with('|') { "\n" } else { " " });
                text(&s).map(Json::String).into_iter().collect()
            }
            Some('#') | None => {
                let first = below.iter().find(|l| !l.trim().is_empty()).map_or(0, |l| deep(l));
                below
                    .iter()
                    .filter(|l| deep(l) == first)
                    .filter_map(|l| l.trim_start().strip_prefix('-'))
                    .filter(|v| v.is_empty() || v.starts_with(' '))
                    .filter_map(scalar)
                    .collect()
            }
            Some('[') if !value.starts_with("[[") => {
                // It can go on for several lines.
                let all = std::iter::once(value).chain(below.iter().map(|l| l.trim())).collect::<Vec<_>>().join(" ");
                in_brackets(&all).iter().filter_map(|v| scalar(v)).collect()
            }
            Some('{') => vec![],
            _ => {
                let all = std::iter::once(value).chain(below.iter().map(|l| l.trim()).filter(|l| !l.is_empty())).collect::<Vec<_>>().join(" ");
                scalar(&all).into_iter().collect()
            }
        };
        if !l.is_empty() {
            out.push((key, l));
        }
    }
    out
}

/// `key: value`, `"a key": value`
fn key_of(l: &str) -> Option<(String, &str)> {
    if let Some(q) = l.chars().next().filter(|c| matches!(c, '"' | '\'')) {
        let (k, r) = l[1..].split_once(q)?;
        return Some((k.into(), r.trim_start().strip_prefix(':')?));
    }
    let at = l.match_indices(':').map(|x| x.0).find(|i| l[i + 1..].is_empty() || l[i + 1..].starts_with([' ', '\t']))?;
    Some(l[..at].trim_end()).filter(|k| !k.is_empty()).map(|k| (k.into(), &l[at + 1..]))
}

/// The values of `[a, "b, c", 'd']`.
fn in_brackets(s: &str) -> Vec<String> {
    let (mut out, mut now, mut quote, mut deep) = (vec![], String::new(), None, 0);
    for c in s.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') if now.trim().is_empty() => quote = Some(c),
            (None, '[') => {
                deep += 1;
                if deep == 1 {
                    continue;
                }
            }
            (None, ']') => {
                deep -= 1;
                if deep == 0 {
                    break;
                }
            }
            (None, ',') if deep == 1 => {
                out.push(std::mem::take(&mut now));
                continue;
            }
            _ => {}
        }
        now.push(c);
    }
    out.push(now);
    out
}

/// One value: a text with or without quotes, a number, yes or no. `[[Note]]` is the name of a note.
fn scalar(s: &str) -> Option<Json> {
    let s = s.trim();
    let link = |s: &str| match s.strip_prefix("[[").and_then(|r| r.strip_suffix("]]")) {
        Some(l) if !l.contains("[[") => l.rsplit('|').next().unwrap_or(l).to_string(),
        _ => s.to_string(),
    };
    if let Some(q) = s.chars().next().filter(|c| matches!(c, '"' | '\'')) {
        let mut out = String::new();
        let mut c = s[1..].chars().peekable();
        while let Some(x) = c.next() {
            match x {
                '\'' if q == '\'' && c.peek() == Some(&'\'') => out.push(c.next().unwrap()),
                '\\' if q == '"' => match c.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(x) => out.push(x),
                    None => {}
                },
                x if x == q => break,
                x => out.push(x),
            }
        }
        return text(&link(&out)).map(Json::String);
    }
    // ` # …` is a comment.
    let s = s.find(" #").map_or(s, |i| s[..i].trim_end());
    Some(match s {
        "" | "~" | "null" | "Null" | "NULL" => return None,
        "true" | "True" | "TRUE" => json!(true),
        "false" | "False" | "FALSE" => json!(false),
        s => {
            let number = s.bytes().all(|c| c.is_ascii_digit() || matches!(c, b'-' | b'+' | b'.' | b'e' | b'E')) && s.bytes().any(|c| c.is_ascii_digit());
            // `007` and `+49…` are no numbers.
            let as_text = s.starts_with('+') || s.trim_start_matches('-').starts_with('0') && s.trim_start_matches('-').len() > 1 && !s.contains('.');
            match s.parse::<f64>() {
                Ok(n) if number && !as_text && n.is_finite() => umodo_formats::value::number(n),
                _ => Json::String(link(s)),
            }
        }
    })
}
