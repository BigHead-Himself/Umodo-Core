//! On the graphics card (wgpu, DX12, RTX 3060): (A) a video frame clipped to a drawdoo shape against the same
//! frame under a Curator-style mask, uploads of frames as RGBA and NV12, many small videos; (B) Ideator boxes
//! holding live views (text-like triangles) clipped four ways: scissor rectangle, rounded rectangle per pixel,
//! stencil of any shape, offscreen texture shown through any shape; (C) a figure.
//!
//! ms-gpu <results folder>

use core_drawing::raster::Image;
use core_drawing::shapes::{rgb, rounded_rect, smooth};
use draw_core::mesh::Tex;
use draw_core::shape::{Feather, Look, PictureFill, Rgbai, Shape};
use draw_core::tess::{Options, tessellate};
use media_shapes::gpu::{FMT, Gpu, DS, U, U_STRIDE, V, from_mesh, quad, save_png};
use media_shapes::{stats, video_frame};
use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Instant;

const CW: u32 = 1920;
const CH: u32 = 1080;

fn nv12(rgba: &[u8], w: usize, h: usize) -> (Vec<u8>, Vec<u8>) {
    let mut y = vec![0u8; w * h];
    let mut uv = vec![0u8; w * h / 2];
    for j in 0..h {
        for i in 0..w {
            let p = &rgba[(j * w + i) * 4..];
            let (r, g, b) = (p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0);
            let yy = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            y[j * w + i] = (16.0 + 219.0 * yy) as u8;
            if j % 2 == 0 && i % 2 == 0 {
                let cb = (b - yy) / 1.8556;
                let cr = (r - yy) / 1.5748;
                let k = (j / 2) * w + i;
                uv[k] = (128.0 + 224.0 * cb) as u8;
                uv[k + 1] = (128.0 + 224.0 * cr) as u8;
            }
        }
    }
    (y, uv)
}

/// A blob drawn by hand around a rectangle: eight points near its corners and sides, smooth.
fn hand_blob(id: u64, r: [f64; 4], seed: u64, look: Look) -> Shape {
    let mut rng = fastrand::Rng::with_seed(seed);
    let (x0, y0, x1, y1) = (r[0], r[1], r[2], r[3]);
    let (w, h) = (x1 - x0, y1 - y0);
    let j = |rng: &mut fastrand::Rng, s: f64| (rng.f64() - 0.5) * s;
    let pts = vec![
        [x0 + w * 0.12 + j(&mut rng, w * 0.05), y0 + j(&mut rng, h * 0.06)],
        [x0 + w * 0.5 + j(&mut rng, w * 0.05), y0 - h * 0.04 + j(&mut rng, h * 0.05)],
        [x1 - w * 0.1 + j(&mut rng, w * 0.05), y0 + h * 0.05 + j(&mut rng, h * 0.05)],
        [x1 + j(&mut rng, w * 0.04), y0 + h * 0.5 + j(&mut rng, h * 0.06)],
        [x1 - w * 0.08 + j(&mut rng, w * 0.05), y1 - h * 0.04 + j(&mut rng, h * 0.05)],
        [x0 + w * 0.5 + j(&mut rng, w * 0.05), y1 + j(&mut rng, h * 0.05)],
        [x0 + w * 0.1 + j(&mut rng, w * 0.05), y1 - h * 0.08 + j(&mut rng, h * 0.05)],
        [x0 - w * 0.02 + j(&mut rng, w * 0.04), y0 + h * 0.45 + j(&mut rng, h * 0.06)],
    ];
    smooth(id, &pts, true, 2.0, look)
}

