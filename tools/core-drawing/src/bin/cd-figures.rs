//! Pictures of draw-core's looks (results/looks.png) and of the two fill models (results/fill-models.png),
//! drawn from the meshes by the processor rasterizer, as a graphics card would draw them.

use core_drawing::raster::{Image, TexImg};
use core_drawing::shapes::*;
use core_drawing::test_picture;
use draw_core::shape::{Bevel, Feather, Glow, Look, PictureFill, Rgbai, Shape};
use draw_core::tess::{self, FillModel, Options};
use std::path::Path;

struct Cell {
    label: &'static str,
    shapes: Vec<Shape>,
    model: FillModel,
}

fn look() -> Look {
    Look::default()
}

fn main() {
    let out_dir = std::env::args().nth(1).unwrap_or_else(|| "tools/core-drawing/results".into());
    let pic = test_picture(256, 160);
    let pics = [TexImg { w: 256, h: 160, rgba: &pic }];

    // ------------------------------------------------------------------ looks
    let mut cells: Vec<Cell> = Vec::new();
    {
        let mut s = smooth(1, &[[30.0, 150.0], [110.0, 60.0], [200.0, 150.0], [280.0, 70.0]], false, 2.0, look());
        let ws = [2.0, 16.0, 6.0, 12.0];
        for (a, w) in s.anchors.iter_mut().zip(ws) {
            a.w = w;
        }
        cells.push(Cell { label: "CURVE: WIDTH PER POINT", shapes: vec![s], model: FillModel::Separate });
    }
    {
        let mut s = smooth(2, &[[30.0, 150.0], [110.0, 60.0], [200.0, 150.0], [280.0, 70.0]], false, 12.0, look());
        let cs = [Rgbai::new(0.95, 0.2, 0.2, 1.0, 1.0), Rgbai::new(0.98, 0.9, 0.2, 1.0, 1.0), Rgbai::new(0.2, 0.5, 1.0, 1.0, 1.0), Rgbai::new(0.2, 0.5, 1.0, 1.0, 6.0)];
        for (a, c) in s.anchors.iter_mut().zip(cs) {
            a.look.stroke = Some(c);
        }
        // The last edge: blue at intensity 1 against blue at 6: same colour, no change; edge 2: yellow (1) to blue (1): halfway.
        // Edge 1 made uneven: red at intensity 4 holds most of the way to yellow.
        s.anchors[0].look.stroke = Some(Rgbai::new(0.95, 0.2, 0.2, 1.0, 4.0));
        cells.push(Cell { label: "CURVE GRADIENT, RED I=4", shapes: vec![s], model: FillModel::Separate });
    }
    {
        let mut l = look();
        l.stroke = rgb(0.15, 0.65, 0.6);
        l.tube = 1.0;
        let a = smooth(3, &[[30.0, 80.0], [150.0, 40.0], [280.0, 90.0]], false, 26.0, l.clone());
        l.tube = -1.0;
        let b = smooth(4, &[[30.0, 170.0], [150.0, 130.0], [280.0, 180.0]], false, 26.0, l);
        cells.push(Cell { label: "TUBE +1 AND -1", shapes: vec![a, b], model: FillModel::Separate });
    }
    {
        let mut l = look();
        l.stroke = rgb(0.9, 0.95, 1.0);
        let mut s = smooth(5, &[[30.0, 160.0], [120.0, 60.0], [210.0, 160.0], [285.0, 80.0]], false, 4.0, l);
        let sizes = [0.0, 26.0, 10.0, 10.0];
        for (a, z) in s.anchors.iter_mut().zip(sizes) {
            a.look.glow = Some(Glow { size: z, color: [0.2, 0.85, 1.0, 0.85] });
        }
        cells.push(Cell { label: "GLOW PER POINT 0-26-10-10", shapes: vec![s], model: FillModel::Separate });
    }
    {
        let mut l = look();
        l.stroke = rgb(0.95, 0.85, 0.4);
        l.fill = Rgbai::rgba(0.25, 0.2, 0.1, 1.0);
        l.glow = Glow { size: 16.0, color: [1.0, 0.7, 0.2, 0.9] };
        let s = widths(star(6, 155.0, 115.0, 85.0, 40.0, 5, l), 2.0);
        cells.push(Cell { label: "GLOW, CLOSED: OUTSIDE ONLY", shapes: vec![s], model: FillModel::Separate });
    }
    {
        let mut l = look();
        l.fill = Rgbai::rgba(0.32, 0.42, 0.62, 1.0);
        l.stroke = Rgbai::NONE;
        l.bevel_in = Bevel { size: 8.0, depth: 0.9 };
        let s = widths(rounded_rect(7, 50.0, 70.0, 210.0, 80.0, 18.0, l), 0.0);
        cells.push(Cell { label: "RAISE BEVEL (INSIDE, +0.9)", shapes: vec![s], model: FillModel::Separate });
    }
    {
        let mut l = look();
        l.fill = Rgbai::rgba(0.14, 0.16, 0.2, 1.0);
        l.stroke = Rgbai::NONE;
        l.bevel_out = Bevel { size: 6.0, depth: -0.9 };
        let s = widths(rounded_rect(8, 50.0, 80.0, 210.0, 60.0, 10.0, l), 0.0);
        cells.push(Cell { label: "SINK BEVEL (OUTSIDE, -0.9)", shapes: vec![s], model: FillModel::Separate });
    }
    {
        let mut l = look();
        l.stroke = Rgbai::NONE;
        l.fill = Rgbai::rgba(0.4, 0.4, 0.4, 1.0);
        let mut s = widths(rounded_rect(9, 50.0, 50.0, 210.0, 130.0, 22.0, l), 0.0);
        for (i, a) in s.anchors.iter_mut().enumerate() {
            // Anchors 0, 1 (top side), 2, 7 (upper ends of the sides): light; the others dark.
            let top = matches!(i, 0 | 1 | 2 | 7);
            a.look.fill = Some(if top { Rgbai::new(0.55, 0.8, 1.0, 1.0, 1.0) } else { Rgbai::new(0.05, 0.15, 0.45, 1.0, 1.0) });
        }
        cells.push(Cell { label: "FILL GRADIENT, POINT COLOURS", shapes: vec![s], model: FillModel::Separate });
    }
    {
        let mut l = look();
        l.stroke = Rgbai::NONE;
        l.fill = Rgbai::rgba(0.95, 0.5, 0.2, 1.0);
        l.feather = Feather { inside: 12.0, outside: 12.0 };
        let s = widths(ellipse(10, 155.0, 115.0, 100.0, 62.0, l), 0.0);
        cells.push(Cell { label: "FEATHER 12 IN + 12 OUT", shapes: vec![s], model: FillModel::Separate });
    }
    {
        let mut l = look();
        l.stroke = Rgbai::NONE;
        l.fill = Rgbai::rgba(0.4, 0.9, 0.5, 1.0);
        let mut s = widths(blob(11, 155.0, 115.0, 80.0, 0.35, 9, l), 0.0);
        let n = s.anchors.len();
        for (i, a) in s.anchors.iter_mut().enumerate() {
            let f = (i as f32 / (n - 1) as f32) * 28.0;
            a.look.feather = Some(Feather { inside: f / 2.0, outside: f / 2.0 });
        }
        cells.push(Cell { label: "VARIABLE FEATHER 0 TO 28", shapes: vec![s], model: FillModel::Separate });
    }
    {
        let mut l = look();
        l.stroke = rgb(1.0, 1.0, 1.0);
        l.picture = Some(PictureFill { tex: 0, frame: Some([[60.0, 40.0], [190.0, 0.0], [0.0, 150.0]]), opacity: 1.0 });
        let s = widths(blob(12, 155.0, 115.0, 85.0, 0.3, 7, l), 3.0);
        cells.push(Cell { label: "PICTURE INSIDE A CURVE", shapes: vec![s], model: FillModel::Separate });
    }
    {
        let mut l = look();
        l.stroke = Rgbai::rgba(0.75, 0.9, 1.0, 0.9);
        l.fill = Rgbai::rgba(0.2, 0.4, 0.8, 1.0);
        l.bevel_in = Bevel { size: 5.0, depth: 0.7 };
        l.glow = Glow { size: 14.0, color: [0.3, 0.6, 1.0, 0.7] };
        let mut s = widths(rounded_rect(13, 60.0, 80.0, 190.0, 56.0, 14.0, l), 1.5);
        for (i, a) in s.anchors.iter_mut().enumerate() {
            let top = matches!(i, 0 | 1 | 2 | 7);
            a.look.fill = Some(if top { Rgbai::new(0.35, 0.6, 1.0, 1.0, 1.0) } else { Rgbai::new(0.1, 0.25, 0.65, 1.0, 1.0) });
        }
        cells.push(Cell { label: "A BUTTON: ALL TOGETHER", shapes: vec![s], model: FillModel::Separate });
    }
    render_grid(&cells, 4, &pics, &Path::new(&out_dir).join("looks.png"));

    // ------------------------------------------------------------------ fill models
    let mut cells: Vec<Cell> = Vec::new();
    let soft = |id: u64, s: Shape| -> Shape {
        let _ = id;
        s
    };
    // Unified.
    {
        let mut l = look();
        l.stroke = Rgbai::NONE;
        l.fill = Rgbai::new(1.0, 1.0, 1.0, 1.0, 1.0);
        let mut s = widths(ellipse(20, 155.0, 115.0, 110.0, 70.0, l), 0.0);
        for a in &mut s.anchors {
            a.look.fill = Some(Rgbai::new(0.1, 0.3, 0.9, 1.0, 1.0));
        }
        cells.push(Cell { label: "U: OBJ WHITE I1, PTS BLUE I1", shapes: vec![s], model: FillModel::Unified });
    }
    let soft_edge = |id: u64, cx: f64, cy: f64, rx: f64, ry: f64, ie: f32| -> Shape {
        let mut l = look();
        l.stroke = Rgbai::NONE;
        l.fill = Rgbai::new(0.95, 0.5, 0.2, 1.0, 1.0);
        let mut s = widths(ellipse(id, cx, cy, rx, ry, l), 0.0);
        for a in &mut s.anchors {
            a.look.fill = Some(Rgbai::new(0.95, 0.5, 0.2, 0.0, ie));
        }
        soft(id, s)
    };
    cells.push(Cell { label: "U: PTS A=0 I=.15, OBJ I=1", shapes: vec![soft_edge(21, 155.0, 115.0, 110.0, 70.0, 0.15)], model: FillModel::Unified });
    cells.push(Cell { label: "U: SAME, SMALLER SHAPE", shapes: vec![soft_edge(22, 155.0, 115.0, 40.0, 25.0, 0.15)], model: FillModel::Unified });
    {
        let mut l = look();
        l.stroke = Rgbai::NONE;
        l.fill = Rgbai::new(0.4, 0.9, 0.5, 1.0, 1.0);
        let mut s = widths(blob(23, 155.0, 115.0, 85.0, 0.35, 9, l), 0.0);
        for (i, a) in s.anchors.iter_mut().enumerate() {
            let hard = i < 3;
            a.look.fill = Some(Rgbai::new(0.4, 0.9, 0.5, if hard { 1.0 } else { 0.0 }, 0.25));
        }
        cells.push(Cell { label: "U: 3 PTS A=1, 6 PTS A=0", shapes: vec![s], model: FillModel::Unified });
    }
    {
        let mut l = look();
        l.stroke = Rgbai::NONE;
        l.fill = Rgbai::new(0.95, 0.85, 0.3, 1.0, 1.0);
        let mut s = widths(star(24, 155.0, 115.0, 95.0, 42.0, 5, l), 0.0);
        for a in &mut s.anchors {
            a.look.fill = Some(Rgbai::new(0.95, 0.85, 0.3, 0.0, 0.2));
        }
        cells.push(Cell { label: "U: CONCAVE STAR, A=0 I=.2", shapes: vec![s], model: FillModel::Unified });
    }
    // Separate.
    {
        let mut l = look();
        l.stroke = Rgbai::NONE;
        l.fill = Rgbai::new(1.0, 1.0, 1.0, 1.0, 1.0);
        let mut s = widths(ellipse(30, 155.0, 115.0, 110.0, 70.0, l), 0.0);
        for (i, a) in s.anchors.iter_mut().enumerate() {
            a.look.fill = Some(if i == 0 { Rgbai::new(1.0, 1.0, 1.0, 1.0, 1.0) } else { Rgbai::new(0.1, 0.3, 0.9, 1.0, 1.0) });
        }
        cells.push(Cell { label: "S: TOP PT WHITE, OTHERS BLUE", shapes: vec![s], model: FillModel::Separate });
    }
    let feathered = |id: u64, cx: f64, cy: f64, rx: f64, ry: f64, f: f32| -> Shape {
        let mut l = look();
        l.stroke = Rgbai::NONE;
        l.fill = Rgbai::new(0.95, 0.5, 0.2, 1.0, 1.0);
        l.feather = Feather { inside: f, outside: 0.0 };
        widths(ellipse(id, cx, cy, rx, ry, l), 0.0)
    };
    cells.push(Cell { label: "S: FEATHER 16 PX INSIDE", shapes: vec![feathered(31, 155.0, 115.0, 110.0, 70.0, 16.0)], model: FillModel::Separate });
    cells.push(Cell { label: "S: SAME, SMALLER SHAPE", shapes: vec![feathered(32, 155.0, 115.0, 40.0, 25.0, 16.0)], model: FillModel::Separate });
    {
        let mut l = look();
        l.stroke = Rgbai::NONE;
        l.fill = Rgbai::new(0.4, 0.9, 0.5, 1.0, 1.0);
        let mut s = widths(blob(33, 155.0, 115.0, 85.0, 0.35, 9, l), 0.0);
        for (i, a) in s.anchors.iter_mut().enumerate() {
            let f = if i < 3 { 0.0 } else { 18.0 };
            a.look.feather = Some(Feather { inside: f, outside: 0.0 });
        }
        cells.push(Cell { label: "S: 3 PTS 0 PX, 6 PTS 18 PX", shapes: vec![s], model: FillModel::Separate });
    }
    {
        let mut l = look();
        l.stroke = Rgbai::NONE;
        l.fill = Rgbai::new(0.95, 0.85, 0.3, 1.0, 1.0);
        l.feather = Feather { inside: 10.0, outside: 0.0 };
        let s = widths(star(34, 155.0, 115.0, 95.0, 42.0, 5, l), 0.0);
        cells.push(Cell { label: "S: CONCAVE STAR, 10 PX IN", shapes: vec![s], model: FillModel::Separate });
    }
    // Gradients two ways: colours at the fill's corners (cheap) against a computed texture (exact).
    {
        let mut l = look();
        l.stroke = Rgbai::NONE;
        l.fill = Rgbai::rgba(0.4, 0.4, 0.4, 1.0);
        let mut r = widths(rounded_rect(40, 50.0, 50.0, 210.0, 130.0, 22.0, l.clone()), 0.0);
        for (i, a) in r.anchors.iter_mut().enumerate() {
            let top = matches!(i, 0 | 1 | 2 | 7);
            a.look.fill = Some(if top { Rgbai::new(0.55, 0.8, 1.0, 1.0, 1.0) } else { Rgbai::new(0.05, 0.15, 0.45, 1.0, 1.0) });
        }
        let mut e = widths(ellipse(41, 155.0, 115.0, 110.0, 70.0, l), 0.0);
        for (i, a) in e.anchors.iter_mut().enumerate() {
            a.look.fill = Some(if i == 0 { Rgbai::new(1.0, 1.0, 1.0, 1.0, 1.0) } else { Rgbai::new(0.1, 0.3, 0.9, 1.0, 1.0) });
        }
        let v = |s: &Shape, label: &'static str| Cell { label, shapes: vec![s.clone()], model: FillModel::Separate };
        render_grid_with(&[v(&r, "TOP TO BOTTOM: CORNER COLOURS"), v(&e, "ONE WHITE POINT: CORNER COLOURS")], 2, &pics, &Path::new(&out_dir).join("gradients-corners.png"), true);
        render_grid_with(&[v(&r, "TOP TO BOTTOM: COMPUTED TEXTURE"), v(&e, "ONE WHITE POINT: COMPUTED TEXTURE")], 2, &pics, &Path::new(&out_dir).join("gradients-texture.png"), false);
    }
    // The fill models with the exact gradient (a computed texture), not the cheaper colours at the corners.
    render_grid_with(&cells, 5, &pics, &Path::new(&out_dir).join("fill-models.png"), false);
}

fn render_grid(cells: &[Cell], cols: usize, pics: &[TexImg], path: &Path) {
    render_grid_with(cells, cols, pics, path, true)
}

fn render_grid_with(cells: &[Cell], cols: usize, pics: &[TexImg], path: &Path, vertex_gradients: bool) {
    let (cw, ch) = (320usize, 250usize);
    let rows = cells.len().div_ceil(cols);
    let mut im = Image::checker(cols * cw, rows * ch, [0.11, 0.115, 0.13], [0.15, 0.155, 0.17], 10);
    for (i, c) in cells.iter().enumerate() {
        let (x0, y0) = ((i % cols) * cw, (i / cols) * ch);
        let o = Options { fill_model: c.model, vertex_gradients, ..Options::default() };
        for s in &c.shapes {
            let out = tess::tessellate(s, &o);
            im.draw_out(&out, pics, x0 as f32 + 5.0, y0 as f32 + 18.0, 1.0);
        }
        im.text(c.label, x0 + 8, y0 + 6, 1, [0.85, 0.87, 0.9]);
    }
    im.save_png(path).expect("png");
    println!("{}", path.display());
}
