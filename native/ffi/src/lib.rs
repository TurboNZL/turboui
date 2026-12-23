//! The shared page behind a C interface, for languages that are not Rust (Blood uses it). One page per thread:
//! send it input, call `turbo_frame`, then read the items and the two glass pictures.

use std::cell::RefCell;
use std::time::Instant;
use turbo_core::{App, Font, Frame, HEIGHT, WIDTH, backdrop};

struct Page {
    app: App,
    frame: Frame,
    start: Instant,
    time: f32,
    scale: f32,
    back: Option<(backdrop::Backdrop, [u32; 2])>,
}

thread_local! {
    static PAGE: RefCell<Page> = RefCell::new(Page { app: App::default(), frame: Frame::default(), start: Instant::now(), time: 0.0, scale: 1.0, back: None });
}

fn page<T>(f: impl FnOnce(&mut Page) -> T) -> T {
    PAGE.with_borrow_mut(f)
}

/// `kind`: 0 pointer moved, 1 left down, 2 left up, 3 right down, 4 key (`code` is its character; 27 is Escape).
#[unsafe(no_mangle)]
pub extern "C" fn turbo_input(kind: u32, x: f32, y: f32, code: u32) {
    page(|p| match kind {
        0 => p.app.pointer_moved(x, y),
        1 => p.app.left_down(x, y),
        2 => p.app.left_up(x, y),
        3 => p.app.right_down(x, y),
        _ => p.app.key(char::from_u32(code).unwrap_or(' ')),
    })
}

/// Lays out a frame. Bit 0 of the result: show the pointing hand; bit 1: quit.
#[unsafe(no_mangle)]
pub extern "C" fn turbo_frame(scale: f32) -> u64 {
    page(|p| {
        let now = p.start.elapsed().as_secs_f64();
        (p.time, p.scale) = (now as f32, if scale > 0.0 { scale } else { 1.0 });
        p.frame = p.app.frame(now);
        u64::from(p.frame.hand) | u64::from(p.frame.quit) << 1
    })
}

/// Items in `layer` (0 page, 1 menu).
#[unsafe(no_mangle)]
pub extern "C" fn turbo_count(layer: u32) -> u64 {
    page(|p| if layer == 0 { p.frame.page.len() } else { p.frame.menu.len() } as u64)
}

const FIELDS: usize = 24;

/// x, y, w, h, four corner radii, fill rgba (0..255), ring width, ring rgba, text size, face (0..3), ink rgba, centred.
///
/// # Safety
/// `out` points to `len` writable floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn turbo_item(layer: u32, index: u64, out: *mut f32, len: u64) -> u64 {
    if out.is_null() || (len as usize) < FIELDS {
        return 0;
    }
    page(|p| {
        let list = if layer == 0 { &p.frame.page } else { &p.frame.menu };
        let Some(i) = list.get(index as usize) else { return 0 };
        let face = match i.font { Font::Regular => 0.0, Font::Bold => 1.0, Font::Roboto => 2.0, Font::RobotoBold => 3.0 };
        let r = i.rect;
        let half = r.w.min(r.h) / 2.0;
        let mut v = vec![r.x, r.y, r.w, r.h];
        v.extend(i.radius.map(|x| x.min(half)));
        v.extend(i.fill.0.map(f32::from));
        v.push(i.ring);
        v.extend(i.ring_colour.0.map(f32::from));
        v.extend([i.size, face]);
        v.extend(i.ink.0.map(f32::from));
        v.push(if i.centred { 1.0 } else { 0.0 });
        // SAFETY: the caller gave at least FIELDS floats.
        unsafe { std::ptr::copy_nonoverlapping(v.as_ptr(), out, FIELDS) };
        v.len() as u64
    })
}

/// The item's text as UTF-8; returns how many bytes were written.
///
/// # Safety
/// `out` points to `len` writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn turbo_text(layer: u32, index: u64, out: *mut u8, len: u64) -> u64 {
    page(|p| {
        let list = if layer == 0 { &p.frame.page } else { &p.frame.menu };
        let Some(i) = list.get(index as usize) else { return 0 };
        let n = i.text.len().min(len as usize);
        // SAFETY: the caller gave `len` bytes and n <= len.
        unsafe { std::ptr::copy_nonoverlapping(i.text.as_ptr(), out, n) };
        n as u64
    })
}

/// The glass as straight-alpha RGBA: `which` 0 is the whole page, 1 the menu (nothing when it is closed).
/// `rect` receives x, y, width, height in logical px, then the picture's width and height in pixels.
///
/// # Safety
/// `out` points to `len` writable bytes and `rect` to `rect_len` writable floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn turbo_image(which: u32, out: *mut u8, len: u64, rect: *mut f32, rect_len: u64) -> u64 {
    page(|p| {
        let size = [(WIDTH * p.scale).round() as u32, (HEIGHT * p.scale).round() as u32];
        if p.back.as_ref().is_none_or(|b| b.1 != size) {
            p.back = Some((backdrop::offscreen(size[0], size[1]), size));
        }
        let back = &mut p.back.as_mut().expect("made above").0;
        let got = if which == 0 {
            Some(([0, 0, size[0], size[1]], back.page_pixels(&p.app, p.frame.card, p.scale, p.time)))
        } else {
            p.frame.menu_glass.and_then(|g| back.menu_pixels(&p.app, g, p.scale, p.time))
        };
        let Some(([x, y, w, h], px)) = got else { return 0 };
        if px.len() > len as usize || rect_len < 6 {
            return 0;
        }
        let r = [x as f32 / p.scale, y as f32 / p.scale, w as f32 / p.scale, h as f32 / p.scale, w as f32, h as f32];
        // SAFETY: both lengths were checked.
        unsafe {
            std::ptr::copy_nonoverlapping(px.as_ptr(), out, px.len());
            std::ptr::copy_nonoverlapping(r.as_ptr(), rect, 6);
        }
        px.len() as u64
    })
}
