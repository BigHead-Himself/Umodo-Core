//! Angles 3 and 4, the video case: how a frame rendered by another program
//! (Curator) reaches the shell. Three paths, per frame size:
//! - through the pipe, as the hand-over sends textures today;
//! - through shared memory, with only a short message on the pipe;
//! - then the shell's own step: uploading the frame to the graphics card.
//! Zero-copy sharing of a texture on the graphics card (a DXGI shared handle
//! imported with wgpu's hal) is not measured here.
//!
//! `ab-video` runs everything; `ab-video --produce <pipe|shm> <w> <h> <name>` is the other program.

use std::io::{BufReader, BufWriter, Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn frame(w: usize, h: usize) -> Vec<u8> {
    let mut v = vec![0u8; w * h * 4];
    for (i, px) in v.chunks_exact_mut(4).enumerate() {
        let (x, y) = (i % w, i / w);
        px.copy_from_slice(&[(x * 255 / w.max(1)) as u8, (y * 255 / h.max(1)) as u8, 128, 255]);
    }
    v
}

fn produce(mode: &str, w: usize, h: usize, name: &str) {
    let mut input = std::io::stdin().lock();
    let mut out = BufWriter::with_capacity(1 << 20, std::io::stdout().lock());
    let mut buf = frame(w, h);
    let len = w * h * 4;
    let mut shm = if mode == "shm" { Some(app_borrowing::shm::Shm::open(name, len * 2).expect("open shared memory")) } else { None };
    let mut req = [0u8; 4];
    let mut n: u32 = 0;
    while input.read_exact(&mut req).is_ok() {
        n += 1;
        buf[..4].copy_from_slice(&n.to_le_bytes());
        match &mut shm {
            None => {
                out.write_all(&(len as u32).to_le_bytes()).unwrap();
                out.write_all(&buf).unwrap();
            }
            Some(s) => {
                // Two slots, so the shell can read one while the next is written.
                let slot = (n % 2) as usize;
                s.bytes_mut()[slot * len..(slot + 1) * len].copy_from_slice(&buf);
                out.write_all(&(slot as u32).to_le_bytes()).unwrap();
                out.write_all(&n.to_le_bytes()).unwrap();
            }
        }
        out.flush().unwrap();
    }
}

fn stats(v: &mut [f64]) -> (f64, f64, f64) {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    (v[v.len() / 2], v[(v.len() - 1) * 9 / 10], v[v.len() - 1])
}

fn run(mode: &str, w: usize, h: usize, frames: usize) -> (f64, f64, f64, f64) {
    let len = w * h * 4;
    let name = format!("Local\\ab-video-{}-{w}x{h}", std::process::id());
    let shm = if mode == "shm" { Some(app_borrowing::shm::Shm::create(&name, len * 2).expect("create shared memory")) } else { None };
    let exe = std::env::current_exe().unwrap();
    let mut child = Command::new(exe).args(["--produce", mode, &w.to_string(), &h.to_string(), &name]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut to = child.stdin.take().unwrap();
    let mut from = BufReader::with_capacity(1 << 20, child.stdout.take().unwrap());
    let mut mine = vec![0u8; len];
    let mut lat = Vec::new();
    let mut copy = Vec::new();
    let started = Instant::now();
    for k in 0..frames {
        let t = Instant::now();
        to.write_all(&[1, 0, 0, 0]).unwrap();
        to.flush().unwrap();
        let mut head = [0u8; 4];
        from.read_exact(&mut head).unwrap();
        match &shm {
            None => {
                // The frame itself comes through the pipe into the shell's memory.
                from.read_exact(&mut mine).unwrap();
                lat.push(t.elapsed().as_secs_f64() * 1e3);
            }
            Some(s) => {
                let slot = u32::from_le_bytes(head) as usize;
                let mut nb = [0u8; 4];
                from.read_exact(&mut nb).unwrap();
                lat.push(t.elapsed().as_secs_f64() * 1e3);
                // Taking it over: a copy out of shared memory (an upload can read the mapping directly instead).
                let c = Instant::now();
                mine.copy_from_slice(&s.bytes()[slot * len..(slot + 1) * len]);
                copy.push(c.elapsed().as_secs_f64() * 1e3);
            }
        }
        let n = u32::from_le_bytes([mine[0], mine[1], mine[2], mine[3]]);
        assert_eq!(n as usize, k + 1, "frame number");
    }
    let fps = frames as f64 / started.elapsed().as_secs_f64();
    drop(to);
    let _ = child.wait();
    let (m, p, _) = stats(&mut lat);
    let c = if copy.is_empty() { 0.0 } else { stats(&mut copy).0 };
    (m, p, c, fps)
}

fn gpu_upload(sizes: &[(usize, usize)]) -> Vec<(String, f64, f64)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() })) else {
        return Vec::new();
    };
    let info = adapter.get_info();
    let Ok((device, queue)) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for &(w, h) in sizes {
        let data = frame(w, h);
        let size = wgpu::Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 };
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let mut times = Vec::new();
        for _ in 0..40 {
            let t = Instant::now();
            queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                &data,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * w as u32), rows_per_image: Some(h as u32) },
                size,
            );
            queue.submit([]);
            let _ = device.poll(wgpu::PollType::wait_indefinitely());
            times.push(t.elapsed().as_secs_f64() * 1e3);
        }
        let (m, p, _) = stats(&mut times[5..].to_vec());
        out.push((format!("{} ({:?})", info.name, info.backend), m, p));
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--produce") {
        produce(&args[2], args[3].parse().unwrap(), args[4].parse().unwrap(), &args[5]);
        return;
    }
    let sizes = [(472usize, 270usize), (960, 540), (1920, 1080), (3840, 2160)];
    let mut md = String::from("# Video frames from another program to the shell\n\n");
    md.push_str("Each frame: the shell asks, the producing program sends it, the shell has it in its memory. Median / p90 per frame, then frames per second when asked back to back.\n\n");
    md.push_str("| Frame | Size | Pipe: frame in the shell's memory (ms) | Pipe fps | Shared memory: frame ready (ms) | + copy out (ms) | Shared memory fps | Upload to the graphics card (median / p90 ms) |\n|---|---|---|---|---|---|---|---|\n");
    let gpu = gpu_upload(&sizes);
    for (i, &(w, h)) in sizes.iter().enumerate() {
        let frames = if w > 2000 { 60 } else { 200 };
        let (pm, pp, _, pf) = run("pipe", w, h, frames);
        let (sm, sp, sc, sf) = run("shm", w, h, frames);
        let g = gpu.get(i).map(|(_, m, p)| format!("{m:.2} / {p:.2}")).unwrap_or_else(|| "-".into());
        md.push_str(&format!("| {w}x{h} | {:.1} MB | {pm:.2} / {pp:.2} | {pf:.0} | {sm:.3} / {sp:.3} | {sc:.2} | {sf:.0} | {g} |\n", (w * h * 4) as f64 / 1e6));
    }
    if let Some((name, _, _)) = gpu.first() {
        md.push_str(&format!("\nGraphics card: {name}. One upload = `queue.write_texture` of the whole frame, submitted and waited for.\n"));
    }
    std::thread::sleep(Duration::from_millis(10));
    print!("{md}");
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("results");
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("video.md"), md);
}
