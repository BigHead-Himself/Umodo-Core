//! Draws egui output into a texture as large as the screen, reads it back, and
//! keeps it as a picture with smaller versions of itself (mip levels), the way
//! a screenshot goes into a box.

use egui_wgpu::{Renderer, RendererOptions, ScreenDescriptor};
use std::time::Instant;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// What one egui context wants drawn: magnified by `scale`, its corner at `at` (pixels).
pub struct Layer<'a> {
    pub who: usize,
    pub ctx: &'a egui::Context,
    pub out: egui::FullOutput,
    pub scale: f32,
    pub at: [f32; 2],
}

pub struct Picture {
    pub id: egui::TextureId,
    pub bytes: u64,
    _texture: wgpu::Texture,
}

pub struct Gpu {
    pub name: String,
    pub size: [u32; 2],
    device: wgpu::Device,
    queue: wgpu::Queue,
    /// One for each egui context: their font atlases have the same name.
    renderers: Vec<Renderer>,
    target: wgpu::Texture,
    view: wgpu::TextureView,
    buffer: wgpu::Buffer,
    stride: u32,
    halve: wgpu::RenderPipeline,
    linear: wgpu::Sampler,
}

impl Gpu {
    pub fn new(size: [u32; 2], contexts: usize) -> Gpu {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() })).expect("a graphics card");
        let info = adapter.get_info();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("a device");
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let stride = (size[0] * 4).next_multiple_of(256);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (stride * size[1]) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(
                "@group(0) @binding(0) var t: texture_2d<f32>; @group(0) @binding(1) var s: sampler;
                struct V { @builtin(position) p: vec4<f32>, @location(0) uv: vec2<f32> }
                @vertex fn vs(@builtin(vertex_index) i: u32) -> V { let q = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)); return V(vec4<f32>(q * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0), q); }
                @fragment fn fs(v: V) -> @location(0) vec4<f32> { return textureSample(t, s, v.uv); }"
                    .into(),
            ),
        });
        let halve = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(FORMAT.into())] }),
            multiview_mask: None,
            cache: None,
        });
        let linear = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        Gpu {
            name: format!("{} ({:?})", info.name, info.backend),
            renderers: (0..contexts).map(|_| Renderer::new(&device, FORMAT, RendererOptions { dithering: false, ..Default::default() })).collect(),
            view: target.create_view(&Default::default()),
            size, device, queue, target, buffer, stride, halve, linear,
        }
    }

    /// Draws the layers over each other. Milliseconds of the processor, then of the graphics card.
    pub fn draw(&mut self, layers: Vec<Layer>, clear: wgpu::Color) -> (f64, f64) {
        let t = Instant::now();
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let mut first = Vec::new();
        for (n, l) in layers.into_iter().enumerate() {
            let r = &mut self.renderers[l.who];
            for (id, list) in &l.out.textures_delta.set {
                for d in list {
                    r.update_texture(&self.device, &self.queue, *id, d);
                }
            }
            let mut jobs = l.ctx.tessellate(l.out.shapes, l.scale);
            let by = egui::vec2(l.at[0] / l.scale, l.at[1] / l.scale);
            for j in &mut jobs {
                j.clip_rect = j.clip_rect.translate(by);
                if let egui::epaint::Primitive::Mesh(m) = &mut j.primitive {
                    m.translate(by);
                }
            }
            let screen = ScreenDescriptor { size_in_pixels: self.size, pixels_per_point: l.scale };
            first.extend(r.update_buffers(&self.device, &self.queue, &mut encoder, &jobs, &screen));
            let load = if n == 0 { wgpu::LoadOp::Clear(clear) } else { wgpu::LoadOp::Load };
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &self.view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load, store: wgpu::StoreOp::Store } })],
                ..Default::default()
            });
            r.render(&mut pass.forget_lifetime(), &jobs, &screen);
            for id in &l.out.textures_delta.free {
                r.free_texture(id);
            }
        }
        self.queue.submit(first.into_iter().chain([encoder.finish()]));
        let cpu = ms(t);
        let t = Instant::now();
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        (cpu, ms(t))
    }

    /// The pixels of what was drawn last.
    pub fn read(&self) -> Vec<u8> {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(self.target.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &self.buffer, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(self.stride), rows_per_image: None } }, self.target.size());
        self.queue.submit([encoder.finish()]);
        self.buffer.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("readable"));
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        let mut out = Vec::with_capacity((self.size[0] * self.size[1] * 4) as usize);
        {
            let data = self.buffer.slice(..).get_mapped_range().expect("mapped");
            for row in data.chunks(self.stride as usize) {
                out.extend_from_slice(&row[..self.size[0] as usize * 4]);
            }
        }
        self.buffer.unmap();
        out
    }

    /// What was drawn last, as a picture for context `who`. With `levels`, smaller versions are made too.
    pub fn keep(&mut self, who: usize, levels: bool) -> Picture {
        let size = self.target.size();
        let count = if levels { size.max_mips(wgpu::TextureDimension::D2) } else { 1 };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: count,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_texture(self.target.as_image_copy(), texture.as_image_copy(), size);
        let level = |n: u32| texture.create_view(&wgpu::TextureViewDescriptor { base_mip_level: n, mip_level_count: Some(1), ..Default::default() });
        for n in 1..count {
            let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.halve.get_bind_group_layout(0),
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&level(n - 1)) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.linear) }],
            });
            let to = level(n);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &to, depth_slice: None, resolve_target: None, ops: wgpu::Operations::default() })],
                ..Default::default()
            });
            pass.set_pipeline(&self.halve);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([encoder.finish()]);
        let sampler = wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, mipmap_filter: wgpu::MipmapFilterMode::Linear, ..Default::default() };
        let id = self.renderers[who].register_native_texture_with_sampler_options(&self.device, &texture.create_view(&Default::default()), sampler);
        let bytes = (0..count).map(|n| ((size.width >> n).max(1) * (size.height >> n).max(1) * 4) as u64).sum();
        Picture { id, bytes, _texture: texture }
    }

    pub fn drop_picture(&mut self, who: usize, p: Picture) {
        self.renderers[who].free_texture(&p.id);
    }
}

pub fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}
