//! Building radial menus: the tiling of standard menus and boxes, around a circle. Purple bullets are for slots, mint ones
//! for bands (steps, rays, heads, curves), blue ones for groups (faces, pies, slices). It only changes a [`Menu`] and says
//! where bullets and edges are; the editor draws them.

use egui::{Pos2, Vec2, vec2};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use umodo_core::menus::draw::{Radial, Shape, polar, slot_of};
use umodo_formats::types::menu::{Band, Curve, Face, Menu, MenuType, Pie, Ring, Slice, Slots};
use umodo_formats::types::metal::{Control, Part, Sizes};

/// A band: a straight or curved strip of slots.
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord, Hash)]
pub enum Line {
    Step { left: bool, face: usize, step: usize },
    Head { pie: usize, head: usize },
    Ray { pie: usize, ray: usize },
    Curve { ring: usize, curve: usize },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Spot {
    Center,
    Slot(Line, usize),
}

/// What a bullet does when it is clicked.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    /// Another slot of the band, at this place in it.
    Slot { of: Line, n: usize },
    /// Another band before or after this one: a step above or below, a curve counterclockwise or clockwise.
    Band { by: Line, after: bool },
    /// Another ring of curves, further out or further in.
    Ring { by: Line, out: bool },
    /// Another face, pie or slice beside the one that this band is in.
    Group { by: Line, after: bool },
    /// The first head of a pie, or its first ray.
    First { pie: usize, head: bool },
}

/// What can be taken out, or copied.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum What {
    Slot(Line, usize),
    Band(Line),
    Group(Line),
}

/// A band, whatever it is called in its type of menu.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Strip {
    pub slots: Vec<Part>,
    pub widths: Vec<f64>,
    pub fit: bool,
    pub arc: Option<[f64; 2]>,
    pub height: Option<f64>,
}

/// Where a slot is, by its path in the file: "/pies/0/rays/1/row/2".
pub fn spot(path: &str) -> Option<Spot> {
    let p: Vec<&str> = path.split('/').skip(1).collect();
    let n = |i: usize| p.get(i).and_then(|s| s.parse::<usize>().ok());
    if p.first() == Some(&"center") {
        return Some(Spot::Center);
    }
    let line = match (*p.first()?, *p.get(2)?) {
        (s @ ("left" | "right"), "steps") => Line::Step { left: s == "left", face: n(1)?, step: n(3)? },
        ("pies", "heads") => Line::Head { pie: n(1)?, head: n(3)? },
        ("pies", "rays") => Line::Ray { pie: n(1)?, ray: n(3)? },
        ("rings", "curves") => Line::Curve { ring: n(1)?, curve: n(3)? },
        _ => return None,
    };
    Some(Spot::Slot(line, if p.get(4) == Some(&"row") { n(5)? } else { 0 }))
}

/// The path of a slot, which depends on whether its band has others.
pub fn path(m: &Menu, s: Spot) -> String {
    let Spot::Slot(l, i) = s else { return "/center".into() };
    let (at, row) = match l {
        Line::Step { left, face, step } => (format!("/{}/{face}/steps/{step}", if left { "left" } else { "right" }), m_side(m, left).get(face).and_then(|f| f.steps.get(step)).is_some_and(|b| matches!(b, Band::Row(_)))),
        Line::Head { pie, head } => (format!("/pies/{pie}/heads/{head}"), m.pies.get(pie).and_then(|p| p.heads.get(head)).is_some_and(|b| matches!(b, Band::Row(_)))),
        Line::Ray { pie, ray } => (format!("/pies/{pie}/rays/{ray}"), m.pies.get(pie).and_then(|p| p.rays.get(ray)).is_some_and(|b| matches!(b, Band::Row(_)))),
        Line::Curve { ring, curve } => (format!("/rings/{ring}/curves/{curve}"), m.rings.get(ring).and_then(|r| r.curves.get(curve)).is_some_and(|b| matches!(b, Band::Row(_)))),
    };
    if row { format!("{at}/row/{i}") } else { at }
}

fn m_side(m: &Menu, left: bool) -> &Vec<Face> {
    if left { &m.left } else { &m.right }
}

fn side(m: &mut Menu, left: bool) -> &mut Vec<Face> {
    if left { &mut m.left } else { &mut m.right }
}

fn bands(m: &mut Menu, l: Line) -> Option<(&mut Vec<Band<Slots>>, usize)> {
    match l {
        Line::Step { left, face, step } => Some((&mut side(m, left).get_mut(face)?.steps, step)),
        Line::Head { pie, head } => Some((&mut m.pies.get_mut(pie)?.heads, head)),
        Line::Ray { pie, ray } => Some((&mut m.pies.get_mut(pie)?.rays, ray)),
        Line::Curve { .. } => None,
    }
}

pub fn get(m: &Menu, l: Line) -> Option<Strip> {
    let of = |b: &Band<Slots>| match b {
        Band::Slot(p) => Strip { slots: vec![(**p).clone()], ..Default::default() },
        Band::Row(r) => Strip { slots: r.row.clone(), widths: r.widths.clone(), fit: r.sizes == Some(Sizes::Fit), ..Default::default() },
    };
    match l {
        Line::Step { left, face, step } => m_side(m, left).get(face)?.steps.get(step).map(of),
        Line::Head { pie, head } => m.pies.get(pie)?.heads.get(head).map(of),
        Line::Ray { pie, ray } => m.pies.get(pie)?.rays.get(ray).map(of),
        Line::Curve { ring, curve } => m.rings.get(ring)?.curves.get(curve).map(|c| match c {
            Band::Slot(p) => Strip { slots: vec![(**p).clone()], ..Default::default() },
            Band::Row(r) => Strip { slots: r.row.clone(), widths: r.widths.clone(), fit: r.sizes == Some(Sizes::Fit), arc: r.arc, height: r.height },
        }),
    }
}

pub fn put(m: &mut Menu, l: Line, s: Strip) {
    let plain = s.slots.len() == 1 && s.widths.is_empty() && !s.fit;
    let sizes = s.fit.then_some(Sizes::Fit);
    if let Line::Curve { ring, curve } = l {
        let c = if plain && s.arc.is_none() && s.height.is_none() { Band::Slot(Box::new(s.slots.into_iter().next().unwrap_or_default())) } else { Band::Row(Curve { row: s.slots, arc: s.arc, height: s.height, widths: s.widths, sizes }) };
        if let Some(x) = m.rings.get_mut(ring).and_then(|r| r.curves.get_mut(curve)) {
            *x = c;
        }
        return;
    }
    let b = if plain { Band::Slot(Box::new(s.slots.into_iter().next().unwrap_or_default())) } else { Band::Row(Slots { row: s.slots, widths: s.widths, sizes }) };
    if let Some((l, n)) = bands(m, l) && let Some(x) = l.get_mut(n) {
        *x = b;
    }
}

fn empty<B>() -> Band<B> {
    Band::Slot(Box::default())
}

/// All bands, in reading order.
pub fn lines(m: &Menu) -> Vec<Line> {
    let mut l = vec![];
    for left in [true, false] {
        l.extend(m_side(m, left).iter().enumerate().flat_map(|(face, f)| (0..f.steps.len()).map(move |step| Line::Step { left, face, step })));
    }
    for (pie, p) in m.pies.iter().enumerate() {
        l.extend((0..p.heads.len()).map(|head| Line::Head { pie, head }));
        l.extend((0..p.rays.len()).map(|ray| Line::Ray { pie, ray }));
    }
    for (ring, r) in m.rings.iter().enumerate() {
        l.extend((0..r.curves.len()).map(|curve| Line::Curve { ring, curve }));
    }
    l
}

/// Whether an automenu fills this band. Nothing can be added inside of it.
pub fn is_auto(m: &Menu, l: Line) -> bool {
    get(m, l).is_some_and(|s| s.slots.iter().any(|p| p.is(Control::Auto).is_some()))
}

