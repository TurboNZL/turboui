//! TurboMusic's desktop trial in egui: step 2 of NATIVE_PLAN.md. This file is the window; see README.md for the rest.

mod app;
mod calm;
mod covers;
mod decode;
mod demo;
mod dock;
mod eq;
mod glass;
mod goo;
mod gpu;
mod icons;
mod kit;
mod lyrics;
mod mood;
mod media;
mod net;
mod player;
mod resample;
mod shot;
mod wheel;
mod times;
mod store;
mod ui;

use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::{Window, WindowId};

enum Said { Draw(Instant), Media(souvlaki::MediaControlEvent), Reader(egui_winit::accesskit_winit::Event) }
impl From<egui_winit::accesskit_winit::Event> for Said { fn from(e: egui_winit::accesskit_winit::Event) -> Said { Said::Reader(e) } }

struct Live { window: Arc<Window>, surface: wgpu::Surface<'static>, config: wgpu::SurfaceConfiguration, paint: glass::Painter, input: egui_winit::State, view: ui::View, app: app::App, media: Option<media::Media>, hidden: bool }
struct Shell { live: Option<Live>, proxy: EventLoopProxy<Said>, start: Instant, times: bool, next: Option<Instant>, drawn: u64 }

impl Live {
    /// what has to go on when nothing is drawn, such as with the window put away
    fn go_on(&mut self, now: f64) { let h = self.app.tick(now); if let Some(m) = &mut self.media { m.tell(&self.app, &h); } }

    fn draw(&mut self) -> bool {
        use wgpu::CurrentSurfaceTexture as Next;
        let frame = match self.surface.get_current_texture() {
            Next::Success(f) | Next::Suboptimal(f) => f,
            Next::Occluded => return false,
            _ => { self.surface.configure(&self.paint.device, &self.config); self.window.request_redraw(); return false; }
        };
        let mut input = self.input.take_egui_input(&self.window);
        let ctx = self.input.egui_ctx().clone();
        self.view.wheel.take(&mut input.events, ctx.zoom_factor());
        let mut glass = Default::default();
        let (view, app) = (&mut self.view, &mut self.app);
        let out = ctx.run_ui(input, |ui| glass = view.draw(ui, app));
        self.input.handle_platform_output(&self.window, out.platform_output);
        self.paint.paint(&frame.texture.create_view(&Default::default()), [self.config.width, self.config.height], &ctx, out.shapes, &out.textures_delta, self.view.palette(), &glass);
        self.window.pre_present_notify();
        self.paint.queue.present(frame);
        true
    }
}

impl ApplicationHandler<Said> for Shell {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.live.is_some() { return; }
        #[allow(unused_mut)]
        let mut attrs = Window::default_attributes().with_title("TurboMusic (egui trial)").with_visible(false).with_inner_size(winit::dpi::LogicalSize::new(1180.0, 760.0)).with_min_inner_size(winit::dpi::LogicalSize::new(640.0, 460.0));
        #[cfg(target_os = "linux")]
        { use winit::platform::{wayland::WindowAttributesExtWayland as W, x11::WindowAttributesExtX11 as X}; attrs = W::with_name(attrs, "turbomusic-egui-trial", ""); attrs = X::with_name(attrs, "turbomusic-egui-trial", "turbomusic-egui-trial"); }
        let window = Arc::new(el.create_window(attrs).expect("window"));
        let instance = gpu::instance();
        let surface = instance.create_surface(window.clone()).expect("surface");
        let (adapter, device, queue) = gpu::device(&instance, Some(&surface));
        let info = adapter.get_info();
        eprintln!("graphics: {} ({:?}, {:?})", info.name, info.backend, info.device_type);
        let size = window.inner_size();
        let caps = surface.get_capabilities(&adapter);
        let mut config = surface.get_default_config(&adapter, size.width.max(1), size.height.max(1)).expect("surface config");
        // the kit mixes colours the way Android and the web do, so no sRGB conversion
        config.format = caps.formats.iter().copied().find(|f| matches!(f, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm)).unwrap_or(config.format);
        config.present_mode = wgpu::PresentMode::AutoVsync;
        config.desired_maximum_frame_latency = 2;
        surface.configure(&device, &config);

