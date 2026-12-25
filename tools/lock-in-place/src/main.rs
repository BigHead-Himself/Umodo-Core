//! Lock in Place on Windows: the content keeps its place on the screen while
//! the window's edge is dragged or the window is moved.
//!
//! Every pixel of the content carries the number of its column, so a picture
//! of the screen tells how far each pixel is from where it should be. The
//! pictures come from the desktop itself (desktop duplication), one for each
//! that the screen shows. The window is small, takes no focus, and nothing is
//! sent to other programs.
//!
//!   lock-in-place [seconds for each try] [only the ways with this in their name]

#[cfg(not(windows))]
fn main() {
    eprintln!("Only for Windows; on Linux: `ulp lock` in tools/linux-companion.");
}

#[cfg(windows)]
fn main() {
    app::main();
}

#[cfg(windows)]
mod app {
    use std::cell::RefCell;
    use std::num::NonZeroIsize;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::*;
    use windows::Win32::Graphics::Direct3D::*;
    use windows::Win32::Graphics::Direct3D11::*;
    use windows::Win32::Graphics::Dwm::DwmFlush;
    use windows::Win32::Graphics::Dxgi::Common::*;
    use windows::Win32::Graphics::Dxgi::*;
    use windows::Win32::Graphics::Gdi::{CreateRectRgn, SetWindowRgn};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::HiDpi::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::{Interface, w};

    /// The blue of every pixel of ours, to tell them from the rest of the screen.
    const SIGN: u8 = 0xA5;
    const TOP: i32 = 420;
    const HEIGHT: i32 = 160;
    /// Where the edges of the window are when nothing moves.
    const LEFT: i32 = 560;
    const RIGHT: i32 = 1160;
    /// How far an edge goes to each side.
    const SWING: f64 = 150.0;

    #[derive(Clone, Copy, PartialEq, Debug)]
    enum How {
        /// Draws after the window has changed, as programs with an event loop do.
        After,
        /// Draws while the window changes, before Windows goes on.
        During,
        /// The same, before the new size is even set, and waits for the screen.
        Before,
        /// As `During`, but the picture belongs to a DirectComposition visual,
        /// which Windows doesn't stretch to the window's new size.
        VisualDuring,
        VisualBefore,
        /// Doesn't change the window at all: the part beyond the edge is see-through.
        SeeThrough,
        /// Doesn't change the window's place, only its region: Windows cuts off
        /// the part beyond the edge, also for the mouse.
        Region,
        VisualRegion,
    }

    impl How {
        fn visual(self) -> bool {
            matches!(self, How::VisualDuring | How::VisualBefore | How::SeeThrough | How::VisualRegion)
        }

        /// The window is as wide as it can get, from the start.
        fn wide(self) -> bool {
            matches!(self, How::SeeThrough | How::Region | How::VisualRegion)
        }
    }

    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Motion {
        LeftEdge,
        RightEdge,
        Whole,
    }

    struct Gpu {
        surface: wgpu::Surface<'static>,
        device: wgpu::Device,
        queue: wgpu::Queue,
        pipeline: wgpu::RenderPipeline,
        uniform: wgpu::Buffer,
        group: wgpu::BindGroup,
        config: wgpu::SurfaceConfiguration,
        how: How,
    }

    thread_local! {
        static GPU: RefCell<Option<Gpu>> = const { RefCell::new(None) };
    }

    const SHADER: &str = "
@group(0) @binding(0) var<uniform> u: vec4<f32>; // screen column of the window, first and last visible column
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> { return vec4(f32(i32(i & 1u) * 4 - 1), f32(i32(i & 2u) * 2 - 1), 0.0, 1.0); }
@fragment fn fs(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let column = floor(p.x) + u.x;
    if (column < u.y || column >= u.z) { return vec4(0.0); }
    return vec4((column % 256.0) / 255.0, floor(column / 256.0) / 255.0, 165.0 / 255.0, 1.0);
}";

