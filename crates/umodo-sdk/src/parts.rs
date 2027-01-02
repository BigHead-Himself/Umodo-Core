//! The parts of default metal, as an app puts them into its views. They are called what the core's own are called.

use crate::color::{Color, Font, theme};
use crate::node::{self, Did};
pub use crate::node::{Btn, Choice};
use crate::ui::{Ctx, InnerResponse, Response, Sense, Stroke, Ui, Widget, middle};
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use std::hash::Hash;

pub mod board;
pub mod kit;
pub mod play;

// ----- texts ---------------------------------------------------------------------------------------------------------

impl Ui {
    fn text(&mut self, how: &str, icon: &str, text: &str, font: Font, color: Color) -> Response {
        self.put("", node::Text { how: how.into(), icon: icon.into(), text: text.into(), font, color })
    }
    pub fn label(&mut self, text: impl AsRef<str>) -> Response {
        self.text("", "", text.as_ref(), Font::default(), Color::default())
    }
    /// A text in a font and a color of its own, in as many lines as it takes.
    pub fn styled(&mut self, text: &str, font: Font, color: Color) -> Response {
        self.text("", "", text, font, color)
    }
    /// A text with an icon, in one line.
    pub fn ent(&mut self, icon: &str, text: &str) -> Response {
        self.text("entry", icon, text, theme().font(), theme().c.text)
    }
    pub fn head(&mut self, icon: &str, text: &str) -> Response {
        self.text("entry", icon, text, theme().title(), theme().c.text_strong)
    }
    pub fn faint(&mut self, text: &str) -> Response {
        self.text("", "", text, theme().small(), theme().c.muted)
    }
    pub fn strong_text(&mut self, text: &str) -> Response {
        self.text("entry", "", text, theme().strong(), theme().c.text_strong)
    }
    /// The same, with an icon.
    pub fn strong_ent(&mut self, icon: &str, text: &str) -> Response {
        self.text("entry", icon, text, theme().strong(), theme().c.text_strong)
    }
    pub fn colored(&mut self, text: &str, c: Color) -> Response {
        self.text("entry", "", text, theme().font(), c)
    }
    /// A text with Markdown.
    pub fn md(&mut self, text: &str) -> Response {
        self.text("md", "", text, theme().font(), theme().c.text)
    }
    pub fn div(&mut self) -> Response {
        self.put("", node::Divider {})
    }

    pub fn btn(&mut self, icon: &str, text: &str, tip: &str) -> Response {
        self.add(Btn::new(text).icon(icon).tip(tip))
    }
    /// A button that is only an icon.
    pub fn ico(&mut self, icon: &str, tip: &str) -> Response {
        self.btn(icon, "", tip)
    }
    /// A button that turns something on and off.
    pub fn lit(&mut self, on: &mut bool, icon: &str, text: &str, tip: &str) -> Response {
        let mut r = self.hbtn(*on, icon, text, tip);
        if r.clicked() {
            *on = !*on;
            r.mark_changed();
        }
        r
    }
    pub fn hbtn(&mut self, on: bool, icon: &str, text: &str, tip: &str) -> Response {
        self.add(Btn::new(text).icon(icon).tip(tip).on(on))
    }
}

impl Btn {
    pub fn new(text: impl Into<String>) -> Btn {
        Btn::default().text(text)
    }
    pub fn tint(mut self, c: Color) -> Btn {
        self.tint = Some(c);
        self
    }
    pub fn ink(mut self, c: Color) -> Btn {
        self.ink = Some(c);
        self
    }
    /// Lit, or not.
    pub fn on(mut self, on: bool) -> Btn {
        self.on = Some(on);
        self
    }
    pub fn small_if(mut self, small: bool) -> Btn {
        self.small = small;
        self
    }
}

impl Widget for Btn {
    fn ui(self, ui: &mut Ui) -> Response {
        ui.put((self.icon.clone(), self.text.clone()), self)
    }
}

/// A lock: closed and gray, or open and bright.
pub fn padlock(ui: &mut Ui, locked: &mut bool, tip: &str) -> Response {
    two(ui, locked, ("lock", "lock-open"), tip)
}

/// An eye: open and bright, or closed and gray.
pub fn eye(ui: &mut Ui, seen: &mut bool, tip: &str) -> Response {
    let mut closed = !*seen;
    let r = two(ui, &mut closed, ("eye-off", "eye"), tip);
    *seen = !closed;
    r
}

fn two(ui: &mut Ui, gray: &mut bool, icon: (&str, &str), tip: &str) -> Response {
    let (icon, c) = if *gray { (icon.0, theme().c.muted) } else { (icon.1, theme().c.accent_light) };
    let mut r = ui.add(Btn::default().icon(icon).ink(c).flat().tip(tip));
    if r.clicked() {
        *gray = !*gray;
        r.mark_changed();
    }
    r
}

impl Choice {
    pub fn new(icon: impl Into<String>, text: impl Into<String>) -> Choice {
        Choice::default().icon(icon).text(text)
    }
    /// A title between the others.
    pub fn title(text: impl Into<String>) -> Choice {
        Choice::new("", text).line()
    }
}

impl From<&str> for Choice {
    fn from(s: &str) -> Choice {
        Choice::new("", s)
    }
}

impl From<String> for Choice {
    fn from(s: String) -> Choice {
        Choice::new("", s)
    }
}

// ----- controls ------------------------------------------------------------------------------------------------------

/// The functions of a control that say how it is, without what it sets.
macro_rules! says {
    ($t:ident: $($f:ident $k:tt),*) => { $(says!(one $f $k);)* };
    (one $f:ident s) => { pub fn $f(mut self, v: impl Into<String>) -> Self { self.n.$f = v.into(); self } };
    (one $f:ident b) => { pub fn $f(mut self, v: bool) -> Self { self.n.$f = v; self } };
    (one $f:ident y) => { pub fn $f(mut self) -> Self { self.n.$f = true; self } };
    (one $f:ident f) => { pub fn $f(mut self, v: f32) -> Self { self.n.$f = node::finite(v); self } };
    (one $f:ident d) => { pub fn $f(mut self, v: f64) -> Self { self.n.$f = v; self } };
    (one $f:ident n) => { pub fn $f(mut self, v: usize) -> Self { self.n.$f = v; self } };
}