/// A glyph atlas: cell 0 is solid white (backgrounds), the others pseudo-letters, premultiplied white.
fn atlas() -> Vec<u8> {
    let mut v = vec![0u8; 256 * 256 * 4];
    let mut rng = fastrand::Rng::with_seed(7);
    for cy in 0..16 {
        for cx in 0..16 {
            let solid = cx == 0 && cy == 0;
            let strokes: Vec<[usize; 4]> = (0..3).map(|_| {
                let x = 3 + rng.usize(0..8);
                let y = 2 + rng.usize(0..9);
                if rng.bool() { [x, 2, x + 2, 14] } else { [3, y, 12, y + 2] }
            }).collect();
            for y in 0..16 {
                for x in 0..16 {
                    let on = solid || strokes.iter().any(|s| x >= s[0] && x < s[2] && y >= s[1] && y < s[3]);
                    if on {
                        let i = ((cy * 16 + y) * 256 + cx * 16 + x) * 4;
                        v[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
                    }
                }
            }
        }
    }
    v
}

/// A live view's triangles: a white background and lines of letters (about as many as a note in a box has),
/// running 30 % below and 10 % right of the box so that clipping matters. Positions relative to `origin`.
fn view_content(r: [f32; 4], glyph: f32, origin: [f32; 2], seed: u64) -> (Vec<V>, Vec<u32>, usize) {
    let mut v = Vec::new();
    let mut idx = Vec::new();
    let (w, h) = (r[2] - r[0], r[3] - r[1]);
    let o = |x: f32, y: f32| [x - origin[0], y - origin[1]];
    let a = o(r[0], r[1]);
    let b = o(r[2] + w * 0.1, r[3] + h * 0.3);
    quad(&mut v, &mut idx, [a[0], a[1], b[0], b[1]], [0.01, 0.01, 0.05, 0.05], [255, 255, 255, 255]);
    let lh = glyph * 1.45;
    let gw = glyph * 0.58;
    let mut rng = fastrand::Rng::with_seed(seed);
    let mut glyphs = 0;
    let mut y = r[1] + glyph * 0.6;
    while y < r[3] + h * 0.3 {
        let mut x = r[0] + glyph * 0.6;
        let len = rng.usize(20..60) as f32 * gw;
        while x < (r[0] + len).min(r[2] + w * 0.1) {
            if rng.f32() > 0.16 {
                let c = 1 + rng.usize(0..255);
                let (u0, v0) = ((c % 16) as f32 / 16.0, (c / 16) as f32 / 16.0);
                let p = o(x, y);
                quad(&mut v, &mut idx, [p[0], p[1], p[0] + gw * 0.9, p[1] + glyph], [u0, v0, u0 + 1.0 / 16.0, v0 + 1.0 / 16.0], [35, 38, 52, 255]);
                glyphs += 1;
            }
            x += gw;
        }
        y += lh;
    }
    (v, idx, glyphs)
}

struct Drawable {
    vb: wgpu::Buffer,
    ib: wgpu::Buffer,
    n: u32,
}

fn drawable(g: &Gpu, v: &[V], idx: &[u32]) -> Drawable {
    let (vb, ib) = g.mesh_buffers(v, idx);
    Drawable { vb, ib, n: idx.len() as u32 }
}

fn draw(pass: &mut wgpu::RenderPass, d: &Drawable) {
    pass.set_vertex_buffer(0, d.vb.slice(..));
    pass.set_index_buffer(d.ib.slice(..), wgpu::IndexFormat::Uint32);
    pass.draw_indexed(0..d.n, 0, 0..1);
}

/// The meshes of a tessellated shape as drawables, with what each is textured with.
fn shape_drawables(g: &Gpu, s: &Shape, dx: f32, dy: f32, k: f32) -> Vec<(Tex, Drawable)> {
    let out = tessellate(s, &Options { scale: k, ..Default::default() });
    out.meshes.iter().filter(|m| !m.is_empty()).map(|m| {
        let (v, i) = from_mesh(m, dx, dy, k);
        (m.tex, drawable(g, &v, &i))
    }).collect()
}

fn timed_pass<'a>(g: &'a Gpu, enc: &'a mut wgpu::CommandEncoder, view: &'a wgpu::TextureView, ds: Option<&'a wgpu::TextureView>, clear: Option<wgpu::Color>, q: Option<(u32, u32)>) -> wgpu::RenderPass<'a> {
    enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: None,
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load: match clear { Some(c) => wgpu::LoadOp::Clear(c), None => wgpu::LoadOp::Load }, store: wgpu::StoreOp::Store },
        })],
        depth_stencil_attachment: ds.map(|v| wgpu::RenderPassDepthStencilAttachment { view: v, depth_ops: None, stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Store }) }),
        timestamp_writes: q.map(|(a, b)| wgpu::RenderPassTimestampWrites { query_set: &g.queries, beginning_of_pass_write_index: Some(a), end_of_pass_write_index: Some(b) }),
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