    impl Gpu {
        fn new(hwnd: HWND, how: How) -> Gpu {
            let kind = if how.visual() { wgpu::Dx12SwapchainKind::DxgiFromVisual } else { wgpu::Dx12SwapchainKind::DxgiFromHwnd };
            let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
            desc.backends = wgpu::Backends::DX12;
            desc.backend_options.dx12.presentation_system = kind;
            let instance = wgpu::Instance::new(desc);
            let mut handle = raw_window_handle::Win32WindowHandle::new(NonZeroIsize::new(hwnd.0 as isize).unwrap());
            handle.hinstance = NonZeroIsize::new(unsafe { GetModuleHandleW(None) }.unwrap().0 as isize);
            let target = wgpu::SurfaceTargetUnsafe::RawHandle { raw_display_handle: Some(raw_window_handle::WindowsDisplayHandle::new().into()), raw_window_handle: handle.into() };
            let surface = unsafe { instance.create_surface_unsafe(target) }.expect("a surface");
            let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { compatible_surface: Some(&surface), ..Default::default() })).expect("a graphics card");
            let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("a device");
            let caps = surface.get_capabilities(&adapter);
            let format = wgpu::TextureFormat::Bgra8Unorm;
            let alpha_mode = if how.visual() { wgpu::CompositeAlphaMode::PreMultiplied } else { wgpu::CompositeAlphaMode::Opaque };
            assert!(caps.alpha_modes.contains(&alpha_mode), "{:?}", caps.alpha_modes);
            let config = wgpu::SurfaceConfiguration { alpha_mode, desired_maximum_frame_latency: 1, present_mode: wgpu::PresentMode::AutoNoVsync, view_formats: vec![], ..surface.get_default_config(&adapter, 100, 100).map(|c| wgpu::SurfaceConfiguration { format, ..c }).unwrap() };
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
            let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: None,
                vertex: wgpu::VertexState { module: &module, entry_point: None, compilation_options: Default::default(), buffers: &[] },
                primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState { module: &module, entry_point: None, compilation_options: Default::default(), targets: &[Some(format.into())] }),
                multiview_mask: None,
                cache: None,
            });
            let uniform = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 16, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipeline.get_bind_group_layout(0), entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() }] });
            Gpu { surface, device, queue, pipeline, uniform, group, config, how }
        }

        /// Draws the content for a window at these columns of the screen.
        fn draw(&mut self, [l, r]: [i32; 2], visible: [i32; 2]) {
            let size = ((r - l).max(1) as u32, HEIGHT as u32);
            if (self.config.width, self.config.height) != size {
                (self.config.width, self.config.height) = size;
                self.surface.configure(&self.device, &self.config);
            }
            let u = [l as f32, visible[0] as f32, visible[1] as f32, 0.0];
            self.queue.write_buffer(&self.uniform, 0, &u.map(f32::to_ne_bytes).concat());
            let (wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t)) = self.surface.get_current_texture() else { return };
            let view = t.texture.create_view(&Default::default());
            let mut e = self.device.create_command_encoder(&Default::default());
            {
                let target = wgpu::RenderPassColorAttachment { view: &view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } };
                let mut pass = e.begin_render_pass(&wgpu::RenderPassDescriptor { color_attachments: &[Some(target)], ..Default::default() });
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &self.group, &[]);
                pass.draw(0..4, 0..1);
            }
            self.queue.submit([e.finish()]);
            self.queue.present(t);
        }
    }

    const WM_DRAW: u32 = WM_APP + 1;

    unsafe extern "system" fn window(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        // Drawing may send messages itself: those find the card taken and pass on.
        let with = |f: &mut dyn FnMut(&mut Gpu)| GPU.with(|g| if let Ok(mut g) = g.try_borrow_mut() { if let Some(g) = g.as_mut() { f(g) } });
        match msg {
            WM_NCCALCSIZE if w.0 != 0 => {
                let r = unsafe { &*(l.0 as *const NCCALCSIZE_PARAMS) }.rgrc[0];
                with(&mut |g| {
                    if matches!(g.how, How::Before | How::VisualBefore) {
                        g.draw([r.left, r.right], [r.left, r.right]);
                        unsafe { let _ = DwmFlush(); }
                    }
                });
                return LRESULT(0);
            }
            WM_WINDOWPOSCHANGED => {
                let p = unsafe { &*(l.0 as *const WINDOWPOS) };
                with(&mut |g| match g.how {
                    How::During | How::VisualDuring => g.draw([p.x, p.x + p.cx], [p.x, p.x + p.cx]),
                    How::After => unsafe { let _ = PostMessageW(Some(hwnd), WM_DRAW, WPARAM(p.x as usize), LPARAM((p.x + p.cx) as isize)); },
                    _ => {}
                });
                return LRESULT(0);
            }
            WM_DRAW => {
                let e = [w.0 as i32, l.0 as i32];
                with(&mut |g| if g.how == How::SeeThrough { g.draw([LEFT - SWING as i32, RIGHT + SWING as i32], e) } else { g.draw(e, e) });
                return LRESULT(0);
            }
            WM_DESTROY => unsafe { PostQuitMessage(0) },
            _ => {}
        }
        unsafe { DefWindowProcW(hwnd, msg, w, l) }
    }

    /// Leaves only these columns of a wide window.
    fn cut(hwnd: HWND, [l, r]: [i32; 2]) {
        let from = LEFT - SWING as i32;
        unsafe {
            SetWindowRgn(hwnd, Some(CreateRectRgn(l - from, 0, r - from, HEIGHT)), true);
        }
    }

    /// The window's edges at a moment of the motion.
    fn edges(m: Motion, t: f64) -> [i32; 2] {
        let d = (SWING * (t * std::f64::consts::TAU / 1.4).sin()).round() as i32;
        match m {
            Motion::LeftEdge => [LEFT + d, RIGHT],
            Motion::RightEdge => [LEFT, RIGHT + d],
            Motion::Whole => [LEFT + d, RIGHT + d],
        }
    }

    /// One look at the screen: how far the pixels were from their place, and
    /// where the content began and ended.
    struct Seen {
        /// At the first and at the last pixel of the content.
        off: [i32; 2],
        edges: [i32; 2],
    }

    /// Looks at every picture that the screen shows, until it is told to stop.
    fn watch(stop: &AtomicBool, ready: &AtomicBool) -> windows::core::Result<Vec<Seen>> {
        unsafe {
            let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
            let (adapter, output) = (0..).map_while(|i| factory.EnumAdapters1(i).ok()).find_map(|a| Some((a.clone(), a.EnumOutputs(0).ok()?))).expect("a screen");
            let (mut device, mut context) = (None, None);
            D3D11CreateDevice(&adapter, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))?;
            let (device, context) = (device.unwrap(), context.unwrap());
            let copy = output.cast::<IDXGIOutput1>()?.DuplicateOutput(&device)?;
            let width = copy.GetDesc().ModeDesc.Width;
            let desc = D3D11_TEXTURE2D_DESC { Width: width, Height: 1, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_STAGING, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, ..Default::default() };
            let mut row = None;
            device.CreateTexture2D(&desc, None, Some(&mut row))?;
            let row = row.unwrap();
            let mut seen = Vec::new();
            ready.store(true, Ordering::SeqCst);
            while !stop.load(Ordering::SeqCst) {
                let (mut info, mut picture) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
                if copy.AcquireNextFrame(50, &mut info, &mut picture).is_err() {
                    continue;
                }
                if info.LastPresentTime != 0 {
                    let y = (TOP + HEIGHT / 2) as u32;
                    let area = D3D11_BOX { left: 0, top: y, front: 0, right: width, bottom: y + 1, back: 1 };
                    context.CopySubresourceRegion(&row, 0, 0, 0, 0, &picture.unwrap().cast::<ID3D11Texture2D>()?, 0, Some(&area));
                    let mut map = D3D11_MAPPED_SUBRESOURCE::default();
                    context.Map(&row, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
                    let px = std::slice::from_raw_parts(map.pData as *const [u8; 4], width as usize);
                    let ours: Vec<(i32, i32)> = px.iter().enumerate().filter(|(_, p)| p[0] == SIGN && p[1] < 8).map(|(x, p)| (x as i32, p[2] as i32 + 256 * p[1] as i32 - x as i32)).collect();
                    if ours.len() > 50 {
                        seen.push(Seen { off: [ours[0].1, ours[ours.len() - 1].1], edges: [ours[0].0, ours[ours.len() - 1].0 + 1] });
                    }
                    context.Unmap(&row, 0);
                }
                copy.ReleaseFrame()?;
            }
            Ok(seen)
        }
    }

    fn attempt(how: How, motion: Motion, seconds: f64) {
        let (stop, ready) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let hwnd = unsafe {
            let ex = WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | if how.visual() { WS_EX_NOREDIRECTIONBITMAP } else { WINDOW_EX_STYLE(0) } | if how == How::SeeThrough { WS_EX_TRANSPARENT } else { WINDOW_EX_STYLE(0) };
            let start = if how.wide() { [LEFT - SWING as i32, RIGHT + SWING as i32] } else { [LEFT, RIGHT] };
            CreateWindowExW(ex, w!("umodo-lock"), w!("Umodo: Lock in Place test"), WS_POPUP, start[0], TOP, start[1] - start[0], HEIGHT, None, None, Some(GetModuleHandleW(None).unwrap().into()), None).expect("a window")
        };
        let mut gpu = Gpu::new(hwnd, how);
        let all = [LEFT - SWING as i32, RIGHT + SWING as i32];
        match how {
            How::SeeThrough => gpu.draw(all, [LEFT, RIGHT]),
            How::Region | How::VisualRegion => {
                gpu.draw(all, all);
                cut(hwnd, [LEFT, RIGHT]);
            }
            _ => gpu.draw([LEFT, RIGHT], [LEFT, RIGHT]),
        }
        GPU.with(|g| *g.borrow_mut() = Some(gpu));
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        let watcher = { let (stop, ready) = (stop.clone(), ready.clone()); std::thread::spawn(move || watch(&stop, &ready)) };
        let handle = hwnd.0 as isize;
        let moves = Arc::new(AtomicI32::new(0));
        let mover = { let (ready, moves) = (ready.clone(), moves.clone()); std::thread::spawn(move || {
            let hwnd = HWND(handle as *mut _);
            let limit = Instant::now();
            while !ready.load(Ordering::SeqCst) && limit.elapsed() < Duration::from_secs(3) {
                std::thread::sleep(Duration::from_millis(5));
            }
            std::thread::sleep(Duration::from_millis(200));
            let t = Instant::now();
            while t.elapsed().as_secs_f64() < seconds {
                let [l, r] = edges(motion, t.elapsed().as_secs_f64());
                unsafe {
                    if how == How::SeeThrough {
                        SendMessageW(hwnd, WM_DRAW, Some(WPARAM(l as usize)), Some(LPARAM(r as isize)));
                    } else if how.wide() {
                        cut(hwnd, [l, r]);
                    } else {
                        // From another thread, as when the system itself drags the edge.
                        let _ = SetWindowPos(hwnd, None, l, TOP, r - l, HEIGHT, SWP_NOZORDER | SWP_NOACTIVATE);
                    }
                }
                moves.fetch_add(1, Ordering::Relaxed);
                // A mouse tells its place 125 times a second.
                std::thread::sleep(Duration::from_millis(8));
            }
            unsafe { let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)); }
        }) };
        unsafe {
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                DispatchMessageW(&m);
            }
        }
        GPU.with(|g| *g.borrow_mut() = None);
        mover.join().unwrap();
        stop.store(true, Ordering::SeqCst);
        match watcher.join().unwrap() {
            Ok(seen) => {
                let moving = &seen[seen.len().min(3)..];
                let wrong = moving.iter().filter(|s| s.off != [0, 0]).count();
                let spread = |side: usize| {
                    let mut off: Vec<i32> = moving.iter().map(|s| s.off[side].abs()).collect();
                    off.sort();
                    format!("{} / {}", off.get(off.len() / 2).copied().unwrap_or(-1), off.last().copied().unwrap_or(-1))
                };
                // Edges that rest must be seen to rest.
                let restless = moving.iter().filter(|s| match motion { Motion::LeftEdge => s.edges[1] != RIGHT, Motion::RightEdge => s.edges[0] != LEFT, Motion::Whole => false }).count();
                let places: std::collections::BTreeSet<i32> = moving.iter().map(|s| s.edges[(motion == Motion::RightEdge) as usize]).collect();
                println!("| {how:?} | {motion:?} | {} | {} | {wrong} | {} | {} | {restless} | {} |", moves.load(Ordering::Relaxed), moving.len(), spread(0), spread(1), places.len());
            }
            Err(e) => println!("| {how:?} | {motion:?} | the screen can't be looked at: {e} |"),
        }
    }

    pub fn main() {
        let seconds = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(3.0);
        let only = std::env::args().nth(2).unwrap_or_default();
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let class = WNDCLASSW { lpfnWndProc: Some(window), hInstance: GetModuleHandleW(None).unwrap().into(), lpszClassName: w!("umodo-lock"), ..Default::default() };
            RegisterClassW(&class);
        }
        println!("| Drawn | What moves | Moves | Pictures seen | Content off its place in | At its left end, middle / most, px | At its right end | Resting edge seen moving in | Moving edge seen at so many places |\n|---|---|---|---|---|---|---|---|---|");
        for how in [How::After, How::During, How::Before, How::VisualDuring, How::VisualBefore, How::SeeThrough, How::Region, How::VisualRegion] {
            for motion in [Motion::RightEdge, Motion::LeftEdge, Motion::Whole] {
                if !format!("{how:?}").contains(&only) {
                    continue;
                }
                attempt(how, motion, seconds);
            }
        }
    }
}