        let ctx = egui::Context::default();
        let proxy = self.proxy.clone();
        ctx.set_request_repaint_callback(move |i| { if let Some(t) = Instant::now().checked_add(i.delay) { let _ = proxy.send_event(Said::Draw(t)); } });
        let side = device.limits().max_texture_dimension_2d as usize;
        let mut input = egui_winit::State::new(ctx.clone(), egui::ViewportId::ROOT, &window, Some(window.scale_factor() as f32), window.theme(), Some(side));
        input.init_accesskit(el, &window, self.proxy.clone());
        let app = app::App::new(&ctx, true);
        let view = ui::View::new(&ctx, &app);
        let c = ctx.clone();
        calm::follow(Arc::new(move || c.request_repaint()));
        let proxy = self.proxy.clone();
        let media = media::Media::new(move |e| { let _ = proxy.send_event(Said::Media(e)); });
        window.set_visible(true);
        window.request_redraw();
        self.live = Some(Live { paint: glass::Painter::new(device, queue, config.format), window, surface, config, input, view, app, media, hidden: false });
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(live) = self.live.as_mut() else { return };
        match &event {
            WindowEvent::CloseRequested => { live.app.write_settings(); return el.exit(); }
            WindowEvent::Resized(s) if s.width > 0 && s.height > 0 => { (live.config.width, live.config.height) = (s.width, s.height); live.surface.configure(&live.paint.device, &live.config); live.window.request_redraw(); }
            WindowEvent::Occluded(h) => live.hidden = *h,
            WindowEvent::RedrawRequested => {
                self.next = None;
                if live.draw() {
                    self.drawn += 1;
                    if self.drawn == 1 && self.times { println!("first picture after {:.0} ms", self.start.elapsed().as_secs_f64() * 1000.0); }
                    if self.times && live.app.ready { self.times = false; println!("library on the screen after {:.0} ms", self.start.elapsed().as_secs_f64() * 1000.0); }
                }
                return live.go_on(self.start.elapsed().as_secs_f64());
            }
            _ => {}
        }
        if live.input.on_window_event(&live.window, &event).repaint { live.window.request_redraw(); }
    }

    fn user_event(&mut self, el: &ActiveEventLoop, e: Said) {
        let Some(live) = self.live.as_mut() else { return };
        match e {
            Said::Draw(t) => self.next = Some(self.next.map_or(t, |n| n.min(t))),
            Said::Media(e) => match media::obey(&mut live.app, e) { Some(front) => { if front { live.window.set_minimized(false); live.window.focus_window(); } self.next = Some(Instant::now()); } None => { live.app.write_settings(); el.exit(); } },
            Said::Reader(e) => {
                use egui_winit::accesskit_winit::WindowEvent as R;
                match e.window_event { R::InitialTreeRequested => live.input.egui_ctx().enable_accesskit(), R::ActionRequested(r) => live.input.on_accesskit_action_request(r), R::AccessibilityDeactivated => live.input.egui_ctx().disable_accesskit() }
                self.next = Some(Instant::now());
            }
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let Some(live) = self.live.as_mut() else { return };
        match self.next {
            Some(t) if t <= Instant::now() => {
                self.next = None;
                live.window.request_redraw();
                // a window that cannot be seen is not asked to draw; the queue goes on all the same
                live.go_on(self.start.elapsed().as_secs_f64());
                if live.app.playing() { let t = Instant::now() + Duration::from_millis(500); self.next = Some(t); el.set_control_flow(ControlFlow::WaitUntil(t)); } else { el.set_control_flow(ControlFlow::Wait); }
            }
            Some(t) => el.set_control_flow(ControlFlow::WaitUntil(t)),
            None => el.set_control_flow(ControlFlow::Wait),
        }
    }
    fn exiting(&mut self, _: &ActiveEventLoop) { if let Some(mut l) = self.live.take() { l.app.write_settings(); } }
}

fn main() {
    let start = Instant::now();
    times::start();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let word = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    if args.iter().any(|a| a == "--help" || a == "-h") { return println!("TurboMusic, egui trial. Start it without anything. --times prints how long loading takes. --shot: see src/shot.rs."); }
    if let Some(steps) = word("--steps").or_else(|| word("--shot").map(|_| "wait 2".into())) {
        let size = word("--size").and_then(|s| s.split_once('x').and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]))).unwrap_or([1180.0, 760.0]);
        let mut s = shot::Shot::new(size, word("--scale").and_then(|s| s.parse().ok()).unwrap_or(1.0), word("--palette"), args.iter().any(|a| a == "--keep"));
        for step in steps.split(';') { s.step(step); }
        if let Some(f) = word("--shot") { s.png(&f); }
        return;
    }
    let el = EventLoop::<Said>::with_user_event().build().unwrap_or_else(|e| { eprintln!("There is no desktop to open a window on: {e}"); std::process::exit(1) });
    if args.iter().any(|a| a == "--times") { times::ALOUD.store(true, std::sync::atomic::Ordering::Relaxed); }
    let mut shell = Shell { live: None, proxy: el.create_proxy(), start, times: args.iter().any(|a| a == "--times"), next: None, drawn: 0 };
    el.run_app(&mut shell).expect("event loop");
}
