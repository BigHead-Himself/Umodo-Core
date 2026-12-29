//! What a finger does with a widget. A mouse drags whatever takes drags, and has a wheel to scroll with. A finger that moves
//! over the items of a list scrolls the list, and only drags an item after it was held on it for a moment.

use egui::{Context, Id, Response, Style};

type Held = std::collections::HashSet<Id>;

fn key() -> Id {
    Id::unique("umodo held first")
}

fn flag() -> Id {
    Id::unique("umodo touch")
}

/// From now on, what is drawn with this context is used with fingers.
pub fn expect(ctx: &Context) {
    ctx.data_mut(|d| d.insert_temp(flag(), true));
    ctx.all_styles_mut(style);
}

/// Whether fingers are what it is used with, so that nothing is under the pointer while nobody touches it.
pub fn are_used(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp(flag())).unwrap_or(false)
}

/// A finger covers more than it points at.
pub(crate) fn style(s: &mut Style) {
    s.interaction.interact_radius = 11.0;
}

/// This widget takes drags, but from a finger only after a long touch.
pub fn held_first(r: &Response) {
    let ctx = &r.ctx;
    let now = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        let all: &mut (u64, Held, Held) = d.get_temp_mut_or_default(key());
        // Those of the picture before count too, because the mouse is looked up at the start of a picture.
        if all.0 != now {
            all.0 = now;
            all.2 = std::mem::take(&mut all.1);
        }
        all.1.insert(r.id);
    });
}

/// Whether what is under the pointer takes a drag of a finger at once: a slider, an edge, a canvas.
pub fn drags(ctx: &Context) -> bool {
    let Some(w) = ctx.viewport(|v| v.interact_widgets.dragged.or(v.hits.drag.as_ref().map(|w| w.id))) else { return false };
    !ctx.data(|d| d.get_temp::<(u64, Held, Held)>(key())).is_some_and(|all| all.1.contains(&w) || all.2.contains(&w))
}