/// A text field.
pub struct Field<'a> {
    text: &'a mut String,
    id: Option<u64>,
    n: node::Field,
}

/// What came of a field.
pub struct Typed {
    pub response: Response,
    /// Enter was pressed in it.
    pub entered: bool,
    /// It was left, by Enter, Tab or a click elsewhere.
    pub done: bool,
}

impl std::ops::Deref for Typed {
    type Target = Response;
    fn deref(&self) -> &Response {
        &self.response
    }
}

impl<'a> Field<'a> {
    pub fn new(text: &'a mut String) -> Field<'a> {
        Field { text, id: None, n: node::Field::default() }
    }
    says!(Field: faint s, icon s, tip s, lines n, high f, wide f, clear y, focus b, first y, bare y, right b, secret y, wrong b, enter_ends y, tab_types y);
    pub fn font(mut self, f: Font) -> Self {
        self.n.font = Some(f);
        self
    }
    pub fn ink(mut self, c: Color) -> Self {
        self.n.ink = Some(c);
        self
    }
    pub fn id(mut self, id: impl Hash) -> Self {
        self.id = Some(crate::ui::Id::new(id).0);
        self
    }
    pub fn show(mut self, ui: &mut Ui) -> Typed {
        self.n.text = self.text.clone();
        let mut response = ui.put((self.id, self.n.faint.clone()), self.n);
        if let Some(t) = response.set::<String>() {
            *self.text = t;
            response.changed = true;
        }
        let entered = matches!(response.did(), Some(Did::Entered));
        Typed { done: entered || response.lost_focus(), entered, response }
    }
}

/// A field whose text counts once it is left: what was typed, if it is another text then. `id` tells it apart from others there.
pub fn later(ui: &mut Ui, id: impl Hash, is: &str, how: impl for<'x> FnOnce(Field<'x>) -> Field<'x>) -> Option<String> {
    let id = ui.scope_id().with(id);
    let mut s = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| is.to_string());
    let r = how(Field::new(&mut s).id(id.0)).show(ui);
    if r.has_focus() && !r.entered {
        ui.data_mut(|d| d.insert_temp(id, s));
        return None;
    }
    ui.data_mut(|d| d.remove::<String>(id));
    (s != is).then_some(s)
}

/// Tags that can be added and taken away.
pub struct Tags<'a> {
    pub faint: &'a str,
    pub known: &'a [String],
    pub hue: Option<f32>,
}

impl Tags<'_> {
    pub fn show(&self, ui: &mut Ui, tags: &mut Vec<String>) -> bool {
        let r = ui.put(self.faint, node::Tags { all: tags.clone(), faint: self.faint.into(), known: self.known.to_vec(), hue: self.hue });
        r.set().map(|t| *tags = t).is_some()
    }
}

/// One of several, out of a list that comes down.
pub struct Drop {
    n: node::Drop,
}

impl Drop {
    pub fn new<C: Into<Choice>>(all: impl IntoIterator<Item = C>) -> Drop {
        Drop { n: node::Drop { all: all.into_iter().map(Into::into).collect(), ..Default::default() } }
    }
    says!(Drop: faint s, tip s, wide f, icon s, bare y);
    pub fn show(mut self, ui: &mut Ui, n: &mut Option<usize>) -> Response {
        self.n.now = *n;
        let mut r = ui.put((self.n.icon.clone(), self.n.tip.clone()), self.n);
        if let Some(x) = r.set::<usize>() {
            *n = Some(x);
            r.changed = true;
        }
        r
    }
    pub fn of<T: PartialEq + Clone>(self, ui: &mut Ui, value: &mut T, values: &[T]) -> bool {
        let mut n = values.iter().position(|v| v == value);
        let r = self.show(ui, &mut n);
        if let Some(v) = n.filter(|_| r.changed).and_then(|n| values.get(n)) {
            *value = v.clone();
        }
        r.changed
    }
}

/// What a control for numbers can set.
pub trait Numeric: Copy {
    const WHOLE: bool;
    fn to_f64(self) -> f64;
    fn from_f64(v: f64) -> Self;
}

macro_rules! numeric {
    ($($t:ty, $whole:literal;)*) => { $(impl Numeric for $t {
        const WHOLE: bool = $whole;
        fn to_f64(self) -> f64 { self as f64 }
        fn from_f64(v: f64) -> Self { if $whole { v.round() as $t } else { v as $t } }
    })* };
}
numeric! { f32, false; f64, false; i8, true; i16, true; i32, true; i64, true; isize, true; u8, true; u16, true; u32, true; u64, true; usize, true; }

/// Sets `v` to what somebody made of it.
fn number<T: Numeric>(r: &mut Response, v: &mut T) {
    if let Some(x) = r.set::<f64>() {
        *v = T::from_f64(x);
        r.changed = true;
    }
}

/// A box with a number.
pub struct Num<'a, T: Numeric> {
    v: &'a mut T,
    n: node::Num,
}

impl<'a, T: Numeric> Num<'a, T> {
    pub fn new(v: &'a mut T) -> Num<'a, T> {
        let n = node::Num { value: v.to_f64(), step: if T::WHOLE { 1.0 } else { 0.0 }, whole: T::WHOLE, ..Default::default() };
        Num { v, n }
    }
    says!(Num: step d, unit s, tip s, name s, wide f, arrows y, endless y, typing b, mixed b, bare y);
    pub fn range(mut self, min: f64, max: f64) -> Self {
        (self.n.min, self.n.max) = (Some(min), Some(max));
        self
    }
}

impl<T: Numeric> Widget for Num<'_, T> {
    fn ui(self, ui: &mut Ui) -> Response {
        let mut r = ui.put((self.n.name.clone(), self.n.tip.clone()), self.n);
        number(&mut r, self.v);
        r
    }
}

