//! The table: a head that stays in sight, columns that are sized, moved and shown in different ways, and totals below them.

use crate::explorer::{Did, Explorer};
use std::collections::HashSet;
use umodo_sdk::explore::{InfoKind, Item, Shown};
use crate::views::{Fill, Same, Style, is_number, text};
use egui::{Rect, Response, Sense, Ui, pos2, vec2};
use metalcore::theme::mix;
use metalcore::{Col, HeadDid, Theme, Tips, flow, icons, outline, pop};
use serde_json::{Value as Json, json};
use umodo_formats::time::Now;
use umodo_formats::types::info::{InfoLook, Place, ViewKind};
use umodo_host::Cx;

/// Changes to be made when a menu is done.
pub(crate) type Later = Vec<Box<dyn FnOnce(&mut Explorer)>>;

/// What was worked out below a column, until other things are shown or selected.
#[derive(Default)]
pub(crate) struct Totals {
    key: (u64, usize, usize),
    said: std::collections::HashMap<(String, String), String>,
}

/// The ways that values can look, as the menu of a column offers them.
const LOOKS: &[(InfoLook, &str, &str)] = &[(InfoLook::Text, "type", "Text"), (InfoLook::Bars, "chart-bar", "Bars"), (InfoLook::Heat, "droplet", "Strong and weak colors"), (InfoLook::Progress, "loader", "Progress"), (InfoLook::Stars, "star", "Stars"), (InfoLook::Picture, "image", "Picture"), (InfoLook::Dot, "circle-dot", "Colored dot"), (InfoLook::Icon, "shapes", "Icon")];
const PLACES: &[(Place, &str, &str)] = &[(Place::Column, "columns-3", "A column of its own"), (Place::Beside, "arrow-right", "Right of the name"), (Place::Edge, "arrow-right-to-line", "The right end of the name"), (Place::Bar, "arrow-down", "Below the name")];

/// How the values of an info look as usual, if that isn't a plain text: its icon and its name.
pub(crate) fn usual_look(k: &InfoKind) -> Option<(&'static str, &'static str)> {
    Some(match k.shown {
        Shown::Stars => ("star", "Stars"),
        Shown::Progress => ("loader", "Progress"),
        Shown::Choice(_) | Shown::Tags => ("tag", "Chips"),
        Shown::Flag => ("square-check", "Checkbox"),
        Shown::Color => ("droplet", "Color"),
        Shown::Keys => ("keyboard", "Keys"),
        _ => return None,
    })
}

/// One number out of many. None: there is nothing to say.
pub(crate) fn sum_up(how: &str, v: &[f64]) -> Option<f64> {
    if how == "count" {
        return Some(v.len() as f64);
    }
    if v.is_empty() {
        return None;
    }
    Some(match how {
        "average" | "avg" => v.iter().sum::<f64>() / v.len() as f64,
        "median" => {
            let mut l = v.to_vec();
            l.sort_by(f64::total_cmp);
            let n = l.len();
            if n % 2 == 1 { l[n / 2] } else { (l[n / 2 - 1] + l[n / 2]) / 2.0 }
        }
        "highest" | "max" => v.iter().copied().fold(f64::MIN, f64::max),
        "lowest" | "min" => v.iter().copied().fold(f64::MAX, f64::min),
        "last" => v[v.len() - 1],
        _ => v.iter().sum(),
    })
}

/// Without what is in one of the folders among them: the size of a folder is that of all that is in it.
fn not_twice(l: Vec<Item>) -> Vec<Item> {
    let folders: HashSet<String> = l.iter().filter(|i| i.folder).map(|i| i.id.clone()).collect();
    let is_in = |i: &Item| std::iter::successors(Some(i.at.as_str()), |p| p.rsplit_once('/').map(|x| x.0)).any(|p| folders.contains(p));
    l.into_iter().filter(|i| !is_in(i)).collect()
}

