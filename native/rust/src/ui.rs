//! The page and its right-click menu. No GPU code here: it only says what is on screen and where the glass goes.

use egui::emath::TSTransform;
use egui::{Color32, CornerRadius, Id, Pos2, Rect, Shape, Stroke, Vec2};
use serde_json::Value;
use std::sync::LazyLock;

static TOKENS: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../shared/tokens.json")).expect("tokens.json"));
static APP: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../shared/app.json")).expect("app.json"));

pub struct Palette {
    pub id: String,
    pub dark: bool,
    pub bg: Color32,
    pub surface: Color32,
    pub fg: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub accent_fg: Color32,
    /// M3 Expressive's tonal roles: primary and secondary containers, and three surface steps.
    pub pc: Color32,
    pub on_pc: Color32,
    pub sc: Color32,
    pub on_sc: Color32,
    pub s1: Color32,
    pub s2: Color32,
    pub s3: Color32,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Theme {
    #[default]
    Ours,
    Kit,
    M3e,
}

impl Theme {
    pub const ALL: [Theme; 3] = [Theme::Ours, Theme::Kit, Theme::M3e];
}

pub fn palettes() -> &'static [Palette] {
    static ALL: LazyLock<Vec<Palette>> = LazyLock::new(|| {
        TOKENS["palettes"].as_array().expect("palettes").iter().map(|p| {
            let c = |k: &str| Color32::from_hex(p[k].as_str().unwrap_or("#ff00ff")).unwrap_or(Color32::MAGENTA);
            let m = |k: &str| Color32::from_hex(p["m3e"][k].as_str().unwrap_or("#ff00ff")).unwrap_or(Color32::MAGENTA);
            Palette {
                id: p["id"].as_str().unwrap_or("").into(),
                dark: p["mode"] == "dark",
                bg: c("bg"), surface: c("surface"), fg: c("fg"), muted: c("muted"), accent: c("accent"), accent_fg: c("accent_fg"),
                pc: m("pc"), on_pc: m("on_pc"), sc: m("sc"), on_sc: m("on_sc"), s1: m("s1"), s2: m("s2"), s3: m("s3"),
            }
        }).collect()
    });
    &ALL
}

pub fn glass(key: &str) -> f32 {
    TOKENS["glass"][key].as_f64().unwrap_or(0.0) as f32
}

fn words(key: &str) -> Vec<&'static str> {
    APP[key].as_array().into_iter().flatten().filter_map(Value::as_str).collect()
}

static MOTION: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../shared/motion.json")).expect("motion.json"));

fn motion(key: &str) -> f32 {
    MOTION[key].as_f64().unwrap_or(0.0) as f32
}

/// The CSS `cubic-bezier()` named in motion.json, at time `x` (0..1).
fn ease(key: &str, x: f32) -> f32 {
    // M3 Expressive's spatial springs (damping, stiffness), over 350 ms and 500 ms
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

/// Inter, the face the Liquid theme falls back to where SF Pro does not exist.
pub fn fonts(ctx: &egui::Context) {
    let mut f = egui::FontDefinitions::default();
    for (name, data) in [("inter", &include_bytes!("../../shared/fonts/Inter-Regular.ttf")[..]), ("inter-bold", &include_bytes!("../../shared/fonts/Inter-SemiBold.ttf")[..])] {
        f.font_data.insert(name.into(), egui::FontData::from_static(data).into());
    }
    for (name, data) in [("roboto", &include_bytes!("../../shared/fonts/Roboto-Regular.ttf")[..]), ("roboto-bold", &include_bytes!("../../shared/fonts/Roboto-Bold.ttf")[..])] {
        f.font_data.insert(name.into(), egui::FontData::from_static(data).into());
    }
    f.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "inter".into());
    f.families.insert(egui::FontFamily::Name("bold".into()), vec!["inter-bold".into(), "inter".into()]);
    f.families.insert(egui::FontFamily::Name("m3".into()), vec!["roboto".into()]);
    f.families.insert(egui::FontFamily::Name("m3-bold".into()), vec!["roboto-bold".into()]);
    ctx.set_fonts(f);
}

/// A value that eases to whatever it was last asked to be.
#[derive(Clone, Copy)]
struct Tween { from: f32, to: f32, start: f64 }

