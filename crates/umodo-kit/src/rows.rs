//! Rows to fill in by hand, one after the other. The last one is always empty: typing in it adds another one below, and an
//! empty row that is left behind goes away by itself.

use egui::{Align2, Id, Key, Rect, Sense, Stroke, Ui, UiBuilder, pos2, vec2};
use metalcore::theme::mix;
use metalcore::widgets::draw;
use metalcore::{Btn, Field, th};

/// A column.
#[derive(Clone, Debug)]
pub struct Cell<'a> {
    pub title: &'a str,
    /// Its share of the room, or its width if it is more than 20.
    pub wide: f32,
    /// Can be typed in. The others only say something.
    pub typed: bool,
    pub right: bool,
    pub faint: &'a str,
}

impl<'a> Cell<'a> {
    pub fn new(title: &'a str, wide: f32) -> Cell<'a> {
        Cell { title, wide, typed: true, right: false, faint: "" }
    }
    pub fn number(mut self) -> Self {
        self.right = true;
        self
    }
    pub fn says(mut self) -> Self {
        (self.typed, self.right) = (false, true);
        self
    }
    pub fn faint(mut self, s: &'a str) -> Self {
        self.faint = s;
        self
    }
}

/// Something that fits what is being typed: its icon, its name, and what stands behind it.
pub type Fits = (String, String, String);

/// The row under the mouse, of the rows with this id.
pub fn under(ui: &Ui, id: Id) -> Option<usize> {
    ui.data(|d| d.get_temp(id.with("under")))
}

pub struct Rows<'a> {
    pub id: Id,
    pub cells: &'a [Cell<'a>],
    /// Below the last row.
    pub total: Option<Vec<String>>,
    /// What fits a text in a column.
    pub fits: &'a dyn Fn(usize, &str) -> Vec<Fits>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RowDid {
    /// A cell was left with another text: row, column, text. The row behind the last one is a new one.
    Set(usize, usize, String),
    /// One of those that fit was chosen: row, column, its number.
    Fit(usize, usize, usize, String),
    /// A row goes.
    Gone(usize),
}

