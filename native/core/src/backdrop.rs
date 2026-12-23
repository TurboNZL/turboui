//! The GPU side shared by all four: the moving backdrop, blur and glass. egui draws into it on the GPU; the other three
//! read the pixels back and show them as a picture under their own controls.

use crate::kit::{self, Kit};
use crate::{App, Glass, Theme, glass};
use bytemuck::{Pod, Zeroable};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default)]
struct Panel {
    rect: [f32; 4],
    look: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Frame {
    size: [f32; 4],
    bg: [f32; 4],
    accent: [f32; 4],
    surface: [f32; 4],
    material: [f32; 4],
    step: [f32; 4],
    panels: [Panel; 8],
}

pub fn instance() -> wgpu::Instance {
    wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env())
}

pub fn device(instance: &wgpu::Instance, surface: Option<&wgpu::Surface>) -> (wgpu::Adapter, wgpu::Device, wgpu::Queue) {
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { compatible_surface: surface, power_preference: wgpu::PowerPreference::from_env().unwrap_or_default(), ..Default::default() }))
        .expect("no GPU adapter (is a Vulkan or GL driver installed?)");
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).expect("device");
    (adapter, device, queue)
}

/// Which textures a fullscreen pass reads: (sharp, soft).
#[derive(Clone, Copy)]
enum Read { Nothing, Scene, BlurA, SceneSoft, Under, UnderSoft }

struct Textures { under_tex: wgpu::Texture, menu_tex: wgpu::Texture, scene: wgpu::TextureView, blur_a: wgpu::TextureView, soft: wgpu::TextureView, under: wgpu::TextureView, under_soft: wgpu::TextureView, none: wgpu::TextureView }

pub struct Backdrop {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    format: wgpu::TextureFormat,
    size: [u32; 2],
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    scene: wgpu::RenderPipeline,
    blur: wgpu::RenderPipeline,
    glass: wgpu::RenderPipeline,
    textures: Textures,
    kit: Kit,
    out: wgpu::Texture,
}

pub fn texture(device: &wgpu::Device, format: wgpu::TextureFormat, [w, h]: [u32; 2], extra: wgpu::TextureUsages) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | extra,
        view_formats: &[],
    })
}

fn textures(device: &wgpu::Device, format: wgpu::TextureFormat, size: [u32; 2]) -> Textures {
    let t = || texture(device, format, size, wgpu::TextureUsages::empty()).create_view(&Default::default());
    let under_tex = texture(device, format, size, wgpu::TextureUsages::COPY_SRC);
    let menu_tex = texture(device, format, size, wgpu::TextureUsages::COPY_SRC);
    Textures { scene: t(), blur_a: t(), soft: t(), under: under_tex.create_view(&Default::default()), under_soft: t(), none: t(), under_tex, menu_tex }
}

