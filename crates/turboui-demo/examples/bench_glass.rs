//! Times the pieces of one frame: layout, and the software glass the GPUI backend remakes when glass changes.
//! `cargo run --release -p turboui-demo --example bench_glass`
use std::time::Instant;
use turboui_core::{layout, Color, DrawItem, Measurer};
use turboui_demo::{screen, theme_from_arg};

fn main() {
    let theme = theme_from_arg("macos-dark/liquid");
    let m = Measurer::new();
    let node = screen::controls(&theme, 0.0, true);
    let (w, h) = (1000.0, 640.0);
    let t = Instant::now();
    let mut scene = layout(&node, w, h, &m);
    for _ in 0..19 {
        scene = layout(&node, w, h, &m);
    }
    println!("cores: {}", std::thread::available_parallelism().map_or(1, |n| n.get()));
    println!("layout: {:.2} ms per frame", t.elapsed().as_secs_f64() * 1000.0 / 20.0);
    for (i, item) in scene.items.iter().enumerate() {
        if !matches!(item, DrawItem::Glass { .. }) {
            continue;
        }
        let (x, y, gw, gh) = turboui_raster::bbox(item);
        for (scale, label) in [(1.0_f32, "1x"), (2.0, "2x"), (1.0, "2x, moving (half resolution)")] {
            let t = Instant::now();
            let n = 5;
            for _ in 0..n {
                let _ = turboui_raster::glass_patch_at(&scene, i, Color::rgb(0), &m, scale, false);
            }
            println!("glass {gw:.0}x{gh:.0} at {x:.0},{y:.0}, {label}: {:.1} ms", t.elapsed().as_secs_f64() * 1000.0 / n as f64);
        }
    }
}
