//! turbo-core-test on Linux: the egui painter in a window over the shared glass.

mod ui;

use std::sync::Arc;
use std::time::Instant;
use turbo_app::{Action, App};
use turbo_core::{Glass, Rect as Area, Theme, backdrop};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

fn glass(r: egui::Rect, opacity: f32) -> Glass {
    Glass { rect: Area::new(r.min.x, r.min.y, r.width(), r.height()), radius: 24.0, opacity }
}

/// The glass, and one egui painter for the page and one for the menu over it.
struct Gfx {
    back: backdrop::Backdrop,
    renderer: [egui_wgpu::Renderer; 2],
}

impl Gfx {
    fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat, w: u32, h: u32) -> Gfx {
        let renderer = std::array::from_fn(|_| egui_wgpu::Renderer::new(&device, format, Default::default()));
        Gfx { back: backdrop::Backdrop::new(device, queue, format, w, h), renderer }
    }

    fn paint(&mut self, which: usize, enc: &mut wgpu::CommandEncoder, view: &wgpu::TextureView, ctx: &egui::Context, out: egui::FullOutput, size: [u32; 2]) -> egui::PlatformOutput {
        let screen = egui_wgpu::ScreenDescriptor { size_in_pixels: size, pixels_per_point: out.pixels_per_point };
        let jobs = ctx.tessellate(out.shapes, out.pixels_per_point);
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
        out.platform_output
    }

    #[allow(clippy::too_many_arguments)]
    fn render(&mut self, target: &wgpu::TextureView, app: &mut App, view_state: &mut ui::View, ctx: &[egui::Context; 2], input: [egui::RawInput; 2], size: [u32; 2], now: f64) -> [egui::PlatformOutput; 2] {
        let motion = app.motion(now);
        let s = app.snapshot();
        let mut actions = Vec::new();
        let [base, over] = input;
        let rows = |i| app.row(i);
        let page = ctx[0].run_ui(base, |u| view_state.page(u, &s, &motion, &rows, &mut actions));
        let menu = ctx[1].run_ui(over, |u| view_state.menu(u, &s, &motion, &mut actions));
        let scale = page.pixels_per_point;
        let time = now as f32;
        // the glass is told what the core says
        let mut look = turbo_core::App::default();
        look.set_palette(s["palette_id"].as_str().unwrap_or(""));
        look.clear = s["clear"] == true;
        look.tint = Some(s["fill"].as_f64().unwrap_or(0.3) as f32);
        look.theme = if s["expressive"] == true { Theme::M3e } else { Theme::Ours };
        let ours = s["expressive"] != true;
        let mut enc = self.back.device.create_command_encoder(&Default::default());
        self.back.page(&mut enc, &look, ours.then(|| glass(view_state.card, motion.card_alpha)), scale, time);
        let view = self.back.page_view();
        let a = self.paint(0, &mut enc, &view, &ctx[0], page, size);
        let over_menu = ours && view_state.menu_rect.is_positive();
        self.back.composite(&mut enc, target, &look, over_menu.then(|| glass(view_state.menu_rect, motion.menu_alpha)), scale, time);
        let b = self.paint(1, &mut enc, target, &ctx[1], menu, size);
        self.back.queue.submit([enc.finish()]);
        for action in actions {
            app.act(action, now);
        }
        [a, b]
    }
}

struct Live {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    gfx: Gfx,
    input: [egui_winit::State; 2],
}

struct Shell {
    app: App,
    view: ui::View,
    live: Option<Live>,
    start: Instant,
    pointer: egui::Pos2,
}

