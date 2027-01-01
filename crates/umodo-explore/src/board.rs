//! Things as cards in columns, one for each value; and things along time, with a lane for each value.

use crate::explorer::{Did, Explorer};
use umodo_sdk::explore::{InfoKind, Item, Shown, local_now, local_us};
use crate::source::{Group, plain};
use crate::table::Later;
use crate::views::{Same, Style, hue_of};
use egui::{Rect, Response, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};
use metalcore::draw::{line, put};
use metalcore::theme::mix;
use metalcore::{Lane, LaneDid, Lanes, Span, Theme, Tips, icons, pop};
use serde_json::{Value as Json, json};
use umodo_formats::query::natural;
use umodo_formats::time::Now;
use umodo_formats::types::info::ViewKind;
use umodo_host::{Carry, Cx, How};

/// A column, or a cell of it: the group, and what is in it in each row of columns.
struct Column {
    title: String,
    value: Json,
    count: usize,
    hue: Option<f32>,
    parts: Vec<Group>,
    /// With more things than that it turns red. 0: there can be any number. The second: somebody has said it for this one.
    most: (usize, bool),
}

impl Column {
    fn is_full(&self) -> bool {
        self.most.0 > 0 && self.count > self.most.0
    }
}

/// How many things a column may hold, as its menu offers it.
const MOST: &[usize] = &[1, 2, 3, 4, 5, 6, 8, 10, 12, 15, 20, 30, 50];

const GAP: f32 = 6.0;

