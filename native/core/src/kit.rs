//! The kit's own glass: its WebGL fragment shader (shared/kit/kit.frag), fed the settings its popup menu and card use
//! (effects/olt/popup/popup.ts in turboengine). What it reads is a picture of what lies under the panel, with mipmaps.

use std::collections::HashMap;

const FRAG: &str = include_str!("../../shared/kit/kit.frag");
/// CSS px per design unit: a 40 px trigger over the kit's DESIGN_HEIGHT of 120.
const UNIT: f32 = 40.0 / 120.0;
const PAD: [f32; 2] = [28.0, 56.0];

/// Byte offsets of the members of the uniform block, by std140's rules.
fn layout() -> (HashMap<String, usize>, usize) {
    let block = FRAG.split_once("uniform Kit {\n").and_then(|(_, r)| r.split_once("};")).map(|(b, _)| b).expect("uniform block");
    let (mut at, mut map) = (0usize, HashMap::new());
    for line in block.lines() {
        let Some((ty, name)) = line.trim().trim_end_matches(';').split_once(' ') else { continue };
        let (name, count) = match name.split_once('[') {
            Some((n, c)) => (n, c.trim_end_matches(']').parse::<usize>().expect("array length")),
            None => (name, 0),
        };
        let (mut align, mut size) = match ty { "float" => (4, 4), "vec2" => (8, 8), "vec3" => (16, 12), "vec4" => (16, 16), other => panic!("uniform type {other}") };
        if count > 0 {
            (align, size) = (16, 16 * count);
        }
        at = at.next_multiple_of(align);
        map.insert(name.to_string(), at);
        at += size;
    }
    (map, at.next_multiple_of(16))
}

pub struct Panel {
    /// x, y, width, height in device pixels
    pub rect: [f32; 4],
    /// corner radius in CSS px
    pub radius: f32,
    pub opacity: f32,
    pub dark: bool,
    pub page: [f32; 3],
}

pub struct Kit {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    blit: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    offsets: HashMap<String, usize>,
    bytes: usize,
    empty: wgpu::TextureView,
    format: wgpu::TextureFormat,
}

const BLIT: &str = "
@group(0) @binding(0) var t: texture_2d<f32>;
@group(0) @binding(1) var s: sampler;
struct V { @builtin(position) p: vec4f, @location(0) uv: vec2f }
@vertex fn vs(@builtin(vertex_index) i: u32) -> V {
  let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
  return V(vec4f(p * 2.0 - 1.0, 0.0, 1.0), vec2f(p.x, 1.0 - p.y));
}
@fragment fn fs(v: V) -> @location(0) vec4f { return textureSample(t, s, v.uv); }
";

