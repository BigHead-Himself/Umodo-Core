//! Text flowed into a closed shape: for each line, the band of the shape it would occupy is cut by the shape's
//! outline into the stretches that lie inside at every height of the band; the line is broken to the widest
//! stretch (Parley's per-line `max_advance` and `x`), and aligned within it. What InDesign does with text frames
//! of any shape, Illustrator with area type, and SVG 2 with `shape-inside`.

use draw_core::curve::P;
use parley::{Alignment, AlignmentOptions, Layout, YieldData};

/// The stretches of a horizontal line at `y` that lie inside the polygon (even-odd), sorted.
pub fn spans_at(pts: &[P], y: f64) -> Vec<(f64, f64)> {
    let mut xs = Vec::new();
    let n = pts.len();
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        if (a[1] <= y && b[1] > y) || (b[1] <= y && a[1] > y) {
            let t = (y - a[1]) / (b[1] - a[1]);
            xs.push(a[0] + t * (b[0] - a[0]));
        }
    }
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    xs.chunks_exact(2).map(|c| (c[0], c[1])).collect()
}

fn intersect(a: &[(f64, f64)], b: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        let lo = a[i].0.max(b[j].0);
        let hi = a[i].1.min(b[j].1);
        if hi > lo {
            out.push((lo, hi));
        }
        if a[i].1 < b[j].1 { i += 1 } else { j += 1 }
    }
    out
}

/// The stretches inside the polygon at every height from `y0` to `y1` (5 heights tested), each pulled in by
/// `pad` on both sides.
pub fn band_spans(pts: &[P], y0: f64, y1: f64, pad: f64) -> Vec<(f64, f64)> {
    let mut acc: Option<Vec<(f64, f64)>> = None;
    for k in 0..5 {
        let y = y0 + (y1 - y0) * k as f64 / 4.0;
        let s = spans_at(pts, y.clamp(y0 + 1e-6, y1 - 1e-6));
        acc = Some(match acc {
            None => s,
            Some(a) => intersect(&a, &s),
        });
    }
    acc.unwrap_or_default().into_iter().map(|(a, b)| (a + pad, b - pad)).filter(|(a, b)| b > a).collect()
}

#[derive(Clone, Copy, Debug)]
pub struct FlowOptions {
    /// Distance kept from the outline, in the shape's units.
    pub pad: f64,
    /// Narrower stretches are skipped (the line moves down), in the shape's units.
    pub min_width: f64,
    /// How far a line moves down when no stretch is wide enough.
    pub step: f64,
    pub align: Alignment,
    /// Centre the text block vertically in the shape (speech bubbles).
    pub center_v: bool,
    /// Where a line goes when the shape is concave at its height and the band splits into several stretches.
    pub split: Split,
}

/// Which stretch of a split band a line takes (InDesign's text wrap offers the same choice: both sides, or the
/// largest area).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Split {
    /// The widest stretch, chosen line by line. Measured: on a heart the lines jump between the two lobes
    /// (the reading order breaks), so not to be used.
    Widest,
    /// The stretch that overlaps the previous line's most (the widest for the first line): the text stays in
    /// one lobe until the lobes join.
    Continue,
    /// Every stretch, left to right, at the same height: a line reads across the gap.
    All,
}

#[derive(Clone, Debug, Default)]
pub struct Flowed {
    pub lines: usize,
    /// Text left over: the shape is too small.
    pub overflow: bool,
    /// Top of the first line and bottom of the last.
    pub top: f64,
    pub bottom: f64,
    /// Lines whose band had more than one stretch (the shape is concave there).
    pub split_bands: usize,
}

fn overlap(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.1.min(b.1) - a.0.max(b.0)).max(0.0)
}

