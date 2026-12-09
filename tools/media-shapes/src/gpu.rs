//! A small wgpu painter for the tests: textured triangles with a colour per corner (the hand-over contract's
//! mesh, as egui paints it: premultiplied, blended over), plus the variants the questions need: a rounded
//! rectangle clip computed per pixel, a mask texture multiplied in (a Curator-style mask), two-plane NV12
//! video converted in the shader, and stencil clipping. GPU times from timestamp queries.

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct V {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub color: [u8; 4],
}

/// Per draw: the target's size, a rectangle (left, top, right, bottom) and a radius for the rounded clip.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct U {
    pub screen: [f32; 2],
    pub _p: [f32; 2],
    pub rect: [f32; 4],
    pub radius: [f32; 4],
}

pub const U_STRIDE: u64 = 256;

const SHADER: &str = r#"
struct U { screen: vec2f, p: vec2f, rect: vec4f, radius: vec4f };
@group(0) @binding(0) var<uniform> u: U;
@group(1) @binding(0) var t0: texture_2d<f32>;
@group(1) @binding(1) var s0: sampler;
@group(2) @binding(0) var t1: texture_2d<f32>;

struct VO { @builtin(position) pos: vec4f, @location(0) uv: vec2f, @location(1) col: vec4f };

@vertex fn vs(@location(0) p: vec2f, @location(1) uv: vec2f, @location(2) col: vec4f) -> VO {
    var o: VO;
    o.pos = vec4f(p.x / u.screen.x * 2.0 - 1.0, 1.0 - p.y / u.screen.y * 2.0, 0.0, 1.0);
    o.uv = uv;
    o.col = col;
    return o;
}

@fragment fn fs_tex(i: VO) -> @location(0) vec4f {
    return textureSample(t0, s0, i.uv) * i.col;
}

fn sd_rrect(p: vec2f, half: vec2f, r: f32) -> f32 {
    let q = abs(p) - half + vec2f(r);
    return length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

@fragment fn fs_rrect(i: VO) -> @location(0) vec4f {
    let c = textureSample(t0, s0, i.uv) * i.col;
    let center = (u.rect.xy + u.rect.zw) * 0.5;
    let half = (u.rect.zw - u.rect.xy) * 0.5;
    let d = sd_rrect(i.pos.xy - center, half, u.radius.x);
    return c * clamp(0.5 - d, 0.0, 1.0);
}

@fragment fn fs_mask(i: VO) -> @location(0) vec4f {
    let m = textureSample(t1, s0, i.uv).r;
    return textureSample(t0, s0, i.uv) * i.col * m;
}

@fragment fn fs_nv12(i: VO) -> @location(0) vec4f {
    let y = (textureSample(t0, s0, i.uv).r - 16.0 / 255.0) * (255.0 / 219.0);
    let c = (textureSample(t1, s0, i.uv).rg - vec2f(128.0 / 255.0)) * (255.0 / 224.0);
    let rgb = vec3f(y + 1.5748 * c.y, y - 0.1873 * c.x - 0.4681 * c.y, y + 1.8556 * c.x);
    return vec4f(clamp(rgb, vec3f(0.0), vec3f(1.0)), 1.0) * i.col;
}
"#;

pub const FMT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
pub const DS: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stencil {
    None,
    /// Writes the reference value where the triangles fall; no colour.
    Write,
    /// Draws only where the stencil equals the reference value.
    Equal,
    /// Draws everywhere in a pass that has a stencil attachment (outlines over clipped content).
    Always,
}

pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub adapter_name: String,
    pub period_ns: f32,
    pub bgl_u: wgpu::BindGroupLayout,
    pub bgl_t: wgpu::BindGroupLayout,
    pub bgl_t1: wgpu::BindGroupLayout,
    pub sampler: wgpu::Sampler,
    pub p_tex: wgpu::RenderPipeline,
    pub p_rrect: wgpu::RenderPipeline,
    pub p_mask: wgpu::RenderPipeline,
    pub p_nv12: wgpu::RenderPipeline,
    pub p_tex_s: wgpu::RenderPipeline,
    pub p_swrite: wgpu::RenderPipeline,
    pub p_seq: wgpu::RenderPipeline,
    pub p_tex_any: wgpu::RenderPipeline,
    pub white: wgpu::BindGroup,
    pub queries: wgpu::QuerySet,
    pub q_resolve: wgpu::Buffer,
    pub q_read: wgpu::Buffer,
}

pub const MAX_Q: u32 = 4096;

