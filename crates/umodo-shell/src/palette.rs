//! The command palette, and the sheet of hotkeys: both list what can be done where the mouse is.

use crate::keys;
use crate::shell::Shell;
use egui::{Align2, Area, Color32, Id, Key, Modifiers, Order, Pos2, Rect, Sense, TextFormat, Ui, pos2, text::LayoutJob, vec2};
use metalcore::widgets::pop;
use metalcore::{Btn, Field, Theme, icons, th};
use std::collections::BTreeMap;
use umodo_sdk::*;

#[derive(Clone, Debug, Default)]
pub struct Palette {
    /// The sheet of hotkeys rather than the palette.
    pub sheet: bool,
    pub text: String,
    pub at: usize,
    /// It was opened just now.
    pub fresh: bool,
    /// Only what works where the mouse was when it was opened.
    pub here: bool,
    /// The area that commands are about.
    pub area: Option<Area_>,
    /// It scrolls to the line that was chosen with the keys.
    pub follow: bool,
}

type Area_ = umodo_sdk::Area;

/// Something that can be done.
#[derive(Clone, Debug)]
pub struct Entry {
    pub app: String,
    pub app_title: String,
    pub command: String,
    pub title: String,
    pub icon: String,
    pub about: String,
    pub group: String,
    pub keys: Vec<String>,
    /// It works here and now.
    pub here: bool,
}

/// How well a text fits what was typed: every word has to be in it, at the start of a word if it can be. Lower is better.
pub fn fits(text: &str, typed: &str) -> Option<usize> {
    let low = text.to_lowercase();
    let mut out = 0;
    for w in typed.to_lowercase().split_whitespace() {
        let at = low.find(w)?;
        let start = low.match_indices(w).any(|(i, _)| i == 0 || low[..i].ends_with([' ', '-', '(', '/']));
        out += at + if start { 0 } else { 40 };
    }
    Some(out)
}

/// A text with what was typed in another color.
pub fn marked(t: &Theme, text: &str, typed: &str, font: egui::FontId, c: Color32) -> LayoutJob {
    let low = text.to_lowercase();
    let mut lit = vec![false; text.len()];
    if low.len() == text.len() {
        for w in typed.to_lowercase().split_whitespace() {
            if let Some(i) = low.find(w) {
                lit[i..i + w.len()].iter_mut().for_each(|x| *x = true);
            }
        }
    }
    let mut job = LayoutJob::default();
    let mut from = 0;
    let bounds: Vec<usize> = text.char_indices().map(|x| x.0).chain([text.len()]).collect();
    for n in 1..bounds.len() {
        let (i, last) = (bounds[n], bounds[n] == text.len());
        if last || lit[i] != lit[from] {
            job.append(&text[from..i], 0.0, TextFormat { font_id: font.clone(), color: if lit[from] { t.c.accent_light } else { c }, ..Default::default() });
            from = i;
        }
    }
    job
}

impl Shell {
    pub fn open_palette(&mut self, win: Win, sheet: bool) {
        let area = self.window(win).and_then(|w| w.now().focus.and_then(|s| w.now().inner.get(&s))).map(|i| i.now().area);
        // It may not have been drawn yet.
        if self.window(win).is_some() {
            let l = self.live.entry(win).or_default();
            let same = l.palette.as_ref().is_some_and(|p| p.sheet == sheet);
            l.palette = (!same).then(|| Palette { sheet, fresh: true, here: true, area, ..Default::default() });
        }
    }

