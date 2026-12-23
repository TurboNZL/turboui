//! The page and its right-click menu: state, positions, colours and motion. Coordinates are logical px in a 900 x 600 window.

use crate::{Palette, Rgba, ease, glass, motion, palettes};
use std::collections::HashMap;

pub const WIDTH: f32 = 900.0;
pub const HEIGHT: f32 = 600.0;
pub const LOOKS: [&str; 3] = ["Our glass", "Kit glass", "M3 Expressive"];
pub const ROWS: [&str; 4] = ["Servers", "Backups", "Mods and plugins", "Network"];
pub const MENU: [&str; 6] = ["Next look", "Next colour", "Light / dark", "Clear / real glass", "Reset", "Quit"];

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Theme {
    #[default]
    Ours,
    Kit,
    M3e,
}
impl Theme {
    pub const ALL: [Theme; 3] = [Theme::Ours, Theme::Kit, Theme::M3e];
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Font { Regular, Bold, Roboto, RobotoBold }
impl Font {
    pub fn family(self) -> &'static str {
        match self { Font::Regular | Font::Bold => "Inter", _ => "Roboto" }
    }
    pub fn bold(self) -> bool {
        matches!(self, Font::Bold | Font::RobotoBold)
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect { Rect { x, y, w, h } }
    pub fn has(&self, x: f32, y: f32) -> bool { x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h }
    /// Scaled by `k` about the point `(ox, oy)`.
    fn about(&self, ox: f32, oy: f32, k: f32) -> Rect { Rect::new(ox + (self.x - ox) * k, oy + (self.y - oy) * k, self.w * k, self.h * k) }
}

/// One thing to draw: a filled rounded box, with an optional ring and a line of text centred vertically in it.
#[derive(Clone, Debug)]
pub struct Item {
    pub rect: Rect,
    /// top-left, top-right, bottom-right, bottom-left
    pub radius: [f32; 4],
    pub fill: Rgba,
    pub ring: f32,
    pub ring_colour: Rgba,
    pub text: String,
    pub size: f32,
    pub font: Font,
    pub ink: Rgba,
    pub centred: bool,
}

/// A glass panel for [`crate::backdrop`] to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glass { pub rect: Rect, pub radius: f32, pub opacity: f32 }

/// What to draw this frame, in order: backdrop with `card` glass, `page`, then `menu_glass`, then `menu`.
#[derive(Default)]
pub struct Frame {
    pub card: Option<Glass>,
    pub page: Vec<Item>,
    pub menu_glass: Option<Glass>,
    pub menu: Vec<Item>,
    /// show a pointing hand rather than the arrow
    pub hand: bool,
    pub quit: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Id { Look(usize), Click, Mode, Real, Clear, Slider, Dot(usize), Row(usize), Menu(usize), RowMark, Ring }

#[derive(Clone, Copy)]
struct Tween { from: f32, to: f32, start: f64 }

pub struct App {
    pub theme: Theme,
    pub palette: usize,
    pub clear: bool,
    pub clicks: u32,
    pub tint: Option<f32>,
    pub row: usize,
    /// shown bottom left when above zero
    pub frame_ms: f32,
    menu: Option<(f32, f32)>,
    menu_at: f64,
    menu_leaving: bool,
    pointer: (f32, f32),
    down: Option<Id>,
    quit: bool,
    born: Option<f64>,
    last: Option<f64>,
    now: f64,
    tweens: HashMap<(Id, u8), Tween>,
    /// what can be clicked, as last drawn; later entries are on top
    hits: Vec<(Rect, Id)>,
    menu_rect: Rect,
}

impl Default for App {
    fn default() -> App {
        App { theme: Theme::Ours, palette: 0, clear: false, clicks: 0, tint: None, row: 0, frame_ms: 0.0, menu: None, menu_at: 0.0, menu_leaving: false, pointer: (-1.0, -1.0), down: None, quit: false, born: None, last: None, now: 0.0, tweens: HashMap::new(), hits: Vec::new(), menu_rect: Rect::default() }
    }
}

const CARD: Rect = Rect::new(230.0, 38.0, 440.0, 524.0);
const LEFT: f32 = 258.0;
const INNER: f32 = 384.0;
const SLIDER: Rect = Rect::new(LEFT, 278.0, 300.0, 36.0);
const TINT_MAX: f32 = 0.9;

impl App {
    pub fn colours(&self) -> &'static Palette {
        &palettes()[self.palette % palettes().len()]
    }

