//! A drag with the right button moves what lies under the mouse, wherever there is more of it than is seen: lists, pages, tables,
//! timelines, canvases. A click with that button is still one. With Ctrl, the outermost of such places moves, whatever lies in it.
//!
//! No widget hears of a press before it is known whether it becomes a drag. Areas that scroll see the drag as a wheel that turns
//! just as far as the mouse goes; others take it with [`take`]. Who has another use for the right button says so with [`mine`].

use egui::{Context, Event, Id, Modifiers, MouseWheelSource, MouseWheelUnit, Plugin, PointerButton, Pos2, RawInput, Rect, ScrollArea, TouchPhase, Ui, Vec2};

/// As far as the mouse may go in a click.
const STILL: f32 = 6.0;

/// What widgets and the plugin tell each other.
#[derive(Clone, Default)]
struct Now {
    on: bool,
    outer: bool,
    by: Vec2,
    /// Places with another use for the right button: in the picture before, and in the one that is made now. True: with Ctrl, they
    /// have none.
    own: Vec<(Rect, bool)>,
    next: Vec<(Rect, bool)>,
    pass: u64,
    /// Only what has popped up moves, and these places; the rest is somebody else's.
    above: bool,
    here: Vec<Rect>,
    /// The picture in which something under the mouse left it all to others.
    left: u64,
}

fn key() -> Id {
    Id::unique("umodo pan")
}

fn with<R>(ctx: &Context, f: impl FnOnce(&mut Now) -> R) -> R {
    ctx.data_mut(|d| f(d.get_temp_mut_or_default(key())))
}

/// Something is being moved in this way.
pub fn is_on(ctx: &Context) -> bool {
    with(ctx, |n| n.on)
}

/// How far a drag over this place went since the last picture. It is only for this place then.
pub fn take(ui: &Ui, r: Rect) -> Vec2 {
    if !is_on(ui.ctx()) || !ui.rect_contains_pointer(r) {
        return Vec2::ZERO;
    }
    let by = with(ui.ctx(), |n| std::mem::take(&mut n.by));
    if by != Vec2::ZERO {
        ui.input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
    }
    by
}

/// In this place, the right button does something else.
pub fn mine(ui: &Ui, r: Rect) {
    keep(ui, r, false);
}

/// Here is a part of another app, which moves by itself. With Ctrl, what is around it moves.
pub fn guest(ui: &Ui, r: Rect) {
    keep(ui, r, true);
}

/// What is under the mouse has no use for the wheel, nor for drags with the right button: they are for what it lies on, which
/// another app may have drawn.
pub fn leave(ui: &Ui) {
    let pass = ui.ctx().cumulative_pass_nr();
    with(ui.ctx(), |n| n.left = pass + 1);
}

/// Whether that is so in the picture that is made now.
pub fn is_left(ctx: &Context) -> bool {
    with(ctx, |n| n.left) == ctx.cumulative_pass_nr() + 1
}

fn keep(ui: &Ui, r: Rect, inner: bool) {
    let r = r.intersect(ui.clip_rect());
    let pass = ui.ctx().cumulative_pass_nr();
    with(ui.ctx(), |n| {
        if n.pass != pass {
            n.pass = pass;
            n.next.clear();
        }
        n.next.push((r, inner));
    });
}

/// For a window that gives most of its room to others: only what has popped up in it moves, and these places.
pub fn only(ctx: &Context, here: Vec<Rect>) {
    with(ctx, |n| (n.above, n.here) = (true, here));
}

/// A part that scrolls inside of another one that does. With Ctrl, that one moves instead.
pub fn inside(ui: &Ui, a: ScrollArea) -> ScrollArea {
    let (on, outer) = with(ui.ctx(), |n| (n.on, n.outer));
    if on && outer { a.scroll_source(egui::containers::scroll_area::ScrollSource { mouse_wheel: false, ..Default::default() }) } else { a }
}

