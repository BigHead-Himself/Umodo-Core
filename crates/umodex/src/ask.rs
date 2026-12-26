//! What somebody wants to see: what is searched, in which order and in which groups it stands, and which infos are shown.

use std::path::Path;
use umodo_formats::address::{Address, Places, path_text};
use umodo_formats::arrange::{By, What, split};
use umodo_formats::query::parse;
use umodo_formats::types::info::Seek;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ask {
    /// The search, as it is typed into the search bar.
    pub find: String,
    /// The first key counts most. Without any, by name.
    pub sort: Vec<By>,
    /// The outermost first.
    pub group: Vec<By>,
    /// Infos and formulas. Without any, each result has all infos of its own.
    pub show: Vec<What>,
}

impl From<&str> for Ask {
    fn from(find: &str) -> Ask {
        Ask { find: find.into(), ..Default::default() }
    }
}

impl Ask {
    /// `rating desc; title`
    pub fn sort(self, by: &str) -> Result<Ask, String> {
        Ok(Ask { sort: By::list(by)?, ..self })
    }

    /// `genre; year by decade`
    pub fn group(self, by: &str) -> Result<Ask, String> {
        Ok(Ask { group: By::list(by)?, ..self })
    }

    /// `rating; p.album.year; =size / 1mb`
    pub fn show(self, infos: &str) -> Result<Ask, String> {
        Ok(Ask { show: split(infos).into_iter().map(What::read).collect::<Result<_, _>>()?, ..self })
    }

    /// What a saved search asks for. `folder` is where its file is.
    pub fn of_seek(s: &Seek, folder: &Path, places: &dyn Places) -> Result<Ask, String> {
        let mut parts: Vec<String> = vec![];
        let mut ask = Ask::default();
        if let Some(q) = &s.search {
            let on = q.filters.iter().filter(|f| f.on);
            parts.extend(q.find.iter().chain(on.clone().filter_map(|f| f.find.as_ref())).cloned());
            let within = |p: &String| -> Result<String, String> {
                // `#jazz`, `@note`, `context:work`: all in a tree that isn't one of folders.
                let term = p.starts_with(['#', '@']) || matches!(Address::read(p), Address::Near(_)) && p.contains(':');
                if term {
                    return Ok(p.clone());
                }
                let at = Address::read(p).path(folder, places).ok_or_else(|| format!("{p} isn't on this device"))?;
                Ok(format!("in:\"{}\"", path_text(&at)))
            };
            let any = q.r#in.iter().map(within).collect::<Result<Vec<_>, _>>()?;
            parts.push(any.join(" | "));
            for p in on.filter_map(|f| f.r#in.as_ref()) {
                parts.push(within(p)?);
            }
            // Each part by itself, whatever stands in it.
            ask.find = parts.iter().filter(|p| !p.trim().is_empty()).map(|p| format!("<{p}>")).collect::<Vec<_>>().join(" ");
            if let Some(n) = q.limit {
                ask.find += &format!(" count:{n}");
            }
            ask.find = parse(&ask.find).to_string();
        }
        if let Some(v) = &s.view {
            let by = |l: &[String]| l.iter().map(|b| By::read(b)).collect::<Result<Vec<_>, _>>();
            ask.sort = by(&v.sort)?;
            ask.group = by(&v.group)?;
            if let Some(b) = &v.split {
                ask.group.insert(0, By::read(b)?);
            }
        }
        ask.show = s.show.iter().map(|x| What::read(x.path())).collect::<Result<_, _>>()?;
        Ok(ask)
    }
}