impl Backdrop {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat, w: u32, h: u32) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("glass"), source: wgpu::ShaderSource::Wgsl(include_str!("../../shared/glass.wgsl").into()) });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty, count: None };
        let tex = wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                entry(0, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
                entry(1, tex),
                entry(2, tex),
                entry(3, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let pipeline = |fs: &str| device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(fs),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some(fs), compilation_options: Default::default(), targets: &[Some(format.into())] }),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        Backdrop {
            scene: pipeline("fs_scene"),
            blur: pipeline("fs_blur"),
            glass: pipeline("fs_glass"),
            textures: textures(&device, format, [w, h]),
            out: texture(&device, format, [w, h], wgpu::TextureUsages::COPY_SRC),
            kit: Kit::new(&device, format),
            size: [w, h],
            layout,
            sampler,
            format,
            device,
            queue,
        }
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        self.size = [w, h];
        self.textures = textures(&self.device, self.format, self.size);
        self.out = texture(&self.device, self.format, self.size, wgpu::TextureUsages::COPY_SRC);
    }

    fn pass(&self, enc: &mut wgpu::CommandEncoder, pipeline: &wgpu::RenderPipeline, target: &wgpu::TextureView, read: Read, frame: Frame) {
        use wgpu::util::DeviceExt;
        let t = &self.textures;
        let (sharp, soft) = match read {
            Read::Nothing => (&t.none, &t.none),
            Read::Scene => (&t.scene, &t.none),
            Read::BlurA => (&t.blur_a, &t.none),
            Read::SceneSoft => (&t.scene, &t.soft),
            Read::Under => (&t.under, &t.none),
            Read::UnderSoft => (&t.under, &t.under_soft),
        };
        let buffer = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::bytes_of(&frame), usage: wgpu::BufferUsages::UNIFORM });
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(sharp) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(soft) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        let mut pass = begin(enc, target, wgpu::LoadOp::Clear(wgpu::Color::BLACK));
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.draw(0..3, 0..1);
    }

    fn frame_uniform(&self, app: &App, panels: &[Panel], dir: [f32; 2], scale: f32, time: f32) -> Frame {
        let p = app.colours();
        let [w, h] = self.size.map(|v| v as f32);
        let mut all = [Panel::default(); 8];
        all[..panels.len()].copy_from_slice(panels);
        Frame {
            size: [w, h, time, scale],
            bg: p.bg.unit(),
            accent: p.accent.unit(),
            surface: p.surface.unit(),
            material: [glass("saturation"), glass("brightness"), glass("ior"), panels.len() as f32],
            step: [dir[0], dir[1], 0.0, 0.0],
            panels: all,
        }
    }

    fn blur_step(app: &App, scale: f32) -> f32 {
        glass(if app.clear { "clear_blur" } else { "blur" }) * scale / 6.0
    }

    fn kit_panel(app: &App, g: Glass, scale: f32) -> kit::Panel {
        let p = app.colours();
        let [r, gr, b, _] = p.bg.unit();
        let q = g.rect;
        kit::Panel { rect: [q.x * scale, q.y * scale, q.w * scale, q.h * scale], radius: g.radius, opacity: g.opacity, dark: p.dark, page: [r, gr, b] }
    }

    fn panel(g: Glass, scale: f32, fill: f32, belt: f32) -> Panel {
        let q = g.rect;
        Panel { rect: [q.x * scale, q.y * scale, q.w * scale, q.h * scale], look: [g.radius * scale, fill, belt, g.opacity] }
    }

    /// The view the page layer is in; a GPU frontend draws its page controls on top of it before [`Self::composite`].
    pub fn page_view(&self) -> wgpu::TextureView {
        self.textures.under.clone()
    }

    /// Backdrop and card glass, into [`Self::page_view`].
    pub fn page(&self, enc: &mut wgpu::CommandEncoder, app: &App, card: Option<Glass>, scale: f32, time: f32) {
        let f = |panels: &[Panel], dir| self.frame_uniform(app, panels, dir, scale, time);
        let step = Self::blur_step(app, scale);
        let ours = app.theme == Theme::Ours;
        let panels: Vec<Panel> = card.filter(|_| ours).map(|g| Self::panel(g, scale, app.fill(), 1.0)).into_iter().collect();
        let t = &self.textures;
        self.pass(enc, &self.scene, &t.scene, Read::Nothing, f(&[], [0.0; 2]));
        self.pass(enc, &self.blur, &t.blur_a, Read::Scene, f(&[], [step, 0.0]));
        self.pass(enc, &self.blur, &t.soft, Read::BlurA, f(&[], [0.0, step]));
        self.pass(enc, &self.glass, &t.under, Read::SceneSoft, f(&panels, [0.0; 2]));
        if let Some(g) = card.filter(|_| app.theme == Theme::Kit) {
            // the kit looks at a copy of the backdrop, not at the picture it is drawing into
            self.pass(enc, &self.glass, &t.menu_tex.create_view(&Default::default()), Read::SceneSoft, f(&[], [0.0; 2]));
            self.kit.draw(&self.device, enc, &t.under, &t.menu_tex, self.size, scale, &Self::kit_panel(app, g, scale));
        }
    }

    /// Copies the page layer to `target`, with the menu's glass over it.
    pub fn composite(&self, enc: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, app: &App, menu: Option<Glass>, scale: f32, time: f32) {
        let f = |panels: &[Panel], dir| self.frame_uniform(app, panels, dir, scale, time);
        let step = Self::blur_step(app, scale);
        let t = &self.textures;
        match menu {
            Some(g) if app.theme == Theme::Kit => {
                self.pass(enc, &self.glass, target, Read::Under, f(&[], [0.0; 2]));
                self.kit.draw(&self.device, enc, target, &t.under_tex, self.size, scale, &Self::kit_panel(app, g, scale));
            }
            Some(g) => {
                // the menu holds text over text, so it is filled more than the card
                let pop = [Self::panel(g, scale, (app.fill() + 0.2).min(0.9), 0.0)];
                self.pass(enc, &self.blur, &t.blur_a, Read::Under, f(&[], [step, 0.0]));
                self.pass(enc, &self.blur, &t.under_soft, Read::BlurA, f(&[], [0.0, step]));
                self.pass(enc, &self.glass, target, Read::UnderSoft, f(&pop, [0.0; 2]));
            }
            None => self.pass(enc, &self.glass, target, Read::Under, f(&[], [0.0; 2])),
        }
    }

    /// For frontends without GPU access: the page layer as opaque RGBA, `size` pixels.
    pub fn page_pixels(&mut self, app: &App, card: Option<Glass>, scale: f32, time: f32) -> Vec<u8> {
        let mut enc = self.device.create_command_encoder(&Default::default());
        self.page(&mut enc, app, card, scale, time);
        self.queue.submit([enc.finish()]);
        read(&self.device, &self.queue, &self.textures.under_tex, [0, 0], self.size)
    }

    /// The menu's glass alone, cut to its rounded shape, as straight-alpha RGBA: (x, y, w, h) in pixels, and the pixels.
    /// Call after [`Self::page_pixels`].
    pub fn menu_pixels(&mut self, app: &App, menu: Glass, scale: f32, time: f32) -> Option<([u32; 4], Vec<u8>)> {
        let q = menu.rect;
        let x = (q.x * scale).floor().max(0.0) as u32;
        let y = (q.y * scale).floor().max(0.0) as u32;
        let w = ((q.w * scale).ceil() as u32).min(self.size[0].saturating_sub(x));
        let h = ((q.h * scale).ceil() as u32).min(self.size[1].saturating_sub(y));
        if w == 0 || h == 0 {
            return None;
        }
        let mut enc = self.device.create_command_encoder(&Default::default());
        let view = self.out.create_view(&Default::default());
        // drawn at full strength, then faded as a whole below
        self.composite(&mut enc, &view, app, Some(Glass { opacity: 1.0, ..menu }), scale, time);
        self.queue.submit([enc.finish()]);
        let mut pixels = read(&self.device, &self.queue, &self.out, [x, y], [w, h]);
        let (r, half) = (menu.radius * scale, [q.w * scale / 2.0, q.h * scale / 2.0]);
        for (i, px) in pixels.chunks_exact_mut(4).enumerate() {
            let at = [(x + i as u32 % w) as f32 + 0.5, (y + i as u32 / w) as f32 + 0.5];
            let d = [(at[0] - q.x * scale - half[0]).abs() - half[0] + r, (at[1] - q.y * scale - half[1]).abs() - half[1] + r];
            let outside = d[0].max(0.0).hypot(d[1].max(0.0)) + d[0].max(d[1]).min(0.0) - r;
            px[3] = ((0.5 - outside).clamp(0.0, 1.0) * menu.opacity * 255.0).round() as u8;
        }
        Some(([x, y, w, h], pixels))
    }
}