    pub fn set_palette(&mut self, id: &str) {
        self.palette = palettes().iter().position(|p| p.id == id).unwrap_or(self.palette);
    }

    /// How much of the surface colour sits in a glass panel.
    pub fn fill(&self) -> f32 {
        if self.clear {
            return glass("clear_fill");
        }
        self.tint.unwrap_or(glass(if self.colours().dark { "fill_dark" } else { "fill_light" }))
    }

    pub fn pointer_moved(&mut self, x: f32, y: f32) {
        self.pointer = (x, y);
        if self.down == Some(Id::Slider) {
            self.slide(x);
        }
    }

    pub fn left_down(&mut self, x: f32, y: f32) {
        self.pointer = (x, y);
        if self.menu.is_some() && !self.menu_leaving && !self.menu_rect.has(x, y) {
            return self.close_menu(); // a click outside only closes the menu
        }
        self.down = self.hit(x, y);
        if self.down == Some(Id::Slider) {
            self.slide(x);
        }
    }

    pub fn left_up(&mut self, x: f32, y: f32) {
        self.pointer = (x, y);
        if let Some(id) = self.down.take()
            && self.hit(x, y) == Some(id)
        {
            self.act(id);
        }
    }

    pub fn right_down(&mut self, x: f32, y: f32) {
        self.pointer = (x, y);
        (self.menu, self.menu_at, self.menu_leaving) = (Some((x, y)), self.now, false);
        self.tweens.retain(|(id, _), _| !matches!(id, Id::Menu(_)));
    }

    /// `1`, `2`, `3` switch looks; `\x1b` closes the menu.
    pub fn key(&mut self, c: char) {
        match c {
            '1' | '2' | '3' => self.theme = Theme::ALL[c as usize - '1' as usize],
            '\x1b' => self.close_menu(),
            _ => {}
        }
    }

    pub fn close_menu(&mut self) {
        if self.menu.is_some() && !self.menu_leaving {
            (self.menu_leaving, self.menu_at) = (true, self.now);
        }
    }

    fn slide(&mut self, x: f32) {
        if !(self.clear && self.theme == Theme::Ours) {
            self.tint = Some(((x - SLIDER.x) / SLIDER.w).clamp(0.0, 1.0) * TINT_MAX);
        }
    }

    fn hit(&self, x: f32, y: f32) -> Option<Id> {
        self.hits.iter().rev().find(|(r, _)| r.has(x, y)).map(|h| h.1)
    }

    fn toggle_mode(&mut self) {
        let id = &self.colours().id;
        let twin = id.strip_suffix("-light").map(str::to_string).unwrap_or_else(|| format!("{id}-light"));
        if let Some(i) = palettes().iter().position(|p| p.id == twin) {
            (self.palette, self.tint) = (i, None);
        }
    }

    fn next_colour(&mut self) {
        let dark = self.colours().dark;
        let n = palettes().len();
        self.palette = (1..=n).map(|i| (self.palette + i) % n).find(|&i| palettes()[i].dark == dark).unwrap_or(0);
        self.tint = None;
    }

    fn act(&mut self, id: Id) {
        match id {
            Id::Look(i) => self.theme = Theme::ALL[i],
            Id::Click => self.clicks += 1,
            Id::Mode => self.toggle_mode(),
            Id::Real => self.clear = false,
            Id::Clear => self.clear = true,
            Id::Dot(i) => (self.palette, self.tint) = (i, None),
            Id::Row(i) => self.row = i,
            Id::Menu(i) => {
                if self.menu_leaving {
                    return;
                }
                match i {
                    0 => self.theme = Theme::ALL[(Theme::ALL.iter().position(|t| *t == self.theme).unwrap_or(0) + 1) % 3],
                    1 => self.next_colour(),
                    2 => self.toggle_mode(),
                    3 => self.clear = !self.clear,
                    4 => (self.palette, self.clear, self.clicks, self.tint, self.row) = (0, false, 0, None, 0),
                    _ => self.quit = true,
                }
                self.close_menu();
            }
            Id::Slider | Id::RowMark | Id::Ring => {}
        }
    }