impl ApplicationHandler for Shell {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        let attrs = Window::default_attributes().with_title("turbo-core-test").with_inner_size(winit::dpi::LogicalSize::new(900.0, 700.0));
        let window = Arc::new(el.create_window(attrs).expect("window"));
        let instance = backdrop::instance();
        let surface = instance.create_surface(window.clone()).expect("surface");
        let (adapter, device, queue) = backdrop::device(&instance, Some(&surface));
        let size = window.inner_size();
        let mut config = surface.get_default_config(&adapter, size.width.max(1), size.height.max(1)).expect("surface config");
        config.format = surface.get_capabilities(&adapter).formats.iter().copied().find(|f| !f.is_srgb()).unwrap_or(config.format);
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&device, &config);
        let gfx = Gfx::new(device, queue, config.format, config.width, config.height);
        let input = ["page", "menu"].map(|id| {
            let ctx = egui::Context::default();
            ui::fonts(&ctx);
            egui_winit::State::new(ctx, egui::ViewportId::from_hash_of(id), &window, Some(window.scale_factor() as f32), None, None)
        });
        self.live = Some(Live { window, surface, config, gfx, input });
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(live) = self.live.as_mut() else { return };
        let scale = live.window.scale_factor() as f32;
        let now = self.start.elapsed().as_secs_f64();
        let outside_menu = !self.view.menu_rect.contains(self.pointer);
        match &event {
            WindowEvent::CloseRequested => return el.exit(),
            WindowEvent::Resized(s) => {
                live.config.width = s.width.max(1);
                live.config.height = s.height.max(1);
                live.surface.configure(&live.gfx.back.device, &live.config);
                live.gfx.back.resize(live.config.width, live.config.height);
            }
            WindowEvent::CursorMoved { position, .. } => self.pointer = egui::pos2(position.x as f32 / scale, position.y as f32 / scale),
            WindowEvent::MouseInput { state: ElementState::Pressed, button, .. } => {
                if *button == MouseButton::Right {
                    return self.app.act(Action::OpenMenu(self.pointer.x, self.pointer.y), now);
                }
                // a click outside only closes the menu
                if self.app.menu_open() && outside_menu {
                    return self.app.act(Action::CloseMenu, now);
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && event.logical_key == Key::Named(NamedKey::Escape) => self.app.act(Action::CloseMenu, now),
            WindowEvent::RedrawRequested => return self.draw(el),
            _ => {}
        }
        let over_menu = self.app.menu_open() && !outside_menu;
        let _ = live.input[usize::from(over_menu)].on_window_event(&live.window, &event);
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let Some(live) = &self.live {
            live.window.request_redraw();
        }
    }
}

impl Shell {
    fn draw(&mut self, el: &ActiveEventLoop) {
        let Some(live) = self.live.as_mut() else { return };
        use wgpu::CurrentSurfaceTexture as Next;
        let texture = match live.surface.get_current_texture() {
            Next::Success(f) | Next::Suboptimal(f) => f,
            _ => return live.surface.configure(&live.gfx.back.device, &live.config),
        };
        let inputs = [live.input[0].take_egui_input(&live.window), live.input[1].take_egui_input(&live.window)];
        let ctx = [live.input[0].egui_ctx().clone(), live.input[1].egui_ctx().clone()];
        let view = texture.texture.create_view(&Default::default());
        let size = [live.config.width, live.config.height];
        let now = self.start.elapsed().as_secs_f64();
        let [page, menu] = live.gfx.render(&view, &mut self.app, &mut self.view, &ctx, inputs, size, now);
        let over_menu = self.app.menu_open() && self.view.menu_rect.contains(self.pointer);
        live.input[0].handle_platform_output(&live.window, page);
        if over_menu {
            live.input[1].handle_platform_output(&live.window, menu);
        }
        live.gfx.back.queue.present(texture);
        if self.app.snapshot()["quit"] == true {
            el.exit();
        }
    }
}

/// `--png out.png [--look 2] [--menu X,Y]`: one settled frame offscreen.
fn png(path: &str, app: &mut App, view_state: &mut ui::View) {
    let (w, h) = (900, 700);
    let (_, device, queue) = backdrop::device(&backdrop::instance(), None);
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut gfx = Gfx::new(device, queue, format, w, h);
    let out = backdrop::texture(&gfx.back.device, format, [w, h], wgpu::TextureUsages::COPY_SRC);
    let view = out.create_view(&Default::default());
    let ctx: [egui::Context; 2] = Default::default();
    ctx.iter().for_each(ui::fonts);
    let input = |t: f64| egui::RawInput { time: Some(t), screen_rect: Some(egui::Rect::from_min_size(Default::default(), egui::vec2(w as f32, h as f32))), ..Default::default() };
    for t in [0.0, 5.0, 10.0] {
        gfx.render(&view, app, view_state, &ctx, [input(t), input(t)], [w, h], t);
    }
    let pixels = backdrop::read(&gfx.back.device, &gfx.back.queue, &out, [0, 0], [w, h]);
    let mut enc = png::Encoder::new(std::fs::File::create(path).expect("create png"), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.write_header().and_then(|mut wr| wr.write_image_data(&pixels)).expect("write png");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let (mut app, mut view) = (App::default(), ui::View::default());
    if arg("--look").as_deref() == Some("2") {
        app.act(Action::Look(1), 0.0);
    }
    if let Some(path) = arg("--png") {
        if let Some((x, y)) = arg("--menu").as_deref().and_then(|s| s.split_once(',')) {
            app.act(Action::OpenMenu(x.parse().unwrap_or(0.0), y.parse().unwrap_or(0.0)), 0.0);
        }
        return png(&path, &mut app, &mut view);
    }
    let el = EventLoop::new().expect("event loop");
    el.run_app(&mut Shell { app, view, live: None, start: Instant::now(), pointer: egui::Pos2::ZERO }).expect("run");
}
