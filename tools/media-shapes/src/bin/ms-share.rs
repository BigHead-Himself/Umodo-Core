//! A video frame shared between two programs on the graphics card, never copied: a stand-in for Curator (the
//! producer, a separate program) draws each frame into a D3D12 texture created shareable, and signals a shared
//! fence; the core (this program) opened the same texture and fence by name, makes its GPU queue wait for the
//! fence, and draws the texture inside a feathered drawdoo shape. Both sides use wgpu (DX12), with the raw D3D12
//! objects handed over through wgpu's hal layer. Measured: the core's frame, the GPU time of its pass, the
//! latency from the producer's signal to the core's frame being done, and (separately) whether the core shows
//! the very frame it waited for.
//!
//! ms-share <results folder>          (starts the producer itself)

use draw_core::mesh::Tex;
use draw_core::shape::{Feather, Look, PictureFill, Rgbai};
use draw_core::tess::{Options, tessellate};
use media_shapes::gpu::{FMT, Gpu, U, from_mesh, quad};
use media_shapes::stats;
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Write as _};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wgpu::hal::api::Dx12;
use windows::Win32::Foundation::{CloseHandle, GENERIC_ALL, HANDLE};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::core::{HSTRING, PCWSTR};

fn qpc() -> i64 {
    let mut t = 0i64;
    unsafe { QueryPerformanceCounter(&mut t).unwrap() };
    t
}

fn qpc_ms(dt: i64) -> f64 {
    let mut f = 0i64;
    unsafe { QueryPerformanceFrequency(&mut f).unwrap() };
    dt as f64 * 1000.0 / f as f64
}

fn names(w: u32) -> (HSTRING, HSTRING) {
    (HSTRING::from(format!("Local\\UmodoMsShareFrame{w}")), HSTRING::from(format!("Local\\UmodoMsShareFence{w}")))
}

fn color_of(n: u64) -> [u8; 4] {
    [(n * 37 % 251) as u8, (n * 91 % 241) as u8, (n * 53 % 239) as u8, 255]
}

