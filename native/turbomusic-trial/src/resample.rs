//! From a song's sample rate to the sound card's: a windowed sinc, continuous over any number of pushes.

use crate::decode::Frame;

const HALF: usize = 16;
const PHASES: usize = 512;

pub struct Resampler {
    from: u32,
    to: u32,
    step: f64,
    /// where the next output frame lies in `hist`
    at: f64,
    hist: Vec<Frame>,
    table: Vec<f32>,
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Resampler {
        // going down, what the new rate cannot hold is taken out
        let cut = (to as f64 / from as f64).min(1.0) * 0.97;
        let mut table = Vec::with_capacity((PHASES + 1) * HALF * 2);
        for p in 0..=PHASES {
            let row: Vec<f64> = (0..HALF * 2).map(|i| {
                let x = i as f64 - (HALF - 1) as f64 - p as f64 / PHASES as f64;
                let sinc = if x.abs() < 1e-9 { 1.0 } else { (std::f64::consts::PI * x * cut).sin() / (std::f64::consts::PI * x * cut) };
                let w = x / HALF as f64;
                sinc * if w.abs() >= 1.0 { 0.0 } else { 0.42 + 0.5 * (std::f64::consts::PI * w).cos() + 0.08 * (2.0 * std::f64::consts::PI * w).cos() }
            }).collect();
            let sum: f64 = row.iter().sum();
            table.extend(row.iter().map(|v| (v / sum) as f32));
        }
        Resampler { from, to, step: from as f64 / to as f64, at: (HALF - 1) as f64, hist: vec![[0.0; 2]; HALF - 1], table }
    }
    pub fn rates(&self) -> (u32, u32) { (self.from, self.to) }

    pub fn push(&mut self, input: impl IntoIterator<Item = Frame>, out: &mut impl Extend<Frame>) {
        if self.from == self.to { return out.extend(input); }
        self.hist.extend(input);
        while (self.at as usize) + HALF < self.hist.len() {
            let i = self.at as usize;
            let fine = (self.at - i as f64) * PHASES as f64;
            let (p, t) = (fine as usize, fine.fract() as f32);
            let (a, b) = (&self.table[p * HALF * 2..][..HALF * 2], &self.table[(p + 1) * HALF * 2..][..HALF * 2]);
            let mut f = [0.0f32; 2];
            for (k, s) in self.hist[i + 1 - HALF..i + 1 + HALF].iter().enumerate() {
                let w = a[k] + (b[k] - a[k]) * t;
                f[0] += s[0] * w;
                f[1] += s[1] * w;
            }
            out.extend([f]);
            self.at += self.step;
        }
        let used = (self.at as usize + 1).saturating_sub(HALF).min(self.hist.len());
        self.hist.drain(..used);
        self.at -= used as f64;
    }
    /// The last few frames, once nothing follows.
    pub fn end(&mut self, out: &mut impl Extend<Frame>) { if self.from != self.to { self.push([[0.0; 2]; HALF], out); } }
}

#[cfg(test)]
mod test {
    use super::*;
    use std::collections::VecDeque;
    fn tone(hz: f64, rate: u32, n: usize) -> Vec<Frame> { (0..n).map(|i| [(std::f64::consts::TAU * hz * i as f64 / rate as f64).sin() as f32 * 0.5; 2]).collect() }
    #[test]
    fn a_tone_stays_a_tone() {
        for (from, to) in [(44100, 48000), (48000, 44100), (96000, 48000), (22050, 48000)] { for hz in [100.0, 1000.0, 8000.0] {
            let mut out = VecDeque::new();
            let mut rs = Resampler::new(from, to);
            // in uneven pieces, as a decoder gives them
            for piece in tone(hz, from, from as usize).chunks(777) { rs.push(piece.iter().copied(), &mut out); }
            rs.end(&mut out);
            assert!((out.len() as i64 - to as i64).abs() <= 1, "{from}>{to}: {} frames", out.len());
            let want = tone(hz, to, to as usize);
            let off = out.iter().zip(&want).skip(100).take(to as usize - 200).map(|(a, b)| (a[0] - b[0]).abs()).fold(0.0, f32::max);
            assert!(off < 0.004, "{from}>{to} at {hz} Hz: off by {off}");
        } }
    }
}