impl Kit {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let (offsets, bytes) = layout();
        let full = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(BLIT.into()) });
        let frag = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("kit"), source: wgpu::ShaderSource::Glsl { shader: FRAG.into(), stage: wgpu::naga::ShaderStage::Fragment, defines: &[] } });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty, count: None };
        let tex = wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                entry(0, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
                entry(1, tex), entry(2, tex), entry(3, tex), entry(4, tex),
                entry(5, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let make = |label, pl: Option<&wgpu::PipelineLayout>, vs: (&wgpu::ShaderModule, &str), fs: (&wgpu::ShaderModule, &str), blend| device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: pl,
            vertex: wgpu::VertexState { module: vs.0, entry_point: Some(vs.1), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState { module: fs.0, entry_point: Some(fs.1), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })] }),
            multiview_mask: None,
            cache: None,
        });
        // the kit draws premultiplied colour
        let pipeline = make("kit", Some(&pipeline_layout), (&full, "vs"), (&frag, "main"), Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING));
        let blit = make("blit", None, (&full, "vs"), (&full, "fs"), None);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, mipmap_filter: wgpu::MipmapFilterMode::Linear, ..Default::default() });
        let empty = crate::backdrop::texture(device, format, [1, 1], wgpu::TextureUsages::empty()).create_view(&Default::default());
        Kit { pipeline, layout, blit, sampler, offsets, bytes, empty, format }
    }

    /// Draws one panel of kit glass over `target`, seeing `under` (the same size as the window) through it.
    pub fn draw(&self, device: &wgpu::Device, enc: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, under: &wgpu::Texture, window: [u32; 2], scale: f32, p: &Panel) {
        use wgpu::util::DeviceExt;
        if p.opacity <= 0.0 {
            return;
        }
        // the panel's canvas: the panel with room around it for its shadow
        let pad = PAD[0] * scale;
        let (bx, by) = ((p.rect[0] - pad).floor(), (p.rect[1] - pad).floor());
        let bw = (p.rect[2] + 2.0 * pad).ceil().max(1.0);
        let bh = (p.rect[3] + pad + PAD[1] * scale).ceil().max(1.0);
        let size = [bw as u32, bh as u32];
        let mips = 32 - size[0].max(size[1]).leading_zeros();
        let back = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            mip_level_count: mips,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let (x0, y0) = (bx.max(0.0) as u32, by.max(0.0) as u32);
        let (x1, y1) = (((bx + bw).max(0.0) as u32).min(window[0]), ((by + bh).max(0.0) as u32).min(window[1]));
        if x1 > x0 && y1 > y0 {
            enc.copy_texture_to_texture(
                wgpu::TexelCopyTextureInfo { texture: under, mip_level: 0, origin: wgpu::Origin3d { x: x0, y: y0, z: 0 }, aspect: wgpu::TextureAspect::All },
                wgpu::TexelCopyTextureInfo { texture: &back, mip_level: 0, origin: wgpu::Origin3d { x: (x0 as f32 - bx) as u32, y: (y0 as f32 - by) as u32, z: 0 }, aspect: wgpu::TextureAspect::All },
                wgpu::Extent3d { width: (x1 - x0).min(size[0]), height: (y1 - y0).min(size[1]), depth_or_array_layers: 1 },
            );
        }
        let level = |i| back.create_view(&wgpu::TextureViewDescriptor { base_mip_level: i, mip_level_count: Some(1), ..Default::default() });
        for i in 1..mips {
            let (from, to) = (level(i - 1), level(i));
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.blit.get_bind_group_layout(0),
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&from) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) }],
            });
            let mut pass = crate::backdrop::begin(enc, &to, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT));
            pass.set_pipeline(&self.blit);
            pass.set_bind_group(0, &bind, &[]);
            pass.draw(0..3, 0..1);
        }

        let unit = UNIT * scale; // device px per design unit
        let mut data = vec![0u8; self.bytes];
        let mut set = |name: &str, values: &[f32]| {
            let at = *self.offsets.get(name).unwrap_or_else(|| panic!("no uniform {name}"));
            data[at..at + values.len() * 4].copy_from_slice(bytemuck::cast_slice(values));
        };
        let du = |device_px: f32| device_px / unit;
        let radius = du((p.radius * scale).min(p.rect[2] / 2.0).min(p.rect[3] / 2.0));
        let light = !p.dark;
        set("uSize", &[bw, bh]);
        set("uOrigin", &[bx, by]);
        set("uOpacity", &[p.opacity]);
        set("uUnit", &[unit]);
        set("uDevicePx", &[1.0 / unit]);
        set("uCssPx", &[1.0 / UNIT]);
        set("uCenter", &[du(p.rect[0] + p.rect[2] / 2.0 - bx), du(p.rect[1] + p.rect[3] / 2.0 - by)]);
        set("uHalf", &[du(p.rect[2] / 2.0), du(p.rect[3] / 2.0)]);
        set("uRadius", &[radius]);
        set("uFieldRadius", &[radius]);
        set("uCorners", &[radius; 4]);
        set("uFieldCorners", &[radius; 4]);
        set("uBevel", &[120.0 * 0.42]);
        set("uTextured", &[1.0]);
        set("uRefract", &[44.0]);
        set("uBlurCenter", &[0.35]);
        set("uBlurEdge", &[2.2]);
        set("uBlurShift", &[(unit / 2.27).max(1e-3).log2()]);
        set("uFrost", &[0.6]); // CARD.tint / darkTint
        set("uFrostBlur", &[10.25 / UNIT]);
        set("uFrostMix", &[0.89]);
        set("uFrostEdge", &[1.15]);
        set("uSaturation", &[1.5]);
        set("uBendCurve", &[12.0]);
        set("uEdgeBand", &[0.35 * 0.7]);
        set("uEdgeClear", &[0.2]);
        set("uColor", &[if light { 1.0 } else { 0.0 }; 3]);
        set("uSurface", &p.page);
        set("uBorder", &[if light { 0.0 } else { 1.0 }; 3]);
        set("uBorderWidth", &[0.3 / UNIT]);
        set("uBorderAlpha", &[if light { 0.08 } else { 0.79 }]);
        set("uRimWidth", &[1.0]);
        set("uLightDir", &[-0.5, -0.866]);
        set("uFall", &[1.0]);
        set("uUnder", &[0.0, 1.0]);
        // the kit lifts its cards with a CSS shadow; this is the shader's own, at the values its trigger uses
        set("uShadow", &[0.12]);
        set("uShadowSoft", &[34.0]);
        set("uShadowOffset", &[22.0]);

        let uniforms = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &data, usage: wgpu::BufferUsages::UNIFORM });
        let view = back.create_view(&Default::default());
        let tex = |binding, v| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(v) };
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniforms.as_entire_binding() },
                tex(1, &view), tex(2, &self.empty), tex(3, &self.empty), tex(4, &self.empty),
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        let (sx, sy) = (x0.min(window[0] - 1), y0.min(window[1] - 1));
        let mut pass = crate::backdrop::begin(enc, target, wgpu::LoadOp::Load);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.set_scissor_rect(sx, sy, x1.saturating_sub(sx).max(1), y1.saturating_sub(sy).max(1));
        pass.draw(0..3, 0..1);
    }
}