    /// Everything that can be done: the app's own commands first, then those of the windows.
    pub fn entries(&self, win: Win, area: Option<Area_>) -> Vec<Entry> {
        let mut out = vec![];
        let held = self.contexts(win);
        let tab = area.and_then(|a| self.windows.iter().flat_map(|w| &w.works).flat_map(|k| k.tabs()).find(|t| t.area == a));
        let mut add = |m: &Manifest, name: &str, kind: &str| {
            for c in &m.commands {
                if !c.area.is_empty() && c.area != kind {
                    continue;
                }
                let own: Vec<&keys::Hot> = self.hot.iter().filter(|h| h.app == name && h.command == c.name && h.args == Args::default()).collect();
                let here = c.when.iter().all(|x| held.contains(&if x.contains(':') { x.clone() } else { format!("{}:{x}", m.name) }));
                out.push(Entry {
                    app: name.into(),
                    app_title: m.title.clone(),
                    command: c.name.clone(),
                    title: c.title.clone(),
                    icon: c.icon.clone(),
                    about: c.about.clone(),
                    group: if c.group.is_empty() { m.title.clone() } else { c.group.clone() },
                    // This one is a key held with another, and none of the usual ones.
                    keys: if c.name == "cheat-sheet" { vec!["Esc+Alt".into()] } else { own.iter().map(|h| keys::shown(&h.keys)).collect() },
                    here: here && !c.quiet,
                });
            }
        };
        if let Some(t) = tab {
            if let Some(k) = self.apps.known.get(&t.app) {
                add(&k.manifest, &t.app, &t.kind);
            }
        }
        add(&crate::commands::manifest(), "", "");
        out
    }
}

/// Shows it, over everything else of the window.
pub fn show(s: &Shell, ui: &mut Ui, win: Win, all: Rect) {
    let Some(p) = s.live.get(&win).and_then(|l| l.palette.clone()) else { return };
    let ctx = ui.ctx().clone();
    let t = th(ui);
    let mut new = p.clone();
    new.follow = false;
    let wide = if p.sheet { (all.width() - 60.0).min(980.0) } else { (all.width() - 40.0).min(560.0) };
    let high = if p.sheet { (all.height() - 90.0).min(720.0) } else { (all.height() - 90.0).min(430.0) };
    let mut run: Option<Entry> = None;
    let mut done = false;
    let (up, down, enter, esc) = ctx.input_mut(|i| (i.consume_key(Modifiers::NONE, Key::ArrowUp), i.consume_key(Modifiers::NONE, Key::ArrowDown), i.consume_key(Modifiers::NONE, Key::Enter), i.consume_key(Modifiers::NONE, Key::Escape)));
    let mut list = s.entries(win, p.area);
    if p.sheet {
        list.retain(|e| !e.keys.is_empty());
    } else {
        list.retain(|e| e.here);
    }
    if !p.text.is_empty() {
        let mut ranked: Vec<(usize, Entry)> = list.into_iter().filter_map(|e| fits(&format!("{} {} {}", e.title, e.group, e.keys.join(" ")), &p.text).map(|n| (n, e))).collect();
        if !p.sheet {
            ranked.sort_by_key(|x| x.0);
        }
        list = ranked.into_iter().map(|x| x.1).collect();
    } else if !p.sheet {
        // What was used last comes first.
        list.sort_by_key(|e| s.recent.iter().rev().position(|r| *r == (e.app.clone(), e.command.clone())).unwrap_or(usize::MAX));
    }
    let r = Area::new(Id::unique(("palette", win))).order(Order::Foreground).fixed_pos(pos2(all.center().x - wide / 2.0, all.min.y + 44.0)).show(&ctx, |ui| {
        pop::frame(&t).show(ui, |ui| {
            ui.set_width(wide);
            ui.horizontal(|ui| {
                let more = if p.sheet { 128.0 } else { 0.0 };
                let f = Field::new(&mut new.text).faint(if p.sheet { "Find a hotkey" } else { "What do you want to do?" }).icon("search").id(Id::unique("palette")).wide(wide - more).focus(p.fresh).show(ui);
                // The first time that something is shown, it is only measured: the keyboard comes with the next frame.
                new.fresh = p.fresh && !f.response.has_focus();
                if f.response.changed() {
                    new.at = 0;
                }
                if p.sheet {
                    if ui.add(Btn::new("Works here").on(p.here).tip("Only what works right now, where the mouse was")).clicked() {
                        new.here = !p.here;
                    }
                    if ui.add(Btn::new("").icon("x").flat().tip("Close (Esc)")).clicked() {
                        done = true;
                    }
                }
            });
            ui.add_space(6.0);
            if p.sheet {
                sheet(ui, &t, &list, &p, wide, high);
            } else {
                if list.is_empty() {
                    metalcore::show::nothing(ui, "search", "Nothing is called that", "Try another word.");
                }
                new.at = new.at.min(list.len().saturating_sub(1));
                if down {
                    new.at = (new.at + 1) % list.len().max(1);
                    new.follow = true;
                }
                if up {
                    new.at = (new.at + list.len().max(1) - 1) % list.len().max(1);
                    new.follow = true;
                }
                if enter {
                    run = list.get(new.at).cloned();
                }
                egui::ScrollArea::vertical().max_height(high).auto_shrink([false, true]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    for (n, e) in list.iter().enumerate() {
                        let resp = line(ui, &t, e, &p.text, n == new.at);
                        if resp.hovered() && ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
                            new.at = n;
                        }
                        if resp.clicked() {
                            run = Some(e.clone());
                        }
                        if n == new.at && new.follow {
                            resp.scroll_to_me(None);
                        }
                    }
                });
            }
        });
    });
    let outside = ctx.input(|i| i.pointer.any_pressed()) && !p.fresh && !r.response.rect.contains(ctx.input(|i| i.pointer.latest_pos()).unwrap_or(Pos2::ZERO));
    done |= outside || esc || run.is_some();
    s.later(move |s| {
        if let Some(l) = s.live.get_mut(&win) {
            l.palette = (!done).then_some(new);
        }
        if let Some(e) = run {
            s.recent.retain(|r| *r != (e.app.clone(), e.command.clone()));
            s.recent.push((e.app.clone(), e.command.clone()));
            s.run(&e.app, &e.command, Args::default(), p.area);
        }
    });
}

