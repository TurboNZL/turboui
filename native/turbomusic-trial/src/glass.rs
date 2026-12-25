//! Puts one picture together: the page over its light, the glass over that, what lies on the glass, and a menu or the slider's lens over everything.
//! egui draws all of it in one go; the two marks it leaves (`mark`) say where the glass goes in between.

use crate::kit::{Glass, Palette};
use bytemuck::{Pod, Zeroable};
use egui::epaint::{ClippedShape, PaintCallback};
use egui::{Id, LayerId, Order, Rect, Shape};
use std::sync::Arc;
use wgpu::util::DeviceExt;

/// Leaves a mark at the end of everything of this order.
pub fn mark(ctx: &egui::Context, order: Order) {
    let all = ctx.content_rect();
    ctx.layer_painter(LayerId::new(order, Id::unique(("mark", order)))).add(Shape::Callback(PaintCallback { rect: all, callback: Arc::new(()) }));
}

#[repr(C)] #[derive(Clone, Copy, Pod, Zeroable, Default)]
struct Light { at: [f32; 2], size: [f32; 2], ink: [f32; 4] }
#[repr(C)] #[derive(Clone, Copy, Pod, Zeroable, Default)]
struct PaneData { rect: [f32; 4], fill: [f32; 4], round: f32, high: f32, amount: f32, alpha: f32, thick: f32, pad: [f32; 3] }
#[repr(C)] #[derive(Clone, Copy, Pod, Zeroable, Default)]
struct Scene { size: [f32; 2], scale: f32, press: f32, bg: [f32; 4], lights: [Light; 4], panes: [PaneData; 8], drop: [f32; 4], body: [f32; 4], menu: [f32; 4], radii: [f32; 2], soft: f32, pad: f32, neck: [f32; 2], room: [f32; 2], menu_fill: [f32; 4] }
#[repr(C)] #[derive(Clone, Copy, Pod, Zeroable)]
struct BlurData { step: [f32; 2], sigma: f32, spread: f32 }

fn rgba(c: egui::Color32) -> [f32; 4] { c.to_srgba_unmultiplied().map(|x| x as f32 / 255.0) }

struct Tex { view: wgpu::TextureView, #[allow(dead_code)] tex: wgpu::Texture }
/// A soft copy of a picture. `sigma` in points.
struct Soft { a: Tex, b: Tex, binds: [wgpu::BindGroup; 2], data: [wgpu::BindGroup; 2] }
struct Sized { size: [u32; 2], scale: f32, page: Tex, under: Tex, soft: Soft, softer: Soft, under_soft: Soft, under_softer: Soft, from_page: wgpu::BindGroup, from_under: wgpu::BindGroup, over_page: wgpu::BindGroup, over_under: wgpu::BindGroup }

pub struct Painter {
    pub device: wgpu::Device, pub queue: wgpu::Queue, format: wgpu::TextureFormat,
    egui: egui_wgpu::Renderer, scene: wgpu::Buffer, scene_bind: wgpu::BindGroup, reads: wgpu::BindGroupLayout, blurs: wgpu::BindGroupLayout, sampler: wgpu::Sampler,
    wash: wgpu::RenderPipeline, copy: wgpu::RenderPipeline, pane: wgpu::RenderPipeline, drop: wgpu::RenderPipeline, goo: wgpu::RenderPipeline, smaller: wgpu::RenderPipeline, gauss: wgpu::RenderPipeline,
    sized: Option<Sized>,
}

fn pass<'a>(enc: &'a mut wgpu::CommandEncoder, to: &wgpu::TextureView, clear: bool) -> wgpu::RenderPass<'a> {
    enc.begin_render_pass(&wgpu::RenderPassDescriptor { color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: to, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: if clear { wgpu::LoadOp::Clear(wgpu::Color::BLACK) } else { wgpu::LoadOp::Load }, store: wgpu::StoreOp::Store } })], ..Default::default() })
}