/// How narrow a column gets by itself when there is little room.
fn least(k: &InfoKind) -> f32 {
    match k.shown {
        Shown::Flag => 40.0,
        Shown::Stars => 82.0,
        Shown::Size | Shown::Number(_) | Shown::Duration | Shown::Color => 80.0,
        Shown::Time => 118.0,
        _ => 90.0,
    }
}

/// So much of the room the names get at most when there is little of it.
pub(crate) const NAMES: f32 = 0.42;

/// As wide as the names always may be, if there is room for a column beside them.
const LEGIBLE: f32 = 190.0;

/// There is too little room: the columns get narrower, as far as they can, so that the names can be read. They are what is
/// looked for. How wide the names are then.
pub(crate) fn give_way(cols: &mut [(InfoKind, f32)], need: f32, room: f32) -> f32 {
    let most = (room * NAMES).max(LEGIBLE.min(room - cols.first().map_or(0.0, |c| least(&c.0))));
    let name = need.min(most).max(130.0);
    let over = cols.iter().map(|c| c.1).sum::<f32>() + name - room;
    let give: f32 = cols.iter().map(|c| (c.1 - least(&c.0)).max(0.0)).sum();
    let part = (over / give.max(1.0)).clamp(0.0, 1.0);
    cols.iter_mut().for_each(|c| c.1 = (c.1 - (c.1 - least(&c.0)).max(0.0) * part).floor());
    name
}

impl Explorer {
    /// Whether nobody has said how wide one of these columns is.
    pub(crate) fn is_free(&self, cols: &[(InfoKind, f32)]) -> bool {
        !cols.iter().any(|c| self.seek.show.iter().any(|s| matches!(s, umodo_formats::types::info::Show::More(m) if m.info == c.0.name && m.width.is_some())))
    }