/// A slider, or one with two ends.
pub struct Slide<'a, T: Numeric> {
    v: &'a mut T,
    high: Option<&'a mut T>,
    n: node::Slide,
}

impl<'a, T: Numeric> Slide<'a, T> {
    pub fn new(v: &'a mut T, from: f64, to: f64) -> Slide<'a, T> {
        let n = node::Slide { value: v.to_f64(), from, to, whole: T::WHOLE, ..Default::default() };
        Slide { v, high: None, n }
    }
    pub fn range(low: &'a mut T, high: &'a mut T, from: f64, to: f64) -> Slide<'a, T> {
        let mut s = Slide::new(low, from, to);
        s.n.high = Some(high.to_f64());
        s.high = Some(high);
        s
    }
    says!(Slide: step d, log y, upright y, long f, tip s, name s);
    pub fn marks(mut self, m: impl IntoIterator<Item = f64>) -> Self {
        self.n.marks = m.into_iter().collect();
        self
    }
    pub fn colors(mut self, c: Vec<Color>) -> Self {
        self.n.colors = c;
        self
    }
}

impl<T: Numeric> Widget for Slide<'_, T> {
    fn ui(self, ui: &mut Ui) -> Response {
        let mut r = ui.put((self.n.name.clone(), self.n.tip.clone()), self.n);
        match self.high {
            None => number(&mut r, self.v),
            Some(h) => {
                if let Some([a, b]) = r.set::<[f64; 2]>() {
                    (*self.v, *h) = (T::from_f64(a), T::from_f64(b));
                    r.changed = true;
                }
            }
        }
        r
    }
}

/// A time of the day, or a duration, in milliseconds.
pub struct TimeBox<'a> {
    ms: &'a mut i64,
    n: node::Time,
}

impl<'a> TimeBox<'a> {
    pub fn new(ms: &'a mut i64) -> TimeBox<'a> {
        let n = node::Time { ms: *ms, ..Default::default() };
        TimeBox { ms, n }
    }
    says!(TimeBox: duration y, seconds y, millis y, tip s);
    pub fn show(self, ui: &mut Ui) -> Response {
        let mut r = ui.put(self.n.tip.clone(), self.n);
        if let Some(x) = r.set::<i64>() {
            *self.ms = x;
            r.changed = true;
        }
        r
    }
}

/// A day out of a calendar.
pub struct Day<'a> {
    day: &'a mut Option<Date>,
    n: node::Day,
}

impl<'a> Day<'a> {
    pub fn new(day: &'a mut Option<Date>, today: Date) -> Day<'a> {
        let n = node::Day { day: day.map_or(String::new(), |d| d.to_string()), today: today.to_string(), ..Default::default() };
        Day { day, n }
    }
    says!(Day: faint s, text s, tip s, wide f);
    /// Those with something on them.
    pub fn marked(mut self, all: impl IntoIterator<Item = Date>) -> Self {
        self.n.marked = all.into_iter().map(|d| d.to_string()).collect();
        self
    }
    pub fn show(self, ui: &mut Ui) -> Response {
        let mut r = ui.put(self.n.tip.clone(), self.n);
        if let Some(x) = r.set::<String>() {
            *self.day = x.parse().ok();
            r.changed = true;
        }
        r
    }
}

/// A month with its days, as wide as there is room.
pub struct Month<'a> {
    month: &'a mut Date,
    n: node::Month,
}

impl<'a> Month<'a> {
    /// `month`: a day of the one in sight. It changes as somebody turns the pages.
    pub fn new(month: &'a mut Date, today: Date) -> Month<'a> {
        let n = node::Month { month: month.to_string(), today: today.to_string(), wide: true, ..Default::default() };
        Month { month, n }
    }
    says!(Month: drags y, tip s);
    /// Small, with a row of its own for the year: for a pop-up.
    pub fn small(mut self) -> Self {
        self.n.wide = false;
        self
    }
    /// The first and the last of the selected days.
    pub fn chosen(mut self, from: Date, to: Date) -> Self {
        (self.n.day, self.n.to) = (from.to_string(), to.to_string());
        self
    }
    /// Those with something on them.
    pub fn marked(mut self, all: impl IntoIterator<Item = Date>) -> Self {
        self.n.marked = all.into_iter().map(|d| d.to_string()).collect();
        self
    }
    /// How full days are, from 0 to 1.
    pub fn full(mut self, all: impl IntoIterator<Item = (Date, f32)>) -> Self {
        self.n.full = all.into_iter().map(|(d, k)| (d.to_string(), node::finite(k))).collect();
        self
    }
    /// The day that was clicked, or the first and the last one that somebody dragged over.
    pub fn show(self, ui: &mut Ui) -> Option<(Date, Date)> {
        let [month, from, to] = ui.put("", self.n).set::<[String; 3]>()?;
        if let Ok(m) = month.parse() {
            *self.month = m;
        }
        Some((from.parse().ok()?, to.parse().ok()?))
    }
}

/// A name with what sets a value at its right.
#[derive(Default)]
pub struct Setv<'a> {
    lock: Option<&'a mut bool>,
    n: node::Setv,
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Set {
    pub changed: bool,
    /// The value of the active item is to go to the other selected ones.
    pub copied: bool,
}

impl<'a> Setv<'a> {
    pub fn new(icon: impl Into<String>, title: impl Into<String>) -> Setv<'a> {
        Setv { lock: None, n: node::Setv::default().icon(icon).title(title) }
    }
    says!(Setv: tip s, mixed b, copy b, back s);
    pub fn lock(mut self, l: &'a mut bool) -> Self {
        self.n.lock = Some(*l);
        self.lock = Some(l);
        self
    }
    pub fn share(mut self, s: f32) -> Self {
        self.n.share = Some(s);
        self
    }
    /// Leaves room for what brings the usual value back, also while it isn't needed.
    pub fn resets(mut self, r: bool) -> Self {
        self.n.resets = self.n.resets.or(r.then_some(false));
        self
    }