    /// A value that eases towards whatever it was last asked to be.
    fn tween(&mut self, id: Id, slot: u8, to: f32, ms: f32, curve: &str) -> f32 {
        let now = self.now;
        let t = self.tweens.entry((id, slot)).or_insert(Tween { from: to, to, start: now });
        let value = |t: Tween| t.from + (t.to - t.from) * ease(curve, (((now - t.start) * 1000.0) as f32 / ms).clamp(0.0, 1.0));
        if t.to != to {
            *t = Tween { from: value(*t), to, start: now };
        }
        value(*t)
    }

    /// A button: a capsule that squeezes on press (Liquid), or one that squares off on a spring (M3 Expressive).
    #[allow(clippy::too_many_arguments)]
    fn button(&mut self, out: &mut Vec<Item>, id: Id, rect: Rect, label: &str, fill: Rgba, ink: Rgba, on: bool, group: Option<[bool; 4]>, centred: bool) {
        let p = self.colours();
        let m3 = self.theme == Theme::M3e;
        let over = self.hits_pointer(id, rect);
        let down = self.down == Some(id) && over;
        let full = rect.h / 2.0;
        let (scale, radius) = if m3 {
            let r = self.tween(id, 0, if down { full * 0.36 } else if on { 12.0 } else if over { full * 0.72 } else { full }, 350.0, "ex-fast").clamp(0.0, full);
            // `group` says which corners face a neighbour in a segmented group; those stay small until chosen
            let inner = self.tween(id, 1, if down { 6.0 } else if on { full } else { 6.0 }, 350.0, "ex-fast").clamp(0.0, full);
            let radius = match group {
                Some(inside) => inside.map(|i| if i { inner } else { r.max(full * 0.9) }),
                None => [r; 4],
            };
            (self.tween(id, 2, if down { 0.95 } else { 1.0 }, 350.0, "ex-fast"), radius)
        } else {
            let s = self.tween(id, 2, if down { motion("press_scale") } else { 1.0 }, motion(if down { "press_ms" } else { "release_ms" }), if down { "ease" } else { "spring" });
            (s, [16f32.min(full); 4])
        };
        let glow = self.tween(id, 3, if down { 1.0 } else if over { 0.55 } else { 0.0 }, motion(if down { "press_ms" } else { "glow_ms" }), "ease");
        let shown = rect.about(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0, scale);
        let layer = if m3 { p.fg.a(0.12 * glow) } else if p.dark { Rgba::WHITE.a(0.12 * glow) } else { Rgba::BLACK.a(0.07 * glow) };
        let font = if m3 { Font::RobotoBold } else { Font::Regular };
        let base = Item { rect: shown, radius, fill, ring: 0.0, ring_colour: Rgba::CLEAR, text: String::new(), size: 0.0, font, ink, centred };
        out.push(base.clone());
        if layer.0[3] > 0 {
            out.push(Item { fill: layer, ..base.clone() });
        }
        let pad = if centred { 0.0 } else { 16.0 * scale };
        out.push(Item { rect: Rect::new(shown.x + pad, shown.y, shown.w - pad, shown.h), fill: Rgba::CLEAR, text: label.into(), size: if m3 { 14.0 } else { 15.0 } * scale, ..base });
        self.hits.push((rect, id));
    }

    fn hits_pointer(&self, id: Id, rect: Rect) -> bool {
        let (x, y) = self.pointer;
        rect.has(x, y) && (matches!(id, Id::Menu(_)) || self.menu.is_none() || !self.menu_rect.has(x, y))
    }

