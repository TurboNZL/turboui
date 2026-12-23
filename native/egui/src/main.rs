//! turbo-egui: egui draws the shared page, on the GPU, straight over the shared glass.
//! `turbo-egui --png out.png [--look 1|2|3] [--theme PALETTE] [--menu X,Y]` renders one settled frame offscreen.

use egui::{Color32, CornerRadius, FontId, Pos2, Stroke, StrokeKind};
use std::sync::Arc;
use std::time::Instant;
use turbo_core::{App, Font, Frame, HEIGHT, Item, Rgba, WIDTH, backdrop};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{CursorIcon, Window, WindowId};

fn colour(c: Rgba) -> Color32 {
    let [r, g, b, a] = c.0;
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn fonts(ctx: &egui::Context) {
    let mut f = egui::FontDefinitions::default();
    for (name, data) in [("Regular", &include_bytes!("../../shared/fonts/Inter-Regular.ttf")[..]), ("Bold", include_bytes!("../../shared/fonts/Inter-SemiBold.ttf")), ("Roboto", include_bytes!("../../shared/fonts/Roboto-Regular.ttf")), ("RobotoBold", include_bytes!("../../shared/fonts/Roboto-Bold.ttf"))] {
        f.font_data.insert(name.into(), egui::FontData::from_static(data).into());
        f.families.insert(egui::FontFamily::Name(name.into()), vec![name.into()]);
    }
    ctx.set_fonts(f);
}

fn draw(painter: &egui::Painter, items: &[Item]) {
    for i in items {
        let r = egui::Rect::from_min_size(Pos2::new(i.rect.x, i.rect.y), egui::vec2(i.rect.w, i.rect.h));
        let [nw, ne, se, sw] = i.radius.map(|v| v.round() as u8);
        let corners = CornerRadius { nw, ne, sw, se };
        if i.fill.0[3] > 0 {
            painter.rect_filled(r, corners, colour(i.fill));
        }
        if i.ring > 0.0 {
            painter.rect_stroke(r, corners, Stroke::new(i.ring, colour(i.ring_colour)), StrokeKind::Inside);
        }
        if !i.text.is_empty() {
            let name: &str = match i.font { Font::Regular => "Regular", Font::Bold => "Bold", Font::Roboto => "Roboto", Font::RobotoBold => "RobotoBold" };
            let (at, align) = if i.centred { (r.center(), egui::Align2::CENTER_CENTER) } else { (r.left_center(), egui::Align2::LEFT_CENTER) };
            painter.text(at, align, &i.text, FontId::new(i.size, egui::FontFamily::Name(name.into())), colour(i.ink));
        }
    }
}

/// The glass, and one egui painter for the page and one for the menu over it.
struct Gfx {
    back: backdrop::Backdrop,
    ctx: [egui::Context; 2],
    renderer: [egui_wgpu::Renderer; 2],
}

impl Gfx {
    fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat, w: u32, h: u32) -> Gfx {
        let renderer = std::array::from_fn(|_| egui_wgpu::Renderer::new(&device, format, Default::default()));
        let ctx: [egui::Context; 2] = std::array::from_fn(|_| {
            let c = egui::Context::default();
            fonts(&c);
            c
        });
        Gfx { back: backdrop::Backdrop::new(device, queue, format, w, h), ctx, renderer }
    }

    fn paint(&mut self, which: usize, enc: &mut wgpu::CommandEncoder, view: &wgpu::TextureView, items: &[Item], size: [u32; 2], scale: f32) {
        let ctx = self.ctx[which].clone();
        ctx.set_pixels_per_point(scale);
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(size[0] as f32, size[1] as f32) / scale)), ..Default::default() };
        let out = ctx.run_ui(input, |ui| draw(ui.painter(), items));
        let screen = egui_wgpu::ScreenDescriptor { size_in_pixels: size, pixels_per_point: scale };
        let jobs = ctx.tessellate(out.shapes, scale);
        let (device, queue, r) = (&self.back.device, &self.back.queue, &mut self.renderer[which]);
        for (id, deltas) in &out.textures_delta.set {
            for delta in deltas {
                r.update_texture(device, queue, *id, delta);
            }
        }
        r.update_buffers(device, queue, enc, &jobs, &screen);
        r.render(&mut backdrop::begin(enc, view, wgpu::LoadOp::Load).forget_lifetime(), &jobs, &screen);
        for id in &out.textures_delta.free {
            r.free_texture(id);
        }
    }

    fn render(&mut self, target: &wgpu::TextureView, app: &App, frame: &Frame, size: [u32; 2], scale: f32, time: f32) {
        let mut enc = self.back.device.create_command_encoder(&Default::default());
        self.back.page(&mut enc, app, frame.card, scale, time);
        let page = self.back.page_view();
        self.paint(0, &mut enc, &page, &frame.page, size, scale);
        self.back.composite(&mut enc, target, app, frame.menu_glass, scale, time);
        self.paint(1, &mut enc, target, &frame.menu, size, scale);
        self.back.queue.submit([enc.finish()]);
    }
}