fn tween(ui: &egui::Ui, id: Id, to: f32, ms: f32, curve: &str) -> f32 {
    let now = ui.input(|i| i.time);
    let mut t = ui.data(|d| d.get_temp::<Tween>(id)).unwrap_or(Tween { from: to, to, start: now });
    let value = |t: Tween, ms: f32| t.from + (t.to - t.from) * ease(curve, (((now - t.start) * 1000.0) as f32 / ms).clamp(0.0, 1.0));
    if t.to != to {
        t = Tween { from: value(t, ms), to, start: now };
    }
    ui.data_mut(|d| d.insert_temp(id, t));
    value(t, ms)
}

/// Which corners of a segmented group a button keeps round.
#[derive(Clone, Copy, PartialEq)]
enum Place { Alone, First, Middle, Last, Top, Between, Bottom }

/// What one button should look like. Liquid themes: a capsule with a light under the pointer that squeezes on press.
/// M3 Expressive: rounded, squaring off as you hover and press, on its fast spring.
struct Look<'a> { theme: Theme, p: &'a Palette, on: bool, fill: Color32, ink: Color32, width: Option<f32>, place: Place }

fn pill(ui: &mut egui::Ui, id: &str, label: &str, look: Look) -> egui::Response {
    let Look { theme, p, on, fill, ink, width, place } = look;
    let m3 = theme == Theme::M3e;
    let family = if m3 { egui::FontFamily::Name("m3-bold".into()) } else { egui::FontFamily::Proportional };
    let text = ui.painter().layout_no_wrap(label.to_string(), egui::FontId::new(if m3 { 14.0 } else { 15.0 }, family), ink);
    let height = if m3 { if matches!(place, Place::Top | Place::Between | Place::Bottom) { 36.0 } else { 40.0 } } else { 32.0 };
    let pad = if place == Place::Alone { 40.0 } else { 26.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width.unwrap_or(text.size().x + if m3 { pad } else { 32.0 }), height), egui::Sense::click());
    let (down, over) = (resp.is_pointer_button_down_on(), resp.hovered());
    let id = Id::unique(id);
    let (scale, corners) = if m3 {
        let full = height / 2.0;
        let r = tween(ui, id.with("r"), if down { full * 0.36 } else if on { 12.0 } else if over { full * 0.72 } else { full }, 350.0, "ex-fast").clamp(0.0, full);
        let inner = if down { 6.0 } else if on { full } else { 8.0 };
        let inner = tween(ui, id.with("inner"), inner, 350.0, "ex-fast").clamp(0.0, full);
        let c = |v: f32| v.round() as u8;
        let corners = match place {
            Place::Alone => CornerRadius::same(c(r)),
            Place::First => CornerRadius { nw: c(r), sw: c(r), ne: c(inner), se: c(inner) },
            Place::Last => CornerRadius { nw: c(inner), sw: c(inner), ne: c(r), se: c(r) },
            Place::Middle => CornerRadius::same(c(inner)),
            Place::Top => CornerRadius { nw: 16, ne: 16, sw: 4, se: 4 },
            Place::Between => CornerRadius::same(4),
            Place::Bottom => CornerRadius { nw: 4, ne: 4, sw: 16, se: 16 },
        };
        (tween(ui, id.with("press"), if down { 0.95 } else { 1.0 }, 350.0, "ex-fast"), corners)
    } else {
        let s = tween(ui, id.with("press"), if down { motion("press_scale") } else { 1.0 }, motion(if down { "press_ms" } else { "release_ms" }), if down { "ease" } else { "spring" });
        (s, CornerRadius::same(16))
    };
    let glow = tween(ui, id.with("glow"), if down { 1.0 } else if over { 0.55 } else { 0.0 }, motion(if down { "press_ms" } else { "glow_ms" }), "ease");
    let mut shapes: Vec<Shape> = vec![Shape::rect_filled(rect, corners, fill)];
    if glow > 0.001 {
        let layer = if m3 { p.fg.gamma_multiply(0.12 * glow) } else { (if p.dark { Color32::WHITE } else { Color32::BLACK }).gamma_multiply(glow * if p.dark { 0.10 } else { 0.06 }) };
        shapes.push(Shape::rect_filled(rect, corners, layer));
        if let Some(at) = ui.input(|i| i.pointer.hover_pos()).filter(|_| !m3) {
            // the radial light that follows the pointer, clipped to the button
            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(at, Color32::from_white_alpha((70.0 * glow) as u8));
            let n = 32;
            for i in 0..=n {
                let a = i as f32 / n as f32 * std::f32::consts::TAU;
                mesh.colored_vertex((at + Vec2::angled(a) * 46.0).clamp(rect.min + Vec2::new(8.0, 0.0), rect.max - Vec2::new(8.0, 0.0)), Color32::TRANSPARENT);
                if i > 0 {
                    mesh.add_triangle(0, i, i + 1);
                }
            }
            shapes.push(Shape::mesh(mesh));
        }
    }
    shapes.push(Shape::galley(rect.center() - text.size() / 2.0, text, ink));
    let about = TSTransform::new(rect.center().to_vec2() * (1.0 - scale), scale);
    for mut shape in shapes {
        shape.transform(about);
        ui.painter().add(shape);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// M3 Expressive's slider: a thick track in two parts with a gap around a narrow upright handle.
fn m3_slider(ui: &mut egui::Ui, value: &mut f32, max: f32, p: &Palette) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(200.0, 36.0), egui::Sense::click_and_drag());
    let mut changed = false;
    if let Some(at) = resp.interact_pointer_pos() {
        *value = ((at.x - rect.left()) / rect.width()).clamp(0.0, 1.0) * max;
        changed = true;
    }
    let held = resp.is_pointer_button_down_on();
    let half = tween(ui, Id::unique("m3-handle"), if held { 1.2 } else { 2.4 }, 350.0, "ex-fast");
    let x = rect.left() + 6.0 + (rect.width() - 12.0) * (*value / max);
    let track = |a: f32, b: f32, colour, left: u8, right: u8| {
        if b - a > 1.0 {
            ui.painter().rect_filled(Rect::from_x_y_ranges(a..=b, rect.center().y - 8.0..=rect.center().y + 8.0), CornerRadius { nw: left, sw: left, ne: right, se: right }, colour);
        }
    };
    track(rect.left(), x - 7.0, p.accent, 8, 2);
    track(x + 7.0, rect.right(), p.sc, 2, 8);
    ui.painter().rect_filled(Rect::from_center_size(Pos2::new(x, rect.center().y), Vec2::new(half * 2.0, 35.0)), CornerRadius::same(3), p.accent);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    changed
}

