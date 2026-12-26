//! `--shot`: the same app without a window, for pictures and for tries that repeat. Time runs in steps of 1/60 s.
//!
//!     turbomusic-egui-trial --shot out.png --size 907x573 --scale 1.5 --steps "wait 2; right 200,300; wait 1"
//!
//! Steps: wait S, sleep S (real time, for sound), move X,Y, click X,Y, right X,Y, down X,Y, up X,Y, still, contrast (as if the desktop asked for less movement or more contrast), wheel NOTCHES (down is below 0), roll NOTCHES (one every 0.1 s of real time; says how many covers came late), watch S (as the window does it: draws when the app asks to, in real time, and says how often and how long it took), type TEXT, key [mod+]NAME, png FILE, tree FILE, open (what lies over the page), say.

use crate::{app::App, glass::Painter, gpu, ui::View};
use egui::{Event, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, RawInput, pos2, vec2};

pub struct Shot { ctx: egui::Context, app: App, view: View, paint: Painter, tex: wgpu::Texture, size: [u32; 2], scale: f32, time: f64, events: Vec<Event>, at: Pos2, mods: Modifiers, tree: Option<egui::accesskit::TreeUpdate>, thought: f64, began: std::time::Instant }

impl Shot {
    pub fn new(size: [f32; 2], scale: f32, palette: Option<String>, keep: bool) -> Shot {
        let (_, device, queue) = gpu::device(&gpu::instance(), None);
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let px = size.map(|x| (x * scale).round() as u32);
        let tex = device.create_texture(&wgpu::TextureDescriptor { label: None, size: wgpu::Extent3d { width: px[0], height: px[1], depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format, usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[] });
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut app = App::new(&ctx, keep);
        if let Some(p) = palette { app.set.palette = p; }
        let view = View::new(&ctx, &app);
        Shot { ctx, app, view, paint: Painter::new(device, queue, format), tex, size: px, scale, time: 0.0, events: Vec::new(), at: pos2(-10.0, -10.0), mods: Modifiers::NONE, tree: None, thought: 0.0, began: std::time::Instant::now() }
    }
    /// Draws one picture and says after how many seconds the app wants another.
    pub fn frame(&mut self) -> f64 {
        self.time += 1.0 / 60.0;
        let t = std::time::Instant::now();
        let mut input = RawInput { time: Some(self.time), predicted_dt: 1.0 / 60.0, screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(self.size[0] as f32, self.size[1] as f32) / self.scale)), events: std::mem::take(&mut self.events), focused: true, max_texture_side: Some(8192), ..Default::default() };
        input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(self.scale);
        self.view.wheel.take(&mut input.events, self.ctx.zoom_factor());
        let mut glass = Default::default();
        let (view, app) = (&mut self.view, &mut self.app);
        let out = self.ctx.run_ui(input, |ui| glass = view.draw(ui, app));
        if let Some(t) = out.platform_output.accesskit_update { self.tree = Some(t); }
        let more = out.viewport_output.values().map(|v| v.repaint_delay.as_secs_f64()).fold(f64::MAX, f64::min);
        self.thought = t.elapsed().as_secs_f64();
        self.paint.paint(&self.tex.create_view(&Default::default()), self.size, &self.ctx, out.shapes, &out.textures_delta, self.view.palette(), &glass);
        more
    }
    pub fn run(&mut self, s: f64) { for _ in 0..(s * 60.0).round().max(1.0) as usize { self.frame(); } }
    fn button(&mut self, b: PointerButton, pressed: bool) { self.events.push(Event::PointerButton { pos: self.at, button: b, pressed, modifiers: self.mods }); self.frame(); }
    fn go(&mut self, to: Pos2) { self.at = to; self.events.push(Event::PointerMoved(to)); self.frame(); }
    pub fn png(&self, file: &str) {
        let p = gpu::read(&self.paint.device, &self.paint.queue, &self.tex, self.size);
        image::save_buffer(file, &p, self.size[0], self.size[1], image::ColorType::Rgba8).expect("png");
    }
    fn tree(&self, file: &str) {
        let mut out = String::new();
        if let Some(t) = &self.tree {
            let at: std::collections::HashMap<_, _> = t.nodes.iter().map(|(i, n)| (*i, n)).collect();
            fn walk(id: egui::accesskit::NodeId, d: usize, at: &std::collections::HashMap<egui::accesskit::NodeId, &egui::accesskit::Node>, focus: egui::accesskit::NodeId, out: &mut String) {
                let Some(n) = at.get(&id) else { return };
                out.push_str(&format!("{}{:?} {:?}{}{}{}\n", "  ".repeat(d), n.role(), n.label().unwrap_or(""), n.value().map_or(String::new(), |v| format!(" = {v:?}")), n.numeric_value().map_or(String::new(), |v| format!(" ({v:.2})")), if id == focus { "  <- focus" } else { "" }));
                for c in n.children() { walk(*c, d + 1, at, focus, out); }
            }
            if let Some(r) = &t.tree { walk(r.root, 0, &at, t.focus, &mut out); }
        }
        std::fs::write(file, out).expect("tree");
    }
    pub fn step(&mut self, s: &str) {
        let (word, rest) = s.trim().split_once(' ').unwrap_or((s.trim(), ""));
        let n = || rest.trim().parse::<f64>().unwrap_or(0.0);
        let p = || rest.split_once(',').map_or(self.at, |(x, y)| pos2(x.trim().parse().unwrap_or(0.0), y.trim().parse().unwrap_or(0.0)));
        match word {
            "" => {}
            "wait" => self.run(n()),
            "sleep" => { let t = std::time::Instant::now(); while t.elapsed().as_secs_f64() < n() { self.frame(); std::thread::sleep(std::time::Duration::from_millis(16)); } }
            "still" => crate::calm::STILL.store(true, std::sync::atomic::Ordering::Relaxed),
            "contrast" => crate::calm::CONTRAST.store(true, std::sync::atomic::Ordering::Relaxed),
            "move" => { let (a, b) = (self.at, p()); for i in 1..=12 { self.go(a + (b - a) * i as f32 / 12.0); } }
            "click" | "right" => { let to = p(); self.go(to); let b = if word == "click" { PointerButton::Primary } else { PointerButton::Secondary }; self.button(b, true); self.frame(); self.button(b, false); }
            "down" => { let to = p(); self.go(to); self.button(PointerButton::Primary, true); }
            "up" => { let to = p(); self.go(to); self.button(PointerButton::Primary, false); }
            "wheel" => { self.events.push(Event::MouseWheel { unit: MouseWheelUnit::Line, delta: vec2(0.0, n() as f32), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: self.mods }); self.frame(); }
            "roll" => {
                let (t0, many) = (std::time::Instant::now(), n());
                let (mut done, mut late, mut most, mut pictures, mut times) = (0, 0, 0, 0, Vec::new());
                while t0.elapsed().as_secs_f64() < many.abs() * 0.1 + 0.4 {
                    let t = std::time::Instant::now();
                    if done < many.abs() as usize && t0.elapsed().as_secs_f64() > done as f64 * 0.1 { done += 1; self.step(if many < 0.0 { "wheel -1" } else { "wheel 1" }); } else { self.frame(); }
                    times.push(t.elapsed().as_secs_f64() * 1000.0);
                    pictures += 1;
                    if self.app.covers.missing > 0 { late += 1; most = most.max(self.app.covers.missing); }
                    std::thread::sleep(std::time::Duration::from_secs_f64(1.0 / 60.0).saturating_sub(t.elapsed()));
                }
                times.sort_by(f64::total_cmp);
                println!("{many} notches: {pictures} pictures, {late} with a cover missing, at most {most} at once; a picture took {:.1} ms, the slowest {:.1} ms", times[times.len() / 2], times[times.len() - 1]);
            }
            "watch" => {
                let (t0, long) = (std::time::Instant::now(), n());
                let (mut all, mut thought) = (Vec::new(), 0.0);
                let mut next = 0.0;
                while t0.elapsed().as_secs_f64() < long {
                    let now = t0.elapsed().as_secs_f64();
                    if now < next { std::thread::sleep(std::time::Duration::from_secs_f64((next - now).min(long - now))); continue; }
                    // the clock of the app goes with the real one
                    let start = std::time::Instant::now();
                    self.time = self.time.max(self.began.elapsed().as_secs_f64());
                    let wait = self.frame();
                    // done only when the graphics card is
                    let _ = self.paint.device.poll(wgpu::PollType::wait_indefinitely());
                    all.push(start.elapsed().as_secs_f64() * 1000.0);
                    thought += self.thought * 1000.0;
                    next = now + wait.max(1.0 / 60.0);
                }
                all.sort_by(f64::total_cmp);
                let n = all.len().max(1);
                println!("{:.1} pictures a second; one took {:.1} ms, the slowest {:.1} ms, of which {:.1} ms on average is the app itself", n as f64 / long, all.get(n / 2).unwrap_or(&0.0), all.last().unwrap_or(&0.0), thought / n as f64);
            }
            "type" => { self.events.push(Event::Text(rest.into())); self.frame(); }
            "key" => {
                let mut mods = Modifiers::NONE;
                let mut name = rest.trim();
                while let Some((m, r)) = name.split_once('+') { match m { "ctrl" => mods |= Modifiers::COMMAND | Modifiers::CTRL, "shift" => mods |= Modifiers::SHIFT, "alt" => mods |= Modifiers::ALT, _ => {} } name = r; }
                let Some(key) = Key::from_name(name) else { panic!("no key {name}") };
                self.mods = mods;
                self.events.push(Event::ModifiersChanged(mods));
                for pressed in [true, false] { self.events.push(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: mods }); self.frame(); }
                self.mods = Modifiers::NONE;
                self.events.push(Event::ModifiersChanged(self.mods));
            }
            "png" => self.png(rest),
            "tree" => self.tree(rest),
            "open" => println!("{}", self.view.open()),
            "say" => { let h = self.app.player.heard(); println!("{:?} at {:.2} of {:.1}, playing {}, queue {:?} + {:?}, status {:?}, notice {:?}\n{}\n{}", self.app.title(), h.pos, h.length, self.app.playing(), self.app.line.state.user, self.app.line.state.active, self.app.status, self.app.notice, self.view.open(), crate::times::lines().join("\n")); }
            _ => panic!("no step called {word}"),
        }
    }
}