    /// With whatever sets the value: `f` gets the room for it and says whether the value changed. `reset`: what brings the usual value
    /// back, if it isn't there.
    pub fn show(mut self, ui: &mut Ui, reset: Option<&mut dyn FnMut()>, f: impl FnOnce(&mut Ui, f32) -> bool) -> Set {
        if reset.is_some() {
            self.n.resets = Some(true);
        }
        let n = ui.hold(self.n.title.clone(), self.n, |ui| {
            let w = ui.available_width();
            f(ui, w)
        });
        let mut done = Set { changed: n.inner, copied: false };
        match n.response.set::<String>().as_deref() {
            Some("lock") => {
                if let Some(l) = self.lock {
                    *l = !*l;
                }
            }
            Some("copy") => done.copied = true,
            Some("reset") => {
                if let Some(f) = reset {
                    f();
                    done.changed = true;
                }
            }
            _ => {}
        }
        done
    }

    pub fn slide<T: Numeric + PartialEq>(self, ui: &mut Ui, v: &mut T, from: f64, to: f64, step: f64, unit: &str, usual: T) -> Set {
        let (mixed, mut now) = (self.n.mixed, *v);
        let mut back = false;
        let mut f = || back = true;
        let mut done = self.resets(true).show(ui, if now != usual { Some(&mut f) } else { None }, |ui, _| {
            let a = ui.add(Slide::new(&mut now, from, to).step(step)).changed();
            let b = ui.add(Num::new(&mut now).range(from, to).step(step).unit(unit).mixed(mixed)).changed();
            a | b
        });
        if back {
            now = usual;
            done.changed = true;
        }
        *v = now;
        done
    }

    /// A slider over names: its place says how much of something there is.
    pub fn steps(self, ui: &mut Ui, n: &mut usize, names: &[String], usual: usize) -> Set {
        if names.is_empty() {
            return Set::default();
        }
        let (title, now, last) = (self.n.title.clone(), *n, names.len() - 1);
        let mut back = false;
        let mut f = || back = true;
        let mut done = self.resets(true).show(ui, (now != usual).then_some(&mut f as &mut dyn FnMut()), |ui, _| {
            let mut s = Slide::new(n, 0.0, last.max(1) as f64).name(title);
            s.n.names = names.to_vec();
            ui.add(s).changed()
        });
        if back {
            (*n, done.changed) = (usual, true);
        }
        *n = (*n).min(last);
        done
    }

    pub fn number<T: Numeric>(self, ui: &mut Ui, v: &mut T, range: std::ops::RangeInclusive<f64>, step: f64, unit: &str) -> bool {
        let mixed = self.n.mixed;
        self.show(ui, None, |ui, w| ui.add(Num::new(v).range(*range.start(), *range.end()).step(step).unit(unit).mixed(mixed).wide(w)).changed()).changed
    }

    pub fn switch(self, ui: &mut Ui, v: &mut bool, usual: bool) -> Set {
        let (now, mut back) = (*v, false);
        let mut f = || back = true;
        let mut done = self.resets(true).show(ui, if now != usual { Some(&mut f) } else { None }, |ui, _| toggle::switch(ui, v, "").changed());
        if back {
            *v = usual;
            done.changed = true;
        }
        done
    }

    pub fn choose<T: PartialEq + Clone>(self, ui: &mut Ui, v: &mut T, all: &[(T, &str)], usual: Option<T>) -> Set {
        let mut back = false;
        let mut f = || back = true;
        let unusual = usual.as_ref().is_some_and(|u| u != v);
        let mut done = self.resets(usual.is_some()).show(ui, if unusual { Some(&mut f) } else { None }, |ui, w| {
            let mut n = all.iter().position(|a| a.0 == *v);
            let r = Drop::new(all.iter().map(|a| a.1)).wide(w).show(ui, &mut n);
            if let Some(a) = n.filter(|_| r.changed()).and_then(|n| all.get(n)) {
                *v = a.0.clone();
            }
            r.changed()
        });
        if let Some(u) = usual.filter(|_| back) {
            *v = u;
            done.changed = true;
        }
        done
    }

    pub fn text(self, ui: &mut Ui, v: &mut String, faint: &str) -> Response {
        let mut r = None;
        self.show(ui, None, |ui, w| {
            let t = Field::new(v).faint(faint).wide(w).show(ui);
            let changed = t.response.changed();
            r = Some(t.response);
            changed
        });
        r.unwrap()
    }

    pub fn color(self, ui: &mut Ui, v: &mut Color, usual: Option<Color>) -> Set {
        let mut back = false;
        let mut f = || back = true;
        let unusual = usual.is_some_and(|u| u != *v);
        let mut done = self.resets(usual.is_some()).show(ui, if unusual { Some(&mut f) } else { None }, |ui, _| color_button(ui, v, true, "").changed());
        if let Some(u) = usual.filter(|_| back) {
            *v = u;
            done.changed = true;
        }
        done
    }
}

/// A field of a color, with a picker below it.
pub fn color_button(ui: &mut Ui, c: &mut Color, full: bool, tip: &str) -> Response {
    let mut r = ui.put(tip, node::Hue { color: *c, full, tip: tip.into() });
    if let Some(x) = r.set() {
        *c = x;
        r.changed = true;
    }
    r
}