    pub(crate) fn table(&mut self, ui: &mut Ui, cx: &mut Cx, t: &Theme, now: &Now) {
        let o = self.opts();
        let shown = self.columns();
        let (beside, mut cols): (Vec<_>, Vec<_>) = shown.into_iter().partition(|c| c.0.place.is_some());
        let bar = beside.iter().any(|c| c.0.place == Some(Place::Bar));
        let row = (self.size() * 1.1).max(t.row()) + if bar { t.size.small * 1.6 } else { 0.0 };
        let room = ui.available_width();
        // As long as nobody has sized them, the columns are as wide as the room: they give way as far as they can, or grow.
        let free = self.is_free(&cols);
        let sum = |cols: &[(InfoKind, f32)]| cols.iter().map(|c| c.1).sum::<f32>();
        let mut name = 170.0;
        if free && sum(&cols) + name > room {
            let need = self.longest_name(ui, t, (room * NAMES).max(LEGIBLE)) + 36.0;
            name = give_way(&mut cols, need, room);
        }
        let title = self.title_width().unwrap_or((room - sum(&cols)).clamp(name, 640.0));
        let rest = room - title - sum(&cols);
        if rest > 0.0 && free && !cols.is_empty() {
            let k = 1.0 + rest / sum(&cols).max(1.0);
            cols.iter_mut().for_each(|c| c.1 = (c.1 * k.min(1.8)).floor());
            // What is left of the last point goes to the last one.
            if k <= 1.8 {
                cols.last_mut().unwrap().1 += room - title - sum(&cols);
            }
        }
        let wide = title + sum(&cols);
        // The names stay, and as many columns behind them as somebody wants, if the others keep some room to scroll in.
        let mut keep = (o.num("freeze") as usize).min(cols.len() + 1);
        while keep > 1 && title + sum(&cols[..keep - 1]) > room * 0.75 {
            keep -= 1;
        }
        let rules = o.word("lines");
        let mut same = Same {
            style: Style::Row, kind: ViewKind::Table, size: self.size(), title, beside,
            lines: (matches!(rules.as_str(), "rows" | "both"), matches!(rules.as_str(), "columns" | "both")),
            wrap: o.on("wrap"), keep: (keep > 0).then_some(f32::MIN), still: keep.saturating_sub(1), cols,
            ..Default::default()
        };
        let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), t.row()), Sense::hover());
        let foot = o.on("totals").then(|| t.row() + 4.0);
        let mut body = ui.available_rect_before_wrap();
        body.max.y -= foot.unwrap_or(0.0);
        self.lay = if same.wrap { self.lay_whole(ui, t, wide, row, &same, now) } else { self.lay_out(wide, vec2(wide, row), 1, t.row() * 1.15, Fill::Middle) };
        // One that is less wide than the room is in the middle.
        let from = ((room - wide) / 2.0).max(0.0).floor();
        self.lay.wide = wide.max(room);
        if same.wrap && from > 0.0 {
            for b in &mut self.lay.blocks {
                if let crate::views::Block::Free { rects, .. } = b {
                    rects.iter_mut().for_each(|r| *r = r.translate(vec2(from, 0.0)));
                }
            }
        }
        let shift = flow::within(ui, body, "rows", |ui| self.scroll(ui, cx, t, now, &mut same));
        ui.allocate_rect(body, Sense::hover());
        let mut cols = vec![Col::new("title", "", "Name", title)];
        cols.extend(same.cols.iter().map(|(k, w)| Col::new(k.name.as_str(), k.icon.as_str(), k.title.as_str(), *w).tip(k.about.as_str())));
        let r = if from > 0.0 { Rect::from_min_size(pos2(head.min.x + from, head.min.y), vec2(wide, head.height())) } else { head };
        let sort = self.view().sort.first().cloned().unwrap_or_default();
        let sort = sort.strip_suffix(" desc").map_or((sort.as_str(), false), |s| (s, true));
        let mut later: Later = vec![];
        let id = ui.scope_id().with("table");
        let did = outline::head(ui, id, r, (shift, keep), &cols, (!sort.0.is_empty()).then_some(sort), |resp, n| self.column_menu(resp, &cols[n].name, &mut later));
        if ui.rect_contains_pointer(head) {
            cx.context("explorer:on-header");
        }
        if let Some(d) = did {
            self.head_does(ui, &cols, d);
        }
        if foot.is_some() {
            let q = Rect::from_min_size(pos2(r.min.x, body.max.y + 2.0), vec2(r.width(), t.row()));
            self.totals_row(ui, t, q, (shift, keep), &cols, &same.cols, now);
            ui.allocate_rect(q, Sense::hover());
        }
        later.into_iter().for_each(|f| f(self));
    }

    /// Rows that are as high as their longest text needs.
    fn lay_whole(&mut self, ui: &Ui, t: &Theme, wide: f32, row: f32, same: &Same, now: &Now) -> crate::views::Lay {
        self.places(wide, t.row() * 1.15, |e, start, count| {
            let mut y = 0.0;
            let rects = (start..start + count).map_while(|n| e.row(n)).map(|i| {
                let most = same.cols.iter().filter(|(k, _)| matches!(k.shown, Shown::Text | Shown::Code)).map(|(k, w)| {
                    let s = k.say(&i.get(&k.name), now);
                    if s.len() < 12 { 0.0 } else { ui.painter().layout(s, t.font(), t.c.text, w - 12.0).size().y.min(t.size.text * 11.0) + 6.0 }
                }).fold(row, f32::max);
                let r = Rect::from_min_size(pos2(0.0, y), vec2(wide, most));
                y += most;
                r
            }).collect();
            (rects, y)
        })
    }

    /// What somebody did with the head of a table.
    pub(crate) fn head_does(&mut self, ui: &Ui, cols: &[Col], d: HeadDid) {
        match d {
            HeadDid::Sort(n) => {
                if ui.input(|i| i.modifiers.shift) { self.then_sort(&cols[n].name) } else { self.sort_by(&cols[n].name) }
            }
            HeadDid::Size(n, w) => self.set_width(&cols[n].name, w),
            HeadDid::Move(a, b) => {
                self.pin_columns();
                let at = |e: &Explorer, n: usize| e.seek.show.iter().position(|s| s.path() == cols[n].name);
                if let (Some(a), Some(b)) = (at(self, a), at(self, b)) {
                    let s = self.seek.show.remove(a);
                    self.seek.show.insert(b, s);
                    self.did.push(Did::Changed);
                }
            }
        }
    }

    /// Sorts by one more info: where the ones before it are the same, it decides. Once more: the other way around, then not at all.
    pub(crate) fn then_sort(&mut self, name: &str) {
        let v = self.view_mut();
        let down = format!("{name} desc");
        match v.sort.iter().position(|s| *s == name || *s == down) {
            Some(n) if v.sort[n] == down => { v.sort.remove(n); }
            Some(n) => v.sort[n] = down,
            None => v.sort.push(name.into()),
        }
        self.did.push(Did::Changed);
    }

    /// The menu of the head of a column.
    pub(crate) fn column_menu(&self, resp: &Response, name: &str, later: &mut Later) {
        let v = self.view();
        let info = self.columns().into_iter().map(|c| c.0).find(|k| k.name == name).unwrap_or_else(|| InfoKind::text("title", "Name", ""));
        let title = name == "title";
        let tree = self.kind_of_view() == ViewKind::Tree;
        let sorted = v.sort.first().cloned().unwrap_or_default();
        let mut then = |f: Box<dyn FnOnce(&mut Explorer)>| later.push(f);
        let sort = |s: String| Box::new(move |e: &mut Explorer| { e.view_mut().sort = vec![s]; e.did.push(Did::Changed); });
        pop::context_menu(resp, |ui| {
            pop::menu_title(ui, &info.title);
            if pop::menu_check(ui, sorted == name, "Lowest first", "").clicked() { then(sort(name.into())) }
            if pop::menu_check(ui, sorted == format!("{name} desc"), "Highest first", "").clicked() { then(sort(format!("{name} desc"))) }
            if !v.sort.is_empty() && sorted.trim_end_matches(" desc") != name && pop::menu_item(ui, "arrow-down-wide-narrow", "Then sort by it", "").clicked() {
                let n = name.to_string();
                then(Box::new(move |e| e.then_sort(&n)));
            }
            if !tree {
                if pop::menu_item(ui, "group", "Group by it", "").clicked() {
                    let n = name.to_string();
                    then(Box::new(move |e| { e.view_mut().group = vec![n]; e.did.push(Did::Changed); }));
                }
                if !v.group.is_empty() && pop::menu_item(ui, "ungroup", "No groups", "").clicked() {
                    then(Box::new(|e| { e.view_mut().group.clear(); e.did.push(Did::Changed); }));
                }
            }
            pop::menu_line(ui);
            // It stays in sight with all that are before it.
            let at = if title { Some(0) } else { self.columns().iter().filter(|c| c.0.place.is_none()).position(|c| c.0.name == name).map(|n| n + 1) };
            if let Some(n) = at.filter(|_| !tree) {
                let on = n < self.opts().num("freeze") as usize;
                if pop::menu_check(ui, on, if title { "Stays in sight" } else { "Stays in sight, up to here" }, "").clicked() { then(Box::new(move |e| e.set_option("freeze", json!(if on { n } else { n + 1 })))) }
            }
            if !title {
                pop::submenu(ui, "eye", "Show as", |ui| {
                    let usual = usual_look(&info);
                    let mut look = |look: Option<InfoLook>| {
                        let n = name.to_string();
                        then(Box::new(move |e| e.set_shown(&n, |m| m.look = look)));
                    };
                    if let Some((icon, text)) = usual && pop::menu_item(ui, if info.look.is_none() { "check" } else { icon }, text, "").clicked() {
                        look(None);
                    }
                    for (l, icon, text) in LOOKS.iter().filter(|l| usual.is_none_or(|u| u.1 != l.2)) {
                        let fits = match l {
                            InfoLook::Bars | InfoLook::Heat | InfoLook::Progress | InfoLook::Stars => is_number(&info),
                            InfoLook::Picture => info.shown == Shown::Text,
                            InfoLook::Icon => matches!(&info.shown, Shown::Choice(l) if l.iter().any(|c| !c.2.is_empty())),
                            _ => true,
                        };
                        let plain = *l == InfoLook::Text && usual.is_none();
                        if fits && pop::menu_item(ui, if info.look == Some(*l) || plain && info.look.is_none() { "check" } else { icon }, text, "").clicked() {
                            look((!plain).then_some(*l));
                        }
                    }
                });
                pop::submenu(ui, "arrow-right-left", "Send to", |ui| {
                    for (place, icon, text) in PLACES {
                        if pop::menu_item(ui, if info.place.unwrap_or_default() == *place { "check" } else { icon }, text, "").clicked() {
                            let (n, place) = (name.to_string(), *place);
                            then(Box::new(move |e| e.set_shown(&n, |m| m.place = (place != Place::Column).then_some(place))));
                        }
                    }
                });
                if pop::menu_item(ui, "eye-off", "Hide", "").clicked() {
                    let n = name.to_string();
                    then(Box::new(move |e| e.turn_column(&n)));
                }
            }
            if pop::menu_item(ui, "info", "Which infos are shown…", "I").clicked() { then(Box::new(|e| e.wants_infos = true)) }
        });
    }

    /// Below each column, what somebody wants to know about all of its values, or about those of what is selected. A click
    /// chooses it. `shift`: how far the table is scrolled sideways, and how many columns stay where they are.
    fn totals_row(&mut self, ui: &mut Ui, t: &Theme, r: Rect, shift: (f32, usize), cols: &[Col], infos: &[(InfoKind, f32)], now: &Now) {
        ui.painter().rect_filled(r, t.round_small(), mix(t.c.main, t.c.raised, 0.7));
        let few = self.selected.len() > 1;
        let of: Json = self.opts().raw("totals-of").unwrap_or(json!({}));
        let mut x = r.min.x - shift.0;
        let old = ui.clip_rect();
        let still = cols.iter().take(shift.1).map(|c| c.wide).sum::<f32>();
        for (n, c) in cols.iter().enumerate() {
            let q = Rect::from_min_size(pos2(if n < shift.1 { x + shift.0 } else { x }, r.min.y), vec2(c.wide, r.height()));
            x += c.wide;
            let clip = if n >= shift.1 { r.with_min_x(r.min.x + still) } else { r };
            if q.max.x < clip.min.x || q.min.x > clip.max.x {
                continue;
            }
            ui.set_clip_rect(clip.intersect(old));
            if n == 0 {
                let count = if few { format!("{} selected", self.selected.len()) } else { format!("{} in all", self.total()) };
                icons::paint(ui.painter(), pos2(q.min.x + 14.0, q.center().y), "sigma", t.size.small * 1.2, t.c.muted);
                text(ui, q.with_min_x(q.min.x + 26.0), &count, t.small(), t.c.text_2, false);
                continue;
            }
            let k = &infos[n - 1].0;
            let numbers = is_number(k);
            let mut how = of[&c.name].as_str().map_or(if numbers { "sum" } else { "" }, |s| crate::options::SUMS.iter().find(|x| x.0 == s).map_or("", |x| x.0)).to_string();
            let said = self.total_of(k, &how, now);
            let resp = ui.interact(q.shrink2(vec2(2.0, 1.0)), ui.scope_id().with(("total", &c.name)), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(q, t.round_small(), t.c.hover);
            }
            let name = crate::options::SUMS.iter().find(|s| s.0 == how).map_or("", |s| s.2);
            // The name of what it is stands before it if there is room.
            let long = metalcore::draw::line(ui, &format!("{name}  {said}"), t.small(), t.c.text, 400.0).size().x;
            text(ui, q.shrink2(vec2(5.0, 0.0)), &if said.is_empty() { String::new() } else if long < q.width() - 12.0 { format!("{name}  {said}") } else { said.clone() }, t.small(), t.c.text, true);
            let mut new = None;
            pop::menu(&resp, |ui| {
                pop::menu_title(ui, &c.title);
                if pop::menu_check(ui, how.is_empty(), "Nothing", "").clicked() { new = Some("") }
                for (n, _, title) in crate::options::SUMS.iter().filter(|s| numbers || s.0 == "count") {
                    if pop::menu_check(ui, how == *n, title, "").clicked() { new = Some(n) }
                }
            });
            resp.tip(if name.is_empty() { format!("{}: a click chooses what is worked out", c.title) } else { format!("{name} of {}{}", c.title, if few { ", of what is selected" } else { "" }) });
            if let Some(s) = new {
                how = s.into();
                let mut of = of.clone();
                of[&c.name] = json!(how);
                self.set_option("totals-of", of);
            }
        }
        ui.set_clip_rect(old);
    }

    /// What stands below a column.
    pub(crate) fn total_of(&mut self, k: &InfoKind, how: &str, now: &Now) -> String {
        if how.is_empty() {
            return String::new();
        }
        let key = (self.finds, self.selected.len(), self.selected.iter().map(|s| s.bytes().map(|b| b as usize).sum::<usize>()).sum());
        if self.totals.key != key {
            self.totals = Totals { key, ..Default::default() };
        }
        let one = (k.name.clone(), how.to_string());
        if let Some(s) = self.totals.said.get(&one) {
            return s.clone();
        }
        let (v, have) = if self.selected.len() > 1 {
            let mut l: Vec<Item> = self.selected.iter().filter_map(|id| self.source.get(id)).collect();
            if how == "sum" && k.shown == Shown::Size {
                l = not_twice(l);
            }
            (l.iter().filter_map(|i| i.number(&k.name)).collect(), l.iter().filter(|i| i.get(&k.name) != Json::Null).count())
        } else {
            self.found.as_ref().map_or((vec![], 0), |f| f.numbers(&k.name, how == "sum"))
        };
        let s = if how == "count" {
            have.to_string()
        } else {
            sum_up(how, &v).map_or(String::new(), |n| if k.shown == Shown::Stars { metalcore::number::write((n * 10.0).round() / 10.0, 0.1) } else { k.say(&json!(n), now) })
        };
        self.totals.said.insert(one, s.clone());
        s
    }
}

#[cfg(test)]
mod tests {
    use super::{not_twice, sum_up};
    use umodo_sdk::explore::Item;

    #[test]
    fn what_is_in_a_folder_counts_with_it() {
        let thing = |id: &str, folder: bool| {
            let (at, name) = id.rsplit_once('/').unwrap();
            Item { folder, ..Item::new("file", id, name, "file").at(at) }
        };
        let l = vec![thing("C:/Work", true), thing("C:/Work/Plans/a.txt", false), thing("C:/Work/Plans", true), thing("C:/Workshop/b.txt", false), thing("C:/c.txt", false)];
        assert_eq!(not_twice(l).iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["C:/Work", "C:/Workshop/b.txt", "C:/c.txt"]);
    }

    #[test]
    fn one_out_of_many() {
        let v = [4.0, 1.0, 3.0, 8.0];
        let l: Vec<_> = ["sum", "count", "average", "median", "lowest", "highest"].iter().map(|h| sum_up(h, &v).unwrap()).collect();
        assert_eq!(l, [16.0, 4.0, 4.0, 3.5, 1.0, 8.0]);
        assert_eq!((sum_up("sum", &[]), sum_up("count", &[])), (None, Some(0.0)));
    }
}