/// The producer (Curator's stand-in): renders frames into the shared texture at 60 a second.
fn producer(w: u32, h: u32, frames: u64, solid: bool) {
    let g = Gpu::new();
    let (frame_name, fence_name) = names(w);
    let (res, fence) = unsafe {
        let hal = g.device.as_hal::<Dx12>().unwrap();
        let dev = hal.raw_device();
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Alignment: 0,
            Width: w as u64,
            Height: h,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET | D3D12_RESOURCE_FLAG_ALLOW_SIMULTANEOUS_ACCESS,
        };
        let mut res: Option<ID3D12Resource> = None;
        dev.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_SHARED, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut res).expect("shared texture");
        let res = res.unwrap();
        let _h: HANDLE = dev.CreateSharedHandle(&res, None, GENERIC_ALL.0, PCWSTR(frame_name.as_ptr())).expect("share texture");
        let fence: ID3D12Fence = dev.CreateFence(0, D3D12_FENCE_FLAG_SHARED).expect("fence");
        let _fh: HANDLE = dev.CreateSharedHandle(&fence, None, GENERIC_ALL.0, PCWSTR(fence_name.as_ptr())).expect("share fence");
        (res, fence)
    };
    let tex = unsafe {
        let ht = wgpu::hal::dx12::Device::texture_from_raw(res.clone(), FMT, wgpu::TextureDimension::D2, wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 }, 1, 1);
        g.device.create_texture_from_hal::<Dx12>(ht, &wgpu::TextureDescriptor {
            label: Some("shared"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FMT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        }, wgpu::TextureUses::COLOR_TARGET)
    };
    let view = tex.create_view(&Default::default());
    // What Curator has on the card: its decoded and composited frames (here eight frames of the test video).
    let src: Vec<wgpu::BindGroup> = (0..8).map(|i| {
        let t = g.texture(w, h, FMT, wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST);
        g.upload(&t, w, h, 4, &media_shapes::video_frame(w as usize, h as usize, i * 4));
        g.tex_bind(&t)
    }).collect();
    let (_ub, ubg) = g.uniforms(&[U { screen: [w as f32, h as f32], _p: [0.0; 2], rect: [0.0; 4], radius: [0.0; 4] }]);
    let mut qv = Vec::new();
    let mut qi = Vec::new();
    quad(&mut qv, &mut qi, [0.0, 0.0, w as f32, h as f32], [0.0, 0.0, 1.0, 1.0], [255, 255, 255, 255]);
    let (vb, ib) = g.mesh_buffers(&qv, &qi);
    g.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let mut out = std::io::stdout();
    writeln!(out, "ready").unwrap();
    out.flush().unwrap();
    let start = Instant::now();
    for n in 1..=frames {
        let due = start + Duration::from_micros(16_667 * n);
        let now = Instant::now();
        if due > now {
            std::thread::sleep(due - now);
        }
        let c = color_of(n);
        let mut enc = g.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: c[0] as f64 / 255.0, g: c[1] as f64 / 255.0, b: c[2] as f64 / 255.0, a: 1.0 }), store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if !solid {
                pass.set_pipeline(&g.p_tex);
                pass.set_bind_group(0, &ubg, &[0]);
                pass.set_bind_group(1, &src[(n % 8) as usize], &[]);
                pass.set_vertex_buffer(0, vb.slice(..));
                pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..6, 0, 0..1);
            }
        }
        unsafe {
            // Signalled on the GPU once this frame's commands are done (staged for the next submit).
            let hq = g.queue.as_hal::<Dx12>().unwrap();
            hq.add_signal_fence(fence.clone(), n);
        }
        g.queue.submit([enc.finish()]);
        writeln!(out, "{n} {}", qpc()).unwrap();
        out.flush().unwrap();
        // Let the producer's own work finish now and then (as a real one would keep a few frames in flight).
        if n % 4 == 0 {
            let _ = g.device.poll(wgpu::PollType::Poll);
        }
    }
    g.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    drop(res);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(|s| s.as_str()) == Some("producer") {
        let w: u32 = args[2].parse().unwrap();
        let h: u32 = args[3].parse().unwrap();
        let frames: u64 = args[4].parse().unwrap();
        producer(w, h, frames, args.get(5).map(|s| s == "solid").unwrap_or(false));
        return;
    }
    let dir = PathBuf::from(args.get(1).cloned().unwrap_or_else(|| "tools/media-shapes/results".into()));
    let g = Gpu::new();
    let (cw, ch) = (1920u32, 1080u32);
    let canvas = g.texture(cw, ch, FMT, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC);
    let cview = canvas.create_view(&Default::default());
    let (_ub, ubg) = g.uniforms(&[U { screen: [cw as f32, ch as f32], _p: [0.0; 2], rect: [0.0; 4], radius: [0.0; 4] }]);
    let mut md = String::new();
    writeln!(md, "# A video frame shared between two programs on the graphics card (ms-share)\n\n{}. The producer (Curator's stand-in, a separate program) renders 60 frames a second into a D3D12 texture created shareable (heap flag SHARED, simultaneous access) and has the GPU signal a shared fence when each is done; the core (this program) opened both by name, makes its queue wait for the fence of the latest frame, then draws the texture inside a feathered drawdoo shape (draw-core mesh) on a 1920 x 1080 canvas and waits for the result. Nothing is copied between the programs. 300 core frames per size; medians (p95).\n", g.adapter_name).unwrap();
    writeln!(md, "| Shared frame | Core frame: wait for the fence, draw, finish (wall) | Core pass on the GPU | From the producer's submit to the core's frame done | Frames shown / new frames | The frame shown is the one waited for |\n|---|---|---|---|---|---|").unwrap();
    for &(w, h) in &[(1920u32, 1080u32), (3840, 2160)] {
        for phase in ["timing", "check"] {
            let solid = phase == "check";
            let nframes = if solid { 90 } else { 330 };
            let mut child = Command::new(std::env::current_exe().unwrap())
                .args(["producer", &w.to_string(), &h.to_string(), &(nframes + 30).to_string(), if solid { "solid" } else { "video" }])
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let stdout = child.stdout.take().unwrap();
            let latest = Arc::new(Mutex::new((0u64, 0i64)));
            let (ready_tx, ready_rx) = std::sync::mpsc::channel();
            {
                let latest = latest.clone();
                std::thread::spawn(move || {
                    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                        if line == "ready" {
                            let _ = ready_tx.send(());
                            continue;
                        }
                        let mut it = line.split(' ');
                        if let (Some(n), Some(t)) = (it.next(), it.next()) {
                            *latest.lock().unwrap() = (n.parse().unwrap(), t.parse().unwrap());
                        }
                    }
                });
            }
            ready_rx.recv_timeout(Duration::from_secs(20)).expect("producer ready");
            let (frame_name, fence_name) = names(w);
            let (res, fence) = unsafe {
                let hal = g.device.as_hal::<Dx12>().unwrap();
                let dev = hal.raw_device();
                let h1 = dev.OpenSharedHandleByName(PCWSTR(frame_name.as_ptr()), GENERIC_ALL.0).expect("open texture");
                let mut res: Option<ID3D12Resource> = None;
                dev.OpenSharedHandle(h1, &mut res).expect("texture");
                let h2 = dev.OpenSharedHandleByName(PCWSTR(fence_name.as_ptr()), GENERIC_ALL.0).expect("open fence");
                let mut fence: Option<ID3D12Fence> = None;
                dev.OpenSharedHandle(h2, &mut fence).expect("fence");
                let _ = CloseHandle(h1);
                let _ = CloseHandle(h2);
                (res.unwrap(), fence.unwrap())
            };
            let shared = unsafe {
                let ht = wgpu::hal::dx12::Device::texture_from_raw(res.clone(), FMT, wgpu::TextureDimension::D2, wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 }, 1, 1);
                g.device.create_texture_from_hal::<Dx12>(ht, &wgpu::TextureDescriptor {
                    label: Some("shared"),
                    size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: FMT,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                }, wgpu::TextureUses::RESOURCE)
            };
            let sbind = g.tex_bind(&shared);
            // The drawdoo shape the video sits in: in the video's pixels, shown 1280 wide.
            let mut look = Look { stroke: Rgbai::rgba(0.0, 0.0, 0.0, 0.0), fill: Rgbai::WHITE, ..Default::default() };
            look.feather = Feather { inside: 24.0 * w as f32 / 1920.0, outside: 24.0 * w as f32 / 1920.0 };
            look.picture = Some(PictureFill { tex: 0, frame: Some([[0.0, 0.0], [w as f64, 0.0], [0.0, h as f64]]), opacity: 1.0 });
            let s = core_drawing::shapes::blob(1, w as f64 / 2.0, h as f64 / 2.0, h as f64 * 0.46, 0.2, 9, look);
            let k = 1280.0 / w as f32;
            let meshes: Vec<(Tex, wgpu::Buffer, wgpu::Buffer, u32)> = tessellate(&s, &Options { scale: k, ..Default::default() }).meshes.iter().filter(|m| !m.is_empty()).map(|m| {
                let (v, i) = from_mesh(m, 320.0, 180.0, k);
                let (vb, ib) = g.mesh_buffers(&v, &i);
                (m.tex, vb, ib, i.len() as u32)
            }).collect();
            let mut wall = Vec::new();
            let mut gpu_t = Vec::new();
            let mut lat = Vec::new();
            let mut shown = 0;
            let mut last_n = 0;
            let mut matched = 0;
            let mut checked = 0;
            let start = Instant::now();
            for f in 0..nframes {
                let due = start + Duration::from_micros(16_667 * (f as u64 + 1));
                let now = Instant::now();
                if due > now {
                    std::thread::sleep(due - now);
                }
                let (n, t_sig) = *latest.lock().unwrap();
                if n == 0 {
                    continue;
                }
                let t0 = Instant::now();
                unsafe {
                    // The GPU waits for the producer's frame n before this submit's commands (no processor wait).
                    let hq = g.queue.as_hal::<Dx12>().unwrap();
                    hq.add_wait_fence(fence.clone(), n);
                }
                let mut enc = g.device.create_command_encoder(&Default::default());
                {
                    let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: None,
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &cview, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.93, g: 0.94, b: 0.96, a: 1.0 }), store: wgpu::StoreOp::Store } })],
                        depth_stencil_attachment: None,
                        timestamp_writes: Some(wgpu::RenderPassTimestampWrites { query_set: &g.queries, beginning_of_pass_write_index: Some(0), end_of_pass_write_index: Some(1) }),
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    pass.set_pipeline(&g.p_tex);
                    pass.set_bind_group(0, &ubg, &[0]);
                    for (tx, vb, ib, ni) in &meshes {
                        pass.set_bind_group(1, if matches!(tx, Tex::Picture(_)) { &sbind } else { &g.white }, &[]);
                        pass.set_vertex_buffer(0, vb.slice(..));
                        pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(0..*ni, 0, 0..1);
                    }
                }
                let ts = g.finish_timed(enc, 2);
                let t_done = qpc();
                wall.push(media_shapes::ms(t0));
                gpu_t.push(ts[1] - ts[0]);
                lat.push(qpc_ms(t_done - t_sig));
                if n != last_n {
                    shown += 1;
                    last_n = n;
                }
                if solid && f % 3 == 0 {
                    // The centre of the shape should be exactly the colour of frame n.
                    let px = g.read_back(&canvas, cw, ch);
                    let i = ((180 + 360) * cw as usize + 320 + 640) * 4;
                    let want = color_of(n);
                    checked += 1;
                    if (0..3).all(|k| (px[i + k] as i32 - want[k] as i32).abs() <= 1) {
                        matched += 1;
                    }
                }
            }
            let _ = child.kill();
            let _ = child.wait();
            if solid {
                writeln!(md, "| {w} x {h} (check: frames of one solid colour each) | | | | | {matched} of {checked} |").unwrap();
            } else {
                let (a, ap, _) = stats(&wall[20..]);
                let (b, bp, _) = stats(&gpu_t[20..]);
                let (c, cp, _) = stats(&lat[20..]);
                writeln!(md, "| {w} x {h} | {a:.2} ({ap:.2}) ms | {:.0} ({:.0}) µs | {c:.2} ({cp:.2}) ms | {shown} / {} | |", b * 1000.0, bp * 1000.0, last_n).unwrap();
            }
            drop(sbind);
            drop(shared);
            drop(res);
            drop(fence);
            g.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        }
    }
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("share.md"), &md).unwrap();
    print!("{md}");
}