/// Whether it fills all of the group. No band can be added there.
pub fn fills_group(m: &Menu, l: Line) -> bool {
    get(m, l).is_some_and(|s| s.slots.iter().any(|p| p.is(Control::Auto).is_some() && p.more.grows.is_some()))
}

/// An automenu gets all of its group: a face, the rays or the heads of a pie, or a slice. What else is there has to be empty,
/// and goes. Returns where the band is then.
pub fn own_group(m: &mut Menu, l: Line) -> Result<Line, &'static str> {
    let me = get(m, l).ok_or("Choose a slot first")?;
    let free = |s: &Strip| s.slots.iter().all(|p| *p == Part::default());
    let in_group = |x: &Line| match (*x, l) {
        (Line::Step { left: a, face: b, .. }, Line::Step { left, face, .. }) => (a, b) == (left, face),
        (Line::Head { pie: a, .. }, Line::Head { pie, .. }) | (Line::Ray { pie: a, .. }, Line::Ray { pie, .. }) => a == pie,
        _ => false,
    };
    const FULL: &str = "The other slots of its group have to be empty first";
    if let Line::Curve { ring, curve } = l {
        let x = mid(arcs(m, ring)[curve]);
        let Some(s) = slice_at(m, ring, x) else {
            // Nothing keeps it from growing outwards, if it is a ring of its own.
            return if arcs(m, ring).len() == 1 { Ok(l) } else { slice(m, ring, &[curve]).map(|()| l) };
        };
        let (arc, first) = (m.slices[s].arc, m.slices[s].ring.unwrap_or(0) as usize);
        let there = |m: &Menu| -> Vec<Line> { (first..m.rings.len()).flat_map(|ring| arcs(m, ring).into_iter().enumerate().filter(|(_, a)| within(mid(*a), arc)).map(move |(curve, _)| Line::Curve { ring, curve }).collect::<Vec<_>>()).collect() };
        let all = there(m);
        if all.iter().filter(|x| **x != l).any(|x| !get(m, *x).is_some_and(|s| free(&s))) {
            return Err(FULL);
        }
        // It goes into the first of them, and all others are taken out.
        put(m, all[0], Strip { arc: get(m, all[0]).and_then(|s| s.arc), ..me });
        while let Some(x) = there(m).get(1).copied() {
            take_out(m, What::Band(x));
        }
        return Ok(all[0]);
    }
    if lines(m).iter().filter(|x| **x != l && in_group(x)).any(|x| !get(m, *x).is_some_and(|s| free(&s))) {
        return Err(FULL);
    }
    let Some((all, n)) = bands(m, l) else { return Ok(l) };
    let one = all.swap_remove(n);
    *all = vec![one];
    Ok(moved(l, 0))
}

/// How a new radial menu begins.
pub fn fresh(kind: MenuType) -> Menu {
    let mut m = Menu { r#type: Some(kind), center: Some(Part::default()), center_size: Some(44.0), ..Default::default() };
    m.head.umodo = "menu/1".into();
    match kind {
        MenuType::Wings => {
            m.left = vec![Face { steps: vec![empty(), empty(), empty()], ..Default::default() }];
            m.right = m.left.clone();
        }
        MenuType::Shine => m.pies = vec![Pie { rays: vec![empty(), empty()], heads: vec![empty()], ..Default::default() }; 2],
        MenuType::Rings => m.rings = vec![Ring { curves: vec![empty(), empty()], ..Default::default() }],
        MenuType::Standard => {}
    }
    m
}

// ----- rings --------------------------------------------------------------------------------------------------

/// Where each curve of a ring begins and ends, as shares of the circle. Those without an arc of their own share it evenly.
pub fn arcs(m: &Menu, ring: usize) -> Vec<[f64; 2]> {
    let Some(r) = m.rings.get(ring) else { return vec![] };
    let n = r.curves.len().max(1) as f64;
    r.curves.iter().enumerate().map(|(i, c)| match c { Band::Row(Curve { arc: Some(a), .. }) => *a, _ => [i as f64 / n, (i + 1) as f64 / n] }).collect()
}

fn round(a: [f64; 2]) -> [f64; 2] {
    a.map(|x| (x * 1e5).round() / 1e5)
}

fn set_arcs(m: &mut Menu, ring: usize, a: &[[f64; 2]]) {
    // Nothing is written about a ring that is shared evenly.
    let n = a.len() as f64;
    let even = m.slices.iter().all(|s| s.ring.unwrap_or(0) as usize > ring) && a.iter().enumerate().all(|(i, a)| (a[0] - i as f64 / n).abs() < 2e-5 && (a[1] - (i + 1) as f64 / n).abs() < 2e-5);
    for (curve, a) in a.iter().enumerate() {
        let l = Line::Curve { ring, curve };
        if let Some(s) = get(m, l) {
            put(m, l, Strip { arc: (!even).then(|| round(*a)), ..s });
        }
    }
}

fn within(x: f64, [a, b]: [f64; 2]) -> bool {
    b - a >= 1.0 - 1e-6 || (x - a).rem_euclid(1.0) < b - a - 1e-9
}

fn mid([a, b]: [f64; 2]) -> f64 {
    (a + b) / 2.0
}

/// The slice that a place on a ring lies in: the narrowest, if one is within another.
pub fn slice_at(m: &Menu, ring: usize, x: f64) -> Option<usize> {
    (0..m.slices.len()).filter(|i| m.slices[*i].ring.unwrap_or(0) as usize <= ring && within(x, m.slices[*i].arc)).min_by(|a, b| { let w = |i: usize| m.slices[i].arc[1] - m.slices[i].arc[0]; w(*a).total_cmp(&w(*b)) })
}

/// The curves that share their part of a ring with this one, and that part: a slice, what is left beside slices, or all of
/// the ring.
pub fn way(m: &Menu, ring: usize, curve: usize) -> (Vec<usize>, [f64; 2]) {
    let a = arcs(m, ring);
    let Some(x) = a.get(curve).map(|a| mid(*a)) else { return (vec![], [0.0, 1.0]) };
    let l: Vec<[f64; 2]> = m.slices.iter().filter(|s| s.ring.unwrap_or(0) as usize <= ring).map(|s| s.arc).collect();
    let span = match slice_at(m, ring, x) {
        Some(s) => m.slices[s].arc,
        None if l.is_empty() => [a[0][0], a[0][0] + 1.0],
        None => {
            let from = l.iter().map(|s| (x - s[1]).rem_euclid(1.0)).fold(1.0, f64::min);
            let to = l.iter().map(|s| (s[0] - x).rem_euclid(1.0)).fold(1.0, f64::min);
            [x - from, x + to]
        }
    };
    let mut l: Vec<usize> = (0..a.len()).filter(|i| within(mid(a[*i]), span)).collect();
    l.sort_by(|i, j| (a[*i][0] - span[0] + 1e-6).rem_euclid(1.0).total_cmp(&(a[*j][0] - span[0] + 1e-6).rem_euclid(1.0)));
    (l, span)
}

/// Puts the curves of a ring in the order in which they lie.
fn sort_ring(m: &mut Menu, ring: usize) {
    let a = arcs(m, ring);
    let mut l: Vec<usize> = (0..a.len()).collect();
    let first = a.first().map_or(0.0, |a| a[0].rem_euclid(1.0).min(0.0));
    l.sort_by(|i, j| (a[*i][0] - first).rem_euclid(1.0).total_cmp(&(a[*j][0] - first).rem_euclid(1.0)));
    let c = std::mem::take(&mut m.rings[ring].curves);
    let mut c: Vec<Option<Band<Curve>>> = c.into_iter().map(Some).collect();
    m.rings[ring].curves = l.iter().map(|i| c[*i].take().unwrap()).collect();
}

/// Shares out a part of a ring evenly.
fn spread(m: &mut Menu, ring: usize, l: &[usize], span: [f64; 2]) {
    let mut a = arcs(m, ring);
    let w = (span[1] - span[0]) / l.len().max(1) as f64;
    for (k, i) in l.iter().enumerate() {
        a[*i] = [span[0] + k as f64 * w, span[0] + (k + 1) as f64 * w];
    }
    set_arcs(m, ring, &a);
}

/// The curves within a part of the circle go one ring out, from this ring on.
fn move_out(m: &mut Menu, from: usize, span: [f64; 2]) {
    let whole = span[1] - span[0] >= 1.0 - 1e-6;
    if whole {
        m.rings.insert(from, Ring::default());
        m.slices.iter_mut().filter(|s| s.ring.unwrap_or(0) as usize >= from).for_each(|s| s.ring = Some(s.ring.unwrap_or(0) + 1));
        return;
    }
    for r in (from..m.rings.len()).rev() {
        let a = arcs(m, r);
        let go: Vec<usize> = (0..a.len()).filter(|i| within(mid(a[*i]), span)).collect();
        if go.is_empty() {
            continue;
        }
        set_arcs_all(m, r, &a);
        if r + 1 == m.rings.len() {
            m.rings.push(Ring::default());
        } else {
            let b = arcs(m, r + 1);
            set_arcs_all(m, r + 1, &b);
        }
        for i in go.into_iter().rev() {
            let c = m.rings[r].curves.remove(i);
            m.rings[r + 1].curves.push(c);
        }
        sort_ring(m, r + 1);
    }
    m.slices.iter_mut().filter(|s| s.ring.unwrap_or(0) as usize >= from && within(mid(s.arc), span) && s.arc != span).for_each(|s| s.ring = Some(s.ring.unwrap_or(0) + 1));
}

/// Writes down all arcs, also those that are even.
fn set_arcs_all(m: &mut Menu, ring: usize, a: &[[f64; 2]]) {
    for (curve, a) in a.iter().enumerate() {
        let l = Line::Curve { ring, curve };
        if let Some(s) = get(m, l) {
            put(m, l, Strip { arc: Some(round(*a)), ..s });
        }
    }
}

/// A part of the circle becomes a slice, if nothing lies further out in it, and the curves are beside each other.
pub fn slice(m: &mut Menu, ring: usize, curves: &[usize]) -> Result<(), &'static str> {
    let a = arcs(m, ring);
    let mut l: Vec<[f64; 2]> = curves.iter().filter_map(|c| a.get(*c).copied()).collect();
    l.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let (Some(first), Some(last)) = (l.first(), l.last()) else { return Err("Choose a curve first") };
    let span = [first[0], last[1]];
    if l.windows(2).any(|w| (w[0][1] - w[1][0]).abs() > 1e-3) {
        return Err("The curves have to be next to each other");
    }
    if span[1] - span[0] >= 1.0 - 1e-6 {
        return Err("A slice can't be the whole circle");
    }
    if m.slices.iter().any(|s| s.arc == span) {
        return Err("It is a slice already");
    }
    if (ring + 1..m.rings.len()).any(|r| arcs(m, r).iter().any(|a| within(mid(*a), span) || within(mid(span), *a))) {
        return Err("There are curves further out already");
    }
    set_arcs_all(m, ring, &a);
    m.slices.push(Slice { arc: round(span), ring: Some(ring as u32), ..Default::default() });
    Ok(())
}

