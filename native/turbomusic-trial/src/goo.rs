//! The kit's gooey menu (compose-kit 0319855, Goo.kt): what opened a menu is the menu while it is open. Its glass grows and flows into the menu's shape,
//! leaves nothing behind, and goes back the same way. The values and the geometry are the kit's; only the drawing differs (a shader works the whole shape out, so no outline is walked).

use crate::kit::calm;
use egui::{Pos2, Rect, Vec2};

fn mix(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }
fn smooth(a: f32, b: f32, v: f32) -> f32 { let t = ((v - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

/// A spring that does not swing past its end.
#[derive(Clone, Copy, Default)]
struct Pull { x: f32, v: f32 }
impl Pull { fn step(&mut self, to: f32, speed: f32, dt: f32) { let d = self.x - to; let b = self.v + speed * d; let e = (-speed * dt).exp(); self.x = to + (d + b * dt) * e; self.v = (self.v - speed * b * dt) * e; } }

/// A rounded box by its middle and half its size.
#[derive(Clone, Copy, Default, Debug)]
pub struct Blob { pub cx: f32, pub cy: f32, pub hx: f32, pub hy: f32, pub r: f32 }

const OPENS: f32 = 15.0;
const CLOSES: f32 = 32.0;
const ROWS_AT: f32 = 0.5;
const ROW_GAP: f32 = 0.03;
const ROW_FADE: f32 = 0.2;

/// `from`: what was pressed, `panel`: where the menu ends up. `whole`: what was pressed is glass of its own, and that glass is what becomes the menu; else a drop swells there first.
/// The whole picture follows from one number, how far open it is, so closing is the same way back and can begin at any moment.
pub struct Goo {
    from: Rect, pub panel: Rect, corner: f32, whole: bool, open: Pull,
    /** the last of the button's glass, drawn along behind the menu and into it */ pub tail: Blob, pub menu: Blob, /** softness, where the neck is, how wide */ pub neck: [f32; 3],
    rows: f32, out: f32, closing: bool, settled: bool,
}

impl Goo {
    pub fn new(from: Rect, panel: Rect, corner: f32, whole: bool) -> Goo {
        let mut g = Goo { from, panel, corner, whole, open: Pull::default(), tail: Blob::default(), menu: Blob::default(), neck: [0.0, 0.0, 1.0], rows: 0.0, out: 1.0, closing: false, settled: false };
        g.shape();
        g
    }
    /// how far row `i` has come in
    pub fn row(&self, i: usize) -> f32 { ((self.rows - i as f32 * ROW_GAP) / ROW_FADE).clamp(0.0, 1.0) * self.out }
    /// how much is left of what lay on the button, and how far it has moved along
    pub fn face(&self) -> f32 { 1.0 - smooth(0.12, 0.55, self.open.x) }
    pub fn along(&self) -> Vec2 { Pos2::new(self.tail.cx, self.tail.cy) - self.from.center() }
    pub fn home(&self) -> Pos2 { self.from.center() }
    pub fn size(&self) -> f32 { self.from.size().min_elem() }
    pub fn close(&mut self) { (self.closing, self.settled) = (true, false); }
    /// pressed again while it was closing
    pub fn again(&mut self) { (self.closing, self.settled, self.out, self.rows) = (false, false, 1.0, 0.0); }
    pub fn closing(&self) -> bool { self.closing }
    pub fn moving(&self) -> bool { !self.settled }

    /// One picture on. False: it is the button again.
    pub fn step(&mut self, dt: f32) -> bool {
        let dt = dt.min(1.0 / 15.0);
        if self.closing {
            if calm() { return false; }
            self.out = (self.out - dt / 0.09).max(0.0);
            self.open.step(0.0, CLOSES, dt);
            self.shape();
            return self.open.x > 0.004;
        }
        if self.settled { return true; }
        if calm() { (self.open.x, self.rows) = (1.0, 100.0); }
        self.open.step(1.0, OPENS, dt);
        if self.open.x > ROWS_AT { self.rows += dt * 1.2; }
        if self.rows >= 1.2 && self.open.x >= 0.9995 { self.open = Pull { x: 1.0, v: 0.0 }; self.settled = true; }
        self.shape();
        true
    }

    /// where the glass is now
    fn shape(&mut self) {
        let t = self.open.x.clamp(0.0, 1.0);
        let (from, panel, corner) = (self.from, self.panel, self.corner);
        let (c, m) = (from.center(), panel.center());
        let up = m.y < c.y;
        let way = if up { -1.0 } else { 1.0 };
        let (near1, far1) = if up { (panel.bottom(), panel.top()) } else { (panel.top(), panel.bottom()) };
        let there = if self.whole { 1.0 } else { smooth(0.0, 0.08, t) };
        let (fx, fy) = (from.width() / 2.0 * there, from.height() / 2.0 * there);
        // the button's own glass: its far side runs ahead, its near side lets go of the button's place a moment later
        let far = mix(c.y + way * fy, far1, t);
        let near = mix(c.y - way * fy, near1, smooth(0.04, 0.62, t));
        let (hx, hy) = (mix(fx, panel.width() / 2.0, t), (far - near).abs() / 2.0);
        // plump on the way
        let swell = smooth(0.0, 0.3, t) * (1.0 - smooth(0.6, 1.0, t));
        self.menu = Blob { cx: mix(c.x, m.x, t), cy: (near + far) / 2.0, hx, hy, r: (mix(fx.min(fy), corner, smooth(0.0, 0.5, t)) + corner * 0.8 * swell).min(hx.min(hy)) };
        // what trails behind narrows to a drop and is drawn in
        let (gone, drawn) = (smooth(0.1, 0.78, t), smooth(0.16, 0.86, t));
        let left = mix(1.0, 0.6, gone) * (1.0 - smooth(0.8, 0.97, t));
        let (hy, hx) = (fy * left, fx.min(mix(fx, fy * 1.5, smooth(0.04, 0.5, t))) * left);
        let inside = near1 + way * (fy + 4.0);
        let lo = panel.left() + corner;
        self.tail = Blob { cx: mix(c.x, c.x.clamp(lo, lo.max(panel.right() - corner)), drawn), cy: mix(c.y, inside, drawn), hx, hy, r: hx.min(hy) };
        self.neck = [56.0 * smooth(0.02, 0.25, t) * (1.0 - smooth(0.62, 0.9, t)), self.tail.cx, (hx * 3.0).max(40.0)];
    }
    pub fn menu_rect(&self) -> Rect { Rect::from_center_size(egui::pos2(self.menu.cx, self.menu.cy), egui::vec2(self.menu.hx, self.menu.hy) * 2.0) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn goo() -> Goo { Goo::new(Rect::from_min_size(Pos2::new(780.0, 12.0), Vec2::splat(50.0)), Rect::from_min_size(Pos2::new(594.0, 72.0), egui::vec2(236.0, 280.0)), 24.0, true) }
    #[test] fn the_button_becomes_the_menu_and_the_button_again() {
        let mut g = goo();
        // the first picture is the button itself
        assert_eq!((g.menu.cx, g.menu.cy, g.menu.hx, g.menu.hy, g.face()), (805.0, 37.0, 25.0, 25.0, 1.0));
        let mut n = 0;
        while g.moving() { assert!(g.step(1.0 / 60.0)); n += 1; assert!(n < 120); }
        assert_eq!((g.menu_rect(), g.face(), g.tail.hx), (g.panel, 0.0, 0.0), "nothing is left where the button was");
        g.close();
        for _ in 0..3 { g.step(1.0 / 60.0); }
        // it can turn round half way
        g.again();
        while g.moving() { g.step(1.0 / 60.0); }
        assert!(g.row(5) == 1.0);
        g.close();
        n = 0;
        while g.step(1.0 / 60.0) { n += 1; assert!(n < 40); }
        assert!((g.menu.cy - 37.0).abs() < 2.0 && (g.menu.hx - 25.0).abs() < 1.0);
    }
}