pub fn title() -> &'static str {
    APP["title"].as_str().unwrap_or("Turbo")
}

pub struct State {
    pub theme: Theme,
    pub palette: usize,
    pub clear: bool,
    pub clicks: u32,
    pub tint: Option<f32>,
    pub row: usize,
    pub menu: Option<Pos2>,
    pub menu_rect: Rect,
    pub card_rect: Rect,
    pub frame_ms: f32,
    pub quit: bool,
    pub card_alpha: f32,
    /// Where the menu's glass is this frame, after its pop animation.
    pub menu_drawn: Rect,
    pub menu_alpha: f32,
    menu_changed: Option<f64>,
    menu_leaving: bool,
    menu_fresh: bool,
    born: Option<f64>,
}

impl State {
    pub fn open_menu(&mut self, at: Pos2) {
        (self.menu, self.menu_leaving, self.menu_fresh) = (Some(at), false, true);
    }

    pub fn close_menu(&mut self) {
        if self.menu.is_some() && !self.menu_leaving {
            (self.menu_leaving, self.menu_fresh) = (true, true);
        }
    }

    pub fn colours(&self) -> &'static Palette {
        &palettes()[self.palette % palettes().len()]
    }

    /// How much of the surface colour sits in a glass panel.
    pub fn fill(&self) -> f32 {
        if self.clear {
            return glass("clear_fill");
        }
        self.tint.unwrap_or(glass(if self.colours().dark { "fill_dark" } else { "fill_light" }))
    }

    /// The same colour in the other mode: the palettes come in "name" / "name-light" pairs.
    fn toggle_mode(&mut self) {
        let id = &self.colours().id;
        let twin = id.strip_suffix("-light").map(str::to_string).unwrap_or_else(|| format!("{id}-light"));
        if let Some(i) = palettes().iter().position(|p| p.id == twin) {
            self.palette = i;
            self.tint = None;
        }
    }

    fn next_colour(&mut self) {
        let dark = self.colours().dark;
        let n = palettes().len();
        self.palette = (1..=n).map(|i| (self.palette + i) % n).find(|&i| palettes()[i].dark == dark).unwrap_or(0);
    }
}

