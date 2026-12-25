//! A cover's own colours, for the light behind the full-screen player.

/// up to six colours and how much of the cover each takes, most first
pub type Mood = [([f32; 3], f32); 6];

fn far(a: [f32; 3], b: [f32; 3]) -> f32 { (0..3).map(|i| (a[i] - b[i]).powi(2)).sum() }
fn light(c: [f32; 3]) -> f32 { let l = c.map(|x| if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }); 0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2] }
/// Dark enough for white letters on it (`most`: how much light it may give back), a little quieter than on the cover.
pub fn behind_text(c: [f32; 3], most: f32) -> [f32; 3] {
    let grey = 0.213 * c[0] + 0.715 * c[1] + 0.072 * c[2];
    let mut c = c.map(|x| (grey + (x - grey) * 0.88).clamp(0.0, 1.0));
    // never quite black: glass on it would not be seen
    let top = c.iter().fold(0f32, |a, b| a.max(*b));
    if top < 0.16 { c = c.map(|x| x + (0.16 - top)); }
    let mut n = 0;
    while light(c) > most && n < 80 { c = c.map(|x| x * 0.97); n += 1; }
    c
}
/// `side`: of the picture; four bytes a pixel.
pub fn of(pixels: &[egui::Color32], side: [usize; 2]) -> Mood {
    const N: usize = 20;
    if side[0] == 0 || side[1] == 0 { return Default::default(); }
    // the cover made very small, so that single dots do not count
    let small: Vec<[f32; 3]> = (0..N * N).map(|i| {
        let (x, y) = (i % N, i / N);
        let mut sum = [0f32; 3];
        for k in 0..9 { let (u, v) = ((x * 3 + k % 3) * side[0] / (N * 3), (y * 3 + k / 3) * side[1] / (N * 3)); let c = pixels[v * side[0] + u]; for (s, c) in sum.iter_mut().zip([c.r(), c.g(), c.b()]) { *s += c as f32 / 255.0 / 9.0; } }
        sum
    }).collect();
    // each new start is the colour furthest from those there are
    let mean: [f32; 3] = std::array::from_fn(|i| small.iter().map(|c| c[i]).sum::<f32>() / small.len() as f32);
    let mut seeds = vec![*small.iter().min_by(|a, b| far(**a, mean).total_cmp(&far(**b, mean))).unwrap_or(&mean)];
    let gap = |s: &[[f32; 3]], c: &[f32; 3]| s.iter().map(|s| far(*s, *c)).fold(f32::MAX, f32::min);
    while seeds.len() < 5 { let Some(c) = small.iter().max_by(|a, b| gap(&seeds, a).total_cmp(&gap(&seeds, b))) else { break }; if gap(&seeds, c) < 0.01 { break; } seeds.push(*c); }
    let mut many = vec![0usize; seeds.len()];
    for _ in 0..8 {
        let mut sums = vec![([0f32; 3], 0usize); seeds.len()];
        for c in &small { let i = (0..seeds.len()).min_by(|a, b| far(seeds[*a], *c).total_cmp(&far(seeds[*b], *c))).unwrap_or(0); for k in 0..3 { sums[i].0[k] += c[k]; } sums[i].1 += 1; }
        for (i, (s, n)) in sums.into_iter().enumerate() { many[i] = n; if n > 0 { seeds[i] = s.map(|x| x / n as f32); } }
    }
    let mut found: Vec<([f32; 3], f32)> = seeds.into_iter().zip(many).map(|(c, n)| (c, n as f32 / small.len() as f32)).filter(|c| c.1 > 0.015).collect();
    found.sort_by(|a, b| b.1.total_cmp(&a.1));
    // what takes much of the cover takes several patches
    let mut parts = found.clone();
    std::array::from_fn(|_| { let i = (0..parts.len()).max_by(|a, b| parts[*a].1.total_cmp(&parts[*b].1)); i.map_or((mean, 1.0), |i| { parts[i].1 *= 0.5; found[i] }) })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn a_red_and_grey_cover() {
        let p: Vec<egui::Color32> = (0..64 * 64).map(|i| if i % 64 < 24 { egui::Color32::from_rgb(200, 10, 20) } else { egui::Color32::from_rgb(210, 210, 212) }).collect();
        let m = of(&p, [64, 64]);
        assert!(m[0].0[1] > 0.7, "the most of it is grey: {m:?}");
        assert!(m.iter().any(|c| c.0[0] > 0.6 && c.0[1] < 0.2), "the red is there: {m:?}");
        for (c, _) in m { let c = behind_text(c, 0.13); assert!(1.05 / (light(c) + 0.05) >= 4.5, "white can be read on {c:?}"); }
    }
    #[test] fn odd_covers() {
        for c in [egui::Color32::BLACK, egui::Color32::WHITE] { let m = of(&vec![c; 9], [3, 3]); assert!(m.iter().all(|m| m.0 == m.0)); assert!(light(behind_text(m[0].0, 0.13)) > 0.005); }
        let _ = of(&[], [0, 0]);
    }
}
