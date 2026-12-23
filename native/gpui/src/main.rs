//! turbo-gpui: GPUI draws the shared page. GPUI has no hook for our shader, so the glass is rendered beside it by the
//! shared wgpu code, read back, and shown as a picture under GPUI's own boxes and text.
//! With `--features headless`: `turbo-gpui --png out.png [--look 1|2|3] [--theme PALETTE] [--menu X,Y] [--click X,Y]...`

use gpui_kit::*;
use std::borrow::Cow;
use std::sync::Arc;
use std::time::Instant;
use turbo_core::{App as Page, HEIGHT, Item, Rect, Rgba, WIDTH, backdrop};

fn c(col: Rgba) -> gpui_kit::Rgba {
    rgba(u32::from_be_bytes(col.0))
}

/// Straight-alpha RGBA bytes to a GPUI image, which wants BGRA.
fn to_image(w: u32, h: u32, mut px: Vec<u8>) -> Arc<RenderImage> {
    px.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
    let img = image::RgbaImage::from_raw(w, h, px).expect("image size matches");
    Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(img)]))
}

fn picture(r: Rect, img: Arc<RenderImage>) -> impl IntoElement {
    canvas(|_, _, _| (), move |bounds, _, window, _| {
        let _ = window.paint_image(bounds, bounds, Corners::default(), img, 0, false);
    })
    .absolute()
    .left(px(r.x))
    .top(px(r.y))
    .w(px(r.w))
    .h(px(r.h))
}

fn element(i: &Item) -> Div {
    let r = i.rect;
    let mut d = div().absolute().left(px(r.x)).top(px(r.y)).w(px(r.w)).h(px(r.h));
    let [tl, tr, br, bl] = i.radius.map(|v| px(v.min(r.w / 2.0).min(r.h / 2.0)));
    d = d.rounded_tl(tl).rounded_tr(tr).rounded_br(br).rounded_bl(bl);
    if i.fill.0[3] > 0 {
        d = d.bg(c(i.fill));
    }
    if i.ring > 0.0 {
        d = d.border_2().border_color(c(i.ring_colour));
    }
    if !i.text.is_empty() {
        d = d.flex().items_center().whitespace_nowrap().font_family(i.font.family()).text_size(px(i.size)).line_height(px(i.size * 1.25)).text_color(c(i.ink));
        if i.font.bold() {
            d = d.font_weight(if i.font.family() == "Inter" { FontWeight::SEMIBOLD } else { FontWeight::BOLD });
        }
        if i.centred {
            d = d.justify_center();
        }
        d = d.child(SharedString::from(i.text.clone()));
    }
    d
}

struct View {
    page: Page,
    back: Option<(backdrop::Backdrop, [u32; 2])>,
    images: Vec<Arc<RenderImage>>,
    start: Instant,
    /// set for screenshots, so that a frame is a fixed moment rather than whenever it happens to run
    clock: Option<f64>,
    focus: FocusHandle,
}

impl View {
    fn new(page: Page, clock: Option<f64>, cx: &mut Context<Self>) -> View {
        View { page, back: None, images: Vec::new(), start: Instant::now(), clock, focus: cx.focus_handle() }
    }
}

fn at(p: Point<Pixels>) -> (f32, f32) {
    (f32::from(p.x), f32::from(p.y))
}

impl Render for View {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.focus.is_focused(window) {
            window.focus(&self.focus, cx);
        }
        let now = self.clock.unwrap_or_else(|| self.start.elapsed().as_secs_f64());
        let frame = self.page.frame(now);
        let scale = window.scale_factor();
        let view = window.viewport_size();
        let size = [(f32::from(view.width) * scale).round().max(1.0) as u32, (f32::from(view.height) * scale).round().max(1.0) as u32];
        if self.back.as_ref().is_none_or(|b| b.1 != size) {
            self.back = Some((backdrop::offscreen(size[0], size[1]), size));
        }
        let back = &mut self.back.as_mut().expect("made above").0;
        // a new picture every frame: give the old ones back to GPUI or its atlas only grows
        for old in self.images.drain(..) {
            let _ = window.drop_image(old);
        }
        let time = now as f32;
        let page_img = to_image(size[0], size[1], back.page_pixels(&self.page, frame.card, scale, time));
        let menu_img = frame.menu_glass.and_then(|g| back.menu_pixels(&self.page, g, scale, time)).map(|([x, y, w, h], px)| (Rect::new(x as f32 / scale, y as f32 / scale, w as f32 / scale, h as f32 / scale), to_image(w, h, px)));
        self.images.push(page_img.clone());
        self.images.extend(menu_img.iter().map(|m| m.1.clone()));
        if self.clock.is_none() {
            window.request_animation_frame();
        }
        if frame.quit {
            cx.quit();
        }