/// One of twelve hues, side by side.
pub fn hues(ui: &mut Ui, hue: &mut f32) -> bool {
    let mut changed = false;
    for h in (0..12).map(|h| h as f32 * 30.0 + 5.0) {
        let (r, resp) = ui.allocate_exact_size(emath::vec2(17.0, 20.0), Sense::click());
        let (p, at) = (ui.painter(), middle(r));
        p.circle_filled(at, if resp.hovered() { 7.5 } else { 6.5 }, theme().hue(h));
        if (*hue - h).abs() < 15.0 {
            p.circle_stroke(at, 8.5, Stroke::new(1.5, theme().c.text_strong));
        }
        if resp.clicked() {
            (*hue, changed) = (h, true);
        }
    }
    changed
}

/// An icon out of all of them.
pub fn icon_button(ui: &mut Ui, id: impl Hash, now: &str, title: &str, first: &[String]) -> Option<String> {
    ui.put(id, node::Icon { now: now.into(), title: title.into(), first: first.to_vec() }).set()
}

/// A picture or a film that stands for something. The answer is the file of another one that was chosen, from
/// the user's folder on, or "" if it is to have none any more:
/// `pic(ui, "picture", node::Pic::default().file(f).icon("image").text("Picture of the dish"))`
pub fn pic(ui: &mut Ui, id: impl Hash, p: node::Pic) -> Option<String> {
    ui.put(id, p).set()
}

/// Keys as they are pressed.
pub fn hotkey_button(ui: &mut Ui, keys: &mut String, faint: &str) -> bool {
    let r = ui.put(faint, node::Hotkey { keys: keys.clone(), faint: faint.into(), ..Default::default() });
    r.set().map(|k| *keys = k).is_some()
}

pub mod toggle {
    use super::*;

    fn one(ui: &mut Ui, how: &str, on: &mut bool, text: &str) -> Response {
        let mut r = ui.put((how, text), node::Toggle { how: how.into(), on: Some(*on), text: text.into() });
        if let Some(x) = r.set() {
            *on = x;
            r.changed = true;
        }
        r
    }
    pub fn check(ui: &mut Ui, on: &mut bool, text: &str) -> Response {
        one(ui, "check", on, text)
    }
    pub fn switch(ui: &mut Ui, on: &mut bool, text: &str) -> Response {
        one(ui, "switch", on, text)
    }
    /// For several things at once, of which some are and some aren't.
    pub fn check_all(ui: &mut Ui, on: &mut Option<bool>, text: &str) -> Response {
        let mut r = ui.put(("check", text), node::Toggle { how: "check".into(), on: *on, text: text.into() });
        if let Some(x) = r.set::<bool>() {
            *on = Some(x);
            r.changed = true;
        }
        r
    }
    pub fn radio(ui: &mut Ui, on: bool, text: &str) -> Response {
        ui.put(("radio", text), node::Toggle { how: "radio".into(), on: Some(on), text: text.into() })
    }

    fn of<T: PartialEq + Clone>(ui: &mut Ui, how: &str, value: &mut T, all: Vec<(T, Choice)>, wide: f32) -> bool {
        let now = all.iter().position(|a| a.0 == *value);
        let (values, all): (Vec<T>, Vec<Choice>) = all.into_iter().unzip();
        let r = ui.put(how, node::One { how: how.into(), all, now, wide, counts: vec![] });
        let Some(v) = r.set::<usize>().and_then(|n| values.into_iter().nth(n)) else { return false };
        *value = v;
        true
    }
    pub fn radios<T: PartialEq + Clone>(ui: &mut Ui, value: &mut T, all: &[(T, &str)]) -> bool {
        of(ui, "radios", value, all.iter().map(|(v, t)| (v.clone(), Choice::new("", *t))).collect(), 0.0)
    }
    /// Buttons beside each other, of which one is on: for each the value, the icon, the text and the tooltip.
    pub fn segments<T: PartialEq + Clone>(ui: &mut Ui, value: &mut T, all: &[(T, &str, &str, &str)]) -> bool {
        segments_wide(ui, value, all, 0.0)
    }
    pub fn segments_wide<T: PartialEq + Clone>(ui: &mut Ui, value: &mut T, all: &[(T, &str, &str, &str)], wide: f32) -> bool {
        of(ui, "segments", value, all.iter().map(|(v, i, t, tip)| (v.clone(), Choice::new(*i, *t).tip(*tip))).collect(), wide)
    }
    /// A button that goes to the next one with each click: for each the icon, the text and the tooltip.
    pub fn cycle(ui: &mut Ui, n: &mut usize, all: &[(&str, &str, &str)]) -> Response {
        let all = all.iter().map(|(i, t, tip)| Choice::new(*i, *t).tip(*tip)).collect();
        let mut r = ui.put("cycle", node::One { how: "cycle".into(), all, now: Some(*n), ..Default::default() });
        if let Some(x) = r.set() {
            *n = x;
            r.changed = true;
        }
        r
    }
    pub fn rate(ui: &mut Ui, stars: &mut u32, of: u32) -> Response {
        let mut r = ui.put("rate", node::Rate { stars: *stars as usize, of: of as usize });
        if let Some(x) = r.set() {
            *stars = x;
            r.changed = true;
        }
        r
    }
}

// ----- where things are ----------------------------------------------------------------------------------------------

/// A row whose things are in the middle of its height.
pub fn row<R>(ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    ui.group(node::Group::default().how("line"), f)
}

/// A row with something at each of its ends.
pub fn ends<L, R>(ui: &mut Ui, left: impl FnOnce(&mut Ui) -> L, right: impl FnOnce(&mut Ui) -> R) -> (L, R) {
    ui.group(node::Group::default().how("ends"), |ui| (ui.hold("left", node::Group::default(), left).inner, ui.hold("right", node::Group::default(), right).inner)).inner
}

