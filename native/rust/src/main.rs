//! The shared Liquid Glass shader and theme tokens in a native window: winit + wgpu, with egui for the controls.
//! `turbo-glass` opens the window (keys 1, 2, 3: our glass, the kit's glass, M3 Expressive).
//! `turbo-glass --png out.png [--look 1|2|3] [--theme PALETTE] [--menu X,Y]` renders one frame offscreen.

mod gfx;
mod kit;
mod ui;

use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowId};

struct Live {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    gfx: gfx::Gfx,
    base: egui_winit::State,
    menu: egui_winit::State,
}

struct App {
    state: ui::State,
    live: Option<Live>,
    start: Instant,
    pointer: egui::Pos2,
    last: Instant,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        let attrs = Window::default_attributes().with_title(ui::title()).with_inner_size(winit::dpi::LogicalSize::new(900.0, 600.0));
        let window = Arc::new(el.create_window(attrs).expect("window"));
        let instance = gfx::instance();
        let surface = instance.create_surface(window.clone()).expect("surface");
        let (adapter, device, queue) = gfx::device(&instance, Some(&surface));
        let size = window.inner_size();
        let mut config = surface.get_default_config(&adapter, size.width.max(1), size.height.max(1)).expect("surface config");
        let caps = surface.get_capabilities(&adapter);
        // egui blends in gamma space, so prefer a non-sRGB format
        config.format = caps.formats.iter().copied().find(|f| !f.is_srgb()).unwrap_or(config.format);
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&device, &config);
        println!("GPU: {} ({:?})", adapter.get_info().name, adapter.get_info().backend);
        let gfx = gfx::Gfx::new(device, queue, config.format, config.width, config.height);
        let make = |id: &str| {
            let ctx = egui::Context::default();
            ui::fonts(&ctx);
            egui_winit::State::new(ctx, egui::ViewportId::from_hash_of(id), &window, Some(window.scale_factor() as f32), None, None)
        };
        self.live = Some(Live { base: make("base"), menu: make("menu"), window: window.clone(), surface, config, gfx });
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(live) = self.live.as_mut() else { return };
        let scale = live.window.scale_factor() as f32;
        match &event {
            WindowEvent::CloseRequested => return el.exit(),
            WindowEvent::Resized(s) => {
                live.config.width = s.width.max(1);
                live.config.height = s.height.max(1);
                live.surface.configure(&live.gfx.device, &live.config);
                live.gfx.resize(live.config.width, live.config.height);
            }
            WindowEvent::CursorMoved { position, .. } => self.pointer = egui::pos2(position.x as f32 / scale, position.y as f32 / scale),
            WindowEvent::MouseInput { state: ElementState::Pressed, button, .. } => {
                if *button == MouseButton::Right {
                    self.state.open_menu(self.pointer);
                    return;
                }
                if self.state.menu.is_some() && !self.state.menu_rect.contains(self.pointer) {
                    self.state.close_menu(); // a click outside only closes the menu
                    return;
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.logical_key == winit::keyboard::Key::Named(winit::keyboard::NamedKey::Escape) => self.state.close_menu(),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed && matches!(event.logical_key.to_text(), Some("1" | "2" | "3")) => {
                self.state.theme = ui::Theme::ALL[event.logical_key.to_text().and_then(|t| t.parse::<usize>().ok()).unwrap_or(1) - 1];
            }
            WindowEvent::RedrawRequested => return self.draw(el),
            _ => {}
        }
        // while the menu is open and under the pointer it gets the input, otherwise the page does
        let over_menu = self.state.menu.is_some() && self.state.menu_rect.contains(self.pointer);
        let target = if over_menu { &mut live.menu } else { &mut live.base };
        let _ = target.on_window_event(&live.window, &event);
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let Some(live) = &self.live {
            live.window.request_redraw();
        }
    }
}

impl App {
    fn draw(&mut self, el: &ActiveEventLoop) {
        let Some(live) = self.live.as_mut() else { return };
        use wgpu::CurrentSurfaceTexture as Frame;
        let frame = match live.surface.get_current_texture() {
            Frame::Success(f) | Frame::Suboptimal(f) => f,
            _ => return live.surface.configure(&live.gfx.device, &live.config),
        };
        let now = Instant::now();
        self.state.frame_ms = self.state.frame_ms * 0.95 + (now - self.last).as_secs_f32() * 1000.0 * 0.05;
        self.last = now;
        let inputs = (live.base.take_egui_input(&live.window), live.menu.take_egui_input(&live.window));
        let ctx = (live.base.egui_ctx().clone(), live.menu.egui_ctx().clone());
        let view = frame.texture.create_view(&Default::default());
        let out = live.gfx.frame(&view, &mut self.state, (&ctx.0, inputs.0), (&ctx.1, inputs.1), live.window.scale_factor() as f32, self.start.elapsed().as_secs_f32());
        live.base.handle_platform_output(&live.window, out);
        live.gfx.queue.present(frame);
        if self.state.quit {
            el.exit();
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let mut state = ui::State::default();
    if let Some(id) = arg("--theme") {
        state.palette = ui::palettes().iter().position(|p| p.id == id).unwrap_or(0);
    }
    if let Some(n) = arg("--look").and_then(|n| n.parse::<usize>().ok()) {
        state.theme = ui::Theme::ALL[n.clamp(1, 3) - 1];
    }
    if let Some(path) = arg("--png") {
        if let Some((x, y)) = arg("--menu").as_deref().and_then(|s| s.split_once(',')) {
            state.open_menu(egui::pos2(x.parse().unwrap_or(0.0), y.parse().unwrap_or(0.0)));
        }
        return gfx::render_png(&path, &mut state);
    }
    let el = EventLoop::new().expect("event loop");
    el.run_app(&mut App { state, live: None, start: Instant::now(), pointer: egui::Pos2::ZERO, last: Instant::now() }).expect("run");
}
