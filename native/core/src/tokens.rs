use serde_json::Value;
use std::sync::LazyLock;

static TOKENS: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../shared/tokens.json")).expect("tokens.json"));
static MOTION: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../shared/motion.json")).expect("motion.json"));

/// Straight-alpha sRGB.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rgba(pub [u8; 4]);

impl Rgba {
    pub const CLEAR: Rgba = Rgba([0; 4]);
    pub const WHITE: Rgba = Rgba([255; 4]);
    pub const BLACK: Rgba = Rgba([0, 0, 0, 255]);
    /// The same colour with its alpha scaled.
    pub fn a(self, k: f32) -> Rgba {
        let [r, g, b, a] = self.0;
        Rgba([r, g, b, (a as f32 * k.clamp(0.0, 1.0)).round() as u8])
    }
    pub fn unit(self) -> [f32; 4] {
        self.0.map(|v| v as f32 / 255.0)
    }
}

pub struct Palette {
    pub id: String,
    pub dark: bool,
    pub bg: Rgba,
    pub surface: Rgba,
    pub fg: Rgba,
    pub muted: Rgba,
    pub accent: Rgba,
    pub accent_fg: Rgba,
    /// M3 Expressive's tonal roles: primary and secondary containers, and three surface steps.
    pub pc: Rgba,
    pub on_pc: Rgba,
    pub sc: Rgba,
    pub on_sc: Rgba,
    pub s1: Rgba,
    pub s2: Rgba,
    pub s3: Rgba,
}

fn hex(v: &Value) -> Rgba {
    let s = v.as_str().unwrap_or("#ff00ff").trim_start_matches('#');
    let at = |i: usize| s.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()).unwrap_or(255);
    Rgba([at(0), at(2), at(4), 255])
}

pub fn palettes() -> &'static [Palette] {
    static ALL: LazyLock<Vec<Palette>> = LazyLock::new(|| {
        TOKENS["palettes"].as_array().expect("palettes").iter().map(|p| Palette {
            id: p["id"].as_str().unwrap_or("").into(),
            dark: p["mode"] == "dark",
            bg: hex(&p["bg"]), surface: hex(&p["surface"]), fg: hex(&p["fg"]), muted: hex(&p["muted"]), accent: hex(&p["accent"]), accent_fg: hex(&p["accent_fg"]),
            pc: hex(&p["m3e"]["pc"]), on_pc: hex(&p["m3e"]["on_pc"]), sc: hex(&p["m3e"]["sc"]), on_sc: hex(&p["m3e"]["on_sc"]), s1: hex(&p["m3e"]["s1"]), s2: hex(&p["m3e"]["s2"]), s3: hex(&p["m3e"]["s3"]),
        }).collect()
    });
    &ALL
}

pub fn glass(key: &str) -> f32 {
    TOKENS["glass"][key].as_f64().unwrap_or(0.0) as f32
}

pub fn motion(key: &str) -> f32 {
    MOTION[key].as_f64().unwrap_or(0.0) as f32
}

/// The CSS `cubic-bezier()` named in motion.json, or one of M3 Expressive's springs, at time `x` (0..1).
pub fn ease(key: &str, x: f32) -> f32 {
    let spring = |zeta: f32, stiffness: f32, seconds: f32| {
        if x >= 1.0 {
            return 1.0;
        }
        let (w, t) = (stiffness.sqrt(), x * seconds);
        let wd = w * (1.0 - zeta * zeta).sqrt();
        1.0 - (-zeta * w * t).exp() * ((wd * t).cos() + zeta * w / wd * (wd * t).sin())
    };
    match key {
        "ex-fast" => return spring(0.6, 800.0, 0.35),
        "ex-def" => return spring(0.8, 380.0, 0.5),
        _ => {}
    }
    let c = |i: usize| MOTION[key][i].as_f64().unwrap_or(0.0) as f32;
    let at = |t: f32, a: f32, b: f32| 3.0 * (1.0 - t) * (1.0 - t) * t * a + 3.0 * (1.0 - t) * t * t * b + t * t * t;
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..20 {
        let mid = (lo + hi) / 2.0;
        if at(mid, c(0), c(2)) < x { lo = mid } else { hi = mid }
    }
    at(lo, c(1), c(3))
}
