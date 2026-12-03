//! Animation without a renderer: named values that glide toward a target over time.
//!
//! The app owns an [`Animator`], feeds it the clock once per frame ([`Animator::advance`]), asks it for values
//! ([`Animator::animate`]) and passes them to nodes (`.opacity()`, `.translate()`, `.scale()`) and to widgets
//! (`button`'s hover amount, `dialog_at`'s open amount). Nothing here knows about GPUI or pixels, so every backend
//! animates the same way, and a test can step the clock by hand.

use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Easing {
    Linear,
    /// Fast start, gentle stop. The default for things appearing.
    OutCubic,
    InOutCubic,
    /// Overshoots the target a little, then settles: the springy "pop".
    OutBack,
}

impl Easing {
    /// Maps progress `k` (0 to 1) to eased progress. `OutBack` goes slightly past 1 on the way.
    pub fn apply(self, k: f32) -> f32 {
        let k = k.clamp(0.0, 1.0);
        match self {
            Easing::Linear => k,
            Easing::OutCubic => 1.0 - (1.0 - k).powi(3),
            Easing::InOutCubic => {
                if k < 0.5 {
                    4.0 * k * k * k
                } else {
                    1.0 - (-2.0 * k + 2.0).powi(3) / 2.0
                }
            }
            Easing::OutBack => {
                let c1 = 1.70158;
                let c3 = c1 + 1.0;
                1.0 + c3 * (k - 1.0).powi(3) + c1 * (k - 1.0).powi(2)
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Track {
    from: f32,
    to: f32,
    start: f32,
    dur: f32,
    easing: Easing,
}

impl Track {
    fn at(&self, now: f32) -> f32 {
        if self.dur <= 0.0 {
            return self.to;
        }
        let k = (now - self.start) / self.dur;
        self.from + (self.to - self.from) * self.easing.apply(k)
    }
    fn done(&self, now: f32) -> bool {
        now >= self.start + self.dur
    }
}

#[derive(Clone, Debug, Default)]
pub struct Animator {
    now: f32,
    tracks: HashMap<String, Track>,
}

impl Animator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the clock, in seconds since any fixed moment. Call once per frame, before asking for values.
    pub fn advance(&mut self, now: f32) {
        self.now = now;
    }

    /// Makes `key` head for `target` over `seconds`, and returns its value right now.
    ///
    /// The first time a key is seen it starts at `from` (use the target itself to appear without animating). When the
    /// target changes, the animation restarts from wherever the value currently is, so reversing mid-way is smooth.
    /// Calling it again with the same target just reads the value.
    pub fn animate(&mut self, key: &str, from: f32, target: f32, seconds: f32, easing: Easing) -> f32 {
        let now = self.now;
        match self.tracks.get_mut(key) {
            Some(t) if t.to == target => t.at(now),
            Some(t) => {
                // an overshooting curve can sit past its end; start the reverse from the true current value
                let current = t.at(now);
                *t = Track { from: current, to: target, start: now, dur: seconds, easing };
                current
            }
            None => {
                self.tracks.insert(key.to_string(), Track { from, to: target, start: now, dur: seconds, easing });
                from
            }
        }
    }

    /// The value of `key` now, or `default` when it was never animated.
    pub fn get(&self, key: &str, default: f32) -> f32 {
        self.tracks.get(key).map_or(default, |t| t.at(self.now))
    }

    /// Jumps `key` to `value` with no animation.
    pub fn set(&mut self, key: &str, value: f32) {
        self.tracks.insert(key.to_string(), Track { from: value, to: value, start: self.now, dur: 0.0, easing: Easing::Linear });
    }

    /// Whether anything is still moving (the app keeps redrawing while this is true, and can stop otherwise).
    pub fn active(&self) -> bool {
        self.tracks.values().any(|t| !t.done(self.now))
    }

    /// Forgets finished tracks that rest at `value` (so a long session does not keep one per button it ever hovered).
    pub fn forget_resting(&mut self, value: f32) {
        let now = self.now;
        self.tracks.retain(|_, t| !(t.done(now) && t.to == value));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glides_to_the_target_and_stops() {
        let mut a = Animator::new();
        a.advance(0.0);
        assert_eq!(a.animate("x", 0.0, 1.0, 0.2, Easing::Linear), 0.0);
        a.advance(0.1);
        assert!((a.get("x", -1.0) - 0.5).abs() < 1e-5);
        assert!(a.active());
        a.advance(0.3);
        assert_eq!(a.animate("x", 0.0, 1.0, 0.2, Easing::Linear), 1.0);
        assert!(!a.active());
    }

    #[test]
    fn reversing_starts_from_the_current_value() {
        let mut a = Animator::new();
        a.advance(0.0);
        a.animate("x", 0.0, 1.0, 0.2, Easing::Linear);
        a.advance(0.1);
        let v = a.animate("x", 0.0, 0.0, 0.2, Easing::Linear);
        assert!((v - 0.5).abs() < 1e-5);
        a.advance(0.2);
        assert!((a.get("x", -1.0) - 0.25).abs() < 1e-5);
    }

    #[test]
    fn out_back_overshoots_then_settles() {
        let peak = (1..100).map(|i| Easing::OutBack.apply(i as f32 / 100.0)).fold(0.0_f32, f32::max);
        assert!(peak > 1.02 && peak < 1.2);
        assert_eq!(Easing::OutBack.apply(1.0), 1.0);
    }
}