        let mut root = div()
            .relative()
            .size_full()
            .track_focus(&self.focus)
            .on_mouse_move(cx.listener(|v, e: &MouseMoveEvent, _, cx| {
                let (x, y) = at(e.position);
                v.page.pointer_moved(x, y);
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(|v, e: &MouseDownEvent, _, cx| {
                let (x, y) = at(e.position);
                v.page.left_down(x, y);
                cx.notify();
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|v, e: &MouseUpEvent, _, cx| {
                let (x, y) = at(e.position);
                v.page.left_up(x, y);
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(|v, e: &MouseDownEvent, _, cx| {
                let (x, y) = at(e.position);
                v.page.right_down(x, y);
                cx.notify();
            }))
            .on_key_down(cx.listener(|v, e: &KeyDownEvent, _, cx| {
                if e.keystroke.key == "escape" {
                    v.page.key('\x1b');
                } else if let Some(t) = &e.keystroke.key_char {
                    t.chars().for_each(|ch| v.page.key(ch));
                }
                cx.notify();
            }));
        root = if frame.hand { root.cursor_pointer() } else { root.cursor_default() };
        root.child(picture(Rect::new(0.0, 0.0, size[0] as f32 / scale, size[1] as f32 / scale), page_img))
            .children(frame.page.iter().map(element))
            .children(menu_img.map(|(r, img)| picture(r, img)))
            .children(frame.menu.iter().map(element))
    }
}

fn add_fonts(cx: &mut gpui_kit::App) {
    let fonts: [&[u8]; 4] = [include_bytes!("../../shared/fonts/Inter-Regular.ttf"), include_bytes!("../../shared/fonts/Inter-SemiBold.ttf"), include_bytes!("../../shared/fonts/Roboto-Regular.ttf"), include_bytes!("../../shared/fonts/Roboto-Bold.ttf")];
    cx.text_system().add_fonts(fonts.map(Cow::Borrowed).to_vec()).expect("bundled fonts load");
}

fn options() -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds { origin: Default::default(), size: gpui_kit::size(px(WIDTH), px(HEIGHT)) })),
        titlebar: Some(TitlebarOptions { title: Some("turbo-gpui".into()), ..Default::default() }),
        is_resizable: false,
        ..Default::default()
    }
}

#[cfg(feature = "headless")]
mod shot {
    use super::*;
    use gpui_kit::test::TestWindowExt as _;

    /// Opens the view offscreen, sends it real GPUI mouse events, and saves what GPUI drew.
    pub fn png(path: &str, page: Page, actions: &[(MouseButton, f32, f32)]) {
        let mut cx = HeadlessAppContext::with_platform(gpui_kit::platform::current_platform(true).text_system(), Arc::new(gpui_kit::assets::Assets), gpui_kit::platform::current_headless_renderer);
        cx.update(gpui_kit::init);
        cx.update(add_fonts);
        let (handle, view) = cx
            .update(|cx| gpui_kit::open_window(WindowOptions { focus: false, show: false, ..options() }, cx, move |_, cx| cx.new(|cx| View::new(page, Some(0.0), cx))))
            .expect("open offscreen window");
        cx.update_window(handle, |_, window, cx| {
            let mut clock = 0.0;
            let mut step = |window: &mut Window, cx: &mut gpui_kit::App, seconds: f64| {
                clock += seconds;
                view.update(cx, |v, cx| {
                    v.clock = Some(clock);
                    cx.notify();
                });
                window.render_frame(cx);
            };
            step(window, cx, 0.0);
            step(window, cx, 5.0);
            for &(button, x, y) in actions {
                let position = point(px(x), px(y));
                window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }), cx);
                window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { position, button, click_count: 1, ..Default::default() }), cx);
                step(window, cx, 0.05);
                window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { position, button, click_count: 1, ..Default::default() }), cx);
                step(window, cx, 0.05);
                step(window, cx, 2.0);
            }
            view.update(cx, |v, _| v.page.frame_ms = 0.0);
            step(window, cx, 5.0);
        })
        .expect("render");
        cx.capture_screenshot(handle).expect("offscreen rendering").save(path).expect("save png");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[allow(unused_mut)]
    let mut page = Page::default();
    #[cfg(feature = "headless")]
    {
        let mut out = None;
        let mut actions = Vec::new();
        for pair in args.chunks(2) {
            let [flag, value] = pair else { continue };
            let xy = || value.split_once(',').map(|(x, y)| (x.parse().unwrap_or(0.0), y.parse().unwrap_or(0.0))).unwrap_or((0.0, 0.0));
            match flag.as_str() {
                "--png" => out = Some(value.clone()),
                "--theme" => page.set_palette(value),
                "--look" => value.chars().for_each(|c| page.key(c)),
                "--menu" => actions.push((MouseButton::Right, xy().0, xy().1)),
                "--click" => actions.push((MouseButton::Left, xy().0, xy().1)),
                _ => {}
            }
        }
        if let Some(path) = out {
            return shot::png(&path, page, &actions);
        }
    }
    let _ = args;
    gpui_kit::application().with_assets(gpui_kit::assets::Assets).run(move |cx| {
        gpui_kit::init(cx);
        add_fonts(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        gpui_kit::open_window(options(), cx, move |_, cx| cx.new(|cx| View::new(page, None, cx))).expect("open window");
        cx.activate(true);
    });
}