/// An offscreen backdrop for the frontends that show it as a picture.
pub fn offscreen(w: u32, h: u32) -> Backdrop {
    let (_, device, queue) = device(&instance(), None);
    Backdrop::new(device, queue, wgpu::TextureFormat::Rgba8Unorm, w, h)
}

/// Copies a region of an RGBA8 texture back to the CPU.
pub fn read(device: &wgpu::Device, queue: &wgpu::Queue, from: &wgpu::Texture, [x, y]: [u32; 2], [w, h]: [u32; 2]) -> Vec<u8> {
    let row = (w * 4).next_multiple_of(256);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (row * h) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
    let mut enc = device.create_command_encoder(&Default::default());
    let source = wgpu::TexelCopyTextureInfo { texture: from, mip_level: 0, origin: wgpu::Origin3d { x, y, z: 0 }, aspect: wgpu::TextureAspect::All };
    enc.copy_texture_to_buffer(source, wgpu::TexelCopyBufferInfo { buffer: &buffer, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None } }, wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 });
    queue.submit([enc.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
    device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
    let data = buffer.slice(..).get_mapped_range().expect("range");
    data.chunks(row as usize).flat_map(|line| line[..(w * 4) as usize].iter().copied()).collect()
}

pub fn begin<'a>(enc: &'a mut wgpu::CommandEncoder, view: &'a wgpu::TextureView, load: wgpu::LoadOp<wgpu::Color>) -> wgpu::RenderPass<'a> {
    enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: None,
        color_attachments: &[Some(wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load, store: wgpu::StoreOp::Store } })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