struct Live {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    gfx: Gfx,
}

struct Shell {
    app: App,
    live: Option<Live>,
    start: Instant,
    pointer: (f32, f32),
}

impl ApplicationHandler for Shell {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        let attrs = Window::default_attributes().with_title("turbo-egui").with_inner_size(winit::dpi::LogicalSize::new(WIDTH, HEIGHT)).with_resizable(false);
        let window = Arc::new(el.create_window(attrs).expect("window"));
        let instance = backdrop::instance();
        let surface = instance.create_surface(window.clone()).expect("surface");
        let (adapter, device, queue) = backdrop::device(&instance, Some(&surface));
        let size = window.inner_size();
        let mut config = surface.get_default_config(&adapter, size.width.max(1), size.height.max(1)).expect("surface config");
        // egui blends in gamma space, so prefer a non-sRGB format
        config.format = surface.get_capabilities(&adapter).formats.iter().copied().find(|f| !f.is_srgb()).unwrap_or(config.format);
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&device, &config);
        println!("GPU: {} ({:?})", adapter.get_info().name, adapter.get_info().backend);
        let gfx = Gfx::new(device, queue, config.format, config.width, config.height);
        self.live = Some(Live { window, surface, config, gfx });
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(live) = self.live.as_mut() else { return };
        let scale = live.window.scale_factor() as f32;
        let (x, y) = self.pointer;
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(s) => {
                live.config.width = s.width.max(1);
                live.config.height = s.height.max(1);
                live.surface.configure(&live.gfx.back.device, &live.config);
                live.gfx.back.resize(live.config.width, live.config.height);
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer = (position.x as f32 / scale, position.y as f32 / scale);
                self.app.pointer_moved(self.pointer.0, self.pointer.1);
            }
            WindowEvent::CursorLeft { .. } => self.app.pointer_moved(-1.0, -1.0),
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                if state == ElementState::Pressed { self.app.left_down(x, y) } else { self.app.left_up(x, y) }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Right, .. } => self.app.right_down(x, y),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => match event.logical_key {
                Key::Named(NamedKey::Escape) => self.app.key('\x1b'),
                Key::Character(c) => c.chars().for_each(|c| self.app.key(c)),
                _ => {}
            },
            WindowEvent::RedrawRequested => {
                use wgpu::CurrentSurfaceTexture as Next;
                let texture = match live.surface.get_current_texture() {
                    Next::Success(f) | Next::Suboptimal(f) => f,
                    _ => return live.surface.configure(&live.gfx.back.device, &live.config),
                };
                let now = self.start.elapsed().as_secs_f64();
                let frame = self.app.frame(now);
                let view = texture.texture.create_view(&Default::default());
                live.gfx.render(&view, &self.app, &frame, [live.config.width, live.config.height], scale, now as f32);
                live.window.set_cursor(if frame.hand { CursorIcon::Pointer } else { CursorIcon::Default });
                live.gfx.back.queue.present(texture);
                if frame.quit {
                    el.exit();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let Some(live) = &self.live {
            live.window.request_redraw();
        }
    }
}

fn png(path: &str, app: &mut App, menu: Option<(f32, f32)>) {
    let (w, h) = (WIDTH as u32, HEIGHT as u32);
    let (_, device, queue) = backdrop::device(&backdrop::instance(), None);
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut gfx = Gfx::new(device, queue, format, w, h);
    let out = backdrop::texture(&gfx.back.device, format, [w, h], wgpu::TextureUsages::COPY_SRC);
    let view = out.create_view(&Default::default());
    app.frame(0.0);
    if let Some((x, y)) = menu {
        app.right_down(x, y);
    }
    let frame = app.frame(5.0);
    app.frame_ms = 0.0;
    for _ in 0..2 {
        gfx.render(&view, app, &frame, [w, h], 1.0, 3.0);
    }
    let pixels = backdrop::read(&gfx.back.device, &gfx.back.queue, &out, [0, 0], [w, h]);
    let mut enc = png::Encoder::new(std::fs::File::create(path).expect("create png"), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.write_header().and_then(|mut wr| wr.write_image_data(&pixels)).expect("write png");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let mut app = App::default();
    if let Some(id) = arg("--theme") {
        app.set_palette(&id);
    }
    if let Some(n) = arg("--look") {
        n.chars().for_each(|c| app.key(c));
    }
    if let Some(path) = arg("--png") {
        let menu = arg("--menu").and_then(|s| s.split_once(',').map(|(x, y)| (x.parse().unwrap_or(0.0), y.parse().unwrap_or(0.0))));
        return png(&path, &mut app, menu);
    }
    let el = EventLoop::new().expect("event loop");
    el.run_app(&mut Shell { app, live: None, start: Instant::now(), pointer: (-1.0, -1.0) }).expect("run");
}