impl Painter {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat) -> Painter {
        let shader = device.create_shader_module(wgpu::include_wgsl!("glass.wgsl"));
        let uniform = |size| wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: wgpu::BufferSize::new(size) }, count: None };
        let layout = |entries: &[wgpu::BindGroupLayoutEntry]| device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries });
        let scenes = layout(&[uniform(size_of::<Scene>() as u64)]);
        let blurs = layout(&[uniform(size_of::<BlurData>() as u64)]);
        let tex = |binding| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None };
        let reads = layout(&[wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None }, tex(1), tex(2), tex(3)]);
        let scene = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: size_of::<Scene>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let scene_bind = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &scenes, entries: &[wgpu::BindGroupEntry { binding: 0, resource: scene.as_entire_binding() }] });
        let make = |vs: &str, fs: &str, strip: bool, blend: bool, blur: bool| {
            let groups: &[Option<&wgpu::BindGroupLayout>] = if blur { &[Some(&scenes), Some(&reads), Some(&blurs)] } else { &[Some(&scenes), Some(&reads)] };
            let l = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: groups, immediate_size: 0 });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs), layout: Some(&l),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some(vs), compilation_options: Default::default(), buffers: &[] },
                primitive: wgpu::PrimitiveState { topology: if strip { wgpu::PrimitiveTopology::TriangleStrip } else { wgpu::PrimitiveTopology::TriangleList }, ..Default::default() },
                depth_stencil: None, multisample: Default::default(),
                fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some(fs), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format, blend: blend.then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })] }),
                multiview_mask: None, cache: None,
            })
        };
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        Painter {
            wash: make("full", "wash", false, false, false), copy: make("full", "copy", false, false, false), pane: make("pane_box", "pane", true, true, false), drop: make("drop_box", "drop", true, true, false), goo: make("goo_box", "goo", true, true, false),
            smaller: make("full", "smaller", false, false, true), gauss: make("full", "gauss", false, false, true),
            egui: egui_wgpu::Renderer::new(&device, format, Default::default()), scene, scene_bind, reads, blurs, sampler, sized: None, device, queue, format,
        }
    }

    fn tex(&self, w: u32, h: u32) -> Tex {
        let tex = self.device.create_texture(&wgpu::TextureDescriptor { label: None, size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: self.format, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING, view_formats: &[] });
        Tex { view: tex.create_view(&Default::default()), tex }
    }
    fn read(&self, a: &Tex, b: &Tex, c: &Tex) -> wgpu::BindGroup {
        fn t(binding: u32, t: &Tex) -> wgpu::BindGroupEntry<'_> { wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(&t.view) } }
        self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.reads, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Sampler(&self.sampler) }, t(1, a), t(2, b), t(3, c)] })
    }
    fn soft(&self, size: [u32; 2], scale: f32, sigma: f32) -> Soft {
        let px = sigma * scale;
        let k = if px > 12.0 { 4 } else { 2 };
        let (w, h) = (size[0].div_ceil(k), size[1].div_ceil(k));
        let (a, b) = (self.tex(w, h), self.tex(w, h));
        let data = [[1.0, 0.0], [0.0, 1.0]].map(|step| {
            let buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::bytes_of(&BlurData { step, sigma: px / k as f32, spread: k as f32 }), usage: wgpu::BufferUsages::UNIFORM });
            self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.blurs, entries: &[wgpu::BindGroupEntry { binding: 0, resource: buf.as_entire_binding() }] })
        });
        Soft { binds: [self.read(&a, &a, &a), self.read(&b, &b, &b)], a, b, data }
    }
    /// makes `s` from what `from` reads; the soft picture ends up in `s.a`
    fn blur(&self, enc: &mut wgpu::CommandEncoder, s: &Soft, from: &wgpu::BindGroup) {
        for (pipe, bind, data, to) in [(&self.smaller, from, 0, &s.a), (&self.gauss, &s.binds[0], 0, &s.b), (&self.gauss, &s.binds[1], 1, &s.a)] {
            let mut p = pass(enc, &to.view, true);
            p.set_pipeline(pipe);
            p.set_bind_group(0, &self.scene_bind, &[]);
            p.set_bind_group(1, bind, &[]);
            p.set_bind_group(2, &s.data[data], &[]);
            p.draw(0..3, 0..1);
        }
    }
    fn resize(&mut self, size: [u32; 2], scale: f32) {
        if self.sized.as_ref().is_some_and(|s| s.size == size && s.scale == scale) { return; }
        self.sized = None;
        let (page, under) = (self.tex(size[0], size[1]), self.tex(size[0], size[1]));
        let soft = |sigma| self.soft(size, scale, sigma);
        let (soft, softer, under_soft, under_softer) = (soft(8.0), soft(18.0), soft(8.0), soft(14.0));
        self.sized = Some(Sized { size, scale, from_page: self.read(&page, &page, &page), from_under: self.read(&under, &under, &under), over_page: self.read(&page, &soft.a, &softer.a), over_under: self.read(&under, &under_soft.a, &under_softer.a), page, under, soft, softer, under_soft, under_softer });
    }

    fn layer(&mut self, mut enc: wgpu::CommandEncoder, to: &wgpu::TextureView, ctx: &egui::Context, shapes: Vec<ClippedShape>, size: [u32; 2], scale: f32) {
        if !shapes.is_empty() {
            let screen = egui_wgpu::ScreenDescriptor { size_in_pixels: size, pixels_per_point: scale };
            let jobs = ctx.tessellate(shapes, scale);
            self.egui.update_buffers(&self.device, &self.queue, &mut enc, &jobs, &screen);
            self.egui.render(&mut pass(&mut enc, to, false).forget_lifetime(), &jobs, &screen);
        }
        // sent at once: the next layer writes its shapes into the same buffers
        self.queue.submit([enc.finish()]);
    }

    pub fn paint(&mut self, target: &wgpu::TextureView, size: [u32; 2], ctx: &egui::Context, shapes: Vec<ClippedShape>, textures: &egui::TexturesDelta, p: &Palette, glass: &Glass) {
        let scale = ctx.pixels_per_point();
        self.resize(size, scale);
        for (id, deltas) in &textures.set { for d in deltas { self.egui.update_texture(&self.device, &self.queue, *id, d); } }

        let mut parts: [Vec<ClippedShape>; 3] = Default::default();
        let mut at = 0;
        for s in shapes { if matches!(s.shape, Shape::Callback(_)) { at = (at + 1).min(2); } else { parts[at].push(s); } }
        let [page, bars, top] = parts;

        let (w, h) = (size[0] as f32, size[1] as f32);
        let px = |r: Rect| [r.left() * scale, r.top() * scale, r.right() * scale, r.bottom() * scale];
        let light = |x: f32, y: f32, wide: f32, high: f32, c, a: f32| { let mut ink = rgba(c); ink[3] = a; Light { at: [w * x, h * y], size: [wide * scale, high * scale], ink } };
        let d = p.dark;
        let mut u = Scene { size: [w, h], scale, bg: rgba(p.bg), ..Default::default() };
        u.lights = [light(0.06, -0.08, 595.0, 397.0, p.accent, if d { 0.40 } else { 0.46 }), light(0.98, 0.06, 499.0, 365.0, p.top, if d { 0.30 } else { 0.38 }), light(0.62, 1.12, 555.0, 397.0, p.bad, if d { 0.18 } else { 0.22 }), light(0.30, 0.60, 384.0, 288.0, p.good, if d { 0.10 } else { 0.16 })];
        let panes = glass.panes.len().min(8);
        for (to, n) in u.panes.iter_mut().zip(&glass.panes) { let half = n.rect.size().min_elem() / 2.0; *to = PaneData { rect: px(n.rect), fill: rgba(n.fill), round: n.round * scale, high: half.min(24.0) * scale, amount: half.min(32.0) * scale, alpha: n.alpha, thick: n.thick as u32 as f32, pad: [0.0; 3] }; }
        if let Some(d) = glass.drop { u.drop = px(d.rect); u.press = d.press; }
        if let Some(g) = &glass.goo {
            let blob = |b: crate::goo::Blob| [b.cx, b.cy, b.hx, b.hy].map(|x| x * scale);
            (u.body, u.menu, u.radii, u.soft, u.neck, u.menu_fill) = (blob(g.body), blob(g.menu), [g.body.r * scale, g.menu.r * scale], g.neck[0] * scale, [g.neck[1] * scale, g.neck[2] * scale], rgba(g.fill));
            u.room = [((g.body.cy - g.body.hy).min(g.menu.cy - g.menu.hy)) * scale, ((g.body.cy + g.body.hy).max(g.menu.cy + g.menu.hy)) * scale];
        }
        self.queue.write_buffer(&self.scene, 0, bytemuck::bytes_of(&u));

        let sized = self.sized.take().expect("just made");
        let s = &sized;
        let draw = |me: &Painter, enc: &mut wgpu::CommandEncoder, to: &wgpu::TextureView, pipe: &wgpu::RenderPipeline, read: &wgpu::BindGroup, v: u32, n: u32, clear: bool| { let mut p = pass(enc, to, clear); p.set_pipeline(pipe); p.set_bind_group(0, &me.scene_bind, &[]); p.set_bind_group(1, read, &[]); p.draw(0..v, 0..n); };
        let new = |me: &Painter| me.device.create_command_encoder(&Default::default());

        let mut enc = new(self);
        draw(self, &mut enc, &s.page.view, &self.wash, &s.from_under, 3, 1, true);
        self.layer(enc, &s.page.view, ctx, page, size, scale);

        // with something over the bars, page and bars are put together aside first, so that it can see through to both
        let last = glass.goo.is_some() || glass.drop.is_some();
        let to = if last { &s.under.view } else { target };
        let mut enc = new(self);
        if glass.panes.iter().any(|p| !p.thick) { self.blur(&mut enc, &s.soft, &s.from_page); }
        if glass.panes.iter().any(|p| p.thick) { self.blur(&mut enc, &s.softer, &s.from_page); }
        draw(self, &mut enc, to, &self.copy, &s.from_page, 3, 1, true);
        if panes > 0 { draw(self, &mut enc, to, &self.pane, &s.over_page, 4, panes as u32, false); }
        self.layer(enc, to, ctx, bars, size, scale);

        if last {
            let mut enc = new(self);
            if glass.drop.is_some() { self.blur(&mut enc, &s.under_soft, &s.from_under); }
            if glass.goo.is_some() { self.blur(&mut enc, &s.under_softer, &s.from_under); }
            draw(self, &mut enc, target, &self.copy, &s.from_under, 3, 1, true);
            if glass.drop.is_some() { draw(self, &mut enc, target, &self.drop, &s.over_under, 4, 1, false); }
            if glass.goo.is_some() { draw(self, &mut enc, target, &self.goo, &s.over_under, 4, 1, false); }
            self.layer(enc, target, ctx, top, size, scale);
        } else if !top.is_empty() { let enc = new(self); self.layer(enc, target, ctx, top, size, scale); }
        self.sized = Some(sized);
        for id in &textures.free { self.egui.free_texture(id); }
    }
}