pub fn scroll_y<R>(ui: &mut Ui, id: impl Hash, f: impl FnOnce(&mut Ui) -> R) -> R {
    ui.hold(id, node::Scroll::default(), f).inner
}
pub fn scroll_x<R>(ui: &mut Ui, id: impl Hash, f: impl FnOnce(&mut Ui) -> R) -> R {
    ui.hold(id, node::Scroll::default().across(true), f).inner
}

/// Columns beside each other that share the room, as large as `shares` says at first. The edges between them can be dragged.
pub fn split(ui: &mut Ui, id: impl Hash, shares: &[f32], least: f32, mut f: impl FnMut(&mut Ui, usize)) {
    ui.hold(id, node::Split { shares: shares.to_vec(), least }, |ui| (0..shares.len()).for_each(|i| drop(ui.hold(i, node::Group::default(), |ui| f(ui, i)))));
}

/// Columns beside each other, each on a ground of its own, between which things can be carried.
#[derive(Default)]
pub struct Columns {
    n: node::Columns,
    takes: Vec<String>,
}

impl Columns {
    /// None gets narrower than `least`. What doesn't fit then scrolls.
    pub fn new(least: f32) -> Columns {
        Columns { n: node::Columns::default().least(least), takes: vec![] }
    }
    /// This one stands out.
    pub fn lit(mut self, n: usize) -> Self {
        self.n.lit.push(n);
        self
    }
    /// The mouse can carry loads of these kinds into them.
    pub fn takes(mut self, kinds: &[&str]) -> Self {
        self.takes = kinds.iter().map(|k| k.to_string()).collect();
        self
    }
    /// The answer: what was let go over one of them just now, and over which.
    pub fn show(self, ui: &mut Ui, id: impl Hash, n: usize, mut f: impl FnMut(&mut Ui, usize)) -> Option<(usize, crate::say::Load)> {
        let r = ui.hold(id, self.n, |ui| (0..n).for_each(|i| drop(ui.hold(i, node::Group::default(), |ui| f(ui, i))))).response;
        if let Some(mut n) = r.node() {
            n.takes = self.takes;
        }
        r.set()
    }
}

/// A list without an end: things of any height, each with a number, of which only those in sight are described.
pub struct Reel {
    id: String,
    n: node::Reel,
}

/// What is in sight of a list.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ReelShown {
    pub first: i64,
    pub last: i64,
    /// The one in the middle.
    pub mid: i64,
    /// A button of the mouse was pressed in this one just now.
    pub pressed: Option<i64>,
}

/// What the core says of it. `go`: the last way to one of them that it has carried out.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReelSaid {
    Sight { go: u64, first: i64, last: i64, mid: i64 },
    Pressed(i64),
}

#[derive(Clone, Copy, Default)]
struct Reeled {
    /// What it was sent to last.
    go: Option<(u64, i64, bool)>,
    sight: Option<(u64, ReelShown)>,
}

impl Reel {
    /// With the numbers from `from` to `to`.
    pub fn new(id: &str, from: i64, to: i64) -> Reel {
        Reel { id: id.into(), n: node::Reel { from, to: to.max(from), guess: 100.0, ..Default::default() } }
    }
    /// How high one of them is for now, until it was seen.
    pub fn guess(mut self, high: f32) -> Self {
        self.n.guess = node::finite(high);
        self
    }
    /// The list that is put here next goes to one of them: its beginning to the upper edge, or its end to the lower one.
    pub fn go(ui: &Ui, id: &str, n: i64, end: bool) {
        let key = ui.would_be(("Reel", id));
        ui.data_mut(|d| {
            let r = d.get_temp_mut_or_default::<Reeled>(key);
            r.go = Some((r.go.map_or(1, |g| g.0 + 1), n, end));
        });
    }
    /// `f` describes one of them. The answer is nothing until the core has said what is in sight.
    pub fn show(mut self, ui: &mut Ui, mut f: impl FnMut(&mut Ui, i64)) -> Option<ReelShown> {
        let key = ui.would_be(("Reel", self.id.as_str()));
        let mut r = ui.data(|d| d.get_temp::<Reeled>(key)).unwrap_or_default();
        let mut pressed = None;
        match ui.ctx().did(key.0) {
            Some(Did::Set { to, .. }) => match serde_json::from_value(to) {
                Ok(ReelSaid::Sight { go, first, last, mid }) => r.sight = Some((go, ReelShown { first, last, mid, pressed: None })),
                Ok(ReelSaid::Pressed(n)) => pressed = Some(n),
                Err(_) => (),
            },
            _ => (),
        }
        ui.data_mut(|d| d.insert_temp(key, r));
        // Where it has been sent to, until it is there. A few more than are in sight: what comes next is there at once.
        let sight = r.sight.filter(|s| r.go.is_none_or(|g| g.0 == s.0)).map(|s| s.1);
        let (a, b) = match (sight, r.go) {
            (Some(s), _) => (s.first - 2, s.last + 2),
            (None, Some((_, n, true))) => (n - 5, n + 1),
            (None, Some((_, n, false))) => (n - 1, n + 5),
            (None, None) => (self.n.from, self.n.from + 6),
        };
        self.n.has = (a.max(self.n.from)..=b.min(self.n.to)).collect();
        self.n.go = r.go;
        let has = self.n.has.clone();
        ui.hold(&self.id, self.n, |ui| has.into_iter().for_each(|n| drop(ui.hold(n, node::Group::default(), |ui| f(ui, n)))));
        sight.map(|s| ReelShown { pressed, ..s })
    }
}

/// A card whose inside can be folded away.
pub fn nest(icon: impl Into<String>, title: impl Into<String>) -> Nest {
    Nest { id: None, n: node::Nest::default().icon(icon).title(title) }
}

pub struct Nest {
    id: Option<u64>,
    n: node::Nest,
}

pub struct Nested<R> {
    pub open: bool,
    pub head: Response,
    /// Nothing while it is folded away.
    pub body: Option<R>,
}