// ----- changes ------------------------------------------------------------------------------------------------

/// Another share among others, as large as they are on average.
fn share_in(w: &mut Vec<f64>, n: usize) {
    if w.is_empty() {
        return;
    }
    let one = 1.0 / (w.len() + 1) as f64;
    w.iter_mut().for_each(|x| *x *= 1.0 - one);
    w.insert(n.min(w.len()), one);
}

fn share_out(w: &mut Vec<f64>, n: usize) {
    if n < w.len() {
        w.remove(n);
        let s: f64 = w.iter().sum();
        w.iter_mut().for_each(|x| *x /= s.max(1e-9));
    }
}

/// Does what a bullet says. Returns the slot that is new.
pub fn act(m: &mut Menu, a: Act) -> Option<Spot> {
    match a {
        Act::Slot { of, n } => {
            let mut s = get(m, of)?;
            let n = n.min(s.slots.len());
            s.slots.insert(n, Part::default());
            share_in(&mut s.widths, n);
            put(m, of, s);
            Some(Spot::Slot(of, n))
        }
        Act::Band { by: Line::Curve { ring, curve }, after } => {
            let (l, span) = way(m, ring, curve);
            let place = l.iter().position(|c| *c == curve)? + after as usize;
            let mut a = arcs(m, ring);
            m.rings[ring].curves.push(empty());
            a.push([0.0, 0.0]);
            let mut l = l;
            l.insert(place, a.len() - 1);
            let w = (span[1] - span[0]) / l.len() as f64;
            for (k, i) in l.iter().enumerate() {
                a[*i] = [span[0] + k as f64 * w, span[0] + (k + 1) as f64 * w];
            }
            let at = a[a.len() - 1];
            // In the order in which they lie, before it is known whether they need to say where that is.
            let mut order: Vec<usize> = (0..a.len()).collect();
            let from = if m.slices.is_empty() { span[0] } else { 0.0 };
            order.sort_by(|i, j| (a[*i][0] - from + 1e-6).rem_euclid(1.0).total_cmp(&(a[*j][0] - from + 1e-6).rem_euclid(1.0)));
            let mut c: Vec<Option<Band<Curve>>> = std::mem::take(&mut m.rings[ring].curves).into_iter().map(Some).collect();
            m.rings[ring].curves = order.iter().map(|i| c[*i].take().unwrap()).collect();
            let a: Vec<[f64; 2]> = order.iter().map(|i| a[*i]).collect();
            set_arcs(m, ring, &a);
            let n = a.iter().position(|x| *x == at)?;
            Some(Spot::Slot(Line::Curve { ring, curve: n }, 0))
        }
        Act::Band { by, after } => {
            let (l, n) = bands(m, by)?;
            let n = (n + after as usize).min(l.len());
            l.insert(n, empty());
            Some(Spot::Slot(moved(by, n), 0))
        }
        Act::Ring { by: Line::Curve { ring, curve }, out } => {
            let (_, span) = way(m, ring, curve);
            let whole = span[1] - span[0] >= 1.0 - 1e-6;
            let to = ring + out as usize;
            let high = m.rings.get(ring).and_then(|r| r.height);
            move_out(m, to, span);
            if to >= m.rings.len() {
                m.rings.push(Ring::default());
            }
            if m.rings[to].curves.is_empty() {
                m.rings[to].height = high;
            }
            // One curve along all of it.
            let old = arcs(m, to);
            if !whole {
                set_arcs_all(m, to, &old);
            }
            m.rings[to].curves.push(if whole { empty() } else { Band::Row(Curve { row: vec![Part::default()], arc: Some(round(span)), ..Default::default() }) });
            sort_ring(m, to);
            let n = arcs(m, to).iter().position(|a| within(mid(*a), span))?;
            Some(Spot::Slot(Line::Curve { ring: to, curve: n }, 0))
        }
        Act::Ring { .. } => None,
        Act::Group { by, after } => match by {
            Line::Step { left, face, .. } => {
                let l = side(m, left);
                let n = (face + after as usize).min(l.len());
                l.insert(n, Face { steps: vec![empty()], ..Default::default() });
                // All of them get the same area.
                l.iter_mut().for_each(|f| f.share = None);
                Some(Spot::Slot(Line::Step { left, face: n, step: 0 }, 0))
            }
            Line::Head { pie, .. } | Line::Ray { pie, .. } => {
                let n = (pie + after as usize).min(m.pies.len());
                m.pies.insert(n, Pie { rays: vec![empty(), empty()], heads: vec![empty()], ..Default::default() });
                Some(Spot::Slot(Line::Head { pie: n, head: 0 }, 0))
            }
            Line::Curve { ring, curve } => {
                let a = arcs(m, ring);
                let s = m.slices[slice_at(m, ring, mid(*a.get(curve)?))?].clone();
                let first = s.ring.unwrap_or(0) as usize;
                let wide = s.arc[1] - s.arc[0];
                let k = 1.0 / (1.0 + wide);
                // Everything from its ring outwards makes room, in proportion.
                let edge = if after { s.arc[1] } else { s.arc[0] };
                let to = |x: f64, end: bool| {
                    let mut d = (x - edge).rem_euclid(1.0);
                    if end && d < 1e-9 {
                        d = 1.0;
                    }
                    if after { edge + wide * k + d * k } else { edge + d * k }
                };
                let turn = |[a, b]: [f64; 2]| { let x = to(a, false); round([x, x + (b - a) * k]) };
                for r in first..m.rings.len() {
                    let a: Vec<[f64; 2]> = arcs(m, r).into_iter().map(turn).collect();
                    set_arcs_all(m, r, &a);
                }
                m.slices.iter_mut().filter(|s| s.ring.unwrap_or(0) as usize >= first).for_each(|s| s.arc = turn(s.arc));
                let new = round(if after { [edge, edge + wide * k] } else { [edge - wide * k, edge] });
                m.slices.push(Slice { arc: new, ring: Some(first as u32), ..Default::default() });
                m.rings[first].curves.push(Band::Row(Curve { row: vec![Part::default()], arc: Some(new), ..Default::default() }));
                sort_ring(m, first);
                let n = arcs(m, first).iter().position(|a| *a == new)?;
                Some(Spot::Slot(Line::Curve { ring: first, curve: n }, 0))
            }
        },
        Act::First { pie, head } => {
            let p = m.pies.get_mut(pie)?;
            if head { p.heads.insert(0, empty()) } else { p.rays.push(empty()) }
            Some(Spot::Slot(if head { Line::Head { pie, head: 0 } } else { Line::Ray { pie, ray: p.rays.len() - 1 } }, 0))
        }
    }
}