impl Explorer {
    pub(crate) fn board(&mut self, ui: &mut Ui, cx: &mut Cx, t: &Theme, now: &Now) {
        let o = self.opts();
        let kind = self.group_info(0);
        let mut groups: Vec<Group> = self.found.as_ref().unwrap().groups().to_vec();
        // All values of a choice have a column, also those that nothing has.
        if let Some(Shown::Choice(all)) = kind.as_ref().map(|k| &k.shown) {
            let mut l: Vec<Group> = all.iter().filter_map(|c| groups.iter().find(|g| plain(&g.value) == c.0).cloned().or_else(|| o.on("empty").then(|| Group { title: c.1.clone(), value: json!(c.0), ..Default::default() }))).collect();
            l.extend(groups.into_iter().filter(|g| !all.iter().any(|c| c.0 == plain(&g.value))));
            groups = l;
        }
        match o.word("order").as_str() {
            "most" => groups.sort_by_key(|g| std::cmp::Reverse(g.count)),
            "name" => groups.sort_by(|a, b| natural(&a.title.to_lowercase(), &b.title.to_lowercase())),
            "hand" => {
                let l: Vec<String> = o.raw("hand").and_then(|j| serde_json::from_value(j).ok()).unwrap_or_default();
                groups.sort_by_key(|g| l.iter().position(|v| *v == plain(&g.value)).unwrap_or(usize::MAX));
            }
            _ => {}
        }
        let own = o.raw("limits").unwrap_or_default();
        let columns: Vec<Column> = groups.into_iter().map(|g| {
            let hue = kind.as_ref().and_then(|k| match &k.shown { Shown::Choice(l) => l.iter().find(|c| c.0 == plain(&g.value)).and_then(|c| c.3), _ => Some(hue_of(&g.title)) });
            Column { title: if g.title.is_empty() { "None".into() } else { g.title.clone() }, hue, value: g.value.clone(), count: g.count, most: own[plain(&g.value).as_str()].as_u64().map_or((o.num("most") as usize, false), |n| (n as usize, true)), parts: if g.groups.is_empty() { vec![Group { title: String::new(), ..g }] } else { g.groups } }
        }).collect();
        // A second level of groups makes a row of columns for each of its values.
        let mut rows: Vec<String> = vec![];
        for g in columns.iter().flat_map(|c| &c.parts) {
            if !rows.contains(&g.title) {
                rows.push(g.title.clone());
            }
        }
        let several = self.view().group.len() > 1;
        let room = ui.available_width() - 2.0;
        let n = columns.len().max(1) as f32;
        let least = (self.size() * 1.6 + 40.0).clamp(150.0, 420.0).min(room);
        let w = ((room + GAP) / n - GAP).clamp(least, least * 1.7).floor();
        let all = n * (w + GAP) - GAP;
        self.lay = Default::default();
        let mut same = Same { style: Style::Card, kind: ViewKind::Board, size: self.size(), names: false, ..Default::default() };
        let shown = self.columns();
        same.cols = shown.into_iter().filter(|(k, _)| kind.as_ref().is_none_or(|x| x.name != k.name)).collect();
        same.tint = o.info("color").and_then(|n| self.source.infos(&self.ask.kind).into_iter().find(|k| k.name == n));
        let mut later: Later = vec![];
        // The bar to scroll with lies below the columns, not on them.
        let bar = if all > room { ui.spacing().scroll.bar_width + 4.0 } else { 0.0 };
        let high = ui.available_height() - 4.0 - bar;
        ScrollArea::horizontal().id_salt("board").auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let top = ui.available_rect_before_wrap().min + vec2(((room - all) / 2.0).max(0.0).floor(), 0.0);
            ui.allocate_space(vec2(all.max(room), high));
            let column = |k: usize| Rect::from_min_size(pos2(top.x + k as f32 * (w + GAP), top.y), vec2(w, high));
            let head = t.row() * 1.15;
            for (k, c) in columns.iter().enumerate() {
                let r = column(k);
                // Also in a picture that is drawn once more, so that all of them find out at once how large they are.
                if !ui.clip_rect().intersects(r) {
                    continue;
                }
                let resp = ui.interact(r, ui.scope_id().with(("column", &c.title)), Sense::click());
                let into = cx.over(&resp, &["items"]).is_some() && kind.as_ref().is_some_and(|k| k.edit);
                let full = c.is_full();
                ui.painter().rect(r, t.round(), mix(t.c.panel, t.c.inset, 0.5), Stroke::new(if into { 2.0 } else { 1.0 }, if into { t.c.accent } else if full { t.c.danger } else { t.c.border }), StrokeKind::Inside);
                let h = self.column_head(ui, t, Rect::from_min_size(r.min, vec2(w, head)).shrink(1.0), c, kind.as_ref());
                let put = |a: usize, b: usize| -> Box<dyn FnOnce(&mut Explorer)> {
                    let mut l: Vec<String> = columns.iter().map(|c| plain(&c.value)).collect();
                    let x = l.remove(a);
                    l.insert(b, x);
                    Box::new(move |e| { e.set_option("hand", json!(l)); e.set_option("order", json!("hand")); })
                };
                self.board_menu(&h, c, (k > 0).then(|| put(k, k - 1)), (k + 1 < columns.len()).then(|| put(k, k + 1)), &mut later);
                if h.dragged() && let Some(p) = h.interact_pointer_pos() {
                    ui.painter().rect_stroke(r, t.round(), Stroke::new(2.0, t.c.accent), StrokeKind::Inside);
                    if let Some(to) = (0..columns.len()).find(|n| column(*n).x_range().contains(p.x)).filter(|n| *n != k) {
                        later.push(put(k, to));
                    }
                }
                if let (Some(l), Some(k)) = (cx.dropped(&resp, &["items"]), &kind) && k.edit {
                    self.did.push(Did::Set(l.items, k.name.clone(), c.value.clone()));
                }
                self.ground_menu(&resp);
                if !several {
                    let inner = Rect::from_min_max(pos2(r.min.x + 2.0, r.min.y + head + 2.0), r.max - vec2(2.0, 3.0));
                    ui.scope_builder(UiBuilder::new().id_salt(("cards", &c.title)).max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
                        metalcore::pan::inside(ui, ScrollArea::vertical().auto_shrink(false)).show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            self.cards_in(ui, cx, t, now, &same, &c.parts[0], inner.width() - 2.0);
                        });
                    });
                }
            }
            if several {
                let inner = Rect::from_min_max(pos2(top.x, top.y + head + 3.0), pos2(top.x + all, top.y + high - 3.0));
                ui.scope_builder(UiBuilder::new().id_salt("rows").max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
                    metalcore::pan::inside(ui, ScrollArea::vertical().auto_shrink(false)).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for title in &rows {
                            let count: usize = columns.iter().flat_map(|c| &c.parts).filter(|g| g.title == *title).map(|g| g.count).sum();
                            let value = columns.iter().flat_map(|c| &c.parts).find(|g| g.title == *title).map_or(Json::Null, |g| g.value.clone());
                            let (q, _) = ui.allocate_exact_size(vec2(all, t.row() * 1.15), Sense::hover());
                            let key = format!("row/{title}");
                            let open = !self.turned.contains(&key);
                            self.group_head(ui, cx, t, q, 1, title, &value, count, &key, open);
                            if !open {
                                continue;
                            }
                            let from = ui.next_widget_position();
                            let mut low = from.y;
                            for (k, c) in columns.iter().enumerate() {
                                let Some(g) = c.parts.iter().find(|g| g.title == *title) else { continue };
                                let place = Rect::from_min_size(pos2(column(k).min.x + 2.0, from.y), vec2(w - 4.0, 4000.0));
                                let mut one = ui.new_child(UiBuilder::new().id_salt(("cell", k, title)).max_rect(place).layout(egui::Layout::top_down(egui::Align::Min)));
                                one.spacing_mut().item_spacing.y = 0.0;
                                self.cards_in(&mut one, cx, t, now, &same, g, w - 6.0);
                                low = low.max(one.min_rect().max.y);
                            }
                            ui.allocate_space(vec2(all, low - from.y + 4.0));
                        }
                    });
                });
            }
        });
        later.into_iter().for_each(|f| f(self));
    }

    /// What can be set for one column: where it is, and how much it should hold at most.
    fn board_menu(&self, h: &Response, c: &Column, left: Option<Box<dyn FnOnce(&mut Explorer)>>, right: Option<Box<dyn FnOnce(&mut Explorer)>>, later: &mut Later) {
        pop::context_menu(h, |ui| {
            pop::menu_title(ui, &c.title);
            for (icon, text, f) in [("arrow-left", "Move left", left), ("arrow-right", "Move right", right)] {
                if ui.add_enabled_ui(f.is_some(), |ui| pop::menu_item(ui, icon, text, "")).inner.clicked() {
                    later.extend(f);
                }
            }
            if !self.opts().is("order", "usual") && pop::menu_item(ui, "list-ordered", "Usual order of the columns", "").clicked() {
                later.push(Box::new(|e| e.set_option("order", json!("usual"))));
            }
            pop::menu_line(ui);
            let mut set = |n: Option<usize>| {
                let v = plain(&c.value);
                later.push(Box::new(move |e| {
                    let mut l = e.opts().raw("limits").and_then(|j| j.as_object().cloned()).unwrap_or_default();
                    match n { Some(n) => { l.insert(v, json!(n)); } None => { l.remove(&v); } }
                    e.set_option("limits", if l.is_empty() { Json::Null } else { json!(l) });
                }));
            };
            pop::submenu(ui, "gauge", "Most in this column", |ui| {
                let all = self.opts().num("most") as usize;
                if pop::menu_check(ui, !c.most.1, &format!("As in all columns: {}", if all > 0 { all.to_string() } else { "any number".into() }), "").clicked() { set(None) }
                pop::menu_line(ui);
                if pop::menu_check(ui, c.most == (0, true), "Any number", "").clicked() { set(Some(0)) }
                for n in MOST {
                    if pop::menu_check(ui, c.most == (*n, true), &n.to_string(), "").clicked() { set(Some(*n)) }
                }
            });
        });
    }

    /// The name of a column in the middle, with its dot and how many things it holds, and a plus that adds one.
    fn column_head(&mut self, ui: &mut Ui, t: &Theme, r: Rect, c: &Column, kind: Option<&InfoKind>) -> Response {
        let color = c.hue.map_or(t.c.muted, |h| t.hue(h));
        let full = c.is_full();
        let grip = ui.interact(r, ui.scope_id().with(("column-head", &c.title)), Sense::click_and_drag());
        metalcore::fingers::held_first(&grip);
        let fill = if full { mix(t.c.raised, t.c.danger, 0.4) } else { mix(t.c.raised, color, 0.3) };
        ui.painter().rect_filled(r, egui::CornerRadius { sw: 0, se: 0, ..t.round() }, if grip.hovered() || grip.dragged() { mix(fill, t.c.text, 0.06) } else { fill });
        let can = self.new.is_some() && kind.is_some_and(|k| k.edit);
        let plus = if can { r.height() } else { 0.0 };
        // "5 / 8": five of at most eight.
        let number = line(ui, &if c.most.0 > 0 { format!("{} / {}", c.count, c.most.0) } else { c.count.to_string() }, t.small(), if full { t.c.danger_text } else { t.c.text_2 }, 60.0);
        let name = line(ui, &c.title, t.strong(), t.c.text_strong, (r.width() - plus * 2.0 - number.size().x - 34.0).max(10.0));
        let long = 14.0 + name.size().x + 7.0 + number.size().x;
        let x = r.center().x - long / 2.0;
        ui.painter().circle_filled(pos2(x + 5.0, r.center().y), 4.2, color);
        let after = x + 14.0 + name.size().x + 7.0;
        put(ui.painter(), r.with_min_x(x + 14.0), name, t.c.text_strong);
        put(ui.painter(), r.with_min_x(after), number, t.c.text_2);
        grip.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &c.title));
        let grip = grip.tip(if full { format!("{}: more than {}, some of it could go elsewhere", c.title, c.most.0) } else { format!("{}: a drag moves the column", c.title) });
        if let (true, Some(k)) = (can, kind) {
            let q = Rect::from_center_size(pos2(r.max.x - r.height() / 2.0 - 1.0, r.center().y), vec2(r.height() - 4.0, r.height() - 4.0));
            let resp = ui.interact(q, ui.scope_id().with(("plus", &c.title)), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(q, t.round_small(), t.c.hover);
            }
            icons::paint(ui.painter(), q.center(), "plus", t.size.text * 1.1, t.c.text_2);
            if resp.tip(format!("Adds one that is \"{}\" from the start", c.title)).clicked() {
                self.did.push(Did::Act("new".into(), vec![Item::default().info(&k.name, c.value.clone())]));
            }
        }
        grip
    }

    #[allow(clippy::too_many_arguments)]
    fn cards_in(&mut self, ui: &mut Ui, cx: &mut Cx, t: &Theme, now: &Now, same: &Same, g: &Group, wide: f32) {
        for k in 0..g.count.min(300) {
            let Some(i) = self.row(g.start + k) else { break };
            let h = t.row() + same.cols.iter().filter(|(k, _)| !i.get(&k.name).is_null()).count() as f32 * t.size.small * 1.55 + 12.0;
            let (r, _) = ui.allocate_exact_size(vec2(wide, h), Sense::hover());
            if ui.is_rect_visible(r) {
                self.one(ui, cx, t, now, same, r, g.start + k, &i);
            }
        }
    }

    // ---- Lanes.

    /// The info that says when something is, or begins.
    pub(crate) fn time_info(&self) -> Option<String> {
        let infos = self.source.infos(&self.ask.kind);
        self.view().x.filter(|x| infos.iter().any(|k| k.name == *x && k.shown == Shown::Time)).or_else(|| infos.into_iter().find(|k| k.shown == Shown::Time).map(|k| k.name))
    }

    pub(crate) fn lanes_view(&mut self, ui: &mut Ui, cx: &mut Cx, t: &Theme, now: &Now) {
        let Some(from) = self.time_info() else {
            metalcore::show::nothing(ui, "chart-gantt", "Lanes need a time", "These things have no info that says when they begin.");
            return;
        };
        let o = self.opts();
        let v = self.view();
        let to = v.y.first().cloned().unwrap_or("duration".into());
        let infos = self.source.infos(&self.ask.kind);
        let color = v.color.as_ref().and_then(|c| infos.iter().find(|k| k.name == *c).cloned());
        let l = self.all(20000);
        let groups = self.found.as_ref().unwrap().groups();
        let span = |i: &Item, n: usize| -> Option<Span> {
            let a = local_us(&i.get(&from), now)?;
            let b = match i.get(&to) {
                Json::Number(n) => a + n.as_f64()? * 1e6,
                Json::Null => a + 60e6,
                j => local_us(&j, now).unwrap_or(a + 60e6),
            };
            let hue = color.as_ref().map_or(i.hue, |c| self.hue_by(c, &i.get(&c.name))).unwrap_or(hue_of(&i.kind));
            Some(Span { id: n as u64, from: a, to: b, text: i.title.clone(), icon: i.icon.clone(), color: t.hue(hue), about: i.text("about").chars().take(160).collect(), faint: i.dim, ..Default::default() })
        };
        let mut lanes: Vec<Lane> = if groups.is_empty() {
            vec![Lane { title: "All".into(), spans: l.iter().enumerate().filter_map(|(n, i)| span(i, n)).collect(), ..Default::default() }]
        } else {
            groups.iter().map(|g| Lane { title: if g.title.is_empty() { "None".into() } else { g.title.clone() }, spans: (g.start..(g.start + g.count).min(l.len())).filter_map(|n| span(&l[n], n)).collect(), ..Default::default() }).collect()
        };
        let ends = lanes.iter().flat_map(|l| &l.spans).fold((f64::MAX, f64::MIN), |(a, b), s| (a.min(s.from), b.max(s.to)));
        if ends.0 > ends.1 {
            metalcore::show::nothing(ui, "chart-gantt", "Nothing here has a time", "");
            return;
        }
        if o.on("free") {
            // The time between the first and the last one of each lane that nothing takes.
            let free = mix(t.c.main, t.c.ok, 0.16);
            for l in &mut lanes {
                l.back = gaps(l.spans.iter().map(|s| (s.from, s.to)).collect()).into_iter().map(|(a, b)| (a, b, free)).collect();
            }
        }
        let room = (ends.1 - ends.0).max(3600e6) * 0.03;
        let all = (ends.0 - room, ends.1 + room);
        let mut view = self.lanes.unwrap_or(all);
        let edit = infos.iter().any(|k| k.name == from && k.edit);
        let chosen = self.active.as_ref().and_then(|a| l.iter().position(|i| i.id == a.id)).map(|n| n as u64);
        let size = ui.available_size();
        let down = match o.word("way").as_str() { "down" => true, "sideways" => false, _ => size.y > size.x * 1.6 };
        // A few lanes get more room than many: what happens at the same time lies side by side in there.
        let high = ((size.y - t.row() * 1.5) / lanes.len().max(1) as f32).clamp(t.row() * 1.35, t.row() * 5.0);
        lanes.iter_mut().for_each(|l| l.high = high);
        let did = ScrollArea::vertical().id_salt("lanes").auto_shrink(false).show(ui, |ui| {
            let mut w = Lanes::new("explorer", &lanes, &mut view, all).now(local_now(now)).chosen(chosen).down(down);
            if edit {
                w = w.edit(300e6);
            }
            if down {
                w = w.long(size.y - 6.0);
            }
            w.share().show(ui).did
        }).inner;
        self.lanes = Some(view);
        let _ = cx;
        match did {
            Some(LaneDid::Clicked { id, .. } | LaneDid::Menu { id, .. }) => if let Some(i) = l.get(id as usize) { self.click(id as usize, i, ui.input(|i| i.modifiers.command), false) },
            Some(LaneDid::Double { id, .. }) => if let Some(i) = l.get(id as usize) { self.did.push(Did::Open(i.clone(), How::Best)) },
            Some(LaneDid::Changed { id, from: a, to: b, lane, was }) => if let Some(i) = l.get(id as usize) {
                self.did.push(Did::Set(vec![i.id.clone()], from, json!(crate::charts::wall_text(a))));
                self.did.push(Did::Set(vec![i.id.clone()], to.clone(), if i.get(&to).is_number() { json!(((b - a) / 1e6).round()) } else { json!(crate::charts::wall_text(b)) }));
                // In another lane, it has the value of that one.
                if lane != was && let (Some(k), Some(g)) = (self.group_info(0).filter(|k| k.edit), groups.get(lane)) {
                    self.did.push(Did::Set(vec![i.id.clone()], k.name, g.value.clone()));
                }
            },
            _ => {}
        }
    }
}

/// What lies between stretches of time.
fn gaps(mut l: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    l.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out = vec![];
    let mut end = f64::MAX;
    for (a, b) in l {
        if a > end {
            out.push((end, a));
        }
        end = if end == f64::MAX { b } else { end.max(b) };
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn free_time() {
        assert_eq!(super::gaps(vec![(5.0, 6.0), (0.0, 2.0), (1.0, 3.0), (8.0, 9.0)]), [(3.0, 5.0), (6.0, 8.0)]);
        assert!(super::gaps(vec![]).is_empty());
    }
}