impl Nest {
    says!(Nest: info s, says s, closed y, fixed y, mini y, drag y, dim b);
    pub fn tip(mut self, s: impl Into<String>) -> Self {
        self.n.about = s.into();
        self
    }
    pub fn tint(mut self, hue: f32) -> Self {
        self.n.tint = Some(hue);
        self
    }
    pub fn id(mut self, id: impl Hash) -> Self {
        self.id = Some(crate::ui::Id::new(id).0);
        self
    }
    fn label(&self) -> (Option<u64>, String) {
        (self.id, if self.id.is_some() { String::new() } else { self.n.title.clone() })
    }
    pub fn show<R>(self, ui: &mut Ui, body: impl FnOnce(&mut Ui) -> R) -> Nested<R> {
        self.show_with(ui, |_| (), body)
    }
    /// With something at the right of its title.
    pub fn show_with<R>(self, ui: &mut Ui, right: impl FnOnce(&mut Ui), body: impl FnOnce(&mut Ui) -> R) -> Nested<R> {
        let usual = !self.n.closed;
        let fixed = self.n.fixed;
        let head = ui.put(self.label(), self.n);
        let set = ui.data_mut(|d| {
            let s = d.get_temp::<Folded>(head.id);
            d.remove::<Folded>(head.id);
            s
        });
        if let Some(Folded(on)) = set {
            head.set_open(on);
        }
        let open = fixed || head.open(usual);
        let body = head.fill(|ui| {
            ui.hold("right", node::Group::default(), right);
            open.then(|| ui.hold("body", node::Group::default(), body).inner)
        });
        Nested { open, head, body }
    }
}

#[derive(Clone)]
struct Folded(bool);

/// Opens or closes a nest from outside: the next time that it is shown in this group.
pub fn set_open(ui: &mut Ui, id: impl Hash, title: &str, open: bool) {
    let id = Some(crate::ui::Id::new(id).0);
    let id = ui.would_be(("Nest", (id, title.to_string())));
    ui.data_mut(|d| d.insert_temp(id, Folded(open)));
}

/// A surface that holds things together.
pub fn seg() -> node::Seg {
    node::Seg::default()
}

impl node::Seg {
    pub fn tint(mut self, hue: f32) -> Self {
        self.tint = Some(hue);
        self
    }
    pub fn badge(self, icon: impl Into<String>, title: impl Into<String>) -> Self {
        self.icon(icon).title(title)
    }
    pub fn pad(mut self, p: f32) -> Self {
        self.pad = Some(p);
        self
    }
    pub fn show<R>(self, ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R {
        ui.hold("", self, f).inner
    }
}

// ----- what pops up --------------------------------------------------------------------------------------------------

pub mod pop {
    use super::*;

    fn below<R>(r: &Response, how: &str, f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
        r.fill(|ui| {
            let m = ui.put(how, node::Menu::default().how(how));
            // What is in it is only asked for once it is open.
            m.open(false).then(|| m.fill(f))
        })
    }
    /// A menu below a button. It goes away with a click on one of its rows.
    pub fn menu<R>(button: &Response, f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
        below(button, "menu", f)
    }
    /// The same, but clicks inside leave it open: for controls.
    pub fn panel<R>(button: &Response, f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
        below(button, "panel", f)
    }
    /// The menu of the right mouse button.
    pub fn context_menu<R>(r: &Response, f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
        below(r, "context", f)
    }
    pub fn submenu<R>(ui: &mut Ui, icon: &str, text: &str, f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
        let m = ui.put(text, node::Menu::default().how("sub").icon(icon).text(text));
        m.open(false).then(|| m.fill(f))
    }

    fn line(ui: &mut Ui, how: &str, icon: &str, text: &str, hot: &str, on: bool) -> Response {
        ui.put((icon, text), node::Row { how: how.into(), icon: icon.into(), text: text.into(), hot: hot.into(), on })
    }
    pub fn menu_item(ui: &mut Ui, icon: &str, text: &str, hot: &str) -> Response {
        line(ui, "", icon, text, hot, false)
    }
    pub fn menu_check(ui: &mut Ui, on: bool, text: &str, hot: &str) -> Response {
        line(ui, "check", "", text, hot, on)
    }
    pub fn menu_danger(ui: &mut Ui, icon: &str, text: &str, hot: &str) -> Response {
        line(ui, "danger", icon, text, hot, false)
    }
    pub fn menu_line(ui: &mut Ui) {
        line(ui, "line", "", "", "", false);
    }
    pub fn menu_title(ui: &mut Ui, text: &str) {
        line(ui, "title", "", text, "", false);
    }

    /// Asks before something is done that can't be taken back. Nothing until somebody has answered.
    pub fn confirm(ctx: &Ctx, id: &str, title: &str, text: &str, action: &str) -> Option<bool> {
        let r = ctx.root().put(id, node::Ask { title: title.into(), text: text.into(), action: action.into() });
        match r.did()? {
            Did::Ended { how } => Some(how == "done"),
            _ => None,
        }
    }