impl Default for State {
    fn default() -> Self {
        State { theme: Theme::Ours, palette: 0, clear: false, clicks: 0, tint: None, row: 0, menu: None, menu_rect: Rect::NOTHING, card_rect: Rect::NOTHING, frame_ms: 0.0, quit: false, card_alpha: 0.0, menu_drawn: Rect::NOTHING, menu_alpha: 0.0, menu_changed: None, menu_leaving: false, menu_fresh: false, born: None }
    }
}

fn style(ctx: &egui::Context, p: &Palette) {
    let mut v = if p.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    let soft = |a: u8| if p.dark { Color32::from_white_alpha(a) } else { Color32::from_black_alpha(a / 2) };
    v.override_text_color = Some(p.fg);
    v.selection.bg_fill = p.accent;
    v.selection.stroke = Stroke::new(1.0, p.accent_fg);
    for (w, a) in [(&mut v.widgets.inactive, 28), (&mut v.widgets.hovered, 52), (&mut v.widgets.active, 76)] {
        w.bg_fill = soft(a);
        w.weak_bg_fill = soft(a);
        w.bg_stroke = Stroke::NONE;
        w.corner_radius = CornerRadius::same(255);
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, soft(30));
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.button_padding = Vec2::new(16.0, 8.0);
        s.spacing.item_spacing = Vec2::new(10.0, 10.0);
        s.spacing.interact_size.y = 28.0;
        for font in s.text_styles.values_mut() {
            font.size = if font.size > 16.0 { 24.0 } else { 15.0 };
        }
    });
}

