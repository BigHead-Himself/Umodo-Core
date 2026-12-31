//! Fields to type in.

use super::Btn;
use super::draw::look;
use super::tip::Tips;
use crate::{icons, th};
use egui::{Align, Color32, FontId, Frame, Galley, Id, Key, Layout, Margin, Rect, Response, Sense, TextBuffer, TextEdit, Ui, UiBuilder, pos2, vec2};
use std::sync::Arc;

type Layouter<'a> = Box<dyn FnMut(&Ui, &str, f32) -> Arc<Galley> + 'a>;

/// A field for a text of one line or several.
pub struct Field<'a> {
    text: &'a mut String,
    faint: &'a str,
    icon: &'a str,
    tip: &'a str,
    id: Option<Id>,
    lines: usize,
    high: Option<f32>,
    wide: Option<f32>,
    font: Option<FontId>,
    clear: bool,
    focus: bool,
    bare: bool,
    right: bool,
    secret: bool,
    wrong: bool,
    ink: Option<Color32>,
    layouter: Option<Layouter<'a>>,
    enter_ends: bool,
    tab_types: bool,
}

/// What came of a field.
pub struct Typed {
    pub response: Response,
    /// Enter was pressed in it.
    pub entered: bool,
    /// It was left, by Enter, Tab or a click elsewhere.
    pub done: bool,
    /// The caret, in characters from the start.
    pub caret: Option<usize>,
    /// Where the text is drawn.
    pub galley: Arc<Galley>,
    pub at: egui::Pos2,
}

impl std::ops::Deref for Typed {
    type Target = Response;
    fn deref(&self) -> &Response {
        &self.response
    }
}