impl Gpu {
    pub fn new() -> Gpu {
        let instance = {
            let mut d = wgpu::InstanceDescriptor::new_without_display_handle();
            d.backends = wgpu::Backends::DX12;
            wgpu::Instance::new(d)
        };
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() })).expect("adapter");
        let feats = wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
        assert!(adapter.features().contains(feats), "timestamp queries not supported");
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { label: None, required_features: feats, required_limits: wgpu::Limits::default(), ..Default::default() })).expect("device");
        let adapter_name = format!("{} ({:?})", adapter.get_info().name, adapter.get_info().backend);
        let period_ns = queue.get_timestamp_period();
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        let bgl_u = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: true, min_binding_size: None },
                count: None,
            }],
        });
        let tex_entry = |b: u32| wgpu::BindGroupLayoutEntry {
            binding: b,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
            count: None,
        };
        let bgl_t = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[tex_entry(0), wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None }],
        });
        let bgl_t1 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[tex_entry(0)] });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let l2 = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&bgl_u), Some(&bgl_t)], immediate_size: 0 });
        let l3 = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&bgl_u), Some(&bgl_t), Some(&bgl_t1)], immediate_size: 0 });
        let mk = |layout: &wgpu::PipelineLayout, fs: &str, st: Stencil| -> wgpu::RenderPipeline {
            let attrs = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Unorm8x4];
            let face = |cmp, op| wgpu::StencilFaceState { compare: cmp, fail_op: wgpu::StencilOperation::Keep, depth_fail_op: wgpu::StencilOperation::Keep, pass_op: op };
            let ds = match st {
                Stencil::None => None,
                Stencil::Write => Some(wgpu::DepthStencilState {
                    format: DS,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Always),
                    stencil: wgpu::StencilState { front: face(wgpu::CompareFunction::Always, wgpu::StencilOperation::Replace), back: face(wgpu::CompareFunction::Always, wgpu::StencilOperation::Replace), read_mask: 0xff, write_mask: 0xff },
                    bias: Default::default(),
                }),
                Stencil::Always => Some(wgpu::DepthStencilState {
                    format: DS,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Always),
                    stencil: wgpu::StencilState { front: face(wgpu::CompareFunction::Always, wgpu::StencilOperation::Keep), back: face(wgpu::CompareFunction::Always, wgpu::StencilOperation::Keep), read_mask: 0xff, write_mask: 0 },
                    bias: Default::default(),
                }),
                Stencil::Equal => Some(wgpu::DepthStencilState {
                    format: DS,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Always),
                    stencil: wgpu::StencilState { front: face(wgpu::CompareFunction::Equal, wgpu::StencilOperation::Keep), back: face(wgpu::CompareFunction::Equal, wgpu::StencilOperation::Keep), read_mask: 0xff, write_mask: 0 },
                    bias: Default::default(),
                }),
            };
            let blend = wgpu::BlendState {
                color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
                alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
            };
            let writes = if st == Stencil::Write { wgpu::ColorWrites::empty() } else { wgpu::ColorWrites::ALL };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<V>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &attrs })],
                },
                primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
                depth_stencil: ds,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some(fs), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: FMT, blend: Some(blend), write_mask: writes })] }),
                multiview_mask: None,
                cache: None,
            })
        };
        let p_tex = mk(&l2, "fs_tex", Stencil::None);
        let p_rrect = mk(&l2, "fs_rrect", Stencil::None);
        let p_mask = mk(&l3, "fs_mask", Stencil::None);
        let p_nv12 = mk(&l3, "fs_nv12", Stencil::None);
        let p_tex_s = mk(&l2, "fs_tex", Stencil::Equal);
        let p_swrite = mk(&l2, "fs_tex", Stencil::Write);
        let p_seq = p_tex_s.clone();
        let p_tex_any = mk(&l2, "fs_tex", Stencil::Always);
        let queries = device.create_query_set(&wgpu::QuerySetDescriptor { label: None, ty: wgpu::QueryType::Timestamp, count: MAX_Q });
        let q_resolve = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: MAX_Q as u64 * 8, usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
        let q_read = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: MAX_Q as u64 * 8, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let wt = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FMT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &wt, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &[255, 255, 255, 255],
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4), rows_per_image: Some(1) },
            wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        );
        let wv = wt.create_view(&Default::default());
        let white = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &bgl_t,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&wv) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) }],
        });
        Gpu { device, queue, adapter_name, period_ns, bgl_u, bgl_t, bgl_t1, sampler, p_tex, p_rrect, p_mask, p_nv12, p_tex_s, p_swrite, p_seq, p_tex_any, white, queries, q_resolve, q_read }
    }

    pub fn texture(&self, w: u32, h: u32, fmt: wgpu::TextureFormat, usage: wgpu::TextureUsages) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: fmt,
            usage,
            view_formats: &[],
        })
    }

    pub fn upload(&self, t: &wgpu::Texture, w: u32, h: u32, bpp: u32, data: &[u8]) {
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: t, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * bpp), rows_per_image: Some(h) },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
    }

    pub fn tex_bind(&self, t: &wgpu::Texture) -> wgpu::BindGroup {
        let v = t.create_view(&Default::default());
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.bgl_t,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&v) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) }],
        })
    }

    pub fn tex1_bind(&self, t: &wgpu::Texture) -> wgpu::BindGroup {
        let v = t.create_view(&Default::default());
        self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.bgl_t1, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&v) }] })
    }

    /// A uniform buffer holding `us` at 256-byte steps, and its bind group (dynamic offsets).
    pub fn uniforms(&self, us: &[U]) -> (wgpu::Buffer, wgpu::BindGroup) {
        let mut bytes = vec![0u8; us.len().max(1) * U_STRIDE as usize];
        for (i, u) in us.iter().enumerate() {
            let b = bytemuck::bytes_of(u);
            bytes[i * U_STRIDE as usize..i * U_STRIDE as usize + b.len()].copy_from_slice(b);
        }
        let buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &bytes, usage: wgpu::BufferUsages::UNIFORM });
        let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.bgl_u,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &buf, offset: 0, size: wgpu::BufferSize::new(std::mem::size_of::<U>() as u64) }) }],
        });
        (buf, bg)
    }

    pub fn mesh_buffers(&self, v: &[V], idx: &[u32]) -> (wgpu::Buffer, wgpu::Buffer) {
        let vb = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(v), usage: wgpu::BufferUsages::VERTEX });
        let ib = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(idx), usage: wgpu::BufferUsages::INDEX });
        (vb, ib)
    }

    /// Resolves `n` timestamps written in `enc`, submits, waits, and returns them in milliseconds.
    pub fn finish_timed(&self, mut enc: wgpu::CommandEncoder, n: u32) -> Vec<f64> {
        if n > 0 {
            enc.resolve_query_set(&self.queries, 0..n, &self.q_resolve, 0);
            enc.copy_buffer_to_buffer(&self.q_resolve, 0, &self.q_read, 0, n as u64 * 8);
        }
        self.queue.submit([enc.finish()]);
        if n == 0 {
            self.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            return Vec::new();
        }
        let slice = self.q_read.slice(0..n as u64 * 8);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        self.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let out: Vec<f64> = {
            let data = slice.get_mapped_range().unwrap();
            let ts: &[u64] = bytemuck::cast_slice(&data);
            ts.iter().map(|t| *t as f64 * self.period_ns as f64 / 1e6).collect()
        };
        self.q_read.unmap();
        out
    }

    /// Reads a texture of this format back (premultiplied RGBA bytes, rows packed).
    pub fn read_back(&self, t: &wgpu::Texture, w: u32, h: u32) -> Vec<u8> {
        let row = (w * 4).div_ceil(256) * 256;
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (row * h) as u64, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: t, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) } },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.queue.submit([enc.finish()]);
        let slice = buf.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        self.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let data = slice.get_mapped_range().unwrap();
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            out.extend_from_slice(&data[(y * row) as usize..(y * row + w * 4) as usize]);
        }
        out
    }
}

/// A draw-core mesh as the painter's vertices, moved by (dx, dy) and scaled by k.
pub fn from_mesh(m: &draw_core::mesh::Mesh, dx: f32, dy: f32, k: f32) -> (Vec<V>, Vec<u32>) {
    (m.vertices.iter().map(|v| V { pos: [v.pos[0] * k + dx, v.pos[1] * k + dy], uv: v.uv, color: v.color }).collect(), m.indices.clone())
}

/// A quad with a texture rectangle.
pub fn quad(v: &mut Vec<V>, idx: &mut Vec<u32>, r: [f32; 4], uv: [f32; 4], c: [u8; 4]) {
    let b = v.len() as u32;
    v.push(V { pos: [r[0], r[1]], uv: [uv[0], uv[1]], color: c });
    v.push(V { pos: [r[2], r[1]], uv: [uv[2], uv[1]], color: c });
    v.push(V { pos: [r[2], r[3]], uv: [uv[2], uv[3]], color: c });
    v.push(V { pos: [r[0], r[3]], uv: [uv[0], uv[3]], color: c });
    idx.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
}

pub fn save_png(path: &std::path::Path, w: u32, h: u32, rgba: &[u8]) {
    let f = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(rgba).unwrap();
}