/// The same kind of band at another place of its group.
fn moved(l: Line, n: usize) -> Line {
    match l {
        Line::Step { left, face, .. } => Line::Step { left, face, step: n },
        Line::Head { pie, .. } => Line::Head { pie, head: n },
        Line::Ray { pie, .. } => Line::Ray { pie, ray: n },
        Line::Curve { ring, .. } => Line::Curve { ring, curve: n },
    }
}

/// How many bands and how many groups there are beside this one.
fn count(m: &Menu, l: Line) -> (usize, usize) {
    match l {
        Line::Step { left, face, .. } => (m_side(m, left).get(face).map_or(0, |f| f.steps.len()), m_side(m, left).len()),
        Line::Head { pie, .. } | Line::Ray { pie, .. } => (m.pies.get(pie).map_or(0, |p| p.heads.len() + p.rays.len()), m.pies.len()),
        Line::Curve { ring, curve } => (way(m, ring, curve).0.len(), m.rings.len()),
    }
}

/// Takes something out, and the rest closes the gap. The last one of all is only emptied.
pub fn take_out(m: &mut Menu, w: What) {
    match w {
        What::Slot(l, n) => {
            let Some(mut s) = get(m, l) else { return };
            if s.slots.len() < 2 {
                return take_out(m, What::Band(l));
            }
            if n < s.slots.len() {
                s.slots.remove(n);
                share_out(&mut s.widths, n);
                put(m, l, s);
            }
        }
        What::Band(l) => {
            let (here, groups) = count(m, l);
            if here < 2 && (!matches!(l, Line::Curve { .. }) && groups > 1) {
                return take_out(m, What::Group(l));
            }
            if here < 2 && groups < 2 {
                let s = get(m, l).unwrap_or_default();
                return put(m, l, Strip { slots: vec![Part::default()], arc: s.arc, height: s.height, ..Default::default() });
            }
            let Line::Curve { ring, curve } = l else {
                if let Some((x, n)) = bands(m, l) && n < x.len() {
                    x.remove(n);
                }
                return;
            };
            let (l, span) = way(m, ring, curve);
            let old = arcs(m, ring);
            let even = l.windows(2).all(|w| ((old[w[0]][1] - old[w[0]][0]) - (old[w[1]][1] - old[w[1]][0])).abs() < 1e-4);
            m.rings[ring].curves.remove(curve);
            let l: Vec<usize> = l.into_iter().filter(|i| *i != curve).map(|i| if i > curve { i - 1 } else { i }).collect();
            if m.rings[ring].curves.is_empty() {
                m.rings.remove(ring);
                m.slices.iter_mut().filter(|s| s.ring.unwrap_or(0) as usize > ring).for_each(|s| s.ring = Some(s.ring.unwrap_or(0) - 1));
            } else if !l.is_empty() {
                let a: Vec<[f64; 2]> = old.iter().enumerate().filter(|(i, _)| *i != curve).map(|(_, a)| *a).collect();
                set_arcs_all(m, ring, &a);
                if even {
                    spread(m, ring, &l, span);
                } else {
                    // Those that were sized by hand keep their proportions.
                    let sum: f64 = l.iter().map(|i| a[*i][1] - a[*i][0]).sum();
                    let k = (span[1] - span[0]) / sum.max(1e-9);
                    let (mut a, mut x) = (a, span[0]);
                    for i in &l {
                        let w = (a[*i][1] - a[*i][0]) * k;
                        a[*i] = [x, x + w];
                        x += w;
                    }
                    set_arcs(m, ring, &a);
                }
            }
            // A slice without anything in it is none.
            let rings: Vec<Vec<[f64; 2]>> = (0..m.rings.len()).map(|r| arcs(m, r)).collect();
            m.slices.retain(|s| rings.iter().skip(s.ring.unwrap_or(0) as usize).flatten().any(|a| within(mid(*a), s.arc)));
        }
        What::Group(l) => {
            let (_, groups) = count(m, l);
            match l {
                Line::Step { left, face, .. } => {
                    let s = side(m, left);
                    if groups > 1 { s.remove(face); } else { s[0] = Face { steps: vec![empty()], ..Default::default() } }
                    side(m, left).iter_mut().for_each(|f| f.share = None);
                }
                Line::Head { pie, .. } | Line::Ray { pie, .. } => {
                    if groups > 1 { m.pies.remove(pie); } else { m.pies[0] = Pie { rays: vec![empty()], heads: vec![empty()], ..Default::default() } }
                }
                Line::Curve { ring, curve } => {
                    let a = arcs(m, ring);
                    let Some(i) = a.get(curve).and_then(|a| slice_at(m, ring, mid(*a))) else { return take_out(m, What::Band(l)) };
                    let s = m.slices.remove(i);
                    let first = s.ring.unwrap_or(0) as usize;
                    let left = 1.0 - (s.arc[1] - s.arc[0]);
                    for r in first..m.rings.len() {
                        let a = arcs(m, r);
                        set_arcs_all(m, r, &a);
                        let mut n = 0;
                        m.rings[r].curves.retain(|_| { n += 1; !within(mid(a[n - 1]), s.arc) });
                        // The others share what it had.
                        let to = |x: f64| s.arc[0] + (x - s.arc[1]).rem_euclid(1.0) / left.max(1e-6);
                        let b: Vec<[f64; 2]> = a.iter().filter(|a| !within(mid(**a), s.arc)).map(|a| { let x = to(a[0]); [x, x + (a[1] - a[0]) / left.max(1e-6)] }).collect();
                        set_arcs_all(m, r, &b);
                    }
                    for o in m.slices.iter_mut().filter(|o| o.ring.unwrap_or(0) as usize >= first) {
                        let x = s.arc[0] + (o.arc[0] - s.arc[1]).rem_euclid(1.0) / left.max(1e-6);
                        o.arc = round([x, x + (o.arc[1] - o.arc[0]) / left.max(1e-6)]);
                    }
                    let gone: Vec<usize> = (0..m.rings.len()).filter(|r| m.rings[*r].curves.is_empty()).collect();
                    for r in gone.into_iter().rev() {
                        if m.rings.len() > 1 {
                            m.rings.remove(r);
                            m.slices.iter_mut().filter(|s| s.ring.unwrap_or(0) as usize > r).for_each(|s| s.ring = Some(s.ring.unwrap_or(0) - 1));
                        } else {
                            m.rings[r].curves.push(empty());
                        }
                    }
                }
            }
        }
    }
}

