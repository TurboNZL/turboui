//! The kit's gooey menu (compose-kit, Goo.kt): it swells out of what opened it as one body of glass, holds on by a neck that thins and snaps, and goes back the same way.
//! The values and the geometry are the kit's; only the drawing differs (a shader works the whole shape out, so no outline is walked).

use egui::{Pos2, Rect};

fn mix(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }
fn smooth(a: f32, b: f32, v: f32) -> f32 { let t = ((v - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

/// A spring that does not swing past its end.
#[derive(Clone, Copy, Default)]
struct Pull { x: f32, v: f32 }
impl Pull { fn step(&mut self, to: f32, speed: f32, dt: f32) { let d = self.x - to; let b = self.v + speed * d; let e = (-speed * dt).exp(); self.x = to + (d + b * dt) * e; self.v = (self.v - speed * b * dt) * e; } }

/// A rounded box by its middle and half its size.
#[derive(Clone, Copy, Default, Debug)]
pub struct Blob { pub cx: f32, pub cy: f32, pub hx: f32, pub hy: f32, pub r: f32 }

const PACE: f32 = 1.55;
const ROWS_AT: f32 = 0.62;
const ROW_GAP: f32 = 0.035;
const ROW_FADE: f32 = 0.2;

/// `from`: what was pressed, `panel`: where the menu ends up. `stays`: what was pressed is glass of its own; `lasts`: the drop on it stays while the menu is open.
pub struct Goo {
    from: Rect, pub panel: Rect, corner: f32, stays: bool, lasts: bool,
    open: Pull, bridge: Pull, snapped: bool, joined: bool,
    pub body: Blob, pub menu: Blob, /** softness, where the neck is, how wide */ pub neck: [f32; 3],
    /// the opening as it was drawn: closing plays it backwards
    played: Vec<[f32; 3]>, clock: f32, rows: f32, out: f32, closing: Option<usize>, settled: bool,
}

impl Goo {
    pub fn new(from: Rect, panel: Rect, corner: f32, stays: bool, lasts: bool) -> Goo {
        let mut g = Goo { from, panel, corner, stays, lasts, open: Pull::default(), bridge: Pull::default(), snapped: false, joined: false, body: Blob::default(), menu: Blob::default(), neck: [0.0, 0.0, 1.0], played: Vec::new(), clock: 0.0, rows: 0.0, out: 1.0, closing: None, settled: false };
        g.shape();
        g
    }
    pub fn from_size(&self) -> f32 { self.from.size().min_elem() }
    /// how far row `i` has come in
    pub fn row(&self, i: usize) -> f32 { ((self.rows - i as f32 * ROW_GAP) / ROW_FADE).clamp(0.0, 1.0) * self.out }
    pub fn close(&mut self) { if self.closing.is_none() { self.closing = Some(self.played.len().saturating_sub(1)); self.clock = self.played.last().map_or(0.0, |p| p[0]); self.settled = false; } }
    pub fn closing(&self) -> bool { self.closing.is_some() }
    pub fn moving(&self) -> bool { !self.settled }

    /// One picture on. False: it has gone back into its button.
    pub fn step(&mut self, dt: f32) -> bool {
        let dt = dt.min(1.0 / 30.0) * PACE;
        if let Some(mut i) = self.closing {
            self.out = (self.out - dt / 0.09).max(0.0);
            self.clock -= dt * 26.0 / 11.0;
            while i > 0 && self.played[i][0] > self.clock { i -= 1; }
            self.closing = Some(i);
            if let Some(p) = self.played.get(i) { self.open.x = p[1]; self.bridge.x = p[2]; }
            self.shape();
            return i > 0;
        }
        if self.settled { return true; }
        // in small steps, so that the neck is as strong on a screen that draws few pictures as on one that draws many
        let held = self.open.x < 0.1;
        let steps = (dt / 0.006).ceil().max(1.0);
        for _ in 0..steps as usize {
            self.open.step(1.0, 11.0, dt / steps);
            let holds = self.open.x < 0.1;
            self.bridge.step(if holds { 1.0 } else { 0.0 }, if holds { 28.0 } else if self.snapped { 16.0 } else { 5.6 }, dt / steps);
        }
        self.clock += dt;
        if self.open.x < 0.985 || self.bridge.x > 0.02 { self.played.push([self.clock, self.open.x, self.bridge.x]); }
        if self.open.x > ROWS_AT { self.rows += dt / PACE * 1.2; }
        let was = self.joined;
        self.shape();
        if was && !self.joined && !held { self.snapped = true; }
        if !(self.rows < 1.2 || self.open.x < 0.9995 || self.bridge.x > 0.002) { self.open = Pull { x: 1.0, v: 0.0 }; self.bridge.x = 0.0; self.settled = true; self.shape(); }
        true
    }

    /// where the two bodies are now
    fn shape(&mut self) {
        let (t, b) = (self.open.x.clamp(0.0, 1.0), self.bridge.x.clamp(0.0, 1.1));
        let (from, panel) = (self.from, self.panel);
        let way = if panel.center().y < from.center().y { -1.0 } else { 1.0 };
        let hold = b * smooth(0.0, 0.6, t);
        // a drop that was not there before swells under the pointer; without a button it is drawn into the menu again
        let there = (if self.stays { 1.0 } else { smooth(0.0, 0.08, t) }) * if self.lasts { 1.0 } else { 1.0 - smooth(0.55, 0.97, t) };
        let Pos2 { x: fx, y: fy } = from.center();
        let (hx, hy) = (((from.width() / 2.0 - 1.5 * hold) * there).max(0.0), ((from.height() / 2.0 + hold) * there).max(0.0));
        self.body = Blob { cx: fx, cy: fy + way * 6.0 * hold, hx, hy, r: hx.min(hy) };
        let (edge, near0, far0) = if way < 0.0 { (from.top(), panel.bottom(), panel.top()) } else { (from.bottom(), panel.top(), panel.bottom()) };
        // the near edge crosses the gap first and leans back while the neck holds
        let near = mix(edge - way * 6.0, near0 - way * 11.0 * b, smooth(0.0, 0.3, t));
        let far = mix(edge - way, far0, t);
        let (hx, hy) = (mix(from.width() * 0.3, panel.width() / 2.0, t), ((far - near).abs() / 2.0).max(0.5));
        self.menu = Blob { cx: mix(self.body.cx, panel.center().x, t), cy: (near + far) / 2.0, hx, hy, r: mix(self.corner, self.corner * 1.8, b).min(hx.min(hy)) };
        let small = 1.0 - smooth(2.0, 2.4, from.width() / from.height());
        let soft = mix(50.0, 26.0, small) * b * smooth(0.0, 90.0, way * (far - edge));
        self.neck = [soft, self.body.cx, (from.width() * mix(0.2, 0.6, b.min(1.0))).max(small * from.height() * mix(0.6, 1.2, b.min(1.0)))];
        self.joined = soft > 2.0 * (way * (near - (self.body.cy + way * self.body.hy))).max(0.0);
    }
    pub fn menu_rect(&self) -> Rect { Rect::from_center_size(egui::pos2(self.menu.cx, self.menu.cy), egui::vec2(self.menu.hx, self.menu.hy) * 2.0) }
}