pub fn page(ui: &mut egui::Ui, s: &mut State) {
    let p = s.colours();
    style(ui.ctx(), p);
    let screen = ui.ctx().content_rect();
    let now = ui.input(|i| i.time);
    let born = *s.born.get_or_insert(now);
    let k = ease("ease", (((now - born) * 1000.0) as f32 / motion("card_in_ms")).clamp(0.0, 1.0));
    s.card_alpha = k;
    let settled = Rect::from_center_size(screen.center(), Vec2::new(440.0, 524.0).min(screen.size() - Vec2::splat(32.0)));
    let zoom = motion("card_in_scale") + (1.0 - motion("card_in_scale")) * k;
    let rise = Vec2::new(0.0, motion("card_in_y") * (1.0 - k));
    s.card_rect = Rect::from_center_size(settled.center() + rise, settled.size() * zoom);
    let inner = settled.shrink(28.0).translate(rise);
    let soft = |a: f32| (if p.dark { Color32::WHITE } else { Color32::BLACK }).gamma_multiply(if p.dark { a } else { a / 2.0 });
    let theme = s.theme;
    let m3 = theme == Theme::M3e;
    if m3 {
        // M3 Expressive is solid: a tonal card with very round corners and no blur at all
        ui.painter().rect_filled(s.card_rect, CornerRadius::same(32), p.s1.gamma_multiply(k));
    }
    // (off, on) colours of a button
    let tone = |on: bool| match (on, m3) {
        (true, _) => (p.accent, p.accent_fg),
        (false, true) => (p.sc, p.on_sc),
        (false, false) => (soft(0.08), p.fg),
    };
    let look = |on: bool, place: Place, width: Option<f32>| {
        let (fill, ink) = tone(on);
        Look { theme, p, on: on && m3 && place != Place::Alone, fill, ink, width, place }
    };
    ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
        ui.set_opacity(k);
        if m3 {
            for font in ui.style_mut().text_styles.values_mut() {
                font.family = egui::FontFamily::Name("m3".into());
            }
        }
        let bold = egui::FontFamily::Name(if m3 { "m3-bold" } else { "bold" }.into());
        ui.label(egui::RichText::new(title()).family(bold).size(24.0));
        ui.colored_label(p.muted, "Right-click for the menu. Keys 1, 2, 3 switch looks.");
        // which look is showing: a segmented group
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let names = words("themes");
            for (i, name) in names.iter().enumerate() {
                let place = if i == 0 { Place::First } else if i + 1 == names.len() { Place::Last } else { Place::Middle };
                if pill(ui, &format!("theme{i}"), name, look(theme == Theme::ALL[i], place, Some((inner.width() - 4.0) / 3.0))).clicked() {
                    s.theme = Theme::ALL[i];
                }
            }
        });
        ui.horizontal(|ui| {
            let (fill, ink) = tone(true);
            if pill(ui, "go", "Click me", Look { theme, p, on: false, fill, ink, width: None, place: Place::Alone }).clicked() {
                s.clicks += 1;
            }
            ui.label(format!("Clicked {} times", s.clicks));
            if pill(ui, "mode", if p.dark { "Light" } else { "Dark" }, look(false, Place::Alone, None)).clicked() {
                s.toggle_mode();
            }
        });
        if theme == Theme::Ours {
            ui.horizontal(|ui| {
                if pill(ui, "real", "Real glass", look(!s.clear, Place::Alone, None)).clicked() {
                    s.clear = false;
                }
                if pill(ui, "clear", "Clear glass", look(s.clear, Place::Alone, None)).clicked() {
                    s.clear = true;
                }
            });
        }
        let mut tint = s.tint.unwrap_or(s.fill());
        ui.horizontal(|ui| {
            let changed = if m3 {
                m3_slider(ui, &mut tint, 0.9, p)
            } else {
                ui.add_enabled(!s.clear, egui::Slider::new(&mut tint, 0.0..=0.9).show_value(false)).changed()
            };
            ui.label(if theme == Theme::Ours { "Tint" } else { "Slider" });
            if changed {
                s.tint = Some(tint);
            }
        });
        ui.horizontal_wrapped(|ui| {
            let mut chosen = None;
            for (i, q) in palettes().iter().enumerate().filter(|(_, q)| q.dark == p.dark) {
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(24.0), egui::Sense::click());
                let (curve, ms) = if m3 { ("ex-fast", 350.0) } else { ("spring", motion("release_ms")) };
                let grow = tween(ui, Id::unique(("dot", i)), if resp.hovered() { 1.15 } else { 1.0 }, ms, curve);
                ui.painter().circle_filled(r.center(), 11.0 * grow, q.accent);
                if i == s.palette {
                    chosen = Some(r.center());
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    s.palette = i;
                    s.tint = None;
                }
            }
            if let Some(c) = chosen {
                // the ring slides to the chosen colour
                let x = tween(ui, Id::unique("ring-x"), c.x - inner.left(), motion("indicator_ms"), "out_ease");
                ui.painter().circle_stroke(Pos2::new(inner.left() + x, c.y), 13.0, Stroke::new(2.0, p.fg));
            }
        });
        ui.separator();
        // the highlight behind the chosen row slides to it (on M3's spring, or Liquid's ease)
        let top = ui.cursor().top();
        let height = if m3 { 40.0 } else { 32.0 };
        ui.spacing_mut().item_spacing.y = 4.0;
        let step = height + 4.0;
        let (curve, ms) = if m3 { ("ex-def", 500.0) } else { ("out_ease", motion("indicator_ms")) };
        let y = tween(ui, Id::unique("row-y"), s.row as f32 * step, ms, curve);
        let chosen_fill = if m3 { p.pc } else { p.accent };
        ui.painter().rect_filled(Rect::from_min_size(Pos2::new(inner.left(), top + y), Vec2::new(inner.width(), height)), CornerRadius::same((height / 2.0) as u8), chosen_fill);
        for (i, row) in words("rows").iter().enumerate() {
            let ink = if s.row != i { p.fg } else if m3 { p.on_pc } else { p.accent_fg };
            if pill(ui, &format!("row{i}"), row, Look { theme, p, on: false, fill: Color32::TRANSPARENT, ink, width: Some(inner.width()), place: Place::Alone }).clicked() {
                s.row = i;
            }
        }
    });
    if s.frame_ms > 0.0 {
        let at = screen.left_bottom() + Vec2::new(12.0, -10.0);
        ui.painter().text(at, egui::Align2::LEFT_BOTTOM, format!("{:.1} ms a frame", s.frame_ms), egui::FontId::monospace(13.0), p.fg);
    }
}

