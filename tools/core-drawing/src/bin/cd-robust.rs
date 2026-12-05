//! What a buggy or hostile app can do to the core through draw-core (results/robust.md):
//! 1. random shapes (also extreme and malformed ones) through validation and the tessellator: refusals, panics,
//!    numbers that are not finite, the slowest one;
//! 2. the worst shapes the limits still let through: how long, how big;
//! 3. an older app and a newer core (and the other way round): JSON against a compact binary format.

use draw_core::shape::{self, Anchor, Bevel, Feather, Glow, Limits, Look, Rgbai, Shape};
use draw_core::tess::{self, FillModel, Options};

use std::fmt::Write as _;
use std::time::Instant;

fn rnd_coord(r: &mut fastrand::Rng) -> f64 {
    match r.u8(0..10) {
        0 => r.f64() * 2e6 - 1e6,
        1 => 0.0,
        2 => f64::NAN,
        3 => r.f64() * 1e-6,
        _ => r.f64() * 2000.0 - 500.0,
    }
}

fn rnd_size(r: &mut fastrand::Rng) -> f32 {
    match r.u8(0..12) {
        0 => 4096.0,
        1 => -3.0,
        2 => f32::INFINITY,
        3 => 0.0,
        4 => r.f32() * 400.0,
        _ => r.f32() * 30.0,
    }
}

fn rnd_color(r: &mut fastrand::Rng) -> [f32; 4] {
    [r.f32() * 1.4 - 0.2, r.f32(), r.f32(), r.f32() * 1.2 - 0.1]
}

fn rnd_shape(r: &mut fastrand::Rng, id: u64) -> Shape {
    let n = match r.u8(0..20) {
        0 => 0,
        1 => 1,
        2 => 2,
        3 => r.usize(200..3000),
        _ => r.usize(3..40),
    };
    let mut anchors = Vec::with_capacity(n);
    let mut last = [r.f64() * 1000.0, r.f64() * 1000.0];
    for i in 0..n {
        let p = match r.u8(0..10) {
            0 => last,
            1 => [rnd_coord(r), rnd_coord(r)],
            _ => [last[0] + r.f64() * 200.0 - 100.0, last[1] + r.f64() * 200.0 - 100.0],
        };
        last = p;
        let h = |r: &mut fastrand::Rng| match r.u8(0..6) {
            0 => [0.0, 0.0],
            1 => [rnd_coord(r), rnd_coord(r)],
            _ => [r.f64() * 120.0 - 60.0, r.f64() * 120.0 - 60.0],
        };
        let mut a = Anchor::new(i as u64, p[0], p[1], rnd_size(r));
        a.hin = h(r);
        a.hout = h(r);
        if r.bool() {
            a.look.stroke = Some(Rgbai { c: rnd_color(r), i: r.f32() * 5.0 });
        }
        if r.bool() {
            a.look.fill = Some(Rgbai { c: rnd_color(r), i: if r.u8(0..8) == 0 { -1.0 } else { r.f32() * 3.0 } });
        }
        if r.u8(0..3) == 0 {
            a.look.glow = Some(Glow { size: rnd_size(r), color: rnd_color(r) });
        }
        if r.u8(0..3) == 0 {
            a.look.bevel_in = Some(Bevel { size: rnd_size(r), depth: r.f32() * 4.0 - 2.0 });
        }
        if r.u8(0..4) == 0 {
            a.look.feather = Some(Feather { inside: rnd_size(r), outside: rnd_size(r) });
        }
        if r.u8(0..4) == 0 {
            a.look.tube = Some(r.f32() * 4.0 - 2.0);
        }
        anchors.push(a);
    }
    let mut l = Look::default();
    l.fill = Rgbai { c: rnd_color(r), i: r.f32() * 2.0 };
    if r.bool() {
        l.glow = Glow { size: rnd_size(r), color: rnd_color(r) };
    }
    if r.bool() {
        l.bevel_out = Bevel { size: rnd_size(r), depth: r.f32() * 2.0 - 1.0 };
    }
    Shape::new(id, r.bool(), anchors, l)
}

// ---------------------------------------------------------------- versions of a message, old and new

mod v1 {
    use serde::{Deserialize, Serialize};
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct Anchor {
        pub id: u64,
        pub p: [f64; 2],
        pub w: f32,
    }
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct Shape {
        pub id: u64,
        pub closed: bool,
        pub anchors: Vec<Anchor>,
    }
}

mod v2 {
    use serde::{Deserialize, Serialize};
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct Anchor {
        pub id: u64,
        pub p: [f64; 2],
        pub w: f32,
        /// New in version 2 (a later look), absent from older apps' messages.
        #[serde(default)]
        pub glow: Option<f32>,
    }
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    pub struct Shape {
        pub id: u64,
        pub closed: bool,
        pub anchors: Vec<Anchor>,
        #[serde(default)]
        pub opacity: Option<f32>,
    }
}