/// One slot takes the room of the one beside it, whose content is gone.
pub fn join(m: &mut Menu, l: Line, keep: usize, gone: usize) {
    let Some(mut s) = get(m, l) else { return };
    if gone >= s.slots.len() || keep >= s.slots.len() {
        return;
    }
    if !s.widths.is_empty() {
        s.widths[keep] += s.widths[gone];
        s.widths.remove(gone);
    }
    s.slots.remove(gone);
    put(m, l, s);
}

/// The slot beside, above or below this one: the nearest one whose middle lies in that direction.
pub fn beside(l: &Radial, from: &str, to: Vec2) -> Option<String> {
    let c = |s: &umodo_core::menus::draw::Slot| s.shape.room(true).0;
    // All that an automenu makes is one slot here.
    let me: Vec<Pos2> = l.slots.iter().filter(|s| slot_of(&s.path) == from).map(c).collect();
    let at = (me.iter().fold(Vec2::ZERO, |a, p| a + p.to_vec2()) / me.len().max(1) as f32).to_pos2();
    l.slots.iter().filter(|s| !me.is_empty() && slot_of(&s.path) != from).filter_map(|s| {
        let d = c(s) - at;
        let along = d.dot(to);
        let across = (d - to * along).length();
        (along > 4.0 && across < along * 2.2).then(|| (along + across * 1.8, slot_of(&s.path).to_string()))
    }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
}

// ----- bullets ------------------------------------------------------------------------------------------------

/// A bullet: its level (0 slot, 1 band, 2 group), where it is from the middle of the menu, and where its round side points
/// to. Those of slots are circles.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Dot {
    pub level: u8,
    pub at: Pos2,
    pub out: f32,
    pub act: Act,
    pub tip: &'static str,
}

/// From an edge to the middle of its bullet.
const OFF: f32 = 11.0;

/// The shape of a whole band.
pub fn shape_of(l: &Radial, line: Line) -> Option<Shape> {
    let mut out: Option<Shape> = None;
    // What says what the rays of an automenu are is a head, but it is none of them.
    let other = |s: &Shape| matches!((line, s), (Line::Ray { .. }, Shape::Sector { .. }));
    for s in l.slots.iter().filter(|s| matches!(spot(&s.path), Some(Spot::Slot(x, _)) if x == line) && !other(&s.shape)) {
        out = Some(match (out, &s.shape) {
            (None, s) => s.clone(),
            (Some(Shape::Sector { c, r, a }), Shape::Sector { r: q, a: b, .. }) => Shape::Sector { c, r: [r[0].min(q[0]), r[1].max(q[1])], a: [a[0].min(b[0]), a[1].max(b[1])] },
            (Some(Shape::Strip { c, a, r, side }), Shape::Strip { r: q, side: t, .. }) => Shape::Strip { c, a, r: [r[0].min(q[0]), r[1].max(q[1])], side: [side[0].min(t[0]), side[1].max(t[1])] },
            (Some(Shape::Step { r, inner, left }), Shape::Step { r: q, .. }) => Shape::Step { r: r.union(*q), inner, left },
            (o, _) => o?,
        });
    }
    out
}

/// The bullets of the slot that the mouse is on, of its band and of its group.
pub fn dots(m: &Menu, l: &Radial, path: &str) -> Vec<Dot> {
    let Some(Spot::Slot(line, n)) = spot(path) else { return vec![] };
    let (auto, whole) = (is_auto(m, line), fills_group(m, line));
    let Some(band) = shape_of(l, line) else { return vec![] };
    let slot = if auto { band.clone() } else { let Some(s) = l.slots.iter().find(|s| s.path == path) else { return vec![] }; s.shape.clone() };
    let mut out = vec![];
    let mut dot = |level: u8, at: Pos2, to: f32, act: Act, tip: &'static str| out.push(Dot { level, at, out: to, act, tip });
    let c = Pos2::ZERO;
    let add = |n: usize| Act::Slot { of: line, n };
    match (&slot, &band) {
        (Shape::Sector { r, a, .. }, Shape::Sector { r: br, a: ba, .. }) => {
            let rm = (r[0] + r[1]) / 2.0;
            let long = (a[1] - a[0]) * rm;
            // Too short for two side by side: one gives way along its edge.
            let (d0, d1) = if long < 4.0 * OFF { let k = ((r[1] - r[0]) / 2.0 - OFF).clamp(0.0, OFF); (rm - k, rm + k) } else { (rm, rm) };
            if !auto {
                dot(0, polar(c, d0, a[0] + OFF / d0), a[0] - FRAC_PI_2, add(n), "Another slot before this one");
                dot(0, polar(c, d1, a[1] - OFF / d1), a[1] + FRAC_PI_2, add(n + 1), "Another slot after this one");
            }
            let am = (ba[0] + ba[1]) / 2.0;
            // The middle of the arc that can be seen, also of a whole circle.
            let am = if ba[1] - ba[0] > TAU - 0.01 { (a[0] + a[1]) / 2.0 } else { am };
            match line {
                Line::Curve { ring, curve } => {
                    if ba[1] - ba[0] < TAU - 0.01 {
                        dot(1, polar(c, rm, ba[0] - OFF / rm), ba[0] - FRAC_PI_2, Act::Band { by: line, after: false }, "Another curve before this one");
                        dot(1, polar(c, rm, ba[1] + OFF / rm), ba[1] + FRAC_PI_2, Act::Band { by: line, after: true }, "Another curve after this one");
                    } else {
                        dot(1, polar(c, rm, ba[1] + OFF / rm), ba[1] + FRAC_PI_2, Act::Band { by: line, after: true }, "Another curve in this ring");
                    }
                    dot(1, polar(c, br[1] + OFF, am), am, Act::Ring { by: line, out: true }, "A ring around this one");
                    if br[0] - OFF > l.center * 0.6 {
                        dot(1, polar(c, br[0] - OFF, am), am + PI, Act::Ring { by: line, out: false }, "A ring further in");
                    }
                    let arcs = arcs(m, ring);
                    if let Some(s) = arcs.get(curve).and_then(|a| slice_at(m, ring, mid(*a))) {
                        let turn = m.turn.unwrap_or(0.0).to_radians() as f32;
                        let ang = |x: f64| x as f32 * TAU - FRAC_PI_2 + turn;
                        let at = (rm + 2.0 * OFF + 2.0).min(br[1] + OFF);
                        dot(2, polar(c, at, ang(m.slices[s].arc[0]) - OFF / at), ang(m.slices[s].arc[0]) - FRAC_PI_2, Act::Group { by: line, after: false }, "Another slice before this one");
                        dot(2, polar(c, at, ang(m.slices[s].arc[1]) + OFF / at), ang(m.slices[s].arc[1]) + FRAC_PI_2, Act::Group { by: line, after: true }, "Another slice after this one");
                    }
                }
                Line::Head { pie, head } => {
                    let p = &m.pies[pie];
                    let last = head + 1 == p.heads.len();
                    dot(1, polar(c, br[0] - OFF, am), am + PI, Act::Band { by: line, after: false }, "A head further in");
                    if last && p.rays.is_empty() {
                        dot(1, polar(c, br[1] + OFF, am), am, Act::First { pie, head: false }, "The first ray");
                    } else {
                        dot(1, polar(c, br[1] + OFF, am), am, Act::Band { by: line, after: true }, "A head further out");
                    }
                }
                _ => {}
            }
        }
        (Shape::Strip { a, r, side, .. }, Shape::Strip { r: br, side: bs, .. }) => {
            let (u, v) = (vec2(a.cos(), a.sin()), vec2(-a.sin(), a.cos()));
            let sm = (side[0] + side[1]) / 2.0;
            let p = |x: f32, y: f32| c + u * x + v * y;
            if !auto {
                dot(0, p(r[0] + OFF, sm), a + PI, add(n), "Another slot before this one");
                dot(0, p(r[1] - OFF, sm), *a, add(n + 1), "Another slot after this one");
            }
            let rm = (br[0] + br[1]) / 2.0;
            dot(1, p(rm, bs[0] - OFF), a - FRAC_PI_2, Act::Band { by: line, after: false }, "Another ray beside this one");
            dot(1, p(rm, bs[1] + OFF), a + FRAC_PI_2, Act::Band { by: line, after: true }, "Another ray beside this one");
            if let Line::Ray { pie, .. } = line && m.pies[pie].heads.is_empty() {
                dot(1, p(br[0] - OFF, sm), a + PI, Act::First { pie, head: true }, "The first head of this pie");
            }
        }
        (Shape::Step { r, left, .. }, Shape::Step { r: b, .. }) => {
            let (near, far) = if *left { (r.max.x - OFF - 4.0, r.min.x + OFF) } else { (r.min.x + OFF + 4.0, r.max.x - OFF) };
            let y = r.center().y;
            let (to_near, to_far) = if *left { (0.0, PI) } else { (PI, 0.0) };
            if !auto {
                dot(0, Pos2::new(near, y), to_near, add(n), "Another slot, nearer to the middle");
                dot(0, Pos2::new(far, y), to_far, add(n + 1), "Another slot, further out");
            }
            let x = b.center().x;
            dot(1, Pos2::new(x, b.min.y - OFF), -FRAC_PI_2, Act::Band { by: line, after: false }, "Another step above");
            dot(1, Pos2::new(x, b.max.y + OFF), FRAC_PI_2, Act::Band { by: line, after: true }, "Another step below");
        }
        _ => {}
    }
    // Faces and pies.
    match line {
        Line::Step { left, face, .. } => {
            let l: Vec<egui::Rect> = l.slots.iter().filter_map(|s| match (spot(&s.path), &s.shape) { (Some(Spot::Slot(Line::Step { left: a, face: f, .. }, _)), Shape::Step { r, .. }) if a == left && f == face => Some(*r), _ => None }).collect();
            if let Some(r) = l.into_iter().reduce(|a, b| a.union(b)) {
                let x = r.center().x + if left { -2.0 } else { 2.0 } * (OFF + 1.0);
                dot(2, Pos2::new(x, r.min.y - OFF), -FRAC_PI_2, Act::Group { by: line, after: false }, "Another face above");
                dot(2, Pos2::new(x, r.max.y + OFF), FRAC_PI_2, Act::Group { by: line, after: true }, "Another face below");
            }
        }
        Line::Head { pie, .. } | Line::Ray { pie, .. } => {
            let n = m.pies.len().max(1) as f32;
            let at = -FRAC_PI_2 + m.turn.unwrap_or(0.0).to_radians() as f32 + pie as f32 * TAU / n;
            let heads = l.slots.iter().filter_map(|s| match (spot(&s.path), &s.shape) { (Some(Spot::Slot(Line::Head { pie: p, .. }, _)), Shape::Sector { r, .. }) if p == pie => Some(r[1]), _ => None }).fold(l.center + 4.0, f32::max);
            let far = heads + 3.0 * OFF;
            let half = PI / n;
            dot(2, polar(c, far, at - half + if n < 2.0 { 0.0 } else { OFF / far }), at - half - FRAC_PI_2, Act::Group { by: line, after: false }, "Another pie before this one");
            dot(2, polar(c, far, at + half - OFF / far), at + half + FRAC_PI_2, Act::Group { by: line, after: true }, "Another pie after this one");
        }
        Line::Curve { .. } => {}
    }
    // An automenu that fills its group only has other groups beside it.
    out.retain(|d| !whole || d.level == 2);
    out
}