impl<'a> Field<'a> {
    pub fn new(text: &'a mut String) -> Field<'a> {
        Field {
            text,
            faint: "",
            icon: "",
            tip: "",
            id: None,
            lines: 1,
            high: None,
            wide: None,
            font: None,
            clear: false,
            focus: false,
            bare: false,
            right: false,
            secret: false,
            wrong: false,
            ink: None,
            layouter: None,
            enter_ends: false,
            tab_types: false,
        }
    }
    /// What it says while it is empty.
    pub fn faint(mut self, s: &'a str) -> Self {
        self.faint = s;
        self
    }
    pub fn icon(mut self, s: &'a str) -> Self {
        self.icon = s;
        self
    }
    pub fn tip(mut self, s: &'a str) -> Self {
        self.tip = s;
        self
    }
    pub fn id(mut self, id: Id) -> Self {
        self.id = Some(id);
        self
    }
    /// Several lines, at least this many.
    pub fn lines(mut self, n: usize) -> Self {
        self.lines = n;
        self
    }
    /// Several lines, in a field that is this high. What doesn't fit scrolls.
    pub fn high(mut self, h: f32) -> Self {
        self.high = Some(h);
        self
    }
    pub fn wide(mut self, w: f32) -> Self {
        self.wide = Some(w);
        self
    }
    pub fn font(mut self, f: FontId) -> Self {
        self.font = Some(f);
        self
    }
    /// It has an X while there is something in it.
    pub fn clear(mut self) -> Self {
        self.clear = true;
        self
    }
    /// It gets the focus now.
    pub fn focus(mut self, now: bool) -> Self {
        self.focus = now;
        self
    }
    /// Without an encasing, as in a table.
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }
    /// The text stands at the right, as numbers do in a table.
    pub fn right(mut self, on: bool) -> Self {
        self.right = on;
        self
    }
    pub fn secret(mut self) -> Self {
        self.secret = true;
        self
    }
    /// What is in it can't be used.
    pub fn wrong(mut self, w: bool) -> Self {
        self.wrong = w;
        self
    }
    pub fn ink(mut self, c: Color32) -> Self {
        self.ink = Some(c);
        self
    }
    /// Colors its text.
    pub fn layouter(mut self, f: impl FnMut(&Ui, &str, f32) -> Arc<Galley> + 'a) -> Self {
        self.layouter = Some(Box::new(f));
        self
    }
    /// Enter leaves a field of several lines too; Shift+Enter makes a new line then.
    pub fn enter_ends(mut self) -> Self {
        self.enter_ends = true;
        self
    }
    /// Tab types a tab instead of going to the next control.
    pub fn tab_types(mut self) -> Self {
        self.tab_types = true;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Typed {
        let t = th(ui);
        let many = self.lines > 1 || self.high.is_some();
        let font = self.font.unwrap_or(t.font());
        let wide = self.wide.unwrap_or(ui.available_width()).max(24.0);
        let id = self.id.unwrap_or_else(|| ui.next_auto_id().with("field"));
        ui.skip_ahead_auto_ids(1);
        // With fingers, a field to search in waits until it is touched: the letters would cover half of what is there.
        if self.focus && !(self.icon == "search" && crate::fingers::are_used(ui.ctx())) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let start = ui.available_rect_before_wrap().min;
        let row = t.row();
        let shape = ui.painter().add(egui::Shape::Noop);
        let glyph = if self.icon.is_empty() { 0.0 } else { t.size.text * 1.2 + 5.0 };
        let cross = if self.clear && !self.text.is_empty() { row - 4.0 } else { 0.0 };
        let pad = if self.bare { 4.0 } else { 7.0 };
        let line = ui.fonts_mut(|f| f.row_height(&font));
        let above = if many { 5.0 } else { ((row - line) / 2.0).max(0.0) };
        let room = Rect::from_min_size(start + vec2(pad + glyph, above), vec2((wide - 2.0 * pad - glyph - cross).max(10.0), if let Some(h) = self.high { (h - 2.0 * above).max(line) } else if many { f32::INFINITY } else { line }));
        let mut inner = ui.new_child(UiBuilder::new().id_salt(id).max_rect(room).layout(Layout::top_down(Align::Min)));
        if !many {
            inner.shrink_clip_rect(Rect::from_x_y_ranges(room.x_range(), f32::MIN..=f32::MAX));
        }
        let entered = many && self.enter_ends && ui.memory(|m| m.has_focus(id)) && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
        let hint = egui::RichText::new(self.faint).font(font.clone()).color(t.c.faint);
        let rows = self.high.map_or(self.lines, |h| ((h - 2.0 * above) / line).floor().max(1.0) as usize);
        let mut edit = if many { TextEdit::multiline(self.text).desired_rows(rows) } else { TextEdit::singleline(self.text) };
        edit = edit.id(id).frame(Frame::NONE).margin(Margin::ZERO).font(font).desired_width(room.width()).hint_text(hint).password(self.secret).text_color(self.ink.unwrap_or(t.c.text)).lock_focus(self.tab_types);
        if self.right {
            edit = edit.align(egui::Align2::RIGHT_TOP);
        }
        let mut own;
        if let Some(mut f) = self.layouter {
            own = move |ui: &Ui, s: &dyn TextBuffer, w: f32| f(ui, s.as_str(), w);
            edit = edit.layouter(&mut own);
        }
        let out = match self.high {
            Some(_) => egui::ScrollArea::vertical().id_salt(id).max_height(room.height()).min_scrolled_height(room.height()).auto_shrink([false, false]).show(&mut inner, |ui| edit.show(ui)).inner,
            None => edit.show(&mut inner),
        };
        let mut resp = out.response.response.clone();
        crate::fingers::held_first(&resp);
        let high = self.high.unwrap_or(if many { inner.min_rect().height() + 2.0 * above } else { row });
        let all = Rect::from_min_size(start, vec2(wide, high));
        ui.allocate_rect(all, Sense::hover());
        // The whole field takes the focus, not only its text.
        let around = ui.interact(all, id.with("around"), Sense::click());
        if around.clicked() {
            resp.request_focus();
        }
        if around.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
        }
        let mut l = look(&t, "field", &around, false);
        l.fill = t.said_color("field", "fill").unwrap_or(t.c.inset);
        if resp.has_focus() {
            l.line = t.c.accent;
        } else if !around.hovered() {
            l.line = t.said_color("field", "border").unwrap_or(t.c.border);
        }
        if self.wrong {
            l.line = t.c.danger;
        }
        if !self.bare || resp.has_focus() || around.hovered() {
            let frame = egui::epaint::RectShape::new(all, t.round_of("field"), l.fill, egui::Stroke::new(t.shape.border, l.line), egui::StrokeKind::Inside);
            ui.painter().set(shape, frame);
        }
        if !self.icon.is_empty() {
            icons::paint(ui.painter(), pos2(all.min.x + pad + t.size.text * 0.6, all.min.y + row / 2.0), self.icon, t.size.text * 1.15, t.c.muted);
        }
        if cross > 0.0 {
            let r = Rect::from_center_size(pos2(all.max.x - cross / 2.0 - 2.0, all.min.y + row / 2.0), vec2(cross, cross));
            // In a place of its own, so that what comes after the field stays where it is.
            let x = ui.new_child(UiBuilder::new().id_salt(id.with("clear")).max_rect(r)).put(r, Btn::new("").icon("x").flat().small().high(cross).tip("Clear"));
            if x.clicked() {
                self.text.clear();
                resp.mark_changed();
                resp.request_focus();
            }
        }
        let lost = resp.lost_focus();
        if entered {
            resp.surrender_focus();
        }
        let entered = entered || (!many && lost && ui.input(|i| i.key_pressed(Key::Enter)));
        let caret = out.cursor_range.map(|c| c.primary.index.into());
        let response = if self.tip.is_empty() { resp } else { resp.tip(self.tip) };
        Typed { response, entered, done: lost || entered, caret, galley: out.galley, at: out.galley_pos }
    }
}

