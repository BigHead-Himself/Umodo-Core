//! Text as it is edited: characters, and how each of them looks. In files it is pieces that hold pieces ([`Rich`]).

use std::ops::Range;
use umodo_formats::types::common::{Color, Link};
use umodo_formats::types::metal::Part;
use umodo_formats::types::text::{Piece, Rich, Style, StyleMore};

/// Stands in the text for something that isn't text: a control, a footnote, the value of an info.
pub const OBJECT: char = '\u{FFFC}';

#[derive(Clone, Debug, PartialEq)]
pub enum Thing {
    Part(Box<Part>),
    Note(Rich),
    Info(Rich),
}

/// Where a link goes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Goes {
    pub to: Option<Link>,
    pub part: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub bold: bool,
    pub italic: bool,
    pub underlined: bool,
    pub struck: bool,
    pub code: bool,
    pub small: bool,
    pub large: bool,
    pub raised: bool,
    pub lowered: bool,
    pub math: bool,
    pub tag: bool,
    /// The ground of a marker, and its color if it isn't the usual one.
    pub marked: Option<Option<Color>>,
    pub colored: Option<Color>,
    pub link: Option<Goes>,
}

impl Look {
    fn flag(&mut self, s: Style) -> Option<&mut bool> {
        Some(match s {
            Style::Bold => &mut self.bold,
            Style::Italic => &mut self.italic,
            Style::Underlined => &mut self.underlined,
            Style::Struck => &mut self.struck,
            Style::Code => &mut self.code,
            Style::Small => &mut self.small,
            Style::Large => &mut self.large,
            Style::Raised => &mut self.raised,
            Style::Lowered => &mut self.lowered,
            Style::Math => &mut self.math,
            Style::Tag => &mut self.tag,
            _ => return None,
        })
    }

    pub fn has(&self, s: Style) -> bool {
        match s {
            Style::Marked => self.marked.is_some(),
            Style::Colored => self.colored.is_some(),
            Style::Link => self.link.is_some(),
            _ => self.clone().flag(s).is_some_and(|f| *f),
        }
    }

    pub fn set(&mut self, s: Style, on: bool) {
        match s {
            Style::Marked => self.marked = on.then_some(None),
            Style::Colored if !on => self.colored = None,
            Style::Link if !on => self.link = None,
            _ => self.flag(s).into_iter().for_each(|f| *f = on),
        }
        // A letter can't be both.
        match s {
            Style::Small if on => self.large = false,
            Style::Large if on => self.small = false,
            Style::Raised if on => self.lowered = false,
            Style::Lowered if on => self.raised = false,
            _ => {}
        }
    }

    fn put(&mut self, s: Style, more: &StyleMore) {
        match s {
            Style::Marked => self.marked = Some(more.color.clone()),
            Style::Colored => self.colored = more.color.clone(),
            Style::Link => self.link = Some(Goes { to: more.to.clone(), part: more.part.clone() }),
            _ => self.set(s, true),
        }
    }

    fn more(&self, s: Style) -> StyleMore {
        match s {
            Style::Marked => StyleMore { color: self.marked.clone().flatten(), ..Default::default() },
            Style::Colored => StyleMore { color: self.colored.clone(), ..Default::default() },
            Style::Link => {
                let g = self.link.clone().unwrap_or_default();
                StyleMore { to: g.to, part: g.part, ..Default::default() }
            }
            _ => StyleMore::default(),
        }
    }

    fn same(&self, o: &Look, s: Style) -> bool {
        match s {
            Style::Marked => self.marked == o.marked,
            Style::Colored => self.colored == o.colored,
            Style::Link => self.link == o.link,
            _ => self.has(s) == o.has(s),
        }
    }
}

