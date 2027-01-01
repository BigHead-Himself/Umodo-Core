//! What an app that draws by itself is to Umodo.

use egui::{Rect, Response, Ui, pos2};
use serde_json::Value;
use umodo_sdk::{Area, Cx, Follow, Load, Manifest, Part, Run, Say};

/// The part of an area that is to be drawn.
pub struct View<'a> {
    pub area: Area,
    pub kind: &'a str,
    pub part: &'a Part,
    /// It has the keyboard.
    pub focus: bool,
    /// How much of its first row belongs to the icons in the corners, at the left and at the right.
    pub room: [f32; 2],
    /// A section of a panel at the top or at the bottom: it has width to spare, and little height.
    pub flat: bool,
    /// It lies on a canvas: which place of its own is at its left upper corner, and how much larger than life it is.
    pub eye: Option<[f64; 3]>,
    /// It is only looked at: whoever shows it in a box has the mouse.
    pub still: bool,
}

impl View<'_> {
    /// The section that is meant, or "" for the main part. One that there can be several of has a number behind its name
    /// from the second on: "mini~2".
    pub fn section(&self) -> &str {
        if let Part::Section(s) = self.part { s } else { "" }
    }
    pub fn is_main(&self) -> bool {
        *self.part == Part::Main
    }

    /// The first row of a part that goes up to the top of its area: between the icons in the corners.
    pub fn first_row<R>(&self, ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R {
        let [l, r] = self.room;
        let all = ui.available_rect_before_wrap();
        let at = Rect::from_min_max(pos2(all.min.x + l, all.min.y), pos2((all.max.x - r).max(all.min.x + l), all.max.y));
        let mut one = ui.new_child(egui::UiBuilder::new().max_rect(at).layout(egui::Layout::left_to_right(egui::Align::Min)));
        // What doesn't fit goes on beyond the icons at its end. The wheel, or a finger, brings it.
        let key = one.scope_id().with(("first-row", self.section()));
        let was: f32 = one.data(|d| d.get_temp(key)).unwrap_or(0.0);
        let (out, wide) = if was > at.width() + 0.5 || metalcore::fingers::are_used(one.ctx()) {
            one.style_mut().always_scroll_the_only_direction = true;
            let o = egui::ScrollArea::horizontal().id_salt("first-row").auto_shrink([false, true]).show(&mut one, |ui| ui.horizontal(f).inner);
            (o.inner, o.content_size.x)
        } else {
            let o = f(&mut one);
            (o, one.min_rect().width())
        };
        // What is drawn once more anyway, since something in it has another width now, says it then.
        if (wide - was).abs() > 0.5 && !one.ctx().will_discard() {
            one.data_mut(|d| d.insert_temp(key, wide));
            if (wide > at.width() + 0.5) != (was > at.width() + 0.5) {
                one.ctx().request_discard("a first row that didn't fit, or does now");
            }
        }
        let used = one.min_rect();
        // As wide as all of it, so that what comes below isn't moved in.
        ui.advance_cursor_after_rect(Rect::from_min_max(pos2(all.min.x, used.min.y), pos2(used.max.x.max(all.min.x), used.max.y)));
        out
    }
}

/// An app.
pub trait App {
    fn manifest(&self) -> Manifest;
    /// Before anything else.
    fn start(&mut self, _cx: &mut Cx) {}
    /// An inner area was opened. `state` is what `save` gave for it once, or null.
    fn open(&mut self, _cx: &mut Cx, _area: Area, _kind: &str, _state: &Value) {}
    fn close(&mut self, _cx: &mut Cx, _area: Area) {}
    fn save(&self, _area: Area) -> Value {
        Value::Null
    }
    /// Once per frame, before the views.
    fn tick(&mut self, _cx: &mut Cx) {}
    /// Draws a part of an area.
    fn view(&mut self, ui: &mut Ui, cx: &mut Cx, v: &View);
    /// Once per frame, after the views.
    fn drawn(&mut self, _cx: &mut Cx) {}
    /// Runs a command. False: it isn't one of its own.
    fn run(&mut self, _cx: &mut Cx, _r: &Run) -> bool {
        false
    }
    fn event(&mut self, _cx: &mut Cx, _name: &str, _with: &Value) {}
    /// An area follows another one from now on, or something else is chosen in that one. Only for kinds of areas that say what
    /// they take (`AreaKind::takes`).
    fn follow(&mut self, _cx: &mut Cx, _area: Area, _what: &Follow) {}
    /// What it does while nobody looks: reminders, and the contexts that hold wherever somebody is (`cx.context`), which
    /// the core then knows. It is called when the app has started, after an event or a command, after `cx.beat()`, and once
    /// the seconds have passed that it gave the last time.
    fn beat(&mut self, _cx: &mut Cx) -> Option<f64> {
        None
    }
}

/// The mouse and what it carries, over things that egui drew.
pub trait Carry {
    /// If this is being dragged, the mouse carries `load` from now on, also into other apps.
    fn drag(&mut self, r: &Response, load: impl FnOnce() -> Load);
    /// What is carried over this now, if it is of one of these kinds.
    fn over(&self, r: &Response, kinds: &[&str]) -> Option<&Load>;
    /// What was let go over this just now.
    fn dropped(&self, r: &Response, kinds: &[&str]) -> Option<Load>;
}

impl Carry for Cx {
    fn drag(&mut self, r: &Response, load: impl FnOnce() -> Load) {
        if r.drag_started_by(egui::PointerButton::Primary) {
            let l = load();
            self.drag = Some(l.clone());
            self.say(Say::Drag(l));
        }
    }

    fn over(&self, r: &Response, kinds: &[&str]) -> Option<&Load> {
        let l = self.drag.as_ref()?;
        let at = r.ctx.input(|i| i.pointer.latest_pos())?;
        (kinds.contains(&l.kind.as_str()) && r.interact_rect.contains(at)).then_some(l)
    }

    fn dropped(&self, r: &Response, kinds: &[&str]) -> Option<Load> {
        let l = self.over(r, kinds)?;
        (self.let_go || r.ctx.input(|i| i.pointer.primary_released())).then(|| l.clone())
    }
}
