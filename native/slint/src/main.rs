//! turbo-slint: feeds the shared frame to ui/app.slint sixty times a second.

use slint::{ComponentHandle, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, Timer, TimerMode, VecModel};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};
use turbo_core::{App, Item as Shared, Rgba, backdrop};

slint::include_modules!();

fn colour(c: Rgba) -> slint::Color {
    let [r, g, b, a] = c.0;
    slint::Color::from_argb_u8(a, r, g, b)
}

fn items(list: &[Shared]) -> ModelRc<crate::Item> {
    ModelRc::new(list.iter().map(|i| {
        let [tl, tr, br, bl] = i.radius.map(|v| v.min(i.rect.w / 2.0).min(i.rect.h / 2.0));
        crate::Item {
            x: i.rect.x, y: i.rect.y, w: i.rect.w, h: i.rect.h,
            tl, tr, br, bl,
            fill: colour(i.fill).into(), ring: i.ring, ring_colour: colour(i.ring_colour),
            text: i.text.as_str().into(), size: i.size, family: i.font.family().into(),
            weight: match (i.font.bold(), i.font.family()) { (false, _) => 400, (true, "Inter") => 600, _ => 700 },
            ink: colour(i.ink), centred: i.centred,
        }
    }).collect::<VecModel<_>>())
}

fn picture(w: u32, h: u32, rgba: &[u8]) -> Image {
    Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(rgba, w, h))
}

fn main() -> Result<(), slint::PlatformError> {
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let mut page = App::default();
    if let Some(id) = arg("--theme") {
        page.set_palette(&id);
    }
    if let Some(n) = arg("--look") {
        n.chars().for_each(|c| page.key(c));
    }
    let app = Rc::new(RefCell::new(page));
    let ui = Main::new()?;

    ui.on_moved({ let a = app.clone(); move |x, y| a.borrow_mut().pointer_moved(x, y) });
    ui.on_left({ let a = app.clone(); move |down, x, y| if down { a.borrow_mut().left_down(x, y) } else { a.borrow_mut().left_up(x, y) } });
    ui.on_right({ let a = app.clone(); move |x, y| a.borrow_mut().right_down(x, y) });
    ui.on_typed({ let a = app.clone(); move |t| t.chars().for_each(|c| a.borrow_mut().key(c)) });

    let start = Instant::now();
    let mut back: Option<(backdrop::Backdrop, [u32; 2])> = None;
    let weak = ui.as_weak();
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_millis(16), move || {
        let Some(ui) = weak.upgrade() else { return };
        let now = start.elapsed().as_secs_f64();
        let mut app = app.borrow_mut();
        let frame = app.frame(now);
        let scale = ui.window().scale_factor();
        let size = [(900.0 * scale).round() as u32, (600.0 * scale).round() as u32];
        if back.as_ref().is_none_or(|b| b.1 != size) {
            back = Some((backdrop::offscreen(size[0], size[1]), size));
        }
        let gpu = &mut back.as_mut().expect("made above").0;
        ui.set_page_image(picture(size[0], size[1], &gpu.page_pixels(&app, frame.card, scale, now as f32)));
        ui.set_page(items(&frame.page));
        match frame.menu_glass.and_then(|g| gpu.menu_pixels(&app, g, scale, now as f32)) {
            Some(([x, y, w, h], px)) => {
                ui.set_menu_x(x as f32 / scale);
                ui.set_menu_y(y as f32 / scale);
                ui.set_menu_w(w as f32 / scale);
                ui.set_menu_h(h as f32 / scale);
                ui.set_menu_image(picture(w, h, &px));
            }
            None => ui.set_menu_image(Image::default()),
        }
        ui.set_menu(items(&frame.menu));
        ui.set_hand(frame.hand);
        if frame.quit {
            let _ = slint::quit_event_loop();
        }
    });
    ui.run()
}