fn skew(md: &mut String) {
    let old = v1::Shape { id: 7, closed: true, anchors: vec![v1::Anchor { id: 1, p: [1.0, 2.0], w: 3.0 }, v1::Anchor { id: 2, p: [4.0, 5.0], w: 6.0 }] };
    let new = v2::Shape { id: 7, closed: true, anchors: vec![v2::Anchor { id: 1, p: [1.0, 2.0], w: 3.0, glow: Some(9.0) }, v2::Anchor { id: 2, p: [4.0, 5.0], w: 6.0, glow: None }], opacity: Some(0.5) };
    let j_old = serde_json::to_vec(&old).unwrap();
    let j_new = serde_json::to_vec(&new).unwrap();
    let p_old = postcard::to_stdvec(&old).unwrap();
    let p_new = postcard::to_stdvec(&new).unwrap();
    let show = |r: Result<String, String>| match r {
        Ok(s) => s,
        Err(e) => format!("FAILS: {e}"),
    };
    let a = show(serde_json::from_slice::<v2::Shape>(&j_old).map(|s| format!("read; the new fields take their defaults ({:?}, {:?})", s.anchors[0].glow, s.opacity)).map_err(|e| e.to_string()));
    let b = show(serde_json::from_slice::<v1::Shape>(&j_new).map(|s| format!("read; the new fields are skipped (anchors {})", s.anchors.len())).map_err(|e| e.to_string()));
    let c = show(postcard::from_bytes::<v2::Shape>(&p_old).map(|s| format!("read, but wrong: {:?}", s)).map_err(|e| e.to_string()));
    let d = show(postcard::from_bytes::<v1::Shape>(&p_new).map(|s| if s == old { "read".to_string() } else { format!("read, but wrong: {:?}", s) }).map_err(|e| e.to_string()));
    writeln!(md, "\n## 3. An older app and a newer core\n").ok();
    writeln!(md, "A shape message gains two optional fields in version 2 (an anchor's `glow`, the shape's `opacity`).\n").ok();
    writeln!(md, "| | JSON ({} / {} bytes) | Compact binary, postcard ({} / {} bytes) |", j_old.len(), j_new.len(), p_old.len(), p_new.len()).ok();
    writeln!(md, "|---|---|---|").ok();
    writeln!(md, "| Newer core reads an older app's message | {a} | {c} |").ok();
    writeln!(md, "| Older app reads a newer core's message | {b} | {d} |").ok();
    // The real shape type: is every field an older app might leave out defaulted?
    let minimal = r#"{"id":1,"closed":false,"anchors":[{"id":1,"p":[0,0],"w":2}],"look":{"stroke":[1,1,1,1,1],"fill":[0,0,0,0,1]}}"#;
    let bare = r#"{"id":1,"closed":false,"anchors":[{"id":1,"p":[0,0],"w":2}],"look":{}}"#;
    let r1 = serde_json::from_str::<Shape>(minimal).map(|_| "read".to_string()).unwrap_or_else(|e| format!("FAILS: {e}"));
    let r2 = serde_json::from_str::<Shape>(bare).map(|_| "read".to_string()).unwrap_or_else(|e| format!("FAILS: {e}"));
    writeln!(md, "\ndraw-core's own `Shape` in JSON: with only a curve and its two colours: {r1}; with an empty look: {r2}.").ok();
}

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "tools/core-drawing/results/robust.md".into());
    let mut md = String::new();
    writeln!(md, "# What an app can do to the core through draw-core\n").ok();
    // ---------------------------------------------------------------- 1. random shapes
    let lim = Limits::default();
    let mut r = fastrand::Rng::with_seed(20261204);
    let n = 4000;
    let (mut refused, mut panics, mut nonfinite, mut ok) = (0, 0, 0, 0);
    let mut slowest = (0.0f64, String::new());
    let mut biggest = (0usize, String::new());
    let mut reasons: std::collections::BTreeMap<String, usize> = Default::default();
    std::panic::set_hook(Box::new(|_| {}));
    for i in 0..n {
        let s = rnd_shape(&mut r, i);
        if let Err(e) = shape::validate(&s, &lim) {
            refused += 1;
            let key = format!("{e}").split(' ').skip(1).collect::<Vec<_>>().join(" ");
            *reasons.entry(key).or_default() += 1;
            continue;
        }
        for model in [FillModel::Separate, FillModel::Unified] {
            let o = Options { fill_model: model, ..Options::default() };
            let t = Instant::now();
            let res = std::panic::catch_unwind(|| tess::tessellate(&s, &o));
            let ms = t.elapsed().as_secs_f64() * 1000.0;
            match res {
                Err(_) => panics += 1,
                Ok(out) => {
                    ok += 1;
                    if out.meshes.iter().any(|m| m.vertices.iter().any(|v| !v.pos[0].is_finite() || !v.pos[1].is_finite() || !v.uv[0].is_finite())) {
                        nonfinite += 1;
                    }
                    let desc = format!("{} anchors, {} samples, {} triangles, {:?}", s.anchors.len(), out.samples, out.tris(), model);
                    if ms > slowest.0 {
                        slowest = (ms, desc.clone());
                    }
                    if out.tris() > biggest.0 {
                        biggest = (out.tris(), format!("{desc}, {:.1} ms", ms));
                    }
                }
            }
        }
    }
    let _ = std::panic::take_hook();
    writeln!(md, "## 1. {n} random shapes (seed 20261204)\n").ok();
    writeln!(md, "- Refused by validation: {refused} ({}).", reasons.iter().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join(", ")).ok();
    writeln!(md, "- Tessellated (both fill models): {ok}; panics caught: {panics}; meshes with numbers that are not finite: {nonfinite}.").ok();
    writeln!(md, "- Slowest: {:.1} ms ({}). Largest: {} triangles ({}).", slowest.0, slowest.1, biggest.0, biggest.1).ok();

    // ---------------------------------------------------------------- 2. the worst the limits let through
    writeln!(md, "\n## 2. The worst shapes the limits let through\n").ok();
    writeln!(md, "| Shape | Time | Samples | Triangles | Mesh bytes |").ok();
    writeln!(md, "|---|---|---|---|---|").ok();
    let mut worst: Vec<(String, Shape)> = Vec::new();
    {
        // 20,000 anchors (the limit), zig-zag over a large area, every look at its largest.
        let mut l = Look::default();
        l.fill = Rgbai::rgba(1.0, 1.0, 1.0, 1.0);
        l.glow = Glow { size: 4096.0, color: [1.0, 1.0, 1.0, 1.0] };
        l.bevel_in = Bevel { size: 4096.0, depth: 1.0 };
        l.bevel_out = Bevel { size: 4096.0, depth: 1.0 };
        l.feather = Feather { inside: 4096.0, outside: 4096.0 };
        l.tube = 1.0;
        let anchors: Vec<Anchor> = (0..20_000).map(|i| Anchor::new(i, (i % 200) as f64 * 50.0, (i / 200) as f64 * 50.0 + if i % 2 == 0 { 0.0 } else { 25.0 }, 4096.0)).collect();
        worst.push(("20,000 anchors, every look at 4,096".into(), Shape::new(1, true, anchors, l)));
    }
    {
        // A few anchors with handles a million units long: the curve is huge, its flattening long.
        let a = |i: u64, x: f64, y: f64| Anchor::new(i, x, y, 2.0).handles([-1.0e6, 1.0e6], [1.0e6, -1.0e6]);
        worst.push(("4 anchors with handles 1,000,000 long".into(), Shape::new(2, true, vec![a(0, 0.0, 0.0), a(1, 1.0e6, 0.0), a(2, 1.0e6, 1.0e6), a(3, 0.0, 1.0e6)], Look::default())));
    }
    {
        // 3,000 anchors whose point colours all differ: a field over a large fill.
        let mut l = Look::default();
        l.fill = Rgbai::rgba(1.0, 0.0, 0.0, 1.0);
        let anchors: Vec<Anchor> = (0..3000)
            .map(|i| {
                let t = i as f64 / 3000.0 * std::f64::consts::TAU;
                let mut a = Anchor::new(i, 5000.0 + 4000.0 * t.cos(), 5000.0 + 4000.0 * t.sin(), 1.0);
                a.look.fill = Some(Rgbai::new((i % 7) as f32 / 7.0, 0.5, 0.5, 1.0, 1.0));
                a
            })
            .collect();
        worst.push(("3,000 anchors, a colour each, 8,000 px across".into(), Shape::new(3, true, anchors, l)));
    }
    for (name, s) in &worst {
        let ok = shape::validate(s, &lim).is_ok();
        let t = Instant::now();
        let res = std::panic::catch_unwind(|| tess::tessellate(s, &Options::default()));
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        match res {
            Ok(out) => {
                writeln!(md, "| {name} (valid: {ok}) | {:.0} ms | {} | {} | {} |", ms, out.samples, out.tris(), out.bytes()).ok();
            }
            Err(_) => {
                writeln!(md, "| {name} (valid: {ok}) | panicked after {:.0} ms | | | |", ms).ok();
            }
        }
    }
    skew(&mut md);
    std::fs::write(&out, &md).unwrap();
    print!("{md}");
}
