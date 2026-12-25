//! The ten-band equaliser, as the web app's (`apps/web/src/lib/eq.ts`): shelves at the two ends, peaks between them, room made for the boosts, and a limiter.

use crate::decode::Frame;

pub const FREQS: [f32; 10] = [31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
pub const RANGE: f32 = 12.0;
pub type Bands = [f32; 10];
pub const PRESETS: [(&str, Bands); 8] = [
    ("Flat", [0.0; 10]),
    ("Bass boost", [6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Treble boost", [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 4.0, 5.0, 6.0]),
    ("Softer highs", [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.0, -3.0, -4.0, -4.0]),
    ("Hip-hop", [5.0, 4.0, 2.0, 3.0, -1.0, -1.0, 1.0, -1.0, 2.0, 3.0]),
    ("Rock", [4.0, 3.0, 2.0, -1.0, -2.0, -1.0, 1.0, 3.0, 4.0, 4.0]),
    ("Electronic", [4.0, 3.0, 1.0, 0.0, -2.0, 2.0, 1.0, 2.0, 4.0, 5.0]),
    ("Vocal", [-2.0, -2.0, -1.0, 1.0, 3.0, 4.0, 3.0, 1.0, 0.0, -1.0]),
];

#[derive(Clone, Copy, Default)]
struct Filter { b: [f32; 3], a: [f32; 2], z: [[f32; 2]; 2] }

impl Filter {
    /// the Audio EQ Cookbook's filters, which Web Audio uses too
    fn tune(&mut self, i: usize, db: f32, rate: f32) {
        let hz = FREQS[i].min(rate * 0.45);
        let a = 10f32.powf(db / 40.0);
        let (sin, cos) = (std::f32::consts::TAU * hz / rate).sin_cos();
        let shelf = |sign: f32| {
            let alpha = sin / 2.0 * 2f32.sqrt();
            let r = 2.0 * a.sqrt() * alpha;
            let (p, m) = (a + 1.0, a - 1.0);
            ([a * (p - sign * m * cos + r), sign * 2.0 * a * (m - sign * p * cos), a * (p - sign * m * cos - r)], [p + sign * m * cos + r, sign * -2.0 * (m + sign * p * cos), p + sign * m * cos - r])
        };
        let (b, d) = match i {
            0 => shelf(1.0),
            9 => shelf(-1.0),
            _ => { let alpha = sin / (2.0 * Q); ([1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a], [1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a]) }
        };
        self.b = b.map(|x| x / d[0]);
        self.a = [d[1] / d[0], d[2] / d[0]];
    }
    fn run(&mut self, f: &mut Frame) {
        for (x, z) in f.iter_mut().zip(&mut self.z) {
            let y = self.b[0] * *x + z[0];
            z[0] = self.b[1] * *x - self.a[0] * y + z[1];
            z[1] = self.b[2] * *x - self.a[1] * y;
            *x = y;
        }
    }
}
const Q: f32 = 1.1;

pub struct Equaliser { filters: [Filter; 10], now: Bands, want: Bands, pre: f32, rate: f32, gain: f32 }

impl Equaliser {
    pub fn new(rate: f32) -> Equaliser { Equaliser { filters: Default::default(), now: [0.0; 10], want: [0.0; 10], pre: 1.0, rate, gain: 1.0 } }
    pub fn set(&mut self, bands: Bands) { self.want = bands; }

    pub fn run(&mut self, frames: &mut [Frame]) {
        // in blocks, so that moving a slider glides instead of clicking
        for block in frames.chunks_mut(256) {
            for i in 0..10 {
                let d = self.want[i] - self.now[i];
                if d != 0.0 { self.now[i] = if d.abs() < 0.02 { self.want[i] } else { self.now[i] + d * 0.15 }; self.filters[i].tune(i, self.now[i], self.rate); }
            }
            let flat = self.now == [0.0; 10];
            if flat && self.pre > 0.9999 && self.gain == 1.0 { continue; }
            // peaks rise by about 55% of the boost in ordinary music
            let pre = 10f32.powf(self.now.iter().fold(0.0f32, |m, b| m.max(*b)) * -0.55 / 20.0);
            for f in block {
                self.pre += (pre - self.pre) * 0.002;
                *f = f.map(|x| x * self.pre);
                if !flat { for (i, q) in self.filters.iter_mut().enumerate() { if self.now[i] != 0.0 { q.run(f); } } }
                // the limiter: down at once, back up over a quarter of a second
                let top = f[0].abs().max(f[1].abs());
                self.gain = if top * self.gain > LIMIT { LIMIT / top } else { (self.gain + 4.0 / self.rate * (1.0 - self.gain) + 1e-7).min(1.0) };
                *f = f.map(|x| x * self.gain);
            }
        }
    }
}
const LIMIT: f32 = 0.98;

#[cfg(test)]
mod test {
    use super::*;
    fn gain(eq: &mut Equaliser, hz: f32) -> f32 {
        let mut b: Vec<[f32; 2]> = (0..48000).map(|i| [(std::f32::consts::TAU * hz * i as f32 / 48000.0).sin() * 0.05; 2]).collect();
        eq.run(&mut b);
        20.0 * (b[24000..].iter().map(|f| f[0] * f[0]).sum::<f32>() / 24000.0 * 2.0).sqrt().log10() - 20.0 * 0.05f32.log10()
    }
    #[test]
    fn each_band_does_its_own() {
        let mut eq = Equaliser::new(48000.0);
        assert!(gain(&mut eq, 1000.0).abs() < 0.05, "flat changes nothing");
        for (i, hz) in FREQS.iter().enumerate().skip(1).take(8) {
            let mut b = [0.0; 10];
            b[i] = -12.0;
            let mut eq = Equaliser::new(48000.0);
            eq.set(b);
            let (at, far) = (gain(&mut eq, *hz as f32), gain(&mut eq, if *hz as f32 > 700.0 { 60.0 } else { 8000.0 }));
            assert!((at + 12.0).abs() < 0.6 && far.abs() < 0.6, "{hz} Hz: {at} dB, far away {far} dB");
        }
    }
    #[test]
    fn it_never_clips() {
        let mut eq = Equaliser::new(48000.0);
        eq.set([12.0; 10]);
        let mut b: Vec<[f32; 2]> = (0..48000).map(|i| [(i as f32 * 0.05).sin(); 2]).collect();
        eq.run(&mut b);
        assert!(b.iter().all(|f| f[0].abs() <= 1.0 && f[0].is_finite()));
    }
}
