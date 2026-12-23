//! The GPU side: backdrop, blur, glass, controls, then the same again for the menu so its glass bends the page under it.

use crate::kit::{self, Kit};
use crate::ui::{self, State, Theme};
use bytemuck::{Pod, Zeroable};
use egui::{Color32, Rect};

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

pub struct Gfx {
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
    base: egui_wgpu::Renderer,
    menu: egui_wgpu::Renderer,
    kit: Kit,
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

impl Gfx {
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
        Gfx {
            scene: pipeline("fs_scene"),
            blur: pipeline("fs_blur"),
            glass: pipeline("fs_glass"),
            textures: textures(&device, format, [w, h]),
            kit: Kit::new(&device, format),
            base: egui_wgpu::Renderer::new(&device, format, Default::default()),
            menu: egui_wgpu::Renderer::new(&device, format, Default::default()),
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

    /// Draws one frame into `target`.
    pub fn frame(&mut self, target: &wgpu::TextureView, state: &mut State, base: (&egui::Context, egui::RawInput), menu: (&egui::Context, egui::RawInput), scale: f32, time: f32) -> egui::PlatformOutput {
        let page = base.0.run_ui(base.1, |u| ui::page(u, state));
        let overlay = menu.0.run_ui(menu.1, |u| ui::menu(u, state));

        let p = state.colours();
        let rgb = |c: Color32| [c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0, 1.0];
        let [w, h] = self.size.map(|v| v as f32);
        let panel = |r: Rect, radius: f32, fill: f32, belt: f32, opacity: f32| Panel { rect: [r.min.x * scale, r.min.y * scale, r.width() * scale, r.height() * scale], look: [radius * scale, fill, belt, opacity] };
        let step = ui::glass(if state.clear { "clear_blur" } else { "blur" }) * scale / 6.0;
        let frame = |panels: &[Panel], dir: [f32; 2]| {
            let mut all = [Panel::default(); 8];
            all[..panels.len()].copy_from_slice(panels);
            Frame {
                size: [w, h, time, scale],
                bg: rgb(p.bg),
                accent: rgb(p.accent),
                surface: rgb(p.surface),
                material: [ui::glass("saturation"), ui::glass("brightness"), ui::glass("ior"), panels.len() as f32],
                step: [dir[0], dir[1], 0.0, 0.0],
                panels: all,
            }
        };
        let theme = state.theme;
        let fill = if theme == Theme::Ours { state.fill() } else { 0.0 };
        let card: Vec<Panel> = (theme == Theme::Ours).then(|| panel(state.card_rect, ui::glass("card_radius"), fill, 1.0, state.card_alpha)).into_iter().collect();
        // the menu holds text over text, so it is filled more than the card
        let pop: Vec<Panel> = (theme == Theme::Ours && state.menu_alpha > 0.0).then(|| panel(state.menu_drawn, ui::glass("menu_radius"), (fill + 0.2).min(0.9), 0.0, state.menu_alpha)).into_iter().collect();
        let kit_panel = |r: Rect, radius: f32, opacity: f32| kit::Panel { rect: [r.min.x * scale, r.min.y * scale, r.width() * scale, r.height() * scale], radius, opacity, dark: p.dark, page: [rgb(p.bg)[0], rgb(p.bg)[1], rgb(p.bg)[2]] };
        let kit_card = (theme == Theme::Kit).then(|| kit_panel(state.card_rect, 24.0, state.card_alpha));
        let kit_menu = (theme == Theme::Kit && state.menu_alpha > 0.0).then(|| kit_panel(state.menu_drawn, 24.0, state.menu_alpha));

        let mut enc = self.device.create_command_encoder(&Default::default());
        let t = &self.textures;
        self.pass(&mut enc, &self.scene, &t.scene, Read::Nothing, frame(&[], [0.0; 2]));
        self.pass(&mut enc, &self.blur, &t.blur_a, Read::Scene, frame(&[], [step, 0.0]));
        self.pass(&mut enc, &self.blur, &t.soft, Read::BlurA, frame(&[], [0.0, step]));
        self.pass(&mut enc, &self.glass, &t.under, Read::SceneSoft, frame(&card, [0.0; 2]));
        if let Some(k) = &kit_card {
            // the kit looks at a copy of the backdrop, not at the picture it is drawing into
            self.pass(&mut enc, &self.glass, &t.menu_tex.create_view(&Default::default()), Read::SceneSoft, frame(&[], [0.0; 2]));
            self.kit.draw(&self.device, &mut enc, &t.under, &t.menu_tex, self.size, scale, k);
        }

        let screen = egui_wgpu::ScreenDescriptor { size_in_pixels: self.size, pixels_per_point: scale };
        let under = self.textures.under.clone();
        draw_egui(&self.device, &self.queue, &mut self.base, &mut enc, &under, base.0, page.shapes, &page.textures_delta, &screen);

        let t = &self.textures;
        if let Some(k) = &kit_menu {
            self.pass(&mut enc, &self.glass, target, Read::Under, frame(&[], [0.0; 2]));
            self.kit.draw(&self.device, &mut enc, target, &t.under_tex, self.size, scale, k);
        } else if pop.is_empty() {
            self.pass(&mut enc, &self.glass, target, Read::Under, frame(&[], [0.0; 2]));
        } else {
            self.pass(&mut enc, &self.blur, &t.blur_a, Read::Under, frame(&[], [step, 0.0]));
            self.pass(&mut enc, &self.blur, &t.under_soft, Read::BlurA, frame(&[], [0.0, step]));
            self.pass(&mut enc, &self.glass, target, Read::UnderSoft, frame(&pop, [0.0; 2]));
        }
        draw_egui(&self.device, &self.queue, &mut self.menu, &mut enc, target, menu.0, overlay.shapes, &overlay.textures_delta, &screen);
        self.queue.submit([enc.finish()]);
        page.platform_output
    }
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

#[allow(clippy::too_many_arguments)]
fn draw_egui(device: &wgpu::Device, queue: &wgpu::Queue, r: &mut egui_wgpu::Renderer, enc: &mut wgpu::CommandEncoder, view: &wgpu::TextureView, ctx: &egui::Context, shapes: Vec<egui::epaint::ClippedShape>, textures: &egui::TexturesDelta, screen: &egui_wgpu::ScreenDescriptor) {
    let jobs = ctx.tessellate(shapes, screen.pixels_per_point);
    for (id, deltas) in &textures.set {
        for delta in deltas {
            r.update_texture(device, queue, *id, delta);
        }
    }
    r.update_buffers(device, queue, enc, &jobs, screen);
    r.render(&mut begin(enc, view, wgpu::LoadOp::Load).forget_lifetime(), &jobs, screen);
    for id in &textures.free {
        r.free_texture(id);
    }
}

pub fn render_png(path: &str, state: &mut State) {
    let (_, device, queue) = device(&instance(), None);
    let (w, h) = (900u32, 600u32);
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut gfx = Gfx::new(device, queue, format, w, h);
    let out = texture(&gfx.device, format, [w, h], wgpu::TextureUsages::COPY_SRC);
    let view = out.create_view(&Default::default());
    let ctx = (egui::Context::default(), egui::Context::default());
    ui::fonts(&ctx.0);
    ui::fonts(&ctx.1);
    let input = |t: f64| egui::RawInput { time: Some(t), screen_rect: Some(Rect::from_min_size(Default::default(), egui::vec2(w as f32, h as f32))), ..Default::default() };
    for t in [0.0, 5.0, 10.0] {
        gfx.frame(&view, state, (&ctx.0, input(t)), (&ctx.1, input(t)), 1.0, 3.0);
    }
    let row = (w * 4).next_multiple_of(256);
    let buffer = gfx.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (row * h) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
    let mut enc = gfx.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(out.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &buffer, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None } }, out.size());
    gfx.queue.submit([enc.finish()]);
    buffer.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
    gfx.device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
    let data = buffer.slice(..).get_mapped_range().expect("range");
    let pixels: Vec<u8> = data.chunks(row as usize).flat_map(|line| line[..(w * 4) as usize].to_vec()).collect();
    let mut enc = png::Encoder::new(std::fs::File::create(path).expect("create png"), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.write_header().and_then(|mut wr| wr.write_image_data(&pixels)).expect("write png");
}