impl Rows<'_> {
    /// `rows`: the texts of the cells. What somebody types is told when the cell is left.
    pub fn show(self, ui: &mut Ui, rows: &[Vec<String>]) -> Option<RowDid> {
        let t = th(ui);
        let mut did = None;
        let all = ui.available_width();
        let fixed: f32 = self.cells.iter().filter(|c| c.wide > 20.0).map(|c| c.wide).sum();
        let shares: f32 = self.cells.iter().filter(|c| c.wide <= 20.0).map(|c| c.wide).sum::<f32>().max(0.01);
        let free = (all - fixed - 18.0).max(60.0);
        let wide: Vec<f32> = self.cells.iter().map(|c| if c.wide > 20.0 { c.wide } else { free * c.wide / shares }).collect();
        let high = t.row() + 2.0;
        let cell_id = |r: usize, c: usize| self.id.with((r, c));
        let kept = self.id.with("typing");
        if self.cells.iter().any(|c| !c.title.is_empty()) {
            let (q, _) = ui.allocate_exact_size(vec2(all, t.size.small + 6.0), Sense::hover());
            let mut x = q.min.x;
            for (c, w) in self.cells.iter().zip(&wide) {
                let (at, a) = if c.right { (pos2(x + w - 6.0, q.center().y), Align2::RIGHT_CENTER) } else { (pos2(x + 5.0, q.center().y), Align2::LEFT_CENTER) };
                ui.painter().text(at, a, c.title, t.small(), t.c.muted);
                x += w;
            }
        }
        let nothing = vec![String::new(); self.cells.len()];
        let mut under = None;
        for r in 0..=rows.len() {
            let row = rows.get(r).unwrap_or(&nothing);
            let (q, resp) = ui.allocate_exact_size(vec2(all, high), Sense::hover());
            let over = ui.rect_contains_pointer(q);
            if over {
                under = Some(r).filter(|r| *r < rows.len());
                ui.painter().rect_filled(q, t.round_small(), t.c.row_hover);
            }
            ui.painter().hline(q.x_range(), q.max.y - 0.5, Stroke::new(1.0, mix(t.c.panel, t.c.border, 0.5)));
            let mut x = q.min.x;
            for (n, (c, w)) in self.cells.iter().zip(&wide).enumerate() {
                let b = Rect::from_min_size(pos2(x, q.min.y), vec2(*w, high));
                x += w;
                if !c.typed {
                    if r < rows.len() {
                        let g = draw::line(ui, &row[n], t.font(), t.c.text_2, w - 8.0);
                        ui.painter().galley(pos2(b.max.x - 6.0 - g.size().x, b.center().y - g.size().y * 0.5), g, t.c.text_2);
                    }
                    continue;
                }
                let id = cell_id(r, n);
                let here = ui.memory(|m| m.has_focus(id));
                // While somebody types, the cell has a text of its own.
                let typing: Option<(Id, String)> = ui.data(|d| d.get_temp(kept));
                let mut text = typing.filter(|x| x.0 == id && here).map_or(row[n].clone(), |x| x.1);
                let mut one = ui.new_child(UiBuilder::new().max_rect(b.shrink2(vec2(1.0, 1.0))).id_salt((r, n)));
                let faint = if r == rows.len() && n == 0 { c.faint } else { "" };
                let f = Field::new(&mut text).id(id).bare().right(c.right).wide(w - 2.0).faint(faint).show(&mut one);
                if f.has_focus() {
                    ui.painter().rect_stroke(b.shrink(0.5), t.round_small(), Stroke::new(1.0, t.c.accent), egui::StrokeKind::Inside);
                    ui.data_mut(|d| d.insert_temp(kept, (id, text.clone())));
                }
                // What fits, below the cell. Down goes into it.
                let sel = id.with("fit");
                let mut took = false;
                if f.has_focus() && !text.trim().is_empty() && text != row[n] {
                    let l = (self.fits)(n, &text);
                    if !l.is_empty() {
                        let mut at: usize = ui.data(|d| d.get_temp(sel)).unwrap_or(0).min(l.len() - 1);
                        ui.input_mut(|i| {
                            if i.consume_key(egui::Modifiers::NONE, Key::ArrowDown) { at = (at + 1) % l.len() }
                            if i.consume_key(egui::Modifiers::NONE, Key::ArrowUp) { at = (at + l.len() - 1) % l.len() }
                        });
                        let mut hit = None;
                        egui::Area::new(id.with("fits")).order(egui::Order::Foreground).fixed_pos(b.left_bottom() + vec2(0.0, 2.0)).constrain_to(ui.ctx().content_rect().shrink(4.0)).show(ui.ctx(), |ui| {
                            metalcore::pop::surface(ui, |ui| {
                                ui.set_width((*w).max(260.0));
                                ui.spacing_mut().item_spacing.y = 1.0;
                                for (k, (icon, name, about)) in l.iter().enumerate() {
                                    let r = ui.add(Btn::new(name.as_str()).icon(icon.as_str()).badge(about.as_str()).left().flat().fill().on(k == at));
                                    if r.contains_pointer() && ui.input(|i| i.pointer.primary_pressed()) || r.clicked() {
                                        hit = Some(k);
                                    }
                                }
                            });
                        });
                        ui.data_mut(|d| d.insert_temp(sel, at));
                        if ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Tab)) {
                            hit = Some(at);
                        }
                        if let Some(k) = hit {
                            did = Some(RowDid::Fit(r, n, k, text.clone()));
                            took = true;
                            ui.data_mut(|d| { d.remove::<usize>(sel); d.remove::<(Id, String)>(kept); });
                            let next = self.cells.iter().enumerate().skip(n + 1).find(|c| c.1.typed).map(|c| c.0);
                            ui.memory_mut(|m| m.request_focus(cell_id(r, next.unwrap_or(n))));
                        }
                    }
                }
                if f.lost_focus() && !took {
                    let typed: Option<(Id, String)> = ui.data(|d| d.get_temp(kept));
                    let new = typed.filter(|x| x.0 == id).map_or(text.clone(), |x| x.1);
                    ui.data_mut(|d| d.remove::<(Id, String)>(kept));
                    let escaped = ui.input(|i| i.key_pressed(Key::Escape));
                    if !escaped && new != row[n] {
                        let whole_row_empty = new.trim().is_empty() && row.iter().zip(self.cells).enumerate().all(|(k, (s, c))| k == n || !c.typed || s.trim().is_empty());
                        did = Some(if whole_row_empty && r < rows.len() { RowDid::Gone(r) } else { RowDid::Set(r, n, new) });
                    }
                    // Enter goes on in the next row.
                    let (enter, shift) = ui.input(|i| (i.key_pressed(Key::Enter), i.modifiers.shift));
                    if enter {
                        let to = if shift { r.saturating_sub(1) } else { r + 1 };
                        let first = self.cells.iter().position(|c| c.typed).unwrap_or(0);
                        ui.memory_mut(|m| m.request_focus(cell_id(to, if shift { n } else { first })));
                    }
                }
            }
            if over && r < rows.len() {
                let mut one = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(pos2(q.max.x - 18.0, q.min.y), vec2(18.0, high))).id_salt((r, "x")));
                if one.add(Btn::new("").icon("x").flat().small().tip("Remove the row")).clicked() {
                    did = Some(RowDid::Gone(r));
                }
            }
            let _ = resp;
        }
        let kept_under = self.id.with("under");
        ui.data_mut(|d| if let Some(n) = under { d.insert_temp(kept_under, n); } else { d.remove::<usize>(kept_under); });
        if let Some(l) = &self.total {
            let (q, _) = ui.allocate_exact_size(vec2(all, high), Sense::hover());
            let mut x = q.min.x;
            for ((s, c), w) in l.iter().zip(self.cells).zip(&wide) {
                let g = draw::line(ui, s, t.strong(), t.c.text_strong, w - 8.0);
                let at = if c.right { x + w - 6.0 - g.size().x } else { x + 5.0 };
                ui.painter().galley(pos2(at, q.center().y - g.size().y * 0.5), g, t.c.text_strong);
                x += w;
            }
        }
        did
    }

    /// The caret goes to a cell.
    pub fn go_to(ui: &Ui, id: Id, row: usize, cell: usize) {
        ui.memory_mut(|m| m.request_focus(id.with((row, cell))));
    }
}