const BG: wgpu::Color = wgpu::Color { r: 0.93, g: 0.94, b: 0.96, a: 1.0 };

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "tools/media-shapes/results".into()));
    std::fs::create_dir_all(&dir).unwrap();
    let g = Gpu::new();
    let mut md = String::new();
    writeln!(md, "# Media in shapes on the graphics card (ms-gpu)\n\n{}; canvas {CW} x {CH}, RGBA8; GPU times from timestamp queries around each pass, wall times include submitting and waiting. Medians (p95) of the runs.\n", g.adapter_name).unwrap();
    let canvas = g.texture(CW, CH, FMT, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::TEXTURE_BINDING);
    let cview = canvas.create_view(&Default::default());
    let dst = g.texture(CW, CH, DS, wgpu::TextureUsages::RENDER_ATTACHMENT);
    let dsview = dst.create_view(&Default::default());
    let (_ub, ubg) = g.uniforms(&[U { screen: [CW as f32, CH as f32], _p: [0.0; 2], rect: [0.0; 4], radius: [0.0; 4] }]);

    // ================================================================ A. video
    eprintln!("A: frames");
    let res = [(1920usize, 1080usize, 8usize), (3840, 2160, 4)];
    let mut frames: Vec<Vec<Vec<u8>>> = Vec::new();
    let mut frames_nv: Vec<Vec<(Vec<u8>, Vec<u8>)>> = Vec::new();
    for &(w, h, n) in &res {
        let f: Vec<Vec<u8>> = (0..n).map(|i| video_frame(w, h, i as u32 * 7)).collect();
        frames_nv.push(f.iter().map(|x| nv12(x, w, h)).collect());
        frames.push(f);
    }
    writeln!(md, "## A. One video frame per display frame\n\n### Upload (the frame reaches the graphics card)\n\n| Frame | Bytes | write_texture (CPU copy) | Upload, submitted and waited for (wall) |\n|---|---|---|---|").unwrap();
    let mut vid_tex = Vec::new();
    for (ri, &(w, h, n)) in res.iter().enumerate() {
        let tex = g.texture(w as u32, h as u32, FMT, wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST);
        let ty = g.texture(w as u32, h as u32, wgpu::TextureFormat::R8Unorm, wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST);
        let tuv = g.texture(w as u32 / 2, h as u32 / 2, wgpu::TextureFormat::Rg8Unorm, wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST);
        for nvmode in [false, true] {
            let mut cpu = Vec::new();
            let mut wall = Vec::new();
            for i in 0..200 {
                let t = Instant::now();
                if nvmode {
                    let (y, uv) = &frames_nv[ri][i % n];
                    g.upload(&ty, w as u32, h as u32, 1, y);
                    g.upload(&tuv, w as u32 / 2, h as u32 / 2, 2, uv);
                } else {
                    g.upload(&tex, w as u32, h as u32, 4, &frames[ri][i % n]);
                }
                cpu.push(media_shapes::ms(t));
                let enc = g.device.create_command_encoder(&Default::default());
                g.finish_timed(enc, 0);
                wall.push(media_shapes::ms(t));
            }
            let (c, cp, _) = stats(&cpu[10..]);
            let (wm, wp, _) = stats(&wall[10..]);
            let bytes = if nvmode { w * h * 3 / 2 } else { w * h * 4 };
            writeln!(md, "| {w} x {h} {} | {:.1} MB | {c:.2} ({cp:.2}) ms | {wm:.2} ({wp:.2}) ms |", if nvmode { "NV12 (two planes)" } else { "RGBA" }, bytes as f64 / 1e6).unwrap();
        }
        vid_tex.push((tex, ty, tuv));
    }

    // The frame shown 1280 x 720 at (320, 180); the shape is defined in the video's own pixels (as a Curator mask
    // would be) and mapped to the screen by the same scale, so both ways draw the same thing.
    let (dx, dy, disp_w) = (320.0f32, 180.0f32, 1280.0f32);
    let mk_blob = |vw: f64, vh: f64| -> Shape {
        let mut look = Look { stroke: Rgbai::rgba(0.0, 0.0, 0.0, 0.0), fill: Rgbai::WHITE, ..Default::default() };
        look.feather = Feather { inside: (24.0 * vw / 1920.0) as f32, outside: (24.0 * vw / 1920.0) as f32 };
        look.picture = Some(PictureFill { tex: 0, frame: Some([[0.0, 0.0], [vw, 0.0], [0.0, vh]]), opacity: 1.0 });
        let mut s = hand_blob(1, [vw * 0.08, vh * 0.08, vw * 0.92, vh * 0.92], 3, look);
        s.look.stroke = Rgbai::rgba(0.0, 0.0, 0.0, 0.0);
        s
    };
    writeln!(md, "\n### Drawing the frame (already on the card), 1280 x 720 on the canvas\n\n| How | Source | Triangles | GPU per frame |\n|---|---|---|---|").unwrap();
    let vid_bind: Vec<(wgpu::BindGroup, wgpu::BindGroup, wgpu::BindGroup)> = vid_tex.iter().map(|(t, y, uv)| (g.tex_bind(t), g.tex_bind(y), g.tex1_bind(uv))).collect();
    for (ri, &(w, h, _)) in res.iter().enumerate() {
        let k = disp_w / w as f32;
        g.upload(&vid_tex[ri].0, w as u32, h as u32, 4, &frames[ri][0]);
        let (y, uv) = &frames_nv[ri][0];
        g.upload(&vid_tex[ri].1, w as u32, h as u32, 1, y);
        g.upload(&vid_tex[ri].2, w as u32 / 2, h as u32 / 2, 2, uv);
        let blob = mk_blob(w as f64, h as f64);
        let blob_d = shape_drawables(&g, &blob, dx, dy, k);
        // The Curator-style mask: the same shape's coverage rasterized at the video's size, once.
        let t = Instant::now();
        let mut mimg = Image::new(w, h, [0.0, 0.0, 0.0]);
        let mut mshape = blob.clone();
        mshape.look.picture = None;
        let mout = tessellate(&mshape, &Options::default());
        mimg.draw_out(&mout, &[], 0.0, 0.0, 1.0);
        let mask: Vec<u8> = mimg.px.iter().map(|p| (p[0].clamp(0.0, 1.0) * 255.0) as u8).collect();
        let mask_ms = media_shapes::ms(t);
        let mtex = g.texture(w as u32, h as u32, wgpu::TextureFormat::R8Unorm, wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST);
        g.upload(&mtex, w as u32, h as u32, 1, &mask);
        let mbind = g.tex1_bind(&mtex);
        let mut qv = Vec::new();
        let mut qi = Vec::new();
        quad(&mut qv, &mut qi, [dx, dy, dx + disp_w, dy + disp_w * 9.0 / 16.0], [0.0, 0.0, 1.0, 1.0], [255, 255, 255, 255]);
        let rect_d = drawable(&g, &qv, &qi);
        let tris_blob: u32 = blob_d.iter().map(|(_, d)| d.n / 3).sum();
        for how in ["rectangle (no clip)", "drawdoo shape, feathered (draw-core mesh)", "rectangle x mask texture (Curator-style)", "rectangle, NV12 converted in the shader"] {
            let mut gpu_t = Vec::new();
            for _ in 0..300 {
                let mut enc = g.device.create_command_encoder(&Default::default());
                {
                    let mut pass = timed_pass(&g, &mut enc, &cview, None, Some(BG), Some((0, 1)));
                    pass.set_bind_group(0, &ubg, &[0]);
                    match how {
                        h if h.starts_with("rectangle (no") => {
                            pass.set_pipeline(&g.p_tex);
                            pass.set_bind_group(1, &vid_bind[ri].0, &[]);
                            draw(&mut pass, &rect_d);
                        }
                        h if h.starts_with("drawdoo") => {
                            pass.set_pipeline(&g.p_tex);
                            for (tx, d) in &blob_d {
                                pass.set_bind_group(1, if matches!(tx, Tex::Picture(_)) { &vid_bind[ri].0 } else { &g.white }, &[]);
                                draw(&mut pass, d);
                            }
                        }
                        h if h.contains("mask") => {
                            pass.set_pipeline(&g.p_mask);
                            pass.set_bind_group(1, &vid_bind[ri].0, &[]);
                            pass.set_bind_group(2, &mbind, &[]);
                            draw(&mut pass, &rect_d);
                        }
                        _ => {
                            pass.set_pipeline(&g.p_nv12);
                            pass.set_bind_group(1, &vid_bind[ri].1, &[]);
                            pass.set_bind_group(2, &vid_bind[ri].2, &[]);
                            draw(&mut pass, &rect_d);
                        }
                    }
                }
                let ts = g.finish_timed(enc, 2);
                gpu_t.push(ts[1] - ts[0]);
            }
            let (m, p, _) = stats(&gpu_t[20..]);
            let tris = if how.starts_with("drawdoo") { tris_blob } else { 2 };
            writeln!(md, "| {how} | {w} x {h} | {tris} | {:.1} ({:.1}) µs |", m * 1000.0, p * 1000.0).unwrap();
        }
        writeln!(md, "| (the mask texture itself, rasterized once on the processor) | {w} x {h} | | {mask_ms:.0} ms, once |").unwrap();
        // A whole display frame: upload this video frame, draw it in the shape, wait.
        let mut wall = Vec::new();
        let mut wall_mask = Vec::new();
        for i in 0..120 {
            for use_mask in [false, true] {
                let t = Instant::now();
                g.upload(&vid_tex[ri].0, w as u32, h as u32, 4, &frames[ri][i % frames[ri].len()]);
                let mut enc = g.device.create_command_encoder(&Default::default());
                {
                    let mut pass = timed_pass(&g, &mut enc, &cview, None, Some(BG), None);
                    pass.set_bind_group(0, &ubg, &[0]);
                    if use_mask {
                        pass.set_pipeline(&g.p_mask);
                        pass.set_bind_group(1, &vid_bind[ri].0, &[]);
                        pass.set_bind_group(2, &mbind, &[]);
                        draw(&mut pass, &rect_d);
                    } else {
                        pass.set_pipeline(&g.p_tex);
                        for (tx, d) in &blob_d {
                            pass.set_bind_group(1, if matches!(tx, Tex::Picture(_)) { &vid_bind[ri].0 } else { &g.white }, &[]);
                            draw(&mut pass, d);
                        }
                    }
                }
                g.finish_timed(enc, 0);
                if use_mask { wall_mask.push(media_shapes::ms(t)) } else { wall.push(media_shapes::ms(t)) }
            }
        }
        let (a, ap, _) = stats(&wall[10..]);
        let (b, bp, _) = stats(&wall_mask[10..]);
        writeln!(md, "| **whole frame: upload + draw + wait**, drawdoo shape / Curator-style mask | {w} x {h} | | {a:.2} ({ap:.2}) ms / {b:.2} ({bp:.2}) ms |").unwrap();
    }

    // Sixteen small videos in sixteen shapes (an Ideator canvas or a drawdoo with many video objects).
    {
        let (vw, vh) = (480usize, 270usize);
        let small: Vec<Vec<u8>> = (0..8).map(|i| video_frame(vw, vh, i * 5)).collect();
        let mut texs = Vec::new();
        let mut items = Vec::new();
        for i in 0..16 {
            let t = g.texture(vw as u32, vh as u32, FMT, wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST);
            let b = g.tex_bind(&t);
            let (cx, cy) = ((i % 4) as f32 * 470.0 + 20.0, (i / 4) as f32 * 265.0 + 10.0);
            let mut s = mk_blob(vw as f64, vh as f64);
            s.id = 100 + i as u64;
            let ds = shape_drawables(&g, &s, cx, cy, 0.92);
            texs.push(t);
            items.push((b, ds));
        }
        let mut wall = Vec::new();
        let mut gput = Vec::new();
        for f in 0..120 {
            let t = Instant::now();
            for (i, tx) in texs.iter().enumerate() {
                g.upload(tx, vw as u32, vh as u32, 4, &small[(f + i) % small.len()]);
            }
            let mut enc = g.device.create_command_encoder(&Default::default());
            {
                let mut pass = timed_pass(&g, &mut enc, &cview, None, Some(BG), Some((0, 1)));
                pass.set_bind_group(0, &ubg, &[0]);
                pass.set_pipeline(&g.p_tex);
                for (b, ds) in &items {
                    for (tx, d) in ds {
                        pass.set_bind_group(1, if matches!(tx, Tex::Picture(_)) { b } else { &g.white }, &[]);
                        draw(&mut pass, d);
                    }
                }
            }
            let ts = g.finish_timed(enc, 2);
            gput.push(ts[1] - ts[0]);
            wall.push(media_shapes::ms(t));
        }
        let (a, ap, _) = stats(&wall[10..]);
        let (b, bp, _) = stats(&gput[10..]);
        writeln!(md, "\nSixteen videos of 480 x 270 in sixteen feathered drawdoo shapes, every frame new: upload + draw + wait {a:.2} ({ap:.2}) ms; drawing alone on the GPU {:.0} ({:.0}) µs.", b * 1000.0, bp * 1000.0).unwrap();
    }

    // ================================================================ B. boxes
    eprintln!("B: boxes");
    let at = atlas();
    let atex = g.texture(256, 256, FMT, wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST);
    g.upload(&atex, 256, 256, 4, &at);
    let abind = g.tex_bind(&atex);
    writeln!(md, "\n## B. Ideator boxes showing live views (another app's triangles), clipped to the box\n\nEach box: a view of text-like triangles (a background and letters from a glyph atlas) running 30 % below and 10 % right of the box, so it must be clipped; the box's outline drawn by draw-core on top. GPU time of the whole canvas (all passes), CPU time to record the commands.\n\n| Boxes | Letters in all | Clip | GPU per frame | Recording (CPU) | Offscreen textures |\n|---|---|---|---|---|---|").unwrap();
    for &(nb, bw, bh, glyph) in &[(20usize, 370.0f32, 250.0f32, 13.0f32), (100, 170.0, 96.0, 8.0)] {
        let cols = (CW as f32 / (bw + 12.0)).floor() as usize;
        let rects: Vec<[f32; 4]> = (0..nb).map(|i| {
            let (c, r) = (i % cols, i / cols);
            let x = 10.0 + c as f32 * (bw + 12.0);
            let y = 10.0 + r as f32 * (bh + 12.0);
            [x, y, x + bw, y + bh]
        }).collect();
        let mut content = Vec::new();
        let mut content_local = Vec::new();
        let mut letters = 0;
        for (i, r) in rects.iter().enumerate() {
            let (v, ix, n) = view_content(*r, glyph, [0.0, 0.0], i as u64);
            letters += n;
            content.push(drawable(&g, &v, &ix));
            let (v2, ix2, _) = view_content(*r, glyph, [r[0], r[1]], i as u64);
            content_local.push(drawable(&g, &v2, &ix2));
        }
        // Outlines and fills: rectangles, rounded rectangles, hand-drawn blobs.
        let stroke_look = Look { stroke: rgb(0.25, 0.3, 0.45), fill: Rgbai::NONE, ..Default::default() };
        let rect_out: Vec<Vec<(Tex, Drawable)>> = rects.iter().enumerate().map(|(i, r)| shape_drawables(&g, &core_drawing::shapes::widths(rounded_rect(i as u64, r[0] as f64, r[1] as f64, bw as f64, bh as f64, 0.0, stroke_look.clone()), 2.0), 0.0, 0.0, 1.0)).collect();
        let rr_out: Vec<Vec<(Tex, Drawable)>> = rects.iter().enumerate().map(|(i, r)| shape_drawables(&g, &core_drawing::shapes::widths(rounded_rect(i as u64, r[0] as f64, r[1] as f64, bw as f64, bh as f64, 14.0, stroke_look.clone()), 2.0), 0.0, 0.0, 1.0)).collect();
        let blobs: Vec<Shape> = rects.iter().enumerate().map(|(i, r)| hand_blob(i as u64, [r[0] as f64 + 6.0, r[1] as f64 + 6.0, r[2] as f64 - 6.0, r[3] as f64 - 6.0], i as u64 + 11, stroke_look.clone())).collect();
        let blob_out: Vec<Vec<(Tex, Drawable)>> = blobs.iter().map(|s| shape_drawables(&g, s, 0.0, 0.0, 1.0)).collect();
        let blob_fill: Vec<Vec<(Tex, Drawable)>> = blobs.iter().map(|s| {
            let mut f = s.clone();
            f.look.stroke = Rgbai::rgba(0.0, 0.0, 0.0, 0.0);
            f.look.fill = Rgbai::WHITE;
            shape_drawables(&g, &f, 0.0, 0.0, 1.0)
        }).collect();
        let blob_pic: Vec<Vec<(Tex, Drawable)>> = blobs.iter().zip(&rects).map(|(s, r)| {
            let mut f = s.clone();
            f.look.stroke = Rgbai::rgba(0.0, 0.0, 0.0, 0.0);
            f.look.fill = Rgbai::WHITE;
            f.look.feather = Feather { inside: 3.0, outside: 3.0 };
            f.look.picture = Some(PictureFill { tex: 0, frame: Some([[r[0] as f64, r[1] as f64], [bw as f64, 0.0], [0.0, bh as f64]]), opacity: 1.0 });
            shape_drawables(&g, &f, 0.0, 0.0, 1.0)
        }).collect();
        let us: Vec<U> = rects.iter().map(|r| U { screen: [CW as f32, CH as f32], _p: [0.0; 2], rect: *r, radius: [14.0, 0.0, 0.0, 0.0] }).chain([U { screen: [bw, bh], _p: [0.0; 2], rect: [0.0; 4], radius: [0.0; 4] }]).collect();
        let (_bu, bubg) = g.uniforms(&us);
        let local_off = (nb as u64 * U_STRIDE) as u32;
        let offs: Vec<wgpu::Texture> = (0..nb).map(|_| g.texture(bw as u32, bh as u32, FMT, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING)).collect();
        let offv: Vec<wgpu::TextureView> = offs.iter().map(|t| t.create_view(&Default::default())).collect();
        let offb: Vec<wgpu::BindGroup> = offs.iter().map(|t| g.tex_bind(t)).collect();
        let off_bytes = nb as f64 * bw as f64 * bh as f64 * 4.0 / 1e6;
        for clip in ["scissor rectangle", "rounded rectangle per pixel", "stencil of a hand-drawn shape", "offscreen + hand-drawn shape, drawn again every frame", "offscreen + hand-drawn shape, content unchanged (cached)"] {
            let mut gpu_t = Vec::new();
            let mut rec_t = Vec::new();
            let iters = 120;
            for it in 0..iters {
                let t = Instant::now();
                let mut enc = g.device.create_command_encoder(&Default::default());
                let mut q = 0u32;
                let offscreen = clip.starts_with("offscreen");
                if offscreen && (clip.contains("every") || it == 0) {
                    for i in 0..nb {
                        let mut pass = timed_pass(&g, &mut enc, &offv[i], None, Some(wgpu::Color::WHITE), if clip.contains("every") { Some((q, q + 1)) } else { None });
                        if clip.contains("every") {
                            q += 2;
                        }
                        pass.set_pipeline(&g.p_tex);
                        pass.set_bind_group(0, &bubg, &[local_off]);
                        pass.set_bind_group(1, &abind, &[]);
                        draw(&mut pass, &content_local[i]);
                    }
                }
                {
                    let stencil = clip.starts_with("stencil");
                    let mut pass = timed_pass(&g, &mut enc, &cview, if stencil { Some(&dsview) } else { None }, Some(BG), Some((q, q + 1)));
                    q += 2;
                    for i in 0..nb {
                        let r = rects[i];
                        let uoff = (i as u64 * U_STRIDE) as u32;
                        match clip {
                            "scissor rectangle" => {
                                pass.set_scissor_rect(r[0] as u32, r[1] as u32, bw as u32, bh as u32);
                                pass.set_pipeline(&g.p_tex);
                                pass.set_bind_group(0, &bubg, &[uoff]);
                                pass.set_bind_group(1, &abind, &[]);
                                draw(&mut pass, &content[i]);
                                pass.set_scissor_rect(0, 0, CW, CH);
                                pass.set_bind_group(1, &g.white, &[]);
                                for (_, d) in &rect_out[i] {
                                    draw(&mut pass, d);
                                }
                            }
                            "rounded rectangle per pixel" => {
                                pass.set_pipeline(&g.p_rrect);
                                pass.set_bind_group(0, &bubg, &[uoff]);
                                pass.set_bind_group(1, &abind, &[]);
                                draw(&mut pass, &content[i]);
                                pass.set_pipeline(&g.p_tex);
                                pass.set_bind_group(1, &g.white, &[]);
                                for (_, d) in &rr_out[i] {
                                    draw(&mut pass, d);
                                }
                            }
                            "stencil of a hand-drawn shape" => {
                                pass.set_stencil_reference((i % 255) as u32 + 1);
                                pass.set_pipeline(&g.p_swrite);
                                pass.set_bind_group(0, &bubg, &[uoff]);
                                pass.set_bind_group(1, &g.white, &[]);
                                for (_, d) in &blob_fill[i] {
                                    draw(&mut pass, d);
                                }
                                pass.set_pipeline(&g.p_seq);
                                pass.set_bind_group(1, &abind, &[]);
                                draw(&mut pass, &content[i]);
                                pass.set_pipeline(&g.p_tex_any);
                                pass.set_bind_group(1, &g.white, &[]);
                                for (_, d) in &blob_out[i] {
                                    draw(&mut pass, d);
                                }
                            }
                            _ => {
                                pass.set_pipeline(&g.p_tex);
                                pass.set_bind_group(0, &bubg, &[uoff]);
                                for (tx, d) in &blob_pic[i] {
                                    pass.set_bind_group(1, if matches!(tx, Tex::Picture(_)) { &offb[i] } else { &g.white }, &[]);
                                    draw(&mut pass, d);
                                }
                                pass.set_bind_group(1, &g.white, &[]);
                                for (_, d) in &blob_out[i] {
                                    draw(&mut pass, d);
                                }
                            }
                        }
                    }
                }
                rec_t.push(media_shapes::ms(t));
                let ts = g.finish_timed(enc, q);
                if it >= 10 {
                    gpu_t.push(ts[q as usize - 1] - ts[0]);
                }
            }
            let (m, p, _) = stats(&gpu_t);
            let (rm, _, _) = stats(&rec_t[10..]);
            let offs_txt = if clip.starts_with("offscreen") { format!("{off_bytes:.1} MB") } else { String::new() };
            writeln!(md, "| {nb} of {bw} x {bh} | {letters} | {clip} | {:.0} ({:.0}) µs | {:.2} ms | {offs_txt} |", m * 1000.0, p * 1000.0, rm).unwrap();
        }
    }

    // ================================================================ C. figure
    eprintln!("C: figure");
    {
        let mut enc = g.device.create_command_encoder(&Default::default());
        let (w, h) = (1920usize, 1080usize);
        // A frame of the user's own render if given (MS_FRAME: raw RGBA 1920 x 1080), else the test video.
        let own = std::env::var("MS_FRAME").ok().and_then(|p| std::fs::read(p).ok()).filter(|b| b.len() == w * h * 4);
        g.upload(&vid_tex[0].0, w as u32, h as u32, 4, own.as_deref().unwrap_or(&frames[0][3]));
        let k = 860.0 / w as f32;
        let blob = mk_blob(w as f64, h as f64);
        let left = shape_drawables(&g, &blob, 60.0, 50.0, k);
        // Curator-style: the same shape as a mask at video resolution.
        let mut mimg = Image::new(w, h, [0.0, 0.0, 0.0]);
        let mut ms = blob.clone();
        ms.look.picture = None;
        mimg.draw_out(&tessellate(&ms, &Options::default()), &[], 0.0, 0.0, 1.0);
        let mask: Vec<u8> = mimg.px.iter().map(|p| (p[0].clamp(0.0, 1.0) * 255.0) as u8).collect();
        let mtex = g.texture(w as u32, h as u32, wgpu::TextureFormat::R8Unorm, wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST);
        g.upload(&mtex, w as u32, h as u32, 1, &mask);
        let mbind = g.tex1_bind(&mtex);
        let mut qv = Vec::new();
        let mut qi = Vec::new();
        quad(&mut qv, &mut qi, [1000.0, 50.0, 1860.0, 50.0 + 860.0 * 9.0 / 16.0], [0.0, 0.0, 1.0, 1.0], [255, 255, 255, 255]);
        let right = drawable(&g, &qv, &qi);
        // Four boxes, one per clip.
        let (bw, bh) = (400.0f32, 260.0f32);
        let rects: Vec<[f32; 4]> = (0..4).map(|i| [60.0 + i as f32 * 455.0, 590.0, 60.0 + i as f32 * 455.0 + bw, 590.0 + bh]).collect();
        let content: Vec<Drawable> = rects.iter().enumerate().map(|(i, r)| { let (v, ix, _) = view_content(*r, 13.0, [0.0, 0.0], i as u64); drawable(&g, &v, &ix) }).collect();
        let local = { let (v, ix, _) = view_content(rects[3], 13.0, [rects[3][0], rects[3][1]], 3); drawable(&g, &v, &ix) };
        let us: Vec<U> = rects.iter().map(|r| U { screen: [CW as f32, CH as f32], _p: [0.0; 2], rect: *r, radius: [22.0, 0.0, 0.0, 0.0] }).chain([U { screen: [bw, bh], _p: [0.0; 2], rect: [0.0; 4], radius: [0.0; 4] }]).collect();
        let (_fu, fbg) = g.uniforms(&us);
        let stroke_look = Look { stroke: rgb(0.25, 0.3, 0.45), fill: Rgbai::NONE, ..Default::default() };
        let r0 = shape_drawables(&g, &core_drawing::shapes::widths(rounded_rect(1, rects[0][0] as f64, rects[0][1] as f64, bw as f64, bh as f64, 0.0, stroke_look.clone()), 2.5), 0.0, 0.0, 1.0);
        let r1 = shape_drawables(&g, &core_drawing::shapes::widths(rounded_rect(2, rects[1][0] as f64, rects[1][1] as f64, bw as f64, bh as f64, 22.0, stroke_look.clone()), 2.5), 0.0, 0.0, 1.0);
        let b2 = hand_blob(3, [rects[2][0] as f64 + 8.0, rects[2][1] as f64 + 8.0, rects[2][2] as f64 - 8.0, rects[2][3] as f64 - 8.0], 21, stroke_look.clone());
        let b3 = hand_blob(4, [rects[3][0] as f64 + 8.0, rects[3][1] as f64 + 8.0, rects[3][2] as f64 - 8.0, rects[3][3] as f64 - 8.0], 22, stroke_look.clone());
        let b2o = shape_drawables(&g, &b2, 0.0, 0.0, 1.0);
        let b2f = { let mut f = b2.clone(); f.look.stroke = Rgbai::rgba(0.0, 0.0, 0.0, 0.0); f.look.fill = Rgbai::WHITE; shape_drawables(&g, &f, 0.0, 0.0, 1.0) };
        let b3p = {
            let mut f = b3.clone();
            f.look.stroke = Rgbai::rgba(0.0, 0.0, 0.0, 0.0);
            f.look.fill = Rgbai::WHITE;
            f.look.feather = Feather { inside: 10.0, outside: 10.0 };
            f.look.picture = Some(PictureFill { tex: 0, frame: Some([[rects[3][0] as f64, rects[3][1] as f64], [bw as f64, 0.0], [0.0, bh as f64]]), opacity: 1.0 });
            shape_drawables(&g, &f, 0.0, 0.0, 1.0)
        };
        let off = g.texture(bw as u32, bh as u32, FMT, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        let offv = off.create_view(&Default::default());
        let offb = g.tex_bind(&off);
        {
            let mut pass = timed_pass(&g, &mut enc, &offv, None, Some(wgpu::Color::WHITE), None);
            pass.set_pipeline(&g.p_tex);
            pass.set_bind_group(0, &fbg, &[(4 * U_STRIDE) as u32]);
            pass.set_bind_group(1, &abind, &[]);
            draw(&mut pass, &local);
        }
        {
            let mut pass = timed_pass(&g, &mut enc, &cview, Some(&dsview), Some(BG), None);
            pass.set_bind_group(0, &fbg, &[0]);
            pass.set_pipeline(&g.p_tex_any);
            for (tx, d) in &left {
                pass.set_bind_group(1, if matches!(tx, Tex::Picture(_)) { &vid_bind[0].0 } else { &g.white }, &[]);
                draw(&mut pass, d);
            }
            // (the mask pipeline has no stencil state, so it is drawn in a second pass below)
            // box 0: scissor
            pass.set_scissor_rect(rects[0][0] as u32, rects[0][1] as u32, bw as u32, bh as u32);
            pass.set_bind_group(1, &abind, &[]);
            draw(&mut pass, &content[0]);
            pass.set_scissor_rect(0, 0, CW, CH);
            pass.set_bind_group(1, &g.white, &[]);
            for (_, d) in &r0 { draw(&mut pass, d); }
            // box 2: stencil
            pass.set_stencil_reference(1);
            pass.set_pipeline(&g.p_swrite);
            for (_, d) in &b2f { draw(&mut pass, d); }
            pass.set_pipeline(&g.p_seq);
            pass.set_bind_group(1, &abind, &[]);
            draw(&mut pass, &content[2]);
            pass.set_pipeline(&g.p_tex_any);
            pass.set_bind_group(1, &g.white, &[]);
            for (_, d) in &b2o { draw(&mut pass, d); }
            // box 3: offscreen through the shape, feathered
            for (tx, d) in &b3p {
                pass.set_bind_group(1, if matches!(tx, Tex::Picture(_)) { &offb } else { &g.white }, &[]);
                draw(&mut pass, d);
            }
        }
        {
            let mut pass = timed_pass(&g, &mut enc, &cview, None, None, None);
            pass.set_bind_group(0, &fbg, &[0]);
            pass.set_pipeline(&g.p_mask);
            pass.set_bind_group(1, &vid_bind[0].0, &[]);
            pass.set_bind_group(2, &mbind, &[]);
            draw(&mut pass, &right);
            // box 1: rounded rectangle per pixel
            pass.set_pipeline(&g.p_rrect);
            pass.set_bind_group(0, &fbg, &[U_STRIDE as u32]);
            pass.set_bind_group(1, &abind, &[]);
            draw(&mut pass, &content[1]);
            pass.set_pipeline(&g.p_tex);
            pass.set_bind_group(1, &g.white, &[]);
            for (_, d) in &r1 { draw(&mut pass, d); }
        }
        g.finish_timed(enc, 0);
        let px = g.read_back(&canvas, CW, CH);
        // Labels.
        let mut im = Image::new(CW as usize, CH as usize, [0.0, 0.0, 0.0]);
        for (i, p) in im.px.iter_mut().enumerate() {
            *p = [px[i * 4] as f32 / 255.0, px[i * 4 + 1] as f32 / 255.0, px[i * 4 + 2] as f32 / 255.0, 1.0];
        }
        let ink = [0.15, 0.17, 0.25];
        im.text("DRAWDOO SHAPE: DRAW-CORE MESH, VIDEO AS ITS PICTURE", 60, 18, 2, ink);
        im.text("CURATOR-STYLE: RECTANGLE X MASK TEXTURE", 1000, 18, 2, ink);
        for (i, l) in ["SCISSOR RECTANGLE", "ROUNDED RECT PER PIXEL", "STENCIL, ANY SHAPE", "OFFSCREEN + SHAPE, FEATHERED"].iter().enumerate() {
            im.text(l, 60 + i * 455, 560, 2, ink);
        }
        let mut out = Vec::with_capacity(px.len());
        for p in &im.px {
            out.extend_from_slice(&[(p[0] * 255.0) as u8, (p[1] * 255.0) as u8, (p[2] * 255.0) as u8, 255]);
        }
        save_png(&dir.join("gpu-figure.png"), CW, CH, &out);
    }
    std::fs::write(dir.join("gpu.md"), &md).unwrap();
    print!("{md}");
}
