//! Research (2026-12-04): the prototype's Flexible UI with its chrome (tabs, bars, panels, panel tabs,
//! handles) drawn by draw-core from a theme made of drawdoos (tools/core-drawing/results/theme.json, written by
//! `cd-theme`). Pictures in target/shots/skin-*.png; timings printed and written to
//! tools/core-drawing/results/skin.md.

mod common;
use common::*;
use egui_kittest::Harness;
use std::rc::Rc;
use std::time::Instant;
use umodo_shell::Shell;
use umodo_shell::skin::Skin;

fn theme_path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/core-drawing/results/theme.json")
}

fn frames(h: &mut Harness<'_, Shell>, n: usize) -> (f64, f64) {
    let mut v = Vec::with_capacity(n);
    for _ in 0..n {
        let t = Instant::now();
        h.step();
        v.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    (v[v.len() / 2], v[(v.len() * 95) / 100])
}

#[test]
fn the_shell_drawn_with_a_theme_made_of_drawdoos() {
    let path = theme_path();
    let Some(skin) = Skin::load(&path) else {
        eprintln!("no theme at {} (run cd-theme first); skipped", path.display());
        return;
    };
    let mut md = String::from("# The prototype's Flexible UI with a theme made of drawdoos\n\n");
    // Without the theme.
    let mut plain = harness(shell());
    plain.run();
    shot(&mut plain, "skin-00-plain");
    let (p50, p95) = frames(&mut plain, 60);
    // With it.
    let mut s = shell();
    s.skin = Some(Rc::new(skin));
    let mut h = harness(s);
    let t = Instant::now();
    h.step();
    let first = t.elapsed().as_secs_f64() * 1000.0;
    h.run();
    shot(&mut h, "skin-01-starter");
    let st0 = *h.state().skin.as_ref().unwrap().stats.borrow();
    let (s50, s95) = frames(&mut h, 60);
    let st1 = *h.state().skin.as_ref().unwrap().stats.borrow();
    // Hover the second tab of the first bar.
    let tabs: Vec<egui::Rect> = plan(h.state()).areas.iter().filter_map(|a| a.bar.as_ref()).flat_map(|b| b.tabs.iter().map(|t| egui::Rect::from_min_size(egui::pos2(t.rect.x, t.rect.y), egui::vec2(t.rect.w, t.rect.h)))).collect();
    if let Some(r) = tabs.get(1) {
        h.input_mut().events.push(egui::Event::PointerMoved(r.center()));
        h.run();
        shot(&mut h, "skin-02-hover");
    }
    // At 150 %.
    let mut s15 = shell();
    s15.skin = Some(Rc::new(Skin::load(&path).unwrap()));
    let mut h15 = Harness::builder().with_size(SIZE).with_pixels_per_point(1.5).wgpu().build_ui_state(|ui, shell: &mut Shell| shell.ui(ui), s15);
    h15.run();
    shot(&mut h15, "skin-03-at-150");
    md.push_str(&format!(
        "- Frames of the starter layout (egui's work, no GPU), median / p95: plain {p50:.2} / {p95:.2} ms; themed {s50:.2} / {s95:.2} ms.\n- The first themed frame: {first:.1} ms; looks made then: {} ({:.1} ms in draw-core), {} kB of triangles kept.\n- Then each frame: {} looks from the cache, {} made; {} triangles painted per frame.\n",
        st0.misses,
        st0.make_us / 1000.0,
        st0.cached_bytes / 1024,
        (st1.hits - st0.hits) / 60,
        st1.misses - st0.misses,
        (st1.tris - st0.tris) / 60
    ));
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/core-drawing/results/skin.md");
    std::fs::write(&out, &md).unwrap();
    println!("{md}");
}
