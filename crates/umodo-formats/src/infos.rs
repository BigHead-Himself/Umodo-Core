//! Which info of an item to show: the item's own, or one of an item connected to it, however far.
//!
//! In the code form the steps stand behind each other with dots between them; `p`, `c`, `s` in front of a step say
//! that it goes to a parent, a child or a sibling, `r` or nothing that any connection will do:
//!
//! ```text
//! rating
//! song.p.album.p.artist.genre.birth year
//! ```
//!
//! People see the branch form, `~ Song ↑ Album ↑ Artist ~ Genre ~ Birth Year`, or a title that was given to it. It can be
//! read too.
//! A name with a dot in it, or one that is just p, c, s or r, stands in quotes.

use crate::query::Relation;
use crate::query::words::{key_stem, pretty};
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct InfoPath {
    pub steps: Vec<Step>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Step {
    pub relation: Relation,
    pub name: String,
}

impl InfoPath {
    /// None if there is no name in it, or a relation without a name behind it.
    pub fn read(text: &str) -> Option<InfoPath> {
        if text.contains(['↑', '↓', '↔']) || text.trim_start().starts_with('~') || text.contains(" ~ ") {
            return InfoPath::read_branch(text);
        }
        let mut steps = vec![];
        let mut relation = Relation::Relative;
        let mut open = false;
        for (part, quoted) in split(text)? {
            let r = if quoted { None } else { one_letter(&part) };
            match r {
                Some(r) => {
                    relation = r;
                    open = true;
                }
                None if part.trim().is_empty() => return None,
                None => {
                    steps.push(Step { relation: std::mem::replace(&mut relation, Relation::Relative), name: part.trim().to_string() });
                    open = false;
                }
            }
        }
        (!open && !steps.is_empty()).then_some(InfoPath { steps })
    }

    /// As the key of a search: `p.album.year:1965`. A text like `site.com:8080` isn't one, so a letter that says how
    /// things are connected has to be in it.
    pub fn read_key(text: &str) -> Option<InfoPath> {
        let parts = split(text)?;
        let (_, before) = parts.split_last()?;
        if before.iter().any(|(p, quoted)| !quoted && one_letter(p).is_some()) { InfoPath::read(text) } else { None }
    }

    /// The key of a search for it: names as they are compared, and always with a letter in it.
    pub fn key(&self) -> String {
        let p = InfoPath { steps: self.steps.iter().map(|s| Step { relation: s.relation, name: key_stem(&s.name) }).collect() };
        if p.steps.iter().all(|s| s.relation == Relation::Relative) { format!("r.{p}") } else { p.to_string() }
    }

    /// The form that people see: a sign in front of each name, which may be left out at the beginning.
    fn read_branch(text: &str) -> Option<InfoPath> {
        let mut steps = vec![];
        let (mut relation, mut from) = (Relation::Relative, 0);
        for (i, c) in text.char_indices().chain([(text.len(), '~')]) {
            let next = match c {
                '↑' => Relation::Parent,
                '↓' => Relation::Child,
                '↔' => Relation::Sibling,
                '~' => Relation::Relative,
                _ => continue,
            };
            let name = text[from..i].trim();
            if name.is_empty() && from > 0 {
                return None;
            }
            if !name.is_empty() {
                steps.push(Step { relation, name: name.into() });
            }
            (relation, from) = (next, i + c.len_utf8());
        }
        (!steps.is_empty()).then_some(InfoPath { steps })
    }

    /// Of the item itself, or of another one?
    pub fn is_own(&self) -> bool {
        self.steps.len() == 1 && self.steps[0].relation == Relation::Relative
    }

    /// How people see it. An info of the item itself is only its name.
    pub fn branch(&self) -> String {
        if self.is_own() {
            return pretty(&self.steps[0].name);
        }
        self.steps
            .iter()
            .map(|s| {
                let sign = match s.relation {
                    Relation::Parent | Relation::Ancestor => "↑",
                    Relation::Child | Relation::Descendant => "↓",
                    Relation::Sibling => "↔",
                    Relation::Relative => "~",
                };
                format!("{sign} {}", pretty(&s.name))
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// In words: "the album's artist's genre".
    pub fn say(&self) -> String {
        let mut out = String::from("the ");
        for (i, s) in self.steps.iter().enumerate() {
            let last = i + 1 == self.steps.len();
            let how = match s.relation {
                Relation::Child | Relation::Descendant => "child",
                Relation::Sibling => "sibling",
                Relation::Parent | Relation::Ancestor if last => "parent",
                Relation::Relative if i == 0 && !last => "connected",
                _ => "",
            };
            let name = s.name.replace('-', " ");
            out += &match (how, last) {
                ("", true) => name,
                ("", false) => format!("{name}'s "),
                // Of whatever is connected in this way.
                (_, true) => format!("{how}'s {name}"),
                (_, false) => format!("{how} {name}'s "),
            };
        }
        out
    }

    /// For comparing: capitals, spaces and hyphens don't count.
    pub fn stem(&self) -> Vec<(Relation, String)> {
        self.steps.iter().map(|s| (s.relation, key_stem(&s.name))).collect()
    }
}

fn one_letter(s: &str) -> Option<Relation> {
    match s.trim() {
        "p" => Some(Relation::Parent),
        "c" => Some(Relation::Child),
        "s" => Some(Relation::Sibling),
        "r" => Some(Relation::Relative),
        _ => None,
    }
}

/// The parts between the dots, and whether a part stood in quotes.
fn split(text: &str) -> Option<Vec<(String, bool)>> {
    let mut out = vec![];
    let (mut part, mut quoted, mut open) = (String::new(), false, false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if open && chars.peek() == Some(&'"') => {
                part.push('"');
                chars.next();
            }
            '"' => {
                open = !open;
                quoted = true;
            }
            '.' if !open => out.push((std::mem::take(&mut part), std::mem::take(&mut quoted))),
            c => part.push(c),
        }
    }
    out.push((part, quoted));
    (!open).then_some(out)
}

impl fmt::Display for InfoPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, s) in self.steps.iter().enumerate() {
            if i > 0 {
                write!(f, ".")?;
            }
            match s.relation {
                Relation::Parent | Relation::Ancestor => write!(f, "p.")?,
                Relation::Child | Relation::Descendant => write!(f, "c.")?,
                Relation::Sibling => write!(f, "s.")?,
                Relation::Relative => {}
            }
            if s.name.contains(['.', '"']) || one_letter(&s.name).is_some() {
                write!(f, "\"{}\"", s.name.replace('"', "\"\""))?
            } else {
                write!(f, "{}", s.name)?
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_and_branch_form() {
        for (code, tidy, branch) in [
            ("rating", "rating", "Rating"),
            ("song.p.album.p.artist.genre.birth year", "song.p.album.p.artist.genre.birth year", "~ Song ↑ Album ↑ Artist ~ Genre ~ Birth Year"),
            ("p.song.p.album.p.artist.r.genre.birth-year", "p.song.p.album.p.artist.genre.birth-year", "↑ Song ↑ Album ↑ Artist ~ Genre ~ Birth Year"),
            ("c.track.s.\"v1.2\"", "c.track.s.\"v1.2\"", "↓ Track ↔ v1.2"),
            ("\"p\"", "\"p\"", "P"),
        ] {
            let p = InfoPath::read(code).unwrap();
            assert_eq!(p.to_string(), tidy);
            assert_eq!(p.branch(), branch);
            assert_eq!(InfoPath::read(tidy).unwrap(), p);
            assert_eq!(InfoPath::read(branch).unwrap().stem(), p.stem(), "{branch}");
        }
        assert_eq!(InfoPath::read("song ~ album ↑ artist").unwrap().to_string(), "song.album.p.artist");
        for bad in ["", "a..b", "a.p", "p", ".a", "\"a", "a.", "~", "↑ a ↑", "↑ ↑ a"] {
            assert_eq!(InfoPath::read(bad), None, "{bad}");
        }
        assert_eq!(InfoPath::read("Birth Year").unwrap().stem(), InfoPath::read("birth-year").unwrap().stem());
    }

    #[test]
    fn as_the_key_of_a_search() {
        for (text, key, say) in [
            ("p.album.Year", "p.album.year", "the album's year"),
            ("p.album.p.artist.\"birth year\"", "p.album.p.artist.birth-year", "the album's artist's birth year"),
            ("r.album.year", "r.album.year", "the connected album's year"),
            ("p.year", "p.year", "the parent's year"),
            ("c.song.rating", "c.song.rating", "the child song's rating"),
        ] {
            let p = InfoPath::read_key(text).unwrap();
            assert_eq!(p.key(), key);
            let p = InfoPath::read_key(key).unwrap();
            assert_eq!((p.key().as_str(), p.say().as_str()), (key, say));
        }
        for bad in ["year", "site.com", "a.b.c", "album.year", "p", "p."] {
            assert_eq!(InfoPath::read_key(bad), None, "{bad}");
        }
    }
}
