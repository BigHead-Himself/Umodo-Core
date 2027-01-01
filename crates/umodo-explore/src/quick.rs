//! Quick filters: searches with a name that hide things as long as they are on, without taking room in the search bar.

use crate::explorer::{Did, Explorer};
use egui::{ScrollArea, Ui};
use metalcore::pop::{self, Ended};
use metalcore::{Btn, Field, Metal, Pop, flow, pick, seg, th};
use serde_json::Value as Json;
use umodo_formats::types::info::Filter;
use umodo_host::Cx;

#[derive(Default)]
pub(crate) struct Quick {
    find: String,
    /// The one that is changed: its number, and how it is now.
    edit: Option<(usize, Filter, bool)>,
}

impl Explorer {
    pub(crate) fn quick_pop(&mut self, ui: &mut Ui, cx: &mut Cx) {
        const WIDE: f32 = 430.0;
        let mut quick = std::mem::take(&mut self.quick);
        let p = Pop::long(("quick", ui.scope_id()), "funnel", "Quick Filters").at(Explorer::pop_at(ui.max_rect(), WIDE)).wide(WIDE).confirm(None).show(ui.ctx(), |ui| {
            let t = th(ui);
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 7.0);
            let find = self.ask.find.trim().to_string();
            ui.horizontal(|ui| {
                let b = Btn::new("Save search as filter").icon("plus");
                let w = ui.available_width() - b.needs(ui) - 4.0;
                Field::new(&mut quick.find).icon("search").faint("Search filters").clear().wide(w).show(ui);
                let tip = if find.is_empty() { "The search bar is empty: there is nothing to save" } else { "What is in the search bar becomes a filter with a name, and leaves the search bar" };
                if ui.add_enabled(!find.is_empty(), b.tip(tip)).clicked() {
                    let mut l = self.shelf.borrow().filters.clone();
                    let name = free_name(&l, &find.chars().take(40).collect::<String>());
                    let f = Filter { filter: name.clone(), find: Some(find.clone()), ..Default::default() };
                    l.push(f.clone());
                    quick.edit = Some((l.len() - 1, f, true));
                    quick.find.clear();
                    self.shelf.borrow_mut().set_filters(l);
                    self.note();
                    self.ask.find.clear();
                    self.on.insert(name);
                    self.note();
                    self.did.push(Did::Changed);
                }
            });
            let l = self.shelf.borrow().filters.clone();
            let words: Vec<String> = quick.find.to_lowercase().split_whitespace().map(String::from).collect();
            let seen: Vec<usize> = (0..l.len()).filter(|n| { let s = format!("{} {}", l[*n].filter, l[*n].find.as_deref().unwrap_or("")).to_lowercase(); words.iter().all(|w| s.contains(w.as_str())) }).collect();
            if seen.is_empty() {
                ui.vertical_centered(|ui| ui.faint(if l.is_empty() { "No filters yet. Type a search, and save it here." } else { "No filters found" }));
            } else {
                let mut kill = None;
                let mut put = None;
                ScrollArea::vertical().max_height(260.0).auto_shrink([false, true]).show(ui, |ui| {
                    let btn = |n: usize| Btn::new(l[n].filter.as_str()).icon(l[n].icon.clone().unwrap_or("funnel".into()));
                    let needs: Vec<(f32, bool)> = seen.iter().map(|n| (btn(*n).needs(ui).min(300.0), true)).collect();
                    flow::bricks(ui, "filters", &needs, usize::MAX, |ui, k, w| {
                        let n = seen[k];
                        let name = &l[n].filter;
                        let on = self.on.contains(name);
                        let r = ui.add(btn(n).on(on).wide(w).tip(format!("{}\nA right click renames, edits or deletes it", l[n].find.as_deref().unwrap_or(""))));
                        if r.clicked() {
                            if on { self.on.remove(name); } else { self.on.insert(name.clone()); }
                            self.did.push(Did::Changed);
                        }
                        pop::context_menu(&r, |ui| {
                            pop::menu_title(ui, name);
                            if pop::menu_item(ui, "pencil", "Rename or edit", "").clicked() {
                                quick.edit = Some((n, l[n].clone(), true));
                            }
                            if n > 0 && pop::menu_item(ui, "arrow-left", "Further to the front", "").clicked() {
                                put = Some((n, n - 1));
                            }
                            if n + 1 < l.len() && pop::menu_item(ui, "arrow-right", "Further to the end", "").clicked() {
                                put = Some((n, n + 1));
                            }
                            if pop::menu_item(ui, "arrow-up-to-line", "Write it into the search bar", "").clicked() {
                                self.on.remove(name);
                                self.ask.find = format!("{} {}", self.ask.find.trim(), l[n].find.as_deref().unwrap_or("")).trim().to_string();
                                self.did.push(Did::Changed);
                            }
                            pop::menu_line(ui);
                            if pop::menu_danger(ui, "trash-2", "Delete", "").clicked() {
                                kill = Some(n);
                            }
                        });
                    });
                });
                if let Some((a, b)) = put {
                    let mut l = l.clone();
                    l.swap(a, b);
                    self.shelf.borrow_mut().set_filters(l);
                }
                if let Some(n) = kill {
                    let mut l = l.clone();
                    let f = l.remove(n);
                    self.on.remove(&f.filter);
                    quick.edit = None;
                    self.shelf.borrow_mut().set_filters(l);
                    self.did.push(Did::Changed);
                    cx.undo_toast("trash-2", format!("\"{}\" deleted", f.filter), "seek-undo", Json::Null);
                }
            }
            if let Some((n, mut f, mut fresh)) = quick.edit.take() {
                let (mut done, mut left) = (false, false);
                seg().badge("pencil", "Rename or edit").show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        if let Some(i) = pick::icon_button(ui, "filter-icon", f.icon.as_deref().unwrap_or("funnel"), "", &["funnel".into(), "star".into(), "tag".into(), "clock".into(), "eye".into()]) {
                            f.icon = Some(i);
                        }
                        let w = ui.available_width();
                        let e = Field::new(&mut f.filter).faint("Name").wide(w).focus(fresh).show(ui);
                        fresh &= !e.has_focus();
                        done |= e.entered;
                    });
                    let mut find = f.find.clone().unwrap_or_default();
                    let w = ui.available_width();
                    let e = Field::new(&mut find).icon("search").faint("What has to be found").wide(w).font(t.mono()).show(ui);
                    done |= e.entered;
                    f.find = Some(find);
                    flow::middle(ui, |ui| {
                        done |= ui.add(Btn::new("Save").icon("check").main()).clicked();
                        left |= ui.add(Btn::new("Cancel").icon("x")).clicked();
                    });
                });
                let good = !f.filter.trim().is_empty() && f.find.as_ref().is_some_and(|s| !s.trim().is_empty());
                if done && good {
                    let mut l = self.shelf.borrow().filters.clone();
                    if let Some(x) = l.get(n).cloned() {
                        let others: Vec<Filter> = l.iter().enumerate().filter(|o| o.0 != n).map(|o| o.1.clone()).collect();
                        f.filter = free_name(&others, f.filter.trim());
                        if self.on.remove(&x.filter) {
                            self.on.insert(f.filter.clone());
                        }
                        l[n] = f;
                        self.shelf.borrow_mut().set_filters(l);
                        self.did.push(Did::Changed);
                    }
                } else if !left {
                    quick.edit = Some((n, f, fresh));
                }
            }
            flow::middle(ui, |ui| {
                let (text, icon, tip) = if self.any { ("Match any of them", "merge", "One filter that fits is enough") } else { ("Match all of them", "list-checks", "Every filter that is on has to fit") };
                if ui.add(Btn::new(text).icon(icon).on(self.any).tip(tip)).clicked() {
                    self.any = !self.any;
                    self.did.push(Did::Changed);
                }
            });
        });
        // Esc first leaves what is being changed.
        if p.ended == Some(Ended::Left) && quick.edit.is_none() {
            self.pop = None;
            quick.find.clear();
        } else if p.ended.is_some() {
            quick.edit = None;
        }
        self.quick = quick;
    }
}

/// A name that no other filter has.
fn free_name(l: &[Filter], name: &str) -> String {
    (1..).map(|n| if n == 1 { name.to_string() } else { format!("{name} {n}") }).find(|s| !l.iter().any(|f| f.filter == *s)).unwrap()
}
