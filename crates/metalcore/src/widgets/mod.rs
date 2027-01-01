//! Default metal: the controls, what shows values, and what holds them together.

pub mod button;
pub mod draw;
pub mod field;
pub mod flow;
pub mod graph;
pub mod lanes;
pub mod md;
pub mod nest;
pub mod number;
pub mod outline;
pub mod pick;
pub mod pop;
pub mod reel;
pub mod setv;
pub mod show;
pub mod time;
pub mod tip;
pub mod toggle;
pub mod transport;
pub mod tree;
pub mod weeks;

pub use button::Btn;
pub use field::{Field, Tags};
pub use flow::{Flow, ends, fill_row, row, tight};
pub use graph::{Form, Graph, Series};
pub use lanes::{Lane, LaneDid, LaneOver, Lanes, LanesShown, Span, Top};
pub use nest::{Nest, Seg, Tabs, divider, nest, seg};
pub use number::{Num, Slide};
pub use pick::{Choice, Drop, choose, color_button, hotkey_button, key_cap, key_caps};
pub use pop::{Pop, context_menu, menu, menu_item, menu_line};
pub use reel::{Reel, ReelShown};
pub use setv::Setv;
pub use time::{Day, Month, TimeBox};
pub use tip::Tips;
pub use transport::{Played, Plays};
pub use outline::{Col, HeadDid, Node, Outline, Spot, Twig};
pub use tree::Branches;
pub use weeks::{Stay, WeekDid, WeekOver, Weeks};

use crate::th;
use egui::{Color32, Label, Response, RichText, Ui};

/// Short ways to say the most common things.
pub trait Metal {
    /// A button with an icon and a text; either may be empty.
    fn btn(&mut self, icon: &str, text: &str, tip: &str) -> Response;
    /// A button that is only an icon.
    fn ico(&mut self, icon: &str, tip: &str) -> Response;
    /// One that lights up while it is on. A click turns it.
    fn lit(&mut self, on: &mut bool, icon: &str, text: &str, tip: &str) -> Response;
    /// One of a group, of which one is on.
    fn hbtn(&mut self, on: bool, icon: &str, text: &str, tip: &str) -> Response;
    /// Text, with or without an icon.
    fn ent(&mut self, icon: &str, text: &str) -> Response;
    /// A title.
    fn head(&mut self, icon: &str, text: &str) -> Response;
    /// Small and faint: what explains.
    fn faint(&mut self, text: &str) -> Response;
    /// Text that stands out.
    fn strong_text(&mut self, text: &str) -> Response;
    fn colored(&mut self, text: &str, c: Color32) -> Response;
    /// Text with markdown in it, over as many lines as it takes.
    fn md(&mut self, text: &str) -> Response;
    /// A thin line between slots.
    fn div(&mut self) -> Response;
    /// Runs `f`, greyed out and without effect unless `on`.
    fn only_if<R>(&mut self, on: bool, f: impl FnOnce(&mut Ui) -> R) -> R;
}

impl Metal for Ui {
    fn btn(&mut self, icon: &str, text: &str, tip: &str) -> Response {
        self.add(Btn::new(text).icon(icon).tip(tip))
    }

    fn ico(&mut self, icon: &str, tip: &str) -> Response {
        self.add(Btn::new("").icon(icon).tip(tip))
    }

    fn lit(&mut self, on: &mut bool, icon: &str, text: &str, tip: &str) -> Response {
        let mut r = self.add(Btn::new(text).icon(icon).tip(tip).on(*on));
        if r.clicked() {
            *on = !*on;
            r.mark_changed();
        }
        r
    }

    fn hbtn(&mut self, on: bool, icon: &str, text: &str, tip: &str) -> Response {
        self.add(Btn::new(text).icon(icon).tip(tip).on(on))
    }

    fn ent(&mut self, icon: &str, text: &str) -> Response {
        let t = th(self);
        show::entry(self, icon, text, t.font(), t.c.text)
    }

    fn head(&mut self, icon: &str, text: &str) -> Response {
        let t = th(self);
        show::entry(self, icon, text, t.title(), t.c.text_strong)
    }

    fn faint(&mut self, text: &str) -> Response {
        let t = th(self);
        self.add(Label::new(RichText::new(text).font(t.small()).color(t.c.muted)))
    }

    fn strong_text(&mut self, text: &str) -> Response {
        let t = th(self);
        show::entry(self, "", text, t.strong(), t.c.text_strong)
    }

    fn colored(&mut self, text: &str, c: Color32) -> Response {
        let t = th(self);
        show::entry(self, "", text, t.font(), c)
    }

    fn md(&mut self, text: &str) -> Response {
        let t = th(self);
        let job = md::job(&t, text, t.font(), t.c.text);
        self.add(Label::new(job).wrap())
    }

    fn div(&mut self) -> Response {
        nest::divider(self)
    }

    fn only_if<R>(&mut self, on: bool, f: impl FnOnce(&mut Ui) -> R) -> R {
        self.add_enabled_ui(on, f).inner
    }
}