fn line(ui: &mut Ui, t: &Theme, e: &Entry, typed: &str, on: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 27.0), Sense::click());
    if !ui.is_rect_visible(r) {
        return resp;
    }
    let p = ui.painter();
    if on {
        p.rect_filled(r, t.round(), metalcore::theme::mix(t.c.raised_2, t.c.accent, 0.22));
    }
    icons::paint(p, r.left_center() + vec2(15.0, 0.0), &e.icon, 15.0, if on { t.c.text_strong } else { t.c.text_2 });
    let g = ui.painter().layout_job(marked(t, &e.title, typed, t.font(), if on { t.c.text_strong } else { t.c.text }));
    let after = r.min.x + 32.0 + g.size().x + 10.0;
    p.galley(pos2(r.min.x + 32.0, r.center().y - g.size().y / 2.0), g, t.c.text);
    let mut right = r.max.x - 8.0;
    if let Some(k) = e.keys.first() {
        let at = p.text(pos2(right, r.center().y), Align2::RIGHT_CENTER, k, t.small(), t.c.muted);
        right = at.min.x - 12.0;
    }
    let what = if e.app.is_empty() { &e.group } else { &e.app_title };
    if after + 60.0 < right {
        let at = p.with_clip_rect(Rect::from_min_max(pos2(after, r.min.y), pos2(right, r.max.y))).text(pos2(right, r.center().y), Align2::RIGHT_CENTER, what, t.small(), t.c.faint);
        right = at.min.x - 14.0;
    }
    // What it does stands beside it. A tooltip, which covers the next lines, says it only where there is no room.
    let mut cut = !e.about.is_empty();
    if cut && after + 60.0 < right {
        let g = metalcore::draw::line(ui, &e.about, t.small(), t.c.muted, right - after);
        cut = g.elided;
        metalcore::draw::put(ui.painter(), r.with_min_x(after + 2.0), g, t.c.muted);
    }
    if cut { metalcore::Tips::tip(resp, &e.about) } else { resp }
}