// ----- edges --------------------------------------------------------------------------------------------------

/// An edge that can be dragged.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Rim {
    Center,
    /// Between a slot and the next one of its band.
    Slots(Line, usize),
    /// Between two curves of a ring, or two slices.
    Curves { ring: usize, a: usize, b: usize },
    /// The outer edge of a ring.
    Ring(usize),
    /// Below a face.
    Face { left: bool, face: usize },
}

/// The edge at a point. `wide`: rather one of a band than one of a slot.
pub fn rim(m: &Menu, l: &Radial, p: Pos2, wide: bool) -> Option<Rim> {
    const NEAR: f32 = 4.5;
    let far = p.to_vec2().length();
    if (far - l.center).abs() < NEAR {
        return Some(Rim::Center);
    }
    let ang = p.y.atan2(p.x);
    let off = |a: f32| { let d = (ang - a).rem_euclid(TAU); d.min(TAU - d) * far };
    let mut found: Vec<(bool, f32, Rim)> = vec![];
    for s in &l.slots {
        let Some(Spot::Slot(line, n)) = spot(&s.path) else { continue };
        let many = get(m, line).map_or(1, |s| s.slots.len());
        if slot_of(&s.path) != s.path {
            continue;
        }
        let inner = n + 1 < many;
        match (&s.shape, line) {
            (Shape::Sector { r, a, .. }, line) => {
                if (r[0]..=r[1]).contains(&far) && off(a[1]) < NEAR {
                    if inner {
                        found.push((false, off(a[1]), Rim::Slots(line, n)));
                    } else if let Line::Curve { ring, curve } = line {
                        let l = arcs(m, ring);
                        let next = (0..l.len()).find(|i| *i != curve && (l[*i][0] - l[curve][1]).rem_euclid(1.0).min((l[curve][1] - l[*i][0]).rem_euclid(1.0)) < 1e-3);
                        if let Some(b) = next {
                            found.push((true, off(a[1]), Rim::Curves { ring, a: curve, b }));
                        }
                    }
                }
                if let Line::Curve { ring, .. } = line && (far - r[1]).abs() < NEAR && { let x = (ang - a[0]).rem_euclid(TAU); x < a[1] - a[0] } {
                    found.push((true, (far - r[1]).abs(), Rim::Ring(ring)));
                }
            }
            (Shape::Strip { a, r, side, .. }, line) => {
                let d = p.to_vec2();
                let (x, y) = (d.dot(vec2(a.cos(), a.sin())), d.dot(vec2(-a.sin(), a.cos())));
                if inner && (x - r[1]).abs() < NEAR && (side[0]..=side[1]).contains(&y) {
                    found.push((false, (x - r[1]).abs(), Rim::Slots(line, n)));
                }
            }
            (Shape::Step { r, left, .. }, line) => {
                let x = if *left { r.min.x } else { r.max.x };
                if inner && (p.x - x).abs() < NEAR && r.y_range().contains(p.y) {
                    found.push((false, (p.x - x).abs(), Rim::Slots(line, n)));
                }
                if let Line::Step { left, face, step } = line && r.x_range().contains(p.x) {
                    let l = m_side(m, left);
                    if face + 1 < l.len() && step + 1 == l[face].steps.len() && (p.y - r.max.y - 5.0).abs() < 6.0 {
                        found.push((true, 0.0, Rim::Face { left, face }));
                    }
                }
            }
            _ => {}
        }
    }
    found.sort_by(|a, b| (a.0 != wide).cmp(&(b.0 != wide)).then(a.1.total_cmp(&b.1)));
    found.first().map(|x| x.2)
}

