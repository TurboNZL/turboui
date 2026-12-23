//! turbo-egui, round two: egui's own widgets over the shared glass, on Linux and Android.

mod ui;

use std::sync::Arc;
use std::time::Instant;
use turbo_core::{Glass, Rect as Area, Theme, backdrop};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

fn glass(r: egui::Rect) -> Glass {
    Glass { rect: Area::new(r.min.x, r.min.y, r.width(), r.height()), radius: 24.0, opacity: 1.0 }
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
    fn render(&mut self, target: &wgpu::TextureView, s: &mut ui::State, ctx: &[egui::Context; 2], input: [egui::RawInput; 2], size: [u32; 2], top: f32, time: f32) -> [egui::PlatformOutput; 2] {
        let [base, over] = input;
        let page = ctx[0].run_ui(base, |u| ui::page(u, s, top));
        let menu = ctx[1].run_ui(over, |u| ui::menu(u, s));
        let scale = page.pixels_per_point;
        let ours = s.look.theme == Theme::Ours;
        let mut enc = self.back.device.create_command_encoder(&Default::default());
        self.back.page(&mut enc, &s.look, ours.then(|| glass(s.card)), scale, time);
        let view = self.back.page_view();
        let a = self.paint(0, &mut enc, &view, &ctx[0], page, size);
        self.back.composite(&mut enc, target, &s.look, (ours && s.menu.is_some()).then(|| glass(s.menu_rect)), scale, time);
        let b = self.paint(1, &mut enc, target, &ctx[1], menu, size);
        self.back.queue.submit([enc.finish()]);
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
    state: ui::State,
    live: Option<Live>,
    start: Instant,
    last: Instant,
    pointer: egui::Pos2,
    /// a finger that went down here and has not moved: held long enough, it opens the menu
    held: Option<(egui::Pos2, Instant)>,
    /// status bar height in logical px
    top: f32,
    #[cfg(target_os = "android")]
    android: winit::platform::android::activity::AndroidApp,
    #[cfg(target_os = "android")]
    keyboard: bool,
}

impl ApplicationHandler for Shell {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        let attrs = Window::default_attributes().with_title("turbo-egui").with_inner_size(winit::dpi::LogicalSize::new(900.0, 700.0));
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

    // Android takes the window away while the app is in the background
    fn suspended(&mut self, _: &ActiveEventLoop) {
        self.live = None;
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(live) = self.live.as_mut() else { return };
        let scale = live.window.scale_factor() as f32;
        let at = |p: winit::dpi::PhysicalPosition<f64>| egui::pos2(p.x as f32 / scale, p.y as f32 / scale);
        match &event {
            WindowEvent::CloseRequested => return el.exit(),
            WindowEvent::Resized(s) => {
                live.config.width = s.width.max(1);
                live.config.height = s.height.max(1);
                live.surface.configure(&live.gfx.back.device, &live.config);
                live.gfx.back.resize(live.config.width, live.config.height);
            }
            WindowEvent::CursorMoved { position, .. } => self.pointer = at(*position),
            WindowEvent::MouseInput { state: ElementState::Pressed, button, .. } => {
                if *button == MouseButton::Right {
                    self.state.menu = Some(self.pointer);
                    return;
                }
                if self.state.menu.is_some() && !self.state.menu_rect.contains(self.pointer) {
                    self.state.menu = None;
                    return;
                }
            }
            WindowEvent::Touch(t) => {
                self.pointer = at(t.location);
                match t.phase {
                    TouchPhase::Started if self.state.menu.is_some() && !self.state.menu_rect.contains(self.pointer) => {
                        self.state.menu = None;
                        return;
                    }
                    TouchPhase::Started => self.held = Some((self.pointer, Instant::now())),
                    TouchPhase::Moved => self.held = self.held.filter(|(from, _)| from.distance(self.pointer) < 10.0),
                    _ => self.held = None,
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let text = event.logical_key.to_text().unwrap_or("").to_string();
                self.state.key(matches!(event.logical_key, Key::Named(NamedKey::Escape | NamedKey::GoBack)), &text);
            }
            WindowEvent::RedrawRequested => return self.draw(el),
            _ => {}
        }
        let over_menu = self.state.menu.is_some() && self.state.menu_rect.contains(self.pointer);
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
        let now = Instant::now();
        self.state.frame_ms = self.state.frame_ms * 0.95 + (now - self.last).as_secs_f32() * 50.0;
        self.last = now;
        if let Some((from, since)) = self.held
            && since.elapsed().as_millis() > 500
        {
            (self.state.menu, self.held) = (Some(from), None);
        }
        let inputs = [live.input[0].take_egui_input(&live.window), live.input[1].take_egui_input(&live.window)];
        let ctx = [live.input[0].egui_ctx().clone(), live.input[1].egui_ctx().clone()];
        let view = texture.texture.create_view(&Default::default());
        let size = [live.config.width, live.config.height];
        let [page, menu] = live.gfx.render(&view, &mut self.state, &ctx, inputs, size, self.top, self.start.elapsed().as_secs_f32());
        let over_menu = self.state.menu.is_some() && self.state.menu_rect.contains(self.pointer);
        live.input[0].handle_platform_output(&live.window, page);
        if over_menu {
            live.input[1].handle_platform_output(&live.window, menu);
        }
        // winit does not raise Android's keyboard for a text field, so ask for it ourselves
        #[cfg(target_os = "android")]
        if self.keyboard != self.state.typing {
            self.keyboard = self.state.typing;
            if self.keyboard { self.android.show_soft_input(false) } else { self.android.hide_soft_input(false) }
        }
        live.gfx.back.queue.present(texture);
        if self.state.quit {
            el.exit();
        }
    }
}

/// One frame offscreen, for pictures: `--png out.png [--look 1|2] [--theme PALETTE] [--menu X,Y] [--size W,H]`.
fn png(path: &str, state: &mut ui::State, (w, h): (u32, u32)) {
    let (_, device, queue) = backdrop::device(&backdrop::instance(), None);
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut gfx = Gfx::new(device, queue, format, w, h);
    let out = backdrop::texture(&gfx.back.device, format, [w, h], wgpu::TextureUsages::COPY_SRC);
    let view = out.create_view(&Default::default());
    let ctx: [egui::Context; 2] = Default::default();
    ctx.iter().for_each(ui::fonts);
    let input = |t: f64| egui::RawInput { time: Some(t), screen_rect: Some(egui::Rect::from_min_size(Default::default(), egui::vec2(w as f32, h as f32))), ..Default::default() };
    for t in [0.0, 1.0, 2.0] {
        gfx.render(&view, state, &ctx, [input(t), input(t)], [w, h], 0.0, 3.0);
    }
    let pixels = backdrop::read(&gfx.back.device, &gfx.back.queue, &out, [0, 0], [w, h]);
    let mut enc = png::Encoder::new(std::fs::File::create(path).expect("create png"), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.write_header().and_then(|mut wr| wr.write_image_data(&pixels)).expect("write png");
}

fn run(mut shell: Shell, el: EventLoop<()>) {
    shell.start = Instant::now();
    el.run_app(&mut shell).expect("run");
}

#[cfg(not(target_os = "android"))]
pub fn desktop(args: Vec<String>) {
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let pair = |s: String| s.split_once(',').map(|(a, b)| (a.parse().unwrap_or(0.0), b.parse().unwrap_or(0.0)));
    let mut state = ui::State::new();
    if let Some(id) = arg("--theme") {
        state.look.set_palette(&id);
    }
    if let Some(n) = arg("--look") {
        state.key(false, &n);
    }
    if let Some(path) = arg("--png") {
        state.menu = arg("--menu").and_then(pair).map(|(x, y): (f32, f32)| egui::pos2(x, y));
        let size = arg("--size").and_then(pair).map_or((900, 700), |(w, h): (f32, f32)| (w as u32, h as u32));
        return png(&path, &mut state, size);
    }
    let el = EventLoop::new().expect("event loop");
    run(Shell { state, live: None, start: Instant::now(), last: Instant::now(), pointer: egui::Pos2::ZERO, held: None, top: 0.0 }, el);
}

#[cfg(target_os = "android")]
pub fn desktop(_: Vec<String>) {}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    use winit::platform::android::EventLoopBuilderExtAndroid;
    let el = EventLoop::builder().with_android_app(app.clone()).build().expect("event loop");
    run(Shell { state: ui::State::new(), live: None, start: Instant::now(), last: Instant::now(), pointer: egui::Pos2::ZERO, held: None, top: 32.0, android: app, keyboard: false }, el);
}