/// Breaks `layout` into lines inside the polygon `pts`, starting `y_start` below the polygon's top.
fn flow_from(layout: &mut Layout<[u8; 4]>, pts: &[P], o: &FlowOptions, y_start: f64) -> Flowed {
    let top = pts.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
    let bottom = pts.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
    let mut out = Flowed { top: f64::NAN, ..Default::default() };
    let mut bl = layout.break_lines();
    bl.state_mut().set_layout_max_advance(f32::INFINITY);
    let mut y = top + o.pad + y_start;
    // A guess of the next line's height; corrected when a line turns out taller (a heading).
    let mut h = 0.0f64;
    let mut guess_from_first = true;
    let mut guard = 0usize;
    // Pieces left at the current height (Split::All), and the previous line's stretch (Split::Continue).
    let mut queue: std::collections::VecDeque<(f64, f64)> = Default::default();
    let mut prev: Option<(f64, f64)> = None;
    loop {
        guard += 1;
        if guard > 200_000 {
            panic!("flow: no progress at y {y}, h {h}, lines {}", out.lines);
        }
        if bl.is_done() {
            break;
        }
        let hh = if guess_from_first { 1.0 } else { h };
        let queued = queue.pop_front();
        if queued.is_none() && y + hh > bottom - o.pad + 0.01 {
            out.overflow = true;
            break;
        }
        let (x0, x1) = match queued {
            Some(p) => p,
            None => {
                let spans: Vec<(f64, f64)> = band_spans(pts, y, y + hh.max(1.0), o.pad).into_iter().filter(|(a, b)| b - a >= o.min_width).collect();
                if spans.is_empty() {
                    y += o.step;
                    continue;
                }
                if spans.len() > 1 {
                    out.split_bands += 1;
                }
                let widest = || spans.iter().copied().max_by(|a, b| (a.1 - a.0).partial_cmp(&(b.1 - b.0)).unwrap()).unwrap();
                match o.split {
                    Split::Widest => widest(),
                    Split::Continue => match prev {
                        Some(p) if spans.len() > 1 => spans.iter().copied().max_by(|a, b| overlap(*a, p).partial_cmp(&overlap(*b, p)).unwrap()).filter(|s| overlap(*s, p) > 0.0).unwrap_or_else(widest),
                        _ => widest(),
                    },
                    Split::All => {
                        if !guess_from_first {
                            queue.extend(spans.iter().skip(1).copied());
                        }
                        spans[0]
                    }
                }
            }
        };
        let in_queue = queued.is_some();
        {
            let st = bl.state_mut();
            st.set_line_y(y);
            st.set_line_x(x0 as f32);
            st.set_line_max_advance((x1 - x0) as f32);
            st.set_line_max_height(if guess_from_first || in_queue { f32::MAX } else { (h + 0.01) as f32 });
        }
        match bl.break_next() {
            None => break,
            Some(YieldData::MaxHeightExceeded(d)) => {
                // Taller than guessed: try again with the real height (the band may be narrower).
                bl.revert();
                if std::env::var("FLOW_DEBUG").is_ok() {
                    eprintln!("max height exceeded at y {y}: line {} > guess {h}", d.line_height);
                }
                // The reported height is the current run's; the line box can be taller (runs of other fonts sit on one
                // baseline), so grow the guess until it fits.
                h = (d.line_height as f64).max(h * 1.06);
                guess_from_first = false;
                queue.clear();
                continue;
            }
            Some(YieldData::LineBreak(d)) => {
                let lh = d.line_y_end - d.line_y_start;
                if guess_from_first {
                    // The first line was broken to a 1-unit band: break it again to its real band.
                    bl.revert();
                    h = lh;
                    guess_from_first = false;
                    queue.clear();
                    continue;
                }
                if out.top.is_nan() {
                    out.top = d.line_y_start;
                }
                out.bottom = out.bottom.max(d.line_y_end);
                out.lines += 1;
                prev = Some((x0, x1));
                if queue.is_empty() {
                    y = d.line_y_end;
                }
                h = lh;
            }
            Some(YieldData::FloatedBox(_)) => break,
        }
    }
    bl.finish();
    out
}

/// Flows `layout` into the polygon; with `center_v`, moves the block down so the space left above and below
/// is even (three tries: the shape's width changes with the height, so the lines change too).
pub fn flow(layout: &mut Layout<[u8; 4]>, pts: &[P], o: &FlowOptions) -> Flowed {
    // Parley aligns when the line breaker is dropped, each line within its own stretch.
    layout.set_alignment(o.align, AlignmentOptions { align_when_overflowing: true, ..Default::default() });
    let mut r = flow_from(layout, pts, o, 0.0);
    if o.center_v && !r.overflow && r.lines > 0 {
        let top = pts.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min) + o.pad;
        let bottom = pts.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max) - o.pad;
        // The lowest height a line of min_width still fits at.
        let mut usable_bottom = bottom;
        let lh = (r.bottom - r.top) / r.lines as f64;
        while usable_bottom > r.bottom {
            let s = band_spans(pts, usable_bottom - lh, usable_bottom, o.pad);
            if s.iter().any(|(a, b)| b - a >= o.min_width) {
                break;
            }
            usable_bottom -= o.step;
        }
        let mut shift = 0.0;
        for _ in 0..3 {
            let free = (usable_bottom - r.bottom).max(0.0);
            if free < 1.0 {
                break;
            }
            shift += free / 2.0;
            let r2 = flow_from(layout, pts, o, shift);
            if r2.overflow {
                shift -= free / 2.0;
                r = flow_from(layout, pts, o, shift);
                break;
            }
            r = r2;
        }
        let _ = top;
    }
    r
}