/// Moves an edge from one point to another. `m` and `l` are as they were when it was taken.
pub fn drag(m: &Menu, l: &Radial, e: Rim, from: Pos2, to: Pos2) -> Menu {
    let mut out = m.clone();
    let (a, b) = (from.to_vec2(), to.to_vec2());
    match e {
        Rim::Center => out.center_size = Some((l.center * 2.0 + (b.length() - a.length()) * 2.0).clamp(20.0, 320.0).round() as f64),
        Rim::Ring(r) => {
            let high = l.slots.iter().filter_map(|s| match (spot(&s.path), &s.shape) { (Some(Spot::Slot(Line::Curve { ring, .. }, _)), Shape::Sector { r: q, .. }) if ring == r => Some(q[1] - q[0]), _ => None }).fold(24.0, f32::max);
            out.rings[r].height = Some((high + b.length() - a.length()).clamp(24.0, 260.0).round() as f64);
        }
        Rim::Slots(line, n) => {
            let mut s = get(m, line).unwrap_or_default();
            // How long each is now.
            let mut w: Vec<f32> = vec![0.0; s.slots.len()];
            let mut by = 0.0;
            for x in &l.slots {
                let Some(Spot::Slot(q, i)) = spot(&x.path) else { continue };
                if q != line || i >= w.len() {
                    continue;
                }
                match &x.shape {
                    Shape::Sector { r, a: q, .. } => {
                        let rm = (r[0] + r[1]) / 2.0;
                        w[i] = (q[1] - q[0]) * rm;
                        let d = (b.angle() - a.angle() + PI).rem_euclid(TAU) - PI;
                        by = d * rm;
                    }
                    Shape::Strip { a: q, r, .. } => {
                        w[i] = r[1] - r[0];
                        by = (b - a).dot(vec2(q.cos(), q.sin()));
                    }
                    Shape::Step { r, left, .. } => {
                        w[i] = r.width();
                        by = if *left { a.x - b.x } else { b.x - a.x };
                    }
                    _ => {}
                }
            }
            if n + 1 < w.len() {
                let by = by.clamp(18.0 - w[n], w[n + 1] - 18.0).clamp(-w[n], w[n + 1]);
                w[n] += by;
                w[n + 1] -= by;
                let sum: f32 = w.iter().sum();
                s.widths = w.iter().map(|x| ((x / sum) as f64 * 1e4).round() / 1e4).collect();
                s.fit = false;
                put(&mut out, line, s);
            }
        }
        Rim::Curves { ring, a: x, b: y } => {
            let l = arcs(m, ring);
            let d = ((b.angle() - a.angle() + PI).rem_euclid(TAU) - PI) as f64 / TAU as f64;
            let least = 0.03;
            let d = d.clamp(least - (l[x][1] - l[x][0]), (l[y][1] - l[y][0]) - least);
            let edge = l[x][1];
            let same = |v: f64| (v - edge).rem_euclid(1.0).min((edge - v).rem_euclid(1.0)) < 1e-3;
            // The edge of a slice goes through all of its rings.
            let slice = m.slices.iter().filter(|s| same(s.arc[0]) || same(s.arc[1])).map(|s| s.ring.unwrap_or(0) as usize).min();
            let rings = match slice { Some(from) if from <= ring => from..m.rings.len(), _ => ring..ring + 1 };
            for r in rings {
                let a: Vec<[f64; 2]> = arcs(m, r).into_iter().map(|[a, b]| [if same(a) { a + d } else { a }, if same(b) { b + d } else { b }]).collect();
                set_arcs_all(&mut out, r, &a);
            }
            if slice.is_some_and(|f| f <= ring) {
                for s in &mut out.slices {
                    s.arc = round([if same(s.arc[0]) { s.arc[0] + d } else { s.arc[0] }, if same(s.arc[1]) { s.arc[1] + d } else { s.arc[1] }]);
                }
            }
        }
        Rim::Face { left, face } => {
            // How high each face is now.
            let n = m_side(m, left).len();
            let mut h = vec![(f32::MAX, f32::MIN); n];
            for s in &l.slots {
                if let (Some(Spot::Slot(Line::Step { left: a, face: f, .. }, _)), Shape::Step { r, .. }) = (spot(&s.path), &s.shape) && a == left && f < n {
                    h[f] = (h[f].0.min(r.min.y), h[f].1.max(r.max.y));
                }
            }
            let (top, low) = (h[0].0, h[n - 1].1);
            // The edges between them.
            let mut e: Vec<f32> = (0..n - 1).map(|i| (h[i].1 + h[i + 1].0) / 2.0).collect();
            let least = |i: usize| h[i].1 - h[i].0;
            let lo = if face == 0 { top } else { e[face - 1] } + least(face).min(20.0);
            let hi = if face + 2 < n { e[face + 1] } else { low } - least(face + 1).min(20.0);
            e[face] = (e[face] + b.y - a.y).clamp(lo.min(hi), hi.max(lo));
            let all = (low - top).max(1.0);
            let ends: Vec<f32> = std::iter::once(top).chain(e).chain([low]).collect();
            for (i, f) in side(&mut out, left).iter_mut().enumerate() {
                f.share = Some((((ends[i + 1] - ends[i]) / all) as f64 * 1e4).round() / 1e4);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everything a menu says is right: it can be read back, and the curves of a ring don't lie on each other.
    fn sound(m: &Menu, what: &str) {
        let v = serde_json::to_value(m).unwrap();
        let text = serde_json::to_string(&v).unwrap();
        let back: Menu = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{what}: {e}\n{text}"));
        assert_eq!(&back, m, "{what}");
        let bad: Vec<String> = umodo_formats::registry::check(&text, Some("x.umenu")).problems.iter().map(|p| p.to_string()).collect();
        assert!(bad.is_empty(), "{what}: {bad:?}\n{text}");
        for r in 0..m.rings.len() {
            let a = arcs(m, r);
            assert!(!a.is_empty(), "{what}: ring {r} is empty\n{text}");
            for (i, x) in a.iter().enumerate() {
                assert!(x[1] - x[0] > 0.0 && x[1] - x[0] < 1.0001, "{what}: {x:?}");
                for y in &a[i + 1..] {
                    assert!(!within(mid(*x), *y) && !within(mid(*y), *x), "{what}: {x:?} lies on {y:?}\n{text}");
                }
            }
        }
    }

    fn all(m: &Menu) -> Vec<(Line, usize)> {
        let mut out = vec![];
        for (left, s) in [(true, &m.left), (false, &m.right)] {
            for (face, f) in s.iter().enumerate() {
                (0..f.steps.len()).for_each(|step| out.push(Line::Step { left, face, step }));
            }
        }
        for (pie, p) in m.pies.iter().enumerate() {
            (0..p.heads.len()).for_each(|head| out.push(Line::Head { pie, head }));
            (0..p.rays.len()).for_each(|ray| out.push(Line::Ray { pie, ray }));
        }
        for (ring, r) in m.rings.iter().enumerate() {
            (0..r.curves.len()).for_each(|curve| out.push(Line::Curve { ring, curve }));
        }
        out.into_iter().map(|l| (l, get(m, l).unwrap().slots.len())).collect()
    }

    #[test]
    fn paths_and_places() {
        for p in ["/left/0/steps/2", "/right/1/steps/0/row/3", "/pies/0/heads/1", "/pies/2/rays/0/row/1", "/rings/0/curves/4", "/rings/1/curves/0/row/2", "/center"] {
            let s = spot(p).unwrap();
            if let Spot::Slot(_, n) = s && n > 0 {
                assert!(p.ends_with(&format!("/row/{n}")));
            }
        }
        let m = fresh(MenuType::Shine);
        assert_eq!(path(&m, spot("/pies/0/rays/1").unwrap()), "/pies/0/rays/1");
        assert!(spot("/layout/row/0").is_none());
    }

    /// Whatever is clicked in whatever order, the menu stays a menu, and each click adds one slot at the place it says.
    #[test]
    fn anything_goes() {
        let mut seed = 7u64;
        let mut rnd = |n: usize| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as usize % n.max(1) };
        for kind in [MenuType::Wings, MenuType::Shine, MenuType::Rings] {
            for round in 0..60 {
                let mut m = fresh(kind);
                let mut did = vec![];
                for _ in 0..12 {
                    let l = all(&m);
                    let (line, n) = l[rnd(l.len())];
                    let after = rnd(2) == 1;
                    let before: usize = l.iter().map(|x| x.1).sum();
                    let act_ = match rnd(7) {
                        0 | 1 => Act::Slot { of: line, n: rnd(n + 1) },
                        2 | 3 => Act::Band { by: line, after },
                        4 => Act::Ring { by: line, out: after },
                        5 => Act::Group { by: line, after },
                        _ => {
                            did.push(format!("out {line:?}"));
                            let w = match rnd(3) { 0 => What::Slot(line, rnd(n)), 1 => What::Band(line), _ => What::Group(line) };
                            take_out(&mut m, w);
                            sound(&m, &format!("{kind:?} {round} {did:?}"));
                            continue;
                        }
                    };
                    if let (Act::Ring { .. }, Line::Curve { ring, curve }) = (act_, line) && rnd(3) == 0 {
                        let _ = slice(&mut m, ring, &[curve]);
                    }
                    did.push(format!("{act_:?}"));
                    let new = act(&mut m, act_);
                    let what = format!("{kind:?} {round} {did:?}");
                    sound(&m, &what);
                    if let Some(Spot::Slot(l, n)) = new {
                        assert_eq!(get(&m, l).unwrap_or_else(|| panic!("{what}: {l:?} isn't there")).slots[n], Part::default(), "{what}");
                        assert!(all(&m).iter().map(|x| x.1).sum::<usize>() > before, "{what}");
                    }
                }
            }
        }
    }

    #[test]
    fn slices_make_room_and_give_it_back() {
        let mut m = fresh(MenuType::Rings);
        act(&mut m, Act::Band { by: Line::Curve { ring: 0, curve: 0 }, after: true });
        act(&mut m, Act::Band { by: Line::Curve { ring: 0, curve: 0 }, after: true });
        assert_eq!(arcs(&m, 0), [[0.0, 0.25], [0.25, 0.5], [0.5, 0.75], [0.75, 1.0]]);
        // Nothing is said about arcs that are even.
        assert!(m.rings[0].curves.iter().all(|c| matches!(c, Band::Slot(_))));
        slice(&mut m, 0, &[1]).unwrap();
        assert!(slice(&mut m, 0, &[1]).is_err());
        // What is added outside of it stays within it.
        let Some(Spot::Slot(Line::Curve { ring, curve }, 0)) = act(&mut m, Act::Ring { by: Line::Curve { ring: 0, curve: 1 }, out: true }) else { panic!() };
        assert_eq!((ring, arcs(&m, 1)[curve]), (1, [0.25, 0.5]));
        act(&mut m, Act::Band { by: Line::Curve { ring: 1, curve: 0 }, after: true });
        assert_eq!(arcs(&m, 1), [[0.25, 0.375], [0.375, 0.5]]);
        // Another slice: everything else gets narrower.
        act(&mut m, Act::Group { by: Line::Curve { ring: 0, curve: 1 }, after: true });
        assert_eq!(m.slices.len(), 2);
        let sum: f64 = arcs(&m, 0).iter().map(|a| a[1] - a[0]).sum();
        assert!((sum - 1.0).abs() < 1e-3, "{sum}");
        let n = arcs(&m, 0).iter().position(|a| *a == m.slices[1].arc).unwrap();
        take_out(&mut m, What::Group(Line::Curve { ring: 0, curve: n }));
        assert_eq!(m.slices.len(), 1);
        assert!((m.slices[0].arc[1] - m.slices[0].arc[0] - 0.25).abs() < 1e-3);
        sound(&m, "after all of it");
    }

    /// An automenu gets a group of its own: what is empty there goes, and nothing else does.
    #[test]
    fn an_automenu_takes_its_group() {
        let auto = |grows: bool| { let mut p = Part::new(Control::Auto, "windows"); p.more.grows = grows.then_some(umodo_formats::types::metal::Side::Down); p };
        let set = |m: &mut Menu, l: Line, p: Part| put(m, l, Strip { slots: vec![p], ..get(m, l).unwrap() });
        let with = |kind| { let mut m = fresh(kind); m.autos.push(serde_json::from_value(serde_json::json!({"auto": "windows", "runs": "umodo:windows"})).unwrap()); m };
        for kind in [MenuType::Wings, MenuType::Shine, MenuType::Rings] {
            let mut m = with(kind);
            let first = lines(&m)[0];
            let new = act(&mut m, match kind { MenuType::Rings => Act::Ring { by: first, out: true }, _ => Act::Band { by: first, after: true } });
            let Some(Spot::Slot(other, _)) = new else { panic!("{kind:?}") };
            let all = lines(&m).len();
            // Something else is there.
            set(&mut m, first, Part::new(Control::Button, "One"));
            set(&mut m, other, auto(false));
            let was = m.clone();
            let at = own_group(&mut m, other);
            if kind == MenuType::Rings {
                // A ring around others has all that is further out, and a curve among others becomes a slice.
                assert!(at.is_ok(), "{at:?}");
            } else {
                assert!(at.is_err() && m == was, "{kind:?}: {at:?}");
                set(&mut m, first, Part::default());
                let at = own_group(&mut m, other).unwrap();
                assert!(lines(&m).len() < all && is_auto(&m, at), "{kind:?}: {m:?}");
                set(&mut m, at, auto(true));
                assert!(fills_group(&m, at) && !fills_group(&was, other));
                // The rest of the menu is as it was.
                assert_eq!(m.right.len().max(m.pies.len()), was.right.len().max(was.pies.len()));
            }
            sound(&m, &format!("{kind:?}"));
        }
        // Curves: one of four becomes a slice, and takes what is around it there.
        let mut m = with(MenuType::Rings);
        let l = Line::Curve { ring: 0, curve: 0 };
        act(&mut m, Act::Band { by: l, after: true });
        act(&mut m, Act::Band { by: l, after: true });
        set(&mut m, l, auto(true));
        assert_eq!((own_group(&mut m, l), m.slices.len()), (Ok(l), 1));
        let Some(Spot::Slot(out, _)) = act(&mut m, Act::Ring { by: l, out: true }) else { panic!() };
        assert_eq!(m.rings.len(), 2);
        assert_eq!((own_group(&mut m, l), m.rings.len(), m.slices.len()), (Ok(l), 1, 1));
        act(&mut m, Act::Ring { by: l, out: true });
        set(&mut m, out, Part::new(Control::Button, "Far"));
        assert!(own_group(&mut m, l).is_err() && m.rings.len() == 2);
        sound(&m, "slices");
    }

    #[test]
    fn slots_join_and_keep_their_room() {
        let mut m = fresh(MenuType::Wings);
        let l = Line::Step { left: false, face: 0, step: 1 };
        act(&mut m, Act::Slot { of: l, n: 1 });
        act(&mut m, Act::Slot { of: l, n: 2 });
        let mut s = get(&m, l).unwrap();
        assert_eq!(s.slots.len(), 3);
        s.widths = vec![0.5, 0.3, 0.2];
        s.slots[0] = Part::new(Control::Button, "One");
        put(&mut m, l, s);
        join(&mut m, l, 0, 1);
        let s = get(&m, l).unwrap();
        assert_eq!((s.slots.len(), s.widths[0]), (2, 0.8));
        act(&mut m, Act::Slot { of: l, n: 0 });
        assert!((get(&m, l).unwrap().widths.iter().sum::<f64>() - 1.0).abs() < 1e-6);
        take_out(&mut m, What::Slot(l, 0));
        assert_eq!(get(&m, l).unwrap().slots[0], Part::new(Control::Button, "One"));
        sound(&m, "joined");
    }
}
