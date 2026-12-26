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
//! People see the branch form, `~ Song ↑ Album ↑ Artist ~ Genre ~ Birth Year`, or a title that was given to it.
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
            if s.name.contains(['.', '"']) || one_letter(&s.name).is_some() { write!(f, "\"{}\"", s.name.replace('"', "\"\""))? } else { write!(f, "{}", s.name)? }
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
        }
        for bad in ["", "a..b", "a.p", "p", ".a", "\"a", "a."] {
            assert_eq!(InfoPath::read(bad), None, "{bad}");
        }
        assert_eq!(InfoPath::read("Birth Year").unwrap().stem(), InfoPath::read("birth-year").unwrap().stem());
    }
}