/// From the outside in, as they are written.
const NEST: [Style; 14] = [
    Style::Link,
    Style::Colored,
    Style::Marked,
    Style::Bold,
    Style::Italic,
    Style::Underlined,
    Style::Struck,
    Style::Large,
    Style::Small,
    Style::Raised,
    Style::Lowered,
    Style::Math,
    Style::Tag,
    Style::Code,
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flat {
    text: String,
    /// How many characters look like this, one after the other.
    runs: Vec<(usize, Look)>,
    things: Vec<Thing>,
}

impl From<&str> for Flat {
    fn from(s: &str) -> Flat {
        let mut f = Flat::default();
        f.push(s, Look::default());
        f
    }
}

impl From<&Rich> for Flat {
    fn from(r: &Rich) -> Flat {
        fn go(r: &Rich, look: &Look, out: &mut Flat) {
            match r {
                Rich::Plain(s) => out.push(s, look.clone()),
                Rich::Pieces(l) => l.iter().for_each(|p| match p {
                    Piece::Text(s) => out.push(s, look.clone()),
                    Piece::Part(p) => out.push_thing(Thing::Part(p.clone()), look.clone()),
                    Piece::Styled(Style::Note, r, _) => out.push_thing(Thing::Note(r.clone()), look.clone()),
                    Piece::Styled(Style::Info, r, _) => out.push_thing(Thing::Info(r.clone()), look.clone()),
                    Piece::Styled(s, r, more) => {
                        let mut l = look.clone();
                        l.put(*s, more);
                        go(r, &l, out);
                    }
                }),
            }
        }
        let mut out = Flat::default();
        go(r, &Look::default(), &mut out);
        out
    }
}

impl Flat {
    pub fn text(&self) -> &str {
        &self.text
    }

    /// How many characters.
    pub fn len(&self) -> usize {
        self.runs.iter().map(|r| r.0).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn runs(&self) -> &[(usize, Look)] {
        &self.runs
    }

    pub fn things(&self) -> &[Thing] {
        &self.things
    }

    pub fn thing_mut(&mut self, n: usize) -> Option<&mut Thing> {
        self.things.get_mut(n)
    }

    /// Where the byte of a character is.
    pub fn byte(&self, at: usize) -> usize {
        self.text.char_indices().nth(at).map_or(self.text.len(), |c| c.0)
    }

    /// The characters of a range of bytes.
    pub fn chars_of(&self, r: Range<usize>) -> Range<usize> {
        let from = self.text[..r.start].chars().count();
        from..from + self.text[r].chars().count()
    }

    fn push(&mut self, s: &str, look: Look) {
        // Somebody's text could hold it too.
        let s = s.replace(OBJECT, "");
        let n = s.chars().count();
        if n > 0 {
            self.text.push_str(&s);
            self.runs.push((n, look));
            self.join();
        }
    }

    pub fn push_thing(&mut self, t: Thing, look: Look) {
        self.text.push(OBJECT);
        self.things.push(t);
        self.runs.push((1, look));
        self.join();
    }

    /// Neighbours that look the same are one.
    fn join(&mut self) {
        self.runs.retain(|r| r.0 > 0);
        self.runs.dedup_by(|b, a| if a.1 == b.1 { a.0 += b.0; true } else { false });
    }

    /// A run begins here.
    fn cut(&mut self, at: usize) -> usize {
        let mut here = 0;
        for i in 0..self.runs.len() {
            if here == at {
                return i;
            }
            let n = self.runs[i].0;
            if at < here + n {
                let look = self.runs[i].1.clone();
                self.runs[i].0 = at - here;
                self.runs.insert(i + 1, (here + n - at, look));
                return i + 1;
            }
            here += n;
        }
        self.runs.len()
    }

    /// How a letter that is typed here looks: like the one before it. A link and a tag end where they end.
    pub fn look_at(&self, at: usize) -> Look {
        let of = |at: usize| {
            let mut here = 0;
            self.runs.iter().find(|r| { here += r.0; at < here }).map(|r| r.1.clone())
        };
        let mut l = if at == 0 { of(0) } else { of(at - 1) }.unwrap_or_default();
        let next = of(at).filter(|_| at > 0);
        if next.as_ref().is_none_or(|n| n.link != l.link) {
            l.link = None;
        }
        if next.as_ref().is_none_or(|n| n.tag != l.tag) {
            l.tag = false;
        }
        l
    }

    pub fn insert(&mut self, at: usize, s: &str, look: Option<Look>) -> usize {
        let look = look.unwrap_or_else(|| self.look_at(at));
        let mut f = Flat::default();
        f.push(s, look);
        let n = f.len();
        self.insert_flat(at, f);
        n
    }

    pub fn insert_flat(&mut self, at: usize, f: Flat) {
        let b = self.byte(at);
        let n = self.text[..b].matches(OBJECT).count();
        let i = self.cut(at);
        self.text.insert_str(b, &f.text);
        self.runs.splice(i..i, f.runs);
        self.things.splice(n..n, f.things);
        self.join();
    }

    pub fn remove(&mut self, r: Range<usize>) {
        let tail = self.split_off(r.end);
        self.split_off(r.start);
        self.append(tail);
    }

    pub fn split_off(&mut self, at: usize) -> Flat {
        let b = self.byte(at);
        let n = self.text[..b].matches(OBJECT).count();
        let i = self.cut(at);
        let mut f = Flat { text: self.text.split_off(b), runs: self.runs.split_off(i), things: self.things.split_off(n) };
        f.join();
        self.join();
        f
    }

    pub fn append(&mut self, f: Flat) {
        self.text.push_str(&f.text);
        self.runs.extend(f.runs);
        self.things.extend(f.things);
        self.join();
    }

    pub fn slice(&self, r: Range<usize>) -> Flat {
        let mut f = self.clone();
        f.split_off(r.end);
        f.split_off(r.start)
    }

    /// Whether all of it looks so. Nothing doesn't.
    pub fn has(&self, r: Range<usize>, s: Style) -> bool {
        let mut here = 0;
        let mut any = false;
        for (n, l) in &self.runs {
            if here < r.end && here + n > r.start {
                any = true;
                if !l.has(s) {
                    return false;
                }
            }
            here += n;
        }
        any
    }

    pub fn change(&mut self, r: Range<usize>, f: impl Fn(&mut Look)) {
        let (a, b) = (self.cut(r.start), self.cut(r.end));
        // The second cut can't move the first one.
        self.runs[a..b.max(a)].iter_mut().for_each(|x| f(&mut x.1));
        self.join();
    }

    /// The link at a letter, and how far it goes.
    pub fn link_at(&self, at: usize) -> Option<(Range<usize>, Goes)> {
        let mut here = 0;
        let mut out: Option<(Range<usize>, Goes)> = None;
        for (n, l) in &self.runs {
            match (&l.link, &mut out) {
                (Some(g), Some(o)) if o.1 == *g && o.0.end == here => o.0.end = here + n,
                (Some(g), _) => {
                    if out.as_ref().is_some_and(|o| o.0.contains(&at)) {
                        break;
                    }
                    out = Some((here..here + n, g.clone()));
                }
                _ => {}
            }
            here += n;
        }
        out.filter(|o| o.0.contains(&at))
    }

    pub fn to_rich(&self) -> Rich {
        // The pieces of the runs, without the styles that are written further out already.
        fn go(f: &Flat, runs: &[(usize, Look)], mut from: usize, done: &[Style], thing: &mut usize) -> Vec<Piece> {
            let mut out: Vec<Piece> = vec![];
            let mut i = 0;
            while i < runs.len() {
                let look = &runs[i].1;
                if let Some(s) = NEST.iter().find(|s| look.has(**s) && !done.contains(s)) {
                    let n = runs[i..].iter().take_while(|r| r.1.same(look, *s)).count();
                    let mut inner_done = done.to_vec();
                    inner_done.push(*s);
                    let inner = go(f, &runs[i..i + n], from, &inner_done, thing);
                    out.push(Piece::Styled(*s, whole(inner), look.more(*s)));
                    from += runs[i..i + n].iter().map(|r| r.0).sum::<usize>();
                    i += n;
                    continue;
                }
                let text = &f.text[f.byte(from)..f.byte(from + runs[i].0)];
                let mut plain = String::new();
                for c in text.chars() {
                    if c != OBJECT {
                        plain.push(c);
                        continue;
                    }
                    if !plain.is_empty() {
                        out.push(Piece::Text(std::mem::take(&mut plain)));
                    }
                    if let Some(t) = f.things.get(*thing) {
                        out.push(match t.clone() {
                            Thing::Part(p) => Piece::Part(p),
                            Thing::Note(r) => Piece::Styled(Style::Note, r, StyleMore::default()),
                            Thing::Info(r) => Piece::Styled(Style::Info, r, StyleMore::default()),
                        });
                    }
                    *thing += 1;
                }
                if !plain.is_empty() {
                    out.push(Piece::Text(plain));
                }
                from += runs[i].0;
                i += 1;
            }
            out
        }
        fn whole(mut l: Vec<Piece>) -> Rich {
            match (l.len(), l.first_mut()) {
                (0, _) => Rich::Plain(String::new()),
                (1, Some(Piece::Text(s))) => Rich::Plain(std::mem::take(s)),
                _ => Rich::Pieces(l),
            }
        }
        whole(go(self, &self.runs, 0, &[], &mut 0))
    }

    // ---- Words.

    /// Where the word before begins.
    pub fn word_left(&self, at: usize) -> usize {
        let c: Vec<char> = self.text.chars().take(at).collect();
        let mut i = c.len();
        while i > 0 && c[i - 1].is_whitespace() {
            i -= 1;
        }
        let Some(k) = i.checked_sub(1).map(|i| kind(c[i])) else { return i };
        while i > 0 && kind(c[i - 1]) == k {
            i -= 1;
        }
        i
    }

    /// Where the next word begins.
    pub fn word_right(&self, at: usize) -> usize {
        let c: Vec<char> = self.text.chars().collect();
        let mut i = at;
        if let Some(k) = c.get(i).map(|c| kind(*c)) {
            while i < c.len() && kind(c[i]) == k {
                i += 1;
            }
        }
        while i < c.len() && c[i].is_whitespace() {
            i += 1;
        }
        i
    }

    /// The word that this letter is in.
    pub fn word_at(&self, at: usize) -> Range<usize> {
        let c: Vec<char> = self.text.chars().collect();
        let i = at.min(c.len().saturating_sub(1));
        let Some(k) = c.get(i).map(|c| kind(*c)) else { return 0..0 };
        let from = (0..i).rev().take_while(|j| kind(c[*j]) == k).last().unwrap_or(i);
        let to = (i..c.len()).take_while(|j| kind(c[*j]) == k).last().unwrap_or(i) + 1;
        from..to
    }
}

/// Letters, spaces, and all other signs.
fn kind(c: char) -> u8 {
    if c.is_whitespace() {
        0
    } else if c.is_alphanumeric() || c == '_' || c == '\'' {
        1
    } else {
        2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rich(s: &str) -> Rich {
        serde_json::from_str(s).unwrap()
    }

    #[test]
    fn there_and_back() {
        for s in [
            r#""plain""#,
            r#"["It cost ",{"bold":"a third more"}," than planned"]"#,
            r##"[{"link":["the ",{"bold":"best"}," one"],"to":"a.md"},", and ",{"marked":"this","color":"#ffee00"}]"##,
            r#"["Paid: ",{"checkbox":true,"name":"paid"}," yes",{"note":"a footnote"}]"#,
            r#"[{"bold":["a",{"italic":"b"},"c"]},{"italic":"d"}]"#,
        ] {
            let r = rich(s);
            assert_eq!(serde_json::to_string(&Flat::from(&r).to_rich()).unwrap(), s);
        }
    }

    #[test]
    fn edits() {
        let mut f = Flat::from(&rich(r#"["ab",{"bold":"cd"},"ef"]"#));
        assert_eq!(f.insert(4, "X", None), 1);
        assert_eq!(serde_json::to_string(&f.to_rich()).unwrap(), r#"["ab",{"bold":"cdX"},"ef"]"#);
        f.remove(1..3);
        assert_eq!(serde_json::to_string(&f.to_rich()).unwrap(), r#"["a",{"bold":"dX"},"ef"]"#);
        assert!(f.has(1..3, Style::Bold) && !f.has(0..3, Style::Bold));
        f.change(0..5, |l| l.set(Style::Bold, false));
        assert_eq!(f.to_rich(), Rich::Plain("adXef".into()));
        // Behind a link one goes on without it, inside of it with it.
        let f = Flat::from(&rich(r#"["see ",{"link":"here","to":"x"}]"#));
        assert!(f.look_at(6).link.is_some() && f.look_at(8).link.is_none());
        assert_eq!(f.link_at(5).unwrap().0, 4..8);
        // What isn't text moves with the text.
        let mut f = Flat::from(&rich(r#"["a",{"checkbox":true},"b",{"note":"n"}]"#));
        let tail = f.split_off(2);
        assert_eq!((f.things().len(), tail.things().len()), (1, 1));
        let w = Flat::from("one two, three");
        assert_eq!((w.word_right(0), w.word_right(4), w.word_left(7), w.word_at(5)), (4, 7, 4, 4..7));
    }
}