/// Several short entries, each a chip with an X. Enter or a comma makes one of what was typed; `known` is suggested.
pub struct Tags<'a> {
    pub faint: &'a str,
    pub known: &'a [String],
    /// How many lines of chips before it scrolls.
    pub hue: Option<f32>,
}

impl Tags<'_> {
    /// True if the entries changed.
    pub fn show(&self, ui: &mut Ui, tags: &mut Vec<String>) -> bool {
        let t = th(ui);
        let id = ui.next_auto_id().with("tags");
        let before = tags.clone();
        let mut text: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
        let frame = Frame::new().fill(t.c.inset).stroke(egui::Stroke::new(t.shape.border, t.c.border)).corner_radius(t.round()).inner_margin(Margin::same(2));
        let mut field = None;
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
                let mut gone = None;
                for (i, tag) in tags.iter().enumerate() {
                    let c = self.hue.map(|h| t.tinted(t.c.raised_2, h)).unwrap_or(t.c.raised_2);
                    if ui.add(Btn::new(tag.as_str()).icon("x").small().tint(c).tip(format!("Take {tag} out"))).clicked() {
                        gone = Some(i);
                    }
                }
                if let Some(i) = gone {
                    tags.remove(i);
                }
                let left = ui.available_size_before_wrap().x;
                if left < 70.0 {
                    ui.end_row();
                }
                let w = if left < 70.0 { ui.max_rect().width() } else { left };
                let f = Field::new(&mut text).faint(self.faint).bare().wide(w - 1.0).id(id.with("text")).show(ui);
                field = Some((f.response.rect, f.response.has_focus(), f.entered));
            });
        });
        let (at, focus, entered) = field.unwrap();
        let mut add = vec![];
        if text.contains(',') {
            let mut all: Vec<String> = text.split(',').map(|s| s.trim().to_string()).collect();
            text = all.pop().unwrap_or_default();
            add = all;
        }
        if entered {
            add.push(text.trim().to_string());
            text.clear();
            ui.memory_mut(|m| m.request_focus(id.with("text")));
        }
        if focus && text.is_empty() && before.len() == tags.len() && ui.input(|i| i.key_pressed(Key::Backspace)) && ui.data(|d| d.get_temp::<bool>(id.with("was empty"))) == Some(true) {
            tags.pop();
        }
        ui.data_mut(|d| d.insert_temp(id.with("was empty"), text.is_empty()));
        if !text.is_empty() {
            let want = text.to_lowercase();
            let near: Vec<&String> = self.known.iter().filter(|k| k.to_lowercase().contains(&want) && !tags.contains(k)).take(8).collect();
            if !near.is_empty() {
                egui::Area::new(id.with("near")).order(egui::Order::Foreground).fixed_pos(at.left_bottom() + vec2(0.0, 3.0)).show(ui.ctx(), |ui| {
                    super::pop::surface(ui, |ui| {
                        for k in near {
                            if super::pop::menu_item(ui, "", k, "").clicked() {
                                add.push(k.clone());
                                text.clear();
                            }
                        }
                    });
                });
            }
        }
        for a in add {
            if !a.is_empty() && !tags.contains(&a) {
                tags.push(a);
            }
        }
        ui.data_mut(|d| d.insert_temp(id, text));
        *tags != before
    }
}