    /// Lays out the frame at time `now` (seconds).
    pub fn frame(&mut self, now: f64) -> Frame {
        self.now = now;
        if let Some(last) = self.last.replace(now).filter(|last| now - last < 1.0) {
            let ms = ((now - last) * 1000.0) as f32;
            self.frame_ms = if self.frame_ms == 0.0 { ms } else { self.frame_ms * 0.95 + ms * 0.05 };
        }
        self.hits.clear();
        let p = self.colours();
        let (theme, m3) = (self.theme, self.theme == Theme::M3e);
        let born = *self.born.get_or_insert(now);
        let k = ease("ease", (((now - born) * 1000.0) as f32 / motion("card_in_ms")).clamp(0.0, 1.0));
        let zoom = motion("card_in_scale") + (1.0 - motion("card_in_scale")) * k;
        let rise = motion("card_in_y") * (1.0 - k);
        let card = {
            let mut r = CARD.about(450.0, 300.0, zoom);
            r.y += rise;
            r
        };
        let soft = |a: f32| if p.dark { Rgba::WHITE.a(a) } else { Rgba::BLACK.a(a / 2.0) };
        let tone = |on: bool| match (on, m3) {
            (true, _) => (p.accent, p.accent_fg),
            (false, true) => (p.sc, p.on_sc),
            (false, false) => (soft(0.10), p.fg),
        };
        let bold = if m3 { Font::RobotoBold } else { Font::Bold };
        let regular = if m3 { Font::Roboto } else { Font::Regular };
        let plain = |rect: Rect, radius: f32, fill: Rgba| Item { rect, radius: [radius; 4], fill, ring: 0.0, ring_colour: Rgba::CLEAR, text: String::new(), size: 0.0, font: regular, ink: p.fg, centred: false };
        let label = |rect: Rect, text: String, size: f32, font: Font, ink: Rgba| Item { text, size, font, ink, ..plain(rect, 0.0, Rgba::CLEAR) };

        let mut out = Vec::new();
        if m3 {
            out.push(plain(CARD, 32.0, p.s1));
        }
        out.push(label(Rect::new(LEFT, 66.0, INNER, 30.0), "Turbo native test".into(), 24.0, bold, p.fg));
        out.push(label(Rect::new(LEFT, 100.0, INNER, 20.0), "Right-click for the menu. Keys 1, 2, 3 switch looks.".into(), 14.0, regular, p.muted));
        // which look is showing: a segmented group
        for (i, (x, w)) in [(LEFT, 126.0), (LEFT + 128.0, 128.0), (LEFT + 258.0, 126.0)].into_iter().enumerate() {
            let on = theme == Theme::ALL[i];
            let (fill, ink) = tone(on);
            let inside = [i > 0, i < 2, i < 2, i > 0];
            self.button(&mut out, Id::Look(i), Rect::new(x, 128.0, w, 40.0), LOOKS[i], fill, ink, on && m3, Some(inside), true);
        }
        let (fill, ink) = tone(true);
        self.button(&mut out, Id::Click, Rect::new(LEFT, 178.0, 110.0, 40.0), "Click me", fill, ink, false, None, true);
        out.push(label(Rect::new(LEFT + 126.0, 178.0, 150.0, 40.0), format!("Clicked {} times", self.clicks), 15.0, regular, p.fg));
        let (fill, ink) = tone(false);
        self.button(&mut out, Id::Mode, Rect::new(LEFT + INNER - 90.0, 178.0, 90.0, 40.0), if p.dark { "Light" } else { "Dark" }, fill, ink, false, None, true);
        for (id, x, name, on) in [(Id::Real, LEFT, "Real glass", !self.clear), (Id::Clear, LEFT + 126.0, "Clear glass", self.clear)] {
            let (fill, ink) = tone(on);
            let dim = if theme == Theme::Ours { 1.0 } else { 0.55 };
            self.button(&mut out, id, Rect::new(x, 228.0, 120.0, 40.0), name, fill.a(dim), ink.a(dim), false, None, true);
        }
        // the slider
        let value = self.tint.unwrap_or(self.fill()) / TINT_MAX;
        let held = self.down == Some(Id::Slider);
        let mid = SLIDER.y + SLIDER.h / 2.0;
        if m3 {
            let half = self.tween(Id::Slider, 0, if held { 1.2 } else { 2.4 }, 350.0, "ex-fast");
            let x = SLIDER.x + 6.0 + (SLIDER.w - 12.0) * value;
            if x - 7.0 > SLIDER.x + 1.0 {
                out.push(Item { radius: [8.0, 2.0, 2.0, 8.0], ..plain(Rect::new(SLIDER.x, mid - 8.0, x - 7.0 - SLIDER.x, 16.0), 0.0, p.accent) });
            }
            if SLIDER.x + SLIDER.w > x + 8.0 {
                out.push(Item { radius: [2.0, 8.0, 8.0, 2.0], ..plain(Rect::new(x + 7.0, mid - 8.0, SLIDER.x + SLIDER.w - x - 7.0, 16.0), 0.0, p.sc) });
            }
            out.push(plain(Rect::new(x - half, mid - 17.5, half * 2.0, 35.0), half.min(3.0), p.accent));
        } else {
            let grow = self.tween(Id::Slider, 0, if held { 1.25 } else { 1.0 }, motion("release_ms"), "spring");
            let x = SLIDER.x + 10.0 + (SLIDER.w - 20.0) * value;
            out.push(plain(Rect::new(SLIDER.x, mid - 3.0, SLIDER.w, 6.0), 3.0, soft(0.16)));
            out.push(plain(Rect::new(SLIDER.x, mid - 3.0, x - SLIDER.x, 6.0), 3.0, p.accent));
            out.push(plain(Rect::new(x - 10.0 * grow, mid - 10.0 * grow, 20.0 * grow, 20.0 * grow), 10.0 * grow, Rgba::WHITE));
        }
        self.hits.push((SLIDER, Id::Slider));
        out.push(label(Rect::new(LEFT + 314.0, SLIDER.y, 70.0, SLIDER.h), if theme == Theme::Ours { "Tint" } else { "Slider" }.into(), 15.0, regular, p.fg));
        // colour swatches, with a ring that slides to the chosen one
        let mut chosen = 0;
        for (n, (i, q)) in palettes().iter().enumerate().filter(|(_, q)| q.dark == p.dark).enumerate() {
            let r = Rect::new(LEFT + 1.0 + n as f32 * 34.0, 324.0, 24.0, 24.0);
            let over = self.hits_pointer(Id::Dot(i), r);
            let (curve, ms) = if m3 { ("ex-fast", 350.0) } else { ("spring", motion("release_ms")) };
            let grow = self.tween(Id::Dot(i), 0, if over { 1.15 } else { 1.0 }, ms, curve);
            let d = 22.0 * grow;
            out.push(plain(Rect::new(r.x + 12.0 - d / 2.0, r.y + 12.0 - d / 2.0, d, d), d / 2.0, q.accent));
            self.hits.push((r, Id::Dot(i)));
            if i == self.palette {
                chosen = n;
            }
        }
        let ring_x = self.tween(Id::Ring, 0, chosen as f32 * 34.0, motion("indicator_ms"), "out_ease");
        out.push(Item { ring: 2.0, ring_colour: p.fg, ..plain(Rect::new(LEFT + ring_x - 1.0, 322.0, 28.0, 28.0), 14.0, Rgba::CLEAR) });
        out.push(plain(Rect::new(LEFT, 360.0, INNER, 1.0), 0.0, soft(0.14)));
        // the list; the highlight behind the chosen row slides to it
        let (curve, ms) = if m3 { ("ex-def", 500.0) } else { ("out_ease", motion("indicator_ms")) };
        let y = self.tween(Id::RowMark, 0, self.row as f32 * 40.0, ms, curve);
        out.push(plain(Rect::new(LEFT, 370.0 + y, INNER, 36.0), 18.0, if m3 { p.pc } else { p.accent }));
        for (i, row) in ROWS.iter().enumerate() {
            let ink = if self.row != i { p.fg } else if m3 { p.on_pc } else { p.accent_fg };
            self.button(&mut out, Id::Row(i), Rect::new(LEFT, 370.0 + i as f32 * 40.0, INNER, 36.0), row, Rgba::CLEAR, ink, false, None, false);
        }
        if self.frame_ms > 0.0 {
            out.push(label(Rect::new(12.0, 572.0, 260.0, 20.0), format!("{:.1} ms a frame", self.frame_ms), 13.0, regular, p.fg));
        }

        for item in &mut out {
            // the card arrives: everything in it fades, scales and rises with it
            if item.rect.y < 570.0 {
                item.rect = item.rect.about(450.0, 300.0, zoom);
                item.rect.y += rise;
                item.size *= zoom;
                (item.fill, item.ink, item.ring_colour) = (item.fill.a(k), item.ink.a(k), item.ring_colour.a(k));
            }
        }

        let mut frame = Frame { card: (!m3).then_some(Glass { rect: card, radius: glass("card_radius"), opacity: k }), page: out, ..Frame::default() };
        self.menu_frame(&mut frame);
        let (x, y) = self.pointer;
        frame.hand = self.hit(x, y).is_some() && !(self.menu.is_some() && self.menu_rect.has(x, y) && !matches!(self.hit(x, y), Some(Id::Menu(_))));
        frame.quit = self.quit;
        frame
    }

