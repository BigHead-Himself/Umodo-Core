//! A little markdown, as tooltips, hints and descriptions use it: **strong**, *italic*, `code`, ~~struck~~, links, headings
//! and lists.

/// How some of a text is meant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mark {
    pub strong: bool,
    pub italic: bool,
    pub code: bool,
    pub struck: bool,
    pub link: bool,
    /// A heading of this level, up to 3.
    pub head: u8,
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

/// What each line says, in pieces that are meant differently. Lines that only begin or end code aren't there.
pub fn lines(text: &str) -> Vec<Vec<(String, Mark)>> {
    let mut out = vec![];
    let mut fence = false;
    for l in text.lines() {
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
        out.push(parts);
    }
    out
}

/// The text without its marks.
pub fn plain(text: &str) -> String {
    let all = lines(text);
    let mut s = String::new();
    for l in all {
        if !s.is_empty() {
            s.push('\n');
        }
        l.iter().for_each(|p| s.push_str(&p.0));
    }
    s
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
