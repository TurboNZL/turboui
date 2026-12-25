//! The mouse wheel. egui moves a third of a step in the first picture and stops easing altogether for a wheel that calls itself a finger (some on Wayland).
//! Here a step sets off gently, runs on into the next one and always lands on a whole pixel, so that text and covers move together.

use egui::{Event, Modifiers, MouseWheelUnit};

/// How far one notch goes, in points at size 100%: what Chromium does on Linux, and so TurboMusic's Electron app (measured: 120).
/// The desktop's own scroll speed is in the number of notches it sends.
const NOTCH: f32 = 120.0;
/// how quickly it follows: nine tenths of the way after 4 / QUICK seconds
const QUICK: f32 = 24.0;

#[derive(Default)]
pub struct Wheel { left: f32, speed: f32, owed: f32 }

impl Wheel {
    /// Takes the plain up and down out of what came in. With Ctrl or Shift it stays egui's.
    pub fn take(&mut self, events: &mut Vec<Event>, zoom: f32) {
        events.retain(|e| {
            let Event::MouseWheel { unit, delta, modifiers, .. } = e else { return true };
            if *modifiers != Modifiers::NONE { return true; }
            let d = match unit { MouseWheelUnit::Point => delta.y, MouseWheelUnit::Line => delta.y * NOTCH / zoom, MouseWheelUnit::Page => delta.y * 600.0 };
            if d == 0.0 { return delta.x != 0.0; }
            if *unit == MouseWheelUnit::Point && d.abs() < 8.0 { self.owed += d; }
            else {
                // the other way round: at once, not after the rest of the old way
                if self.left * d < 0.0 { (self.left, self.speed) = (0.0, 0.0); }
                self.left += d;
            }
            false
        });
    }
    /// Another page: what was left of the way belonged to the old one.
    pub fn stop(&mut self) { (self.left, self.speed, self.owed) = (0.0, 0.0, 0.0); }
    pub fn busy(&self) -> bool { self.left != 0.0 }
    /// How far to move in this picture, a whole number of pixels.
    pub fn step(&mut self, dt: f32, scale: f32) -> f32 {
        if self.left != 0.0 {
            // a spring without a swing, worked out exactly: the same way at any number of pictures a second
            let (x, v) = (self.left, -self.speed);
            let (c, e) = (v + QUICK * x, (-QUICK * dt).exp());
            let (now, speed) = ((x + c * dt) * e, (v - QUICK * c * dt) * e);
            if now.abs() * scale < 0.5 && (speed.abs() * scale) < 8.0 { self.owed += x; (self.left, self.speed) = (0.0, 0.0); } else { self.owed += x - now; (self.left, self.speed) = (now, -speed); }
        }
        let moved = (self.owed * scale).round() / scale;
        self.owed -= moved;
        moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn notch(n: f32, unit: MouseWheelUnit) -> Event { Event::MouseWheel { unit, delta: egui::vec2(0.0, n), phase: egui::TouchPhase::Start, source: egui::MouseWheelSource::Unknown, modifiers: Modifiers::NONE } }
    fn run(hz: f32, scale: f32, notches: &[(usize, f32)], pictures: usize) -> Vec<f32> {
        let mut w = Wheel::default();
        (0..pictures).map(|i| { let mut e: Vec<Event> = notches.iter().filter(|n| n.0 == i).map(|n| notch(n.1, MouseWheelUnit::Line)).collect(); w.take(&mut e, 1.0); assert!(e.is_empty()); w.step(1.0 / hz, scale) }).collect()
    }
    #[test] fn a_notch_arrives_whole_at_any_speed() {
        for hz in [30.0, 60.0, 144.0, 240.0] { for scale in [1.0, 1.2, 1.5] {
            let m = run(hz, scale, &[(0, -1.0)], hz as usize);
            assert!((m.iter().sum::<f32>() + NOTCH).abs() <= 0.51 / scale, "{hz} {scale}");
            assert!(m[(hz * 0.45) as usize..].iter().all(|x| *x == 0.0), "it is over in time");
            for x in m { assert!((x * scale - (x * scale).round()).abs() < 1e-3, "whole pixels"); assert!(x <= 0.0, "never back"); }
        } }
    }
    #[test] fn it_sets_off_gently_and_runs_on() {
        let m = run(60.0, 1.5, &[(0, -1.0)], 60);
        assert!(-m[0] < NOTCH * 0.1, "{}", m[0]);
        // a notch every 80 ms, as a wheel that is turned steadily gives: never a stop in between, and no jump from one picture to the next
        let m = run(60.0, 1.5, &[(0, -1.0), (5, -1.0), (10, -1.0), (15, -1.0), (20, -1.0)], 60);
        for p in m[4..22].windows(2) { assert!(p[1] < -NOTCH * 0.07 && (p[1] - p[0]).abs() < NOTCH * 0.1, "{p:?}"); }
    }
    #[test] fn the_other_way_goes_at_once() { let m = run(60.0, 1.0, &[(0, -5.0), (3, 1.0)], 60); assert!(m[4..].iter().all(|x| *x >= 0.0)); }
    #[test] fn a_touchpad_is_not_slowed() { let mut w = Wheel::default(); w.take(&mut vec![notch(-3.0, MouseWheelUnit::Point)], 1.0); assert_eq!(w.step(0.016, 1.0), -3.0); assert!(!w.busy()); }
    #[test] fn the_size_of_the_page_does_not_change_the_way() { let mut w = Wheel::default(); w.take(&mut vec![notch(-1.0, MouseWheelUnit::Line)], 1.25); let m: f32 = (0..60).map(|_| w.step(1.0 / 60.0, 1.0)).sum(); assert!((m * 1.25 + NOTCH).abs() < 1.0, "{m}"); }
    #[test] fn zooming_stays_eguis() { let mut e = vec![Event::MouseWheel { unit: MouseWheelUnit::Line, delta: egui::vec2(0.0, 1.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Modifiers::COMMAND }]; Wheel::default().take(&mut e, 1.0); assert_eq!(e.len(), 1); }
}