/// Listens to the right button before anything else does. Every context with a look has one.
#[derive(Default)]
pub struct Pan {
    /// Where the button went down.
    from: Option<(Pos2, Modifiers)>,
    /// Where the mouse was seen last.
    at: Pos2,
    on: bool,
}

impl Plugin for Pan {
    fn debug_name(&self) -> &'static str {
        "Pan"
    }

    fn input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        let pass = ctx.cumulative_pass_nr();
        let (own, above, here) = with(ctx, |n| {
            n.by = Vec2::ZERO;
            // A picture that isn't made says nothing new.
            if n.pass + 1 >= pass {
                n.own = std::mem::take(&mut n.next);
            } else {
                n.own.clear();
            }
            (n.own.clone(), n.above, n.here.clone())
        });
        if self.from.is_none() && !input.events.iter().any(|e| matches!(e, Event::PointerButton { button: PointerButton::Secondary, .. })) {
            return;
        }
        let wheel = |phase, delta| Event::MouseWheel { unit: MouseWheelUnit::Point, delta, phase, source: MouseWheelSource::Unknown, modifiers: Modifiers::NONE };
        let free = |p: Pos2, m: Modifiers| !own.iter().any(|r| r.0.contains(p) && !(r.1 && (m.ctrl || m.command))) && (!above || here.iter().any(|r| r.contains(p)) || ctx.layer_id_at(p).is_some_and(|l| l.order > egui::Order::Middle));
        let mut out = Vec::with_capacity(input.events.len() + 2);
        let mut by = Vec2::ZERO;
        for e in input.events.drain(..) {
            match (&e, self.from) {
                (Event::PointerButton { pos, button: PointerButton::Secondary, pressed: true, modifiers }, None) if free(*pos, *modifiers) => {
                    (self.from, self.at, self.on) = (Some((*pos, *modifiers)), *pos, false);
                }
                (Event::PointerMoved(p), Some((from, _))) => {
                    if !self.on {
                        // Far away: the button has led a hotkey, and nobody shall take it for a click.
                        if p.x < -5000.0 {
                            self.from = None;
                        }
                        if p.x < -5000.0 || p.distance(from) < STILL {
                            out.push(e);
                            continue;
                        }
                        self.on = true;
                        out.extend([Event::PointerMoved(from), wheel(TouchPhase::Start, Vec2::ZERO)]);
                    }
                    if p.x > -5000.0 {
                        out.push(wheel(TouchPhase::Move, *p - self.at));
                        by += *p - self.at;
                        self.at = *p;
                    }
                }
                (Event::PointerButton { pos, button: PointerButton::Secondary, pressed: false, .. }, Some((from, modifiers))) => {
                    self.from = None;
                    if std::mem::take(&mut self.on) {
                        out.push(Event::PointerMoved(*pos));
                    } else {
                        // A click after all.
                        out.extend([Event::PointerButton { pos: from, button: PointerButton::Secondary, pressed: true, modifiers }, e]);
                    }
                }
                (Event::PointerGone, Some(_)) if self.on => {}
                (Event::WindowFocused(false), Some(_)) => {
                    (self.from, self.on) = (None, false);
                    out.push(e);
                }
                _ => out.push(e),
            }
        }
        input.events = out;
        let (on, outer) = (self.on || by != Vec2::ZERO, self.from.is_some_and(|f| f.1.ctrl || f.1.command));
        with(ctx, |n| (n.on, n.by, n.outer) = (on, by, outer && on || n.outer && by != Vec2::ZERO));
    }

    fn on_end_pass(&mut self, ui: &mut Ui) {
        if self.on {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Sense, pos2, vec2};

    struct Try {
        ctx: Context,
        time: f64,
        menus: usize,
        drags: usize,
        offset: Vec2,
        canvas: Vec2,
        wheel: Vec2,
        own: bool,
    }

    impl Try {
        fn new() -> Try {
            let ctx = Context::default();
            ctx.add_plugin(Pan::default());
            Try { ctx, time: 0.0, menus: 0, drags: 0, offset: Vec2::ZERO, canvas: Vec2::ZERO, wheel: Vec2::ZERO, own: false }
        }

        /// A list at the left that scrolls both ways, and a canvas at the right.
        fn frame(&mut self, events: Vec<Event>) {
            self.time += 1.0 / 60.0;
            let raw = RawInput { events, time: Some(self.time), screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 400.0))), ..Default::default() };
            let ctx = self.ctx.clone();
            let mut out = ctx.run_ui(raw, |ui| {
                let mut one = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 400.0))));
                let out = ScrollArea::both().show(&mut one, |ui| {
                    let (_, r) = ui.allocate_exact_size(vec2(1000.0, 3000.0), Sense::click_and_drag());
                    self.menus += usize::from(r.secondary_clicked());
                    self.drags += usize::from(r.dragged());
                });
                self.offset = out.state.clamped_offset();
                let r = Rect::from_min_size(pos2(400.0, 0.0), vec2(400.0, 400.0));
                if self.own {
                    mine(ui, r);
                    self.drags += usize::from(ui.interact(r, Id::unique("own"), Sense::drag()).dragged_by(PointerButton::Secondary));
                }
                self.canvas += take(ui, r);
                self.wheel += ui.input(|i| i.smooth_scroll_delta());
            });
            out.textures_delta.clear();
        }

        fn drag(&mut self, from: Pos2, by: Vec2, modifiers: Modifiers) {
            let b = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Secondary, pressed, modifiers };
            self.frame(vec![Event::PointerMoved(from)]);
            self.frame(vec![]);
            self.frame(vec![b(from, true)]);
            for n in 1..=10 {
                self.frame(vec![Event::PointerMoved(from + by * (n as f32 / 10.0))]);
            }
            self.frame(vec![b(from + by, false)]);
            self.frame(vec![]);
        }
    }

    #[test]
    fn as_far_as_the_mouse_goes() {
        let mut t = Try::new();
        t.drag(pos2(200.0, 300.0), vec2(-100.0, -250.0), Modifiers::NONE);
        assert_eq!((t.offset, t.menus, t.drags), (vec2(100.0, 250.0), 0, 0));
        // It goes on when the mouse has left the list.
        t.drag(pos2(200.0, 200.0), vec2(300.0, -190.0), Modifiers::NONE);
        assert_eq!((t.offset, t.canvas), (vec2(0.0, 440.0), Vec2::ZERO));
        // A canvas moves itself, and nothing else does.
        t.wheel = Vec2::ZERO;
        t.drag(pos2(500.0, 200.0), vec2(80.0, 60.0), Modifiers::NONE);
        assert!((t.canvas - vec2(80.0, 60.0)).length() < 0.01 && t.wheel == Vec2::ZERO, "{} {}", t.canvas, t.wheel);
        assert_eq!((t.offset, t.menus), (vec2(0.0, 440.0), 0));
    }

    #[test]
    fn a_click_is_still_one() {
        let mut t = Try::new();
        t.drag(pos2(200.0, 200.0), vec2(2.0, 1.0), Modifiers::NONE);
        assert_eq!((t.menus, t.offset), (1, Vec2::ZERO));
        // Not when the button has led a hotkey: whoever knows sends the mouse far away before it is let go.
        let b = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE };
        t.frame(vec![Event::PointerMoved(pos2(200.0, 200.0)), b(pos2(200.0, 200.0), true)]);
        t.frame(vec![Event::PointerMoved(pos2(-9999.0, -9999.0)), b(pos2(-9999.0, -9999.0), false)]);
        t.frame(vec![]);
        assert_eq!((t.menus, t.offset), (1, Vec2::ZERO));
    }

    #[test]
    fn some_places_have_another_use_for_it() {
        let mut t = Try::new();
        t.own = true;
        t.drag(pos2(500.0, 200.0), vec2(80.0, 60.0), Modifiers::NONE);
        assert!(t.canvas == Vec2::ZERO && t.drags > 3 && t.offset == Vec2::ZERO);
    }
}