/// The hotkeys by the folders that they are in, in columns.
fn sheet(ui: &mut Ui, t: &Theme, list: &[Entry], p: &Palette, wide: f32, high: f32) {
    let mut groups: Vec<(String, Vec<&Entry>)> = vec![];
    let mut at: BTreeMap<String, usize> = BTreeMap::new();
    for e in list.iter().filter(|e| e.here || !p.here) {
        let n = *at.entry(e.group.clone()).or_insert_with(|| {
            groups.push((e.group.clone(), vec![]));
            groups.len() - 1
        });
        groups[n].1.push(e);
    }
    if groups.is_empty() {
        metalcore::show::nothing(ui, "keyboard", "No hotkeys", "Nothing here has one that fits.");
        return;
    }
    let columns = (wide / 300.0).floor().max(1.0) as usize;
    let gap = 12.0;
    // What scrolls it has room at the right.
    let w = (wide - 12.0 - gap * (columns as f32 - 1.0)) / columns as f32;
    egui::ScrollArea::vertical().max_height(high).auto_shrink([false, true]).show(ui, |ui| {
        // Each group goes into the column that is shortest so far.
        let from = ui.cursor().min;
        let mut ends = vec![from.y; columns];
        for (name, all) in &groups {
            let c = (0..columns).min_by(|a, b| ends[*a].total_cmp(&ends[*b])).unwrap();
            let x = from.x + c as f32 * (w + gap);
            let mut one = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(pos2(x, ends[c]), vec2(w, 4000.0))));
            one.spacing_mut().item_spacing.y = 2.0;
            one.add(egui::Label::new(egui::RichText::new(name).font(t.strong()).color(t.c.accent_light)).selectable(false));
            for e in all {
                let (r, resp) = one.allocate_exact_size(vec2(w, 21.0), Sense::hover());
                let pt = one.painter();
                if resp.hovered() {
                    pt.rect_filled(r, t.round_small(), t.c.row_hover);
                }
                let mut right = r.max.x - 2.0;
                for k in e.keys.iter().rev() {
                    for cap in k.split('+').rev() {
                        let g = pt.layout_no_wrap(cap.to_string(), t.small(), t.c.text);
                        let b = Rect::from_min_max(pos2(right - g.size().x.max(8.0) - 8.0, r.min.y + 2.0), pos2(right, r.max.y - 2.0));
                        pt.rect(b, t.round_small(), t.c.raised_2, egui::Stroke::new(1.0, t.c.border_strong), egui::StrokeKind::Inside);
                        pt.galley(b.center() - g.size() / 2.0, g, t.c.text);
                        right = b.min.x - 3.0;
                    }
                    right -= 5.0;
                }
                let g = pt.layout_job(marked(t, &e.title, &p.text, t.font(), if e.here { t.c.text } else { t.c.faint }));
                pt.with_clip_rect(Rect::from_min_max(r.min, pos2(right, r.max.y)).intersect(pt.clip_rect())).galley(pos2(r.min.x + 4.0, r.center().y - g.size().y / 2.0), g, t.c.text);
                if !e.about.is_empty() {
                    metalcore::Tips::tip(resp, &e.about);
                }
            }
            ends[c] = one.min_rect().max.y + 14.0;
        }
        ui.allocate_space(vec2(wide, ends.iter().fold(from.y, |a, b| a.max(*b)) - from.y));
    });
}

#[cfg(test)]
mod tests {
    use super::fits;

    #[test]
    fn what_starts_with_the_words_comes_first() {
        assert!(fits("New app tab", "new tab").is_some());
        assert!(fits("New app tab", "window").is_none());
        assert!(fits("Tab bar", "tab").unwrap() < fits("New app tab", "tab").unwrap());
        assert!(fits("Show tabs", "ab").unwrap() > fits("About", "ab").unwrap());
    }
}