    /// How a pop-up ended, if it did.
    #[derive(Clone, Copy, PartialEq, Debug)]
    pub enum Ended {
        /// With the checkmark, or with Ctrl+Enter.
        Done,
        /// With the X, with Esc, or by a click elsewhere if it is a quick one.
        Left,
    }
}

/// A window that pops up. A quick one goes away as soon as something else is clicked; a long one has a grabber, and goes away with
/// its checkmark or its X.
pub struct Pop {
    id: u64,
    n: node::Pop,
}

pub struct Popped<R> {
    pub inner: R,
    pub ended: Option<pop::Ended>,
}

impl Pop {
    pub fn long(id: impl Hash, icon: impl Into<String>, title: impl Into<String>) -> Pop {
        Pop { id: crate::ui::Id::new(id).0, n: node::Pop { confirm: Some("Done".into()), ..node::Pop::default().icon(icon).title(title).wide(380.0) } }
    }
    pub fn quick(id: impl Hash) -> Pop {
        Pop { id: crate::ui::Id::new(id).0, n: node::Pop::default().quick().wide(380.0) }
    }
    says!(Pop: wide f, top y, danger y);
    /// What its checkmark does, or None if it has none.
    pub fn confirm(mut self, s: Option<&str>) -> Self {
        self.n.confirm = s.map(Into::into);
        self
    }
    /// Whether the checkmark works.
    pub fn can(mut self, can: bool) -> Self {
        self.n.can = Some(can);
        self
    }
    /// It comes up beside something in lanes or weeks: that with this id, wherever it was drawn. If it isn't there, in the middle.
    pub fn beside(mut self, lanes: &Response, id: u64) -> Self {
        self.n.by = Some((lanes.id.0, id));
        self
    }
    /// Its upper left corner at first, measured from that of the part.
    pub fn at(mut self, x: f32, y: f32) -> Self {
        self.n.at = Some([node::finite(x), node::finite(y)]);
        self
    }
    pub fn show<R>(self, ctx: &Ctx, f: impl FnOnce(&mut Ui) -> R) -> Popped<R> {
        let r = ctx.root().hold(self.id, self.n, f);
        let ended = match r.response.did() {
            Some(Did::Ended { how }) => Some(if how == "done" { pop::Ended::Done } else { pop::Ended::Left }),
            _ => None,
        };
        Popped { inner: r.inner, ended }
    }
}

// ----- what only shows -----------------------------------------------------------------------------------------------

pub mod show {
    use super::*;

    pub fn entry(ui: &mut Ui, icon: &str, text: &str, font: Font, color: Color) -> Response {
        ui.put("", node::Text { how: "entry".into(), icon: icon.into(), text: text.into(), font, color })
    }
    /// In the middle of an empty place: what would be there, and how it gets there.
    pub fn nothing(ui: &mut Ui, icon: &str, title: &str, text: &str) {
        ui.put("", node::Nothing_ { icon: icon.into(), title: title.into(), text: text.into() });
    }
    /// A line of a list: `line("Dentist").lead("15:00").dot(c).show(ui)`. It can be clicked as a whole.
    pub fn line(text: impl Into<String>) -> node::Line {
        node::Line::default().text(text)
    }
    /// A point in a color, with or without a word.
    pub fn point(ui: &mut Ui, color: Color, text: &str) -> Response {
        ui.put(text, node::Point { text: text.into(), color })
    }
    impl node::Line {
        /// A point at its beginning.
        pub fn dot(mut self, c: Color) -> Self {
            self.dot = Some(c);
            self
        }
        /// The color of its icon.
        pub fn ink(mut self, c: Color) -> Self {
            self.ink = Some(c);
            self
        }
        /// How much there is of it, from 0 to 1, as a bar behind it.
        pub fn part(mut self, part: f32) -> Self {
            self.part = Some(node::finite(part));
            self
        }
        pub fn show(self, ui: &mut Ui) -> Response {
            ui.put(self.text.clone(), self)
        }
        /// With something at its right. It is put there from the right to the left.
        pub fn show_with<R>(self, ui: &mut Ui, right: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
            ui.hold(self.text.clone(), self, right)
        }
    }
    pub fn chip(ui: &mut Ui, icon: &str, text: &str, hue: Option<f32>) -> Response {
        ui.put(text, node::Chip { icon: icon.into(), text: text.into(), hue })
    }
    pub fn progress(ui: &mut Ui, part: f32, wide: f32, text: &str, mark: Option<f32>) -> Response {
        ui.put("", node::Progress { part, wide, text: text.into(), mark })
    }
    pub fn ring(ui: &mut Ui, part: f32, size: f32, icon: &str) -> Response {
        ui.put("", node::Ring { part, size, icon: icon.into() })
    }
    impl node::Clock {
        /// So many milliseconds have passed, and it goes on.
        pub fn up(ms: i64) -> Self {
            node::Clock { ms, ..Default::default() }
        }
        /// So many are left.
        pub fn left(ms: i64) -> Self {
            node::Clock { ms, down: true, ..Default::default() }
        }
        /// A time that stands still.
        pub fn at(ms: i64) -> Self {
            node::Clock { ms, still: true, ..Default::default() }
        }
        /// With a ring around it that is full after so many milliseconds.
        pub fn ring(mut self, size: f32, of: i64) -> Self {
            (self.size, self.of) = (node::finite(size), of);
            self
        }
        pub fn color(mut self, c: Color) -> Self {
            self.color = Some(c);
            self
        }
        /// Another color for the last of it: for so many milliseconds.
        pub fn soon(mut self, ms: i64, c: Color) -> Self {
            self.soon = Some((ms, c));
            self
        }
        /// What it is written with, without a ring.
        pub fn font(mut self, f: Font) -> Self {
            self.font = Some(f);
            self
        }
        pub fn show(self, ui: &mut Ui) -> Response {
            ui.put("", self)
        }
    }
    pub use node::Clock;
    pub fn waits(ui: &mut Ui, size: f32) -> Response {
        ui.put("", node::Waits { size })
    }
    pub fn spark(ui: &mut Ui, values: &[f64], size: emath::Vec2, color: Color) -> Response {
        ui.put("", node::Spark { values: values.to_vec(), size: size.into(), color, bars: false })
    }
    pub fn bars(ui: &mut Ui, values: &[f64], size: emath::Vec2, color: Color) -> Response {
        ui.put("", node::Spark { values: values.to_vec(), size: size.into(), color, bars: true })
    }
    pub fn pie(ui: &mut Ui, values: &[(f64, Color)], size: f32) -> Response {
        ui.put("", node::Pie { values: values.to_vec(), size })
    }
    /// Keys as they are on a keyboard.
    pub fn keys(ui: &mut Ui, keys: &str) -> Response {
        ui.put(keys, node::Keys { keys: keys.into() })
    }
}