    fn menu_frame(&mut self, frame: &mut Frame) {
        let Some((ax, ay)) = self.menu else {
            self.menu_rect = Rect::default();
            return;
        };
        let ms = ((self.now - self.menu_at) * 1000.0) as f32;
        let p = self.colours();
        let m3 = self.theme == Theme::M3e;
        let h = 16.0 + MENU.len() as f32 * 36.0 + (MENU.len() - 1) as f32 * 2.0;
        let full = Rect::new(ax.min(WIDTH - 228.0), ay.min(HEIGHT - h - 8.0), 220.0, h);
        self.menu_rect = full;
        // Liquid's lg-menu: 0.6 -> 1.012 at 70% -> 1, visible by 30%. M3's ex-menu-in: unfolds on the default spring.
        let (zoom, alpha) = if self.menu_leaving {
            let t = (ms / motion("menu_out_ms")).clamp(0.0, 1.0);
            if t >= 1.0 {
                (self.menu, self.menu_leaving, self.menu_rect) = (None, false, Rect::default());
                return;
            }
            (1.0 - (1.0 - motion("menu_to_scale")) * t * t, 1.0 - t)
        } else if m3 {
            (0.86 + 0.14 * ease("ex-def", (ms / 500.0).clamp(0.0, 1.0)), (ms / 150.0).clamp(0.0, 1.0))
        } else {
            let t = (ms / motion("menu_in_ms")).clamp(0.0, 1.0);
            let from = motion("menu_from_scale");
            let zoom = if t < 0.7 { from + (1.012 - from) * ease("out_ease", t / 0.7) } else { 1.012 - 0.012 * ease("out_ease", (t - 0.7) / 0.3) };
            (zoom, (t / 0.3).min(1.0))
        };
        // grow out of the point nearest the pointer
        let (ox, oy) = (ax.clamp(full.x, full.x + full.w), ay.clamp(full.y, full.y + full.h));
        let radius = if m3 { 24.0 } else { glass("menu_radius") };
        let mut out = Vec::new();
        if m3 {
            out.push(Item { rect: full, radius: [radius; 4], fill: p.s3, ring: 0.0, ring_colour: Rgba::CLEAR, text: String::new(), size: 0.0, font: Font::Roboto, ink: p.fg, centred: false });
        } else {
            frame.menu_glass = Some(Glass { rect: full.about(ox, oy, zoom), radius: radius * zoom, opacity: alpha });
        }
        for (i, name) in MENU.iter().enumerate() {
            let r = Rect::new(full.x + 8.0, full.y + 8.0 + i as f32 * 38.0, 204.0, 36.0);
            let inside = [i > 0, i > 0, i + 1 < MENU.len(), i + 1 < MENU.len()];
            self.button(&mut out, Id::Menu(i), r, name, if m3 { p.s2 } else { Rgba::CLEAR }, p.fg, false, Some(inside).filter(|_| m3), false);
        }
        for item in &mut out {
            item.rect = item.rect.about(ox, oy, zoom);
            item.size *= zoom;
            (item.fill, item.ink) = (item.fill.a(alpha), item.ink.a(alpha));
        }
        frame.menu = out;
    }
}