pub fn menu(ui: &mut egui::Ui, s: &mut State) {
    s.menu_alpha = 0.0;
    let Some(at) = s.menu else {
        s.menu_rect = Rect::NOTHING;
        return;
    };
    let now = ui.input(|i| i.time);
    if s.menu_fresh {
        s.menu_fresh = false;
        s.menu_changed = Some(now);
    }
    let ms = ((now - s.menu_changed.unwrap_or(now - 10.0)) * 1000.0) as f32;
    let p = s.colours();
    style(ui.ctx(), p);
    let m3 = s.theme == Theme::M3e;
    let mut items = vec!["Next look"];
    items.extend(words("menu"));
    let size = Vec2::new(220.0, items.len() as f32 * if m3 { 38.0 } else { 36.0 } + 16.0);
    let max = ui.ctx().content_rect().max - size - Vec2::splat(8.0);
    let full = Rect::from_min_size(at.min(max), size);
    s.menu_rect = full;
    // Liquid's lg-menu: 0.6 -> 1.012 at 70% -> 1, visible by 30%. M3's ex-menu-in: unfolds downwards on the default spring.
    let (zoom, tall, alpha) = if s.menu_leaving {
        let t = (ms / motion("menu_out_ms")).clamp(0.0, 1.0);
        if t >= 1.0 {
            (s.menu, s.menu_leaving, s.menu_rect) = (None, false, Rect::NOTHING);
            return;
        }
        let z = 1.0 - (1.0 - motion("menu_to_scale")) * t * t;
        (if m3 { 1.0 } else { z }, 1.0, 1.0 - t)
    } else if m3 {
        let k = ease("ex-def", (ms / 500.0).clamp(0.0, 1.0));
        (0.86 + 0.14 * k, 0.5 + 0.5 * k, (ms / 150.0).min(1.0))
    } else {
        let t = (ms / motion("menu_in_ms")).clamp(0.0, 1.0);
        let from = motion("menu_from_scale");
        let zoom = if t < 0.7 { from + (1.012 - from) * ease("out_ease", t / 0.7) } else { 1.012 - 0.012 * ease("out_ease", (t - 0.7) / 0.3) };
        (zoom, 1.0, (t / 0.3).min(1.0))
    };
    // grow out of the corner nearest the pointer
    let origin = full.clamp(at);
    let about = TSTransform::new(origin.to_vec2() * (1.0 - zoom), zoom);
    s.menu_drawn = about * full;
    if tall != 1.0 {
        s.menu_drawn.set_height(full.height() * tall);
    }
    s.menu_alpha = alpha;
    if m3 {
        ui.painter().rect_filled(Rect::from_min_size(full.min, Vec2::new(full.width(), full.height() * tall)), CornerRadius::same(24), p.s3.gamma_multiply(alpha));
    }
    let mut picked = None;
    let theme = s.theme;
    ui.scope_builder(egui::UiBuilder::new().max_rect(full.shrink(8.0)), |ui| {
        ui.set_opacity(alpha);
        ui.spacing_mut().item_spacing.y = if m3 { 2.0 } else { 4.0 };
        for (i, item) in items.iter().enumerate() {
            let place = match i { _ if !m3 => Place::Alone, 0 => Place::Top, _ if i + 1 == items.len() => Place::Bottom, _ => Place::Between };
            let fill = if m3 { p.s2 } else { Color32::TRANSPARENT };
            if pill(ui, &format!("menu{i}"), item, Look { theme, p, on: false, fill, ink: p.fg, width: Some(204.0), place }).clicked() {
                picked = Some(i);
            }
        }
    });
    let layer = ui.layer_id();
    ui.ctx().graphics_mut(|g| g.entry(layer).transform(about));
    if let Some(i) = picked.filter(|_| !s.menu_leaving) {
        match i {
            0 => s.theme = Theme::ALL[(Theme::ALL.iter().position(|t| *t == s.theme).unwrap_or(0) + 1) % 3],
            1 => s.next_colour(),
            2 => s.toggle_mode(),
            3 => s.clear = !s.clear,
            4 => *s = State { theme: s.theme, frame_ms: s.frame_ms, born: s.born, menu: s.menu, menu_rect: s.menu_rect, menu_drawn: s.menu_drawn, menu_alpha: alpha, ..State::default() },
            _ => s.quit = true,
        }
        s.close_menu();
    }
}
