//! The kit's look, for egui: the same data the Compose kit reads (assets/kit, unchanged), and its parts (glass, cards, buttons, the liquid slider) drawn with egui.

use crate::icons;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use egui::epaint::text::VariationCoords;
use egui::text::{LayoutJob, TextFormat};
use egui::{Align2, Color32, Context, CornerRadius, FontFamily, FontId, Id, Mesh, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2, WidgetInfo, Role, pos2, vec2};
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct Palette { pub dark: bool, pub bg: Color32, pub surface: Color32, pub raised: Color32, pub line: Color32, pub fg: Color32, pub muted: Color32, pub accent: Color32, pub accent_ink: Color32, pub top: Color32, pub good: Color32, pub bad: Color32 }

fn hex(s: &str) -> Option<Color32> { let n = u32::from_str_radix(s.strip_prefix('#')?, 16).ok()?; Some(Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)) }
/// a colour, see-through
pub fn see(c: Color32, a: f32) -> Color32 { let [r, g, b, _] = c.to_array(); Color32::from_rgba_unmultiplied(r, g, b, (a.clamp(0.0, 1.0) * 255.0).round() as u8) }
pub fn white(a: f32) -> Color32 { Color32::from_white_alpha((a.clamp(0.0, 1.0) * 255.0).round() as u8) }
pub fn blend(a: Color32, b: Color32, t: f32) -> Color32 { let (a, b) = (a.to_array(), b.to_array()); let m = |i: usize| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8; Color32::from_rgb(m(0), m(1), m(2)) }

impl Palette {
    pub fn all() -> Vec<(String, Palette)> {
        let list: Vec<Value> = serde_json::from_str(include_str!("../assets/kit/palettes.json")).unwrap_or_default();
        list.iter().filter_map(|p| {
            let c = |k: &str| p[k].as_str().and_then(hex);
            Some((p["id"].as_str()?.into(), Palette { dark: p["dark"] == true, bg: c("bg")?, surface: c("surface")?, raised: c("raised")?, line: c("line")?, fg: c("fg")?, muted: c("muted")?, accent: c("accent")?, accent_ink: c("accent-fg")?, top: c("top")?, good: c("good")?, bad: c("bad")? }))
        }).collect()
    }
}

/// The words `looks.json` uses for colours: a name of the palette or #rrggbb, `@0.5` see-through, `/surface` over another, `a|b` dark or light.
fn word(p: &Palette, s: &str) -> Color32 {
    let s = s.split('|').nth(if p.dark { 0 } else { 1 }).unwrap_or(s.split('|').next().unwrap_or(s));
    let (front, behind) = s.split_once('/').map_or((s, None), |(a, b)| (a, Some(word(p, b))));
    let (name, a) = front.split_once('@').map_or((front, 1.0), |(n, a)| (n, a.parse().unwrap_or(1.0)));
    let c = match name { "bg" => p.bg, "surface" => p.surface, "raised" => p.raised, "line" => p.line, "fg" => p.fg, "muted" => p.muted, "accent" => p.accent, "accentInk" => p.accent_ink, "none" => return Color32::TRANSPARENT, _ => hex(name).unwrap_or(Color32::TRANSPARENT) };
    match behind { Some(b) => blend(b, c, a), None => see(c, a) }
}

#[derive(Clone)]
pub struct Look { pub card: f32, pub bar: f32, pub menu: f32, pub field: f32, pub title: f32, pub title_weight: f32, pub card_fill: Color32 }

#[derive(Clone)]
pub struct Kit { pub p: Palette, pub l: Look }
impl Kit {
    pub fn new(palette: &str) -> Kit {
        let all = Palette::all();
        let p = all.iter().find(|x| x.0 == palette).or(all.first()).expect("the kit has colours").1.clone();
        let v: Value = serde_json::from_str(include_str!("../assets/kit/looks.json")).expect("looks.json");
        let l = v["looks"].as_array().and_then(|a| a.iter().find(|l| l["id"] == "liquid")).expect("Liquid Glass").clone();
        let n = |k: &str| l[k].as_f64().unwrap_or(0.0) as f32;
        let c = |k: &str| word(&p, l[k].as_str().unwrap_or("none"));
        let l = Look { card: n("card"), bar: n("bar"), menu: n("menu"), field: n("field"), title: n("titleSize"), title_weight: n("titleWeight"), card_fill: c("cardFill") };
        Kit { p, l }
    }
    pub fn dress(&self, ctx: &Context) {
        let mut v = if self.p.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        v.override_text_color = Some(self.p.fg);
        v.selection.bg_fill = see(self.p.accent, 0.45);
        v.selection.stroke = Stroke::new(1.0, self.p.fg);
        v.text_cursor.stroke = Stroke::new(1.5, self.p.accent);
        v.panel_fill = Color32::TRANSPARENT;
        ctx.set_visuals(v);
        ctx.global_style_mut(|s| {
            s.spacing.scroll = egui::style::ScrollStyle::floating();
            s.spacing.item_spacing = Vec2::ZERO;
            s.interaction.selectable_labels = false;
            s.text_styles.insert(egui::TextStyle::Body, FontId::proportional(14.0));
        });
    }
}

pub fn fonts(ctx: &Context) {
    let mut f = egui::FontDefinitions::default();
    f.font_data.insert("geist".into(), egui::FontData::from_static(include_bytes!("../assets/kit/Geist.ttf")).into());
    // egui's own fonts stay behind it, for letters Geist does not have
    for fam in [FontFamily::Proportional, FontFamily::Monospace] { f.families.entry(fam).or_default().insert(0, "geist".into()); }
    ctx.set_fonts(f);
}

pub fn job(s: &str, size: f32, weight: f32, ink: Color32, wide: f32) -> LayoutJob {
    let mut j = LayoutJob::single_section(s.into(), TextFormat { font_id: FontId::proportional(size), color: ink, coords: VariationCoords::new([(b"wght", weight)]), ..Default::default() });
    j.wrap = egui::text::TextWrapping { max_width: wide, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    j
}
/// One line of text, cut with "…" where there is no room. Returns where it went.
pub fn text(p: &Painter, at: Pos2, anchor: Align2, s: &str, size: f32, weight: f32, ink: Color32, wide: f32) -> Rect {
    let g = p.layout_job(job(s, size, weight, ink, wide));
    let r = anchor.anchor_size(at, g.size());
    p.galley(r.min, g, ink);
    r
}
pub fn wrapped(s: &str, size: f32, weight: f32, ink: Color32, wide: f32) -> LayoutJob { let mut j = job(s, size, weight, ink, wide); j.wrap = egui::text::TextWrapping::wrap_at_width(wide); j }
/// Text over several lines.
pub fn lines(p: &Painter, at: Pos2, s: &str, size: f32, weight: f32, ink: Color32, wide: f32) -> f32 {
    let g = p.layout_job(wrapped(s, size, weight, ink, wide));
    let h = g.size().y;
    p.galley(at, g, ink);
    h
}

// ---- motion

/// Less movement: everything is where it is going at once.
pub static CALM: AtomicBool = AtomicBool::new(false);
pub fn calm() -> bool { CALM.load(Relaxed) }
#[derive(Clone, Copy, Default, Debug)]
pub struct Spring { pub x: f32, pub v: f32 }
impl Spring {
    pub fn at(x: f32) -> Spring { Spring { x, v: 0.0 } }
    /// One picture on. False: it rests. `near`: how close counts as there.
    pub fn step(&mut self, to: f32, (z, k): (f32, f32), dt: f32, near: f32) -> bool {
        if calm() || ((self.x - to).abs() < near && self.v.abs() < near * 20.0) { *self = Spring::at(to); return false; }
        let n = (dt / 0.002).ceil().max(1.0);
        for _ in 0..n as usize { let a = -k * (self.x - to) - 2.0 * z * k.sqrt() * self.v; self.v += a * dt / n; self.x += self.v * dt / n; }
        true
    }
}
pub fn dt(ctx: &Context) -> f32 { ctx.input(|i| i.stable_dt).min(1.0 / 30.0) }
/// Compose's `spring(dampingRatio, stiffness)`, remembered under `id`; asks for more pictures until it rests.
pub fn spring(ctx: &Context, id: Id, to: f32, (z, k): (f32, f32)) -> Spring {
    let dt = dt(ctx);
    let mut s = ctx.data_mut(|d| *d.get_temp_mut_or(id, Spring { x: to, v: 0.0 }));
    if s.step(to, (z, k), dt, 0.0005) { ctx.request_repaint(); }
    ctx.data_mut(|d| d.insert_temp(id, s));
    s
}
/// A straight way there: `into` seconds up, `back` seconds down.
pub fn ease(ctx: &Context, id: Id, on: bool, into: f32, back: f32) -> f32 {
    let dt = dt(ctx);
    let mut x: f32 = ctx.data_mut(|d| *d.get_temp_mut_or(id, if on { 1.0 } else { 0.0 }));
    let to = if on { 1.0 } else { 0.0 };
    if calm() { x = to; }
    if x != to { x = if on { (x + dt / into).min(1.0) } else { (x - dt / back).max(0.0) }; ctx.request_repaint(); }
    ctx.data_mut(|d| d.insert_temp(id, x));
    x
}

// ---- shapes

/// the outline of a rounded box, `out` further out
fn outline(r: Rect, round: f32, out: f32) -> impl Iterator<Item = Pos2> {
    let round = round.min(r.width() / 2.0).min(r.height() / 2.0).max(0.01);
    let n = (4.0 + round.sqrt() * 1.6) as usize;
    let corners = [(pos2(r.right() - round, r.top() + round), -0.25), (pos2(r.right() - round, r.bottom() - round), 0.0), (pos2(r.left() + round, r.bottom() - round), 0.25), (pos2(r.left() + round, r.top() + round), 0.5)];
    corners.into_iter().flat_map(move |(c, turn)| (0..=n).map(move |i| c + (round + out) * Vec2::angled((turn + 0.25 * i as f32 / n as f32) * std::f32::consts::TAU)))
}
/// A thin edge whose colour depends on how far down it is (0 to 1).
pub fn rim(p: &Painter, r: Rect, round: f32, wide: f32, colour: impl Fn(f32) -> Color32) {
    let soft = 1.0 / p.pixels_per_point();
    let mut m = Mesh::default();
    let rings: Vec<Vec<Pos2>> = [soft * 0.5, -soft * 0.5, -wide + soft * 0.5, -wide - soft * 0.5].map(|o| outline(r, round, o).collect()).into();
    let n = rings[0].len();
    for (k, ring) in rings.iter().enumerate() { for q in ring { let c = colour(((q.y - r.top()) / r.height()).clamp(0.0, 1.0)); m.colored_vertex(*q, if k == 0 || k == 3 { Color32::TRANSPARENT } else { c }); } }
    for k in 0..3 { for i in 0..n { let j = (i + 1) % n; let (a, b, c, d) = ((k * n + i) as u32, (k * n + j) as u32, ((k + 1) * n + i) as u32, ((k + 1) * n + j) as u32); m.add_triangle(a, b, c); m.add_triangle(b, d, c); } }
    p.add(Shape::mesh(m));
}
/// Fills a rounded box with a colour that changes from place to place.
pub fn shade(p: &Painter, r: Rect, round: f32, colour: impl Fn(Pos2) -> Color32) {
    const ACROSS: usize = 12;
    let round = round.min(r.width() / 2.0).min(r.height() / 2.0);
    let mut ys = Vec::new();
    for i in 0..=7 { ys.push(round * (1.0 - (i as f32 / 7.0 * std::f32::consts::FRAC_PI_2).cos())); }
    let mid = ((r.height() - 2.0 * round) / 24.0).ceil().clamp(1.0, 8.0) as usize;
    for i in 1..mid { ys.push(round + (r.height() - 2.0 * round) * i as f32 / mid as f32); }
    for i in (0..=7).rev() { ys.push(r.height() - round * (1.0 - (i as f32 / 7.0 * std::f32::consts::FRAC_PI_2).cos())); }
    let mut m = Mesh::default();
    for y in &ys {
        let into = round - y.min(r.height() - y).min(round);
        let cut = round - (round * round - into * into).max(0.0).sqrt();
        for i in 0..=ACROSS { let q = pos2(r.left() + cut + (r.width() - 2.0 * cut) * i as f32 / ACROSS as f32, r.top() + y); m.colored_vertex(q, colour(q)); }
    }
    let w = ACROSS as u32 + 1;
    for y in 0..ys.len() as u32 - 1 { for x in 0..ACROSS as u32 { let a = y * w + x; m.add_triangle(a, a + 1, a + w); m.add_triangle(a + 1, a + w + 1, a + w); } }
    p.add(Shape::mesh(m));
}
fn three(a: f32, b: f32, c: f32, t: f32) -> Color32 { white(if t < 0.5 { a + (b - a) * t * 2.0 } else { b + (c - b) * (t * 2.0 - 1.0) }) }
/// the kit's `sheen`: a slanting shine over a card or button
fn sheen(p: &Painter, r: Rect, round: f32) {
    shade(p, r, round, |q| { let t = ((q.x - r.left()) / r.width() + (q.y - r.top()) / r.height()) / 2.0; white(if t < 0.44 { 0.06 + (0.005 - 0.06) * t / 0.44 } else { 0.005 + (0.03 - 0.005) * (t - 0.44) / 0.56 }) });
}
pub fn card(p: &Painter, k: &Kit, r: Rect, round: f32) {
    p.rect_filled(r, CornerRadius::same(round as u8), k.l.card_fill);
    sheen(p, r, round);
    rim(p, r, round, 1.0, |t| white(0.22 + (0.04 - 0.22) * t));
}

// ---- controls

/// Something that can be pressed, by pointer, keyboard and screen reader alike.
pub fn press(ui: &Ui, r: Rect, id: Id, label: &str) -> Response { named(ui, r, id, label, None, Sense::click()) }
pub fn named(ui: &Ui, r: Rect, id: Id, label: &str, on: Option<bool>, sense: Sense) -> Response {
    let q = ui.interact(r, id, sense);
    let enabled = ui.is_enabled();
    q.widget_info(|| match on { Some(on) => WidgetInfo::selected(Role::Button, enabled, on, label), None => WidgetInfo::labeled(Role::Button, enabled, label) });
    q.on_hover_cursor(egui::CursorIcon::PointingHand)
}
pub fn ring(ui: &Ui, k: &Kit, q: &Response, r: Rect, round: f32) { if q.has_focus() { rim(ui.painter(), r.expand(3.0), round + 3.0, 2.0, |_| k.p.accent); } }
#[derive(Clone, Copy)] struct Lit { at: Pos2, x: f32, down: bool }
/// how far the light under a press has come up, and where it is
fn lit(ui: &Ui, q: &Response) -> (Pos2, f32) {
    let id = q.id.with("lit");
    let down = q.is_pointer_button_down_on();
    let mut l = ui.data_mut(|d| *d.get_temp_mut_or(id, Lit { at: q.rect.center(), x: 0.0, down: false }));
    if down && !l.down { l.at = q.interact_pointer_pos().unwrap_or(q.rect.center()); }
    // a quick tap is seen too
    if !down && l.down && l.x < 0.8 { l.x = 0.8; }
    l.down = down;
    let t = dt(ui.ctx());
    let was = l.x;
    l.x = if down { (l.x + t / 0.09).min(1.0) } else { (l.x - t / 0.42).max(0.0) };
    if was != l.x { ui.ctx().request_repaint(); }
    ui.data_mut(|d| d.insert_temp(id, l));
    (l.at, l.x)
}
/// the light from under the finger on a row or a tile
pub fn glow(ui: &Ui, k: &Kit, q: &Response, r: Rect, round: f32) {
    let (at, g) = lit(ui, q);
    let h = ease(ui.ctx(), q.id.with("hover"), q.hovered(), 0.10, 0.18);
    if h > 0.0 { ui.painter().rect_filled(r, CornerRadius::same(round as u8), white(0.055 * h)); }
    if g > 0.0 { let c = blend(k.p.accent, Color32::WHITE, 0.25); let wide = r.size().max_elem() * (0.35 + 0.65 * g); shade(ui.painter(), r, round, |q| see(c, 0.34 * g * (1.0 - (q - at).length() / wide).max(0.0))); }
}
/// Gives a little under the press and springs back.
pub fn squeeze(ui: &Ui, q: &Response, to: f32) -> f32 { spring(ui.ctx(), q.id.with("squeeze"), if q.is_pointer_button_down_on() { to } else { 1.0 }, (0.55, 600.0)).x }

/// The kit's `glassy`: a control inside a page or a bar, glass in look but without blur.
fn glassy(ui: &Ui, k: &Kit, q: &Response, r: Rect, round: f32, strong: bool) {
    let p = ui.painter();
    if strong { shade(p, r, round, |q| see(k.p.accent, 0.96 - 0.24 * ((q.x - r.left()) / r.width() + (q.y - r.top()) / r.height()) / 2.0)); } else { p.rect_filled(r, CornerRadius::same(round.min(r.height() / 2.0) as u8), see(k.p.surface, 0.50)); }
    sheen(p, r, round);
    let h = ease(ui.ctx(), q.id.with("hover"), q.hovered(), 0.10, 0.18);
    if h > 0.0 { shade(p, r, round, |_| white(0.07 * h)); }
    let (at, g) = lit(ui, q);
    if g > 0.0 {
        let c = if strong { Color32::WHITE } else { blend(k.p.accent, Color32::WHITE, 0.35) };
        let wide = r.size().max_elem() * (0.35 + 0.65 * g);
        shade(p, r, round, |q| { let t = ((q - at).length() / wide).min(1.0); see(c, g * if t < 0.5 { 0.42 + (0.10 - 0.42) * t * 2.0 } else { 0.10 * (2.0 - t * 2.0) }) });
    }
    rim(p, r, round, 1.0, |t| three(0.30, 0.07, 0.16, t));
}
/// A round key with an icon. `bare`: no glass of its own.
pub fn key(ui: &Ui, k: &Kit, middle: Pos2, size: f32, icon: &str, label: &str, on: bool, bare: bool) -> Response {
    let r = Rect::from_center_size(middle, Vec2::splat(size));
    let q = press(ui, r, ui.scope_id().with(("key", label)), label);
    let s = squeeze(ui, &q, 0.88);
    let r = Rect::from_center_size(middle, Vec2::splat(size * s));
    if !bare { glassy(ui, k, &q, r, size, on); } else { glow(ui, k, &q, r, size / 2.0 * s); }
    let ink = if on && !bare { k.p.accent_ink } else if on { k.p.accent } else if bare && !q.hovered() { blend(k.p.muted, k.p.fg, 0.35) } else { k.p.fg };
    icons::draw(ui.painter(), icon, Rect::from_center_size(middle, Vec2::splat(size * 0.46 * s)), ink);
    ring(ui, k, &q, r, size / 2.0);
    q
}
/// A button with words. `at`: its left end. Returns its right end too.
pub fn button(ui: &Ui, k: &Kit, at: Pos2, label: &str, icon: Option<&str>, strong: bool) -> (Response, f32) {
    let ink = if strong { k.p.accent_ink } else { k.p.fg };
    let g = ui.painter().layout_job(job(label, 14.0, 600.0, ink, 400.0));
    let left = 20.0 + if icon.is_some() { 24.0 } else { 0.0 };
    let wide = left + g.size().x + 20.0;
    let r = Rect::from_min_size(at, vec2(wide, 44.0));
    let q = press(ui, r, ui.scope_id().with(("button", label)), label);
    let s = squeeze(ui, &q, 0.93);
    let r = Rect::from_center_size(r.center(), r.size() * s);
    glassy(ui, k, &q, r, 100.0, strong);
    if let Some(i) = icon { icons::draw(ui.painter(), i, Rect::from_center_size(pos2(r.left() + 28.0 * s, r.center().y), Vec2::splat(17.0 * s)), ink); }
    ui.painter().galley(pos2(r.left() + left * s, r.center().y - g.size().y / 2.0), g, ink);
    ring(ui, k, &q, r, 22.0);
    (q, at.x + wide)
}

// ---- glass

/// A pane of real glass: drawn by glass.rs between the page and what egui draws on top. In points.
#[derive(Clone, Copy, Debug)]
pub struct Pane { pub rect: Rect, pub round: f32, pub fill: Color32, pub alpha: f32, pub thick: bool, /** how deep its edge bends what is behind it, and how much */ pub bend: [f32; 2], pub rim: f32, /** a light under a press: where (x) and how strong */ pub lit: [f32; 2] }
/// The dock's lens. `row`: the dock's own glass as it is seen through it.
#[derive(Clone, Copy, Debug)]
pub struct Lens { pub rect: Rect, pub press: f32, pub alpha: f32, pub row: Pane }
/// One soft patch of colour; its place and its size as a part of the window.
#[derive(Clone, Copy, Debug, Default)]
pub struct Patch { pub at: [f32; 2], pub spread: f32, pub weight: f32, pub ink: [f32; 3] }
/// One line of a song's words: `blur` 0 to 2, `strong` and `white` 0 to 1.
#[derive(Clone, Copy, Debug)]
pub struct Verse { pub rect: Rect, pub blur: f32, pub strong: f32, pub white: f32 }
/// The full-screen player's background and words. `key` changes when the words have to be drawn again; `size`: of their letters; `fade`: gone, whole, whole, gone, from the top down.
#[derive(Clone, Debug, Default)]
pub struct Full { pub veil: f32, pub patches: [Patch; 6], pub lines: Vec<Verse>, pub fade: [f32; 4], pub size: f32, pub key: u64 }
/// The slider's thumb while it is held.
#[derive(Clone, Copy, Debug)]
pub struct Drop { pub rect: Rect, pub press: f32 }
/// What the painter of the glass has to know about this picture.
pub struct Glass { pub panes: Vec<Pane>, pub drop: Option<Drop>, pub goo: Option<GooShape>, pub lens: Option<Lens>, pub full: Option<Full>, /** how much of what is added now is seen */ pub dim: f32 }
impl Default for Glass { fn default() -> Glass { Glass { panes: Vec::new(), drop: None, goo: None, lens: None, full: None, dim: 1.0 } } }
#[derive(Clone, Copy, Debug)]
pub struct GooShape { pub body: crate::goo::Blob, pub menu: crate::goo::Blob, pub neck: [f32; 3], pub fill: Color32 }
impl Glass {
    pub fn bar(&mut self, k: &Kit, rect: Rect, round: f32) { self.panes.push(Pane { rect, round, fill: see(k.p.surface, 0.40), alpha: self.dim, thick: false, bend: [24.0, 32.0], rim: 1.0, lit: [0.0; 2] }); }
    pub fn sheet(&mut self, k: &Kit, rect: Rect, round: f32, alpha: f32) { self.panes.push(Pane { rect, round, fill: see(k.p.surface, 0.60), alpha: alpha * self.dim, thick: true, bend: [24.0, 32.0], rim: 1.0, lit: [0.0; 2] }); }
}

/// what moved: the value now, and whether it was let go
pub struct Slid { pub value: f32, pub done: bool }
/// What a slider hears: pointer, arrows and screen reader. Also whether the pointer holds it.
#[allow(clippy::too_many_arguments)]
fn slide(ui: &Ui, r: Rect, id: Id, value: f32, label: &str, says: &dyn Fn(f32) -> String, notch: f32, upright: bool) -> (Response, bool, Option<Slid>) {
    let long = if upright { r.height() } else { r.width() };
    let q = ui.interact(r, id, Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let enabled = ui.is_enabled();
    q.widget_info(|| WidgetInfo { value: Some(value as f64), current_text_value: Some(says(value)), ..WidgetInfo::labeled(Role::Slider, enabled, label) });
    ui.ctx().accesskit_node_builder(id, |b| { b.set_min_numeric_value(0.0); b.set_max_numeric_value(1.0); b.set_numeric_value_step(notch as f64); b.add_action(egui::accesskit::Action::Increment); b.add_action(egui::accesskit::Action::Decrement); });
    let held = q.is_pointer_button_down_on() || q.dragged();
    let mut out = None;
    let of = |p: Pos2| (if upright { (r.bottom() - p.y) / long } else { (p.x - r.left()) / long }).clamp(0.0, 1.0);
    if let Some(p) = q.interact_pointer_pos() { if held { out = Some(Slid { value: of(p), done: false }); } if q.drag_stopped() || q.clicked() { out = Some(Slid { value: of(p), done: true }); } }
    if q.has_focus() {
        // the arrows are the slider's while it has the focus
        ui.memory_mut(|m| m.set_focus_lock_filter(id, egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() }));
        use egui::Key::*;
        let by = ui.input(|i| { let n = |k| i.num_presses(k) as f32; n(ArrowRight) + n(ArrowUp) - n(ArrowLeft) - n(ArrowDown) + (i.num_accesskit_action_requests(id, egui::accesskit::Action::Increment) as f32 - i.num_accesskit_action_requests(id, egui::accesskit::Action::Decrement) as f32) });
        if by != 0.0 { out = Some(Slid { value: (value + by * notch).clamp(0.0, 1.0), done: true }); }
    }
    (q, held, out)
}
/// A thin line without a thumb, for the full-screen player: it thickens a little under the pointer.
#[allow(clippy::too_many_arguments)]
pub fn thin(ui: &Ui, k: &Kit, r: Rect, id: Id, value: f32, label: &str, says: &dyn Fn(f32) -> String, notch: f32) -> Option<Slid> {
    let (q, held, out) = slide(ui, r, id, value, label, says, notch, false);
    let x = out.as_ref().map_or(value, |s| s.value).clamp(0.0, 1.0);
    let more = spring(ui.ctx(), id.with("thick"), if held || q.hovered() { 1.0 } else { 0.0 }, (0.7, 500.0)).x;
    let high = 5.0 + 4.0 * more;
    let all = Rect::from_center_size(r.center(), vec2(r.width(), high));
    let p = ui.painter();
    let round = CornerRadius::same((high / 2.0).round() as u8);
    p.rect_filled(all, round, see(k.p.fg, 0.28));
    // cut off straight at the end, as the line it is
    p.with_clip_rect(Rect::from_min_max(all.min, pos2(all.left() + all.width() * x, all.bottom())).intersect(ui.clip_rect())).rect_filled(all, round, see(k.p.fg, 0.92));
    ring(ui, k, &q, all, high / 2.0);
    out
}
/// The kit's liquid slider: a capsule that turns into a lens while it is held. A press anywhere on it takes the thumb along. `says`: the value in words.
#[allow(clippy::too_many_arguments)]
pub fn slider(ui: &Ui, k: &Kit, glass: &mut Glass, r: Rect, id: Id, value: f32, label: &str, says: &dyn Fn(f32) -> String, notch: f32, upright: bool) -> Option<Slid> {
    let long = if upright { r.height() } else { r.width() };
    let (q, held, out) = slide(ui, r, id, value, label, says, notch, upright);
    let shown = out.as_ref().map_or(value, |s| s.value);
    let ctx = ui.ctx();
    // the small steps of a song that plays are taken at once: moving softly between them would redraw all the time
    if !held { ctx.data_mut(|d| { let s = d.get_temp_mut_or(id.with("at"), Spring { x: shown, v: 0.0 }); if (s.x - shown).abs() < 0.004 { *s = Spring { x: shown, v: 0.0 }; } }); }
    let at = spring(ctx, id.with("at"), shown, (1.0, 1000.0));
    let press = spring(ctx, id.with("press"), if held { 1.0 } else { 0.0 }, (1.0, 1000.0)).x.clamp(0.0, 1.0);
    let big = if held { 1.5 } else { 1.0 };
    let (sx, sy) = (spring(ctx, id.with("sx"), big, (0.6, 250.0)).x, spring(ctx, id.with("sy"), big, (0.7, 250.0)).x);
    let speed = spring(ctx, id.with("speed"), if held { at.v } else { 0.0 }, (0.5, 300.0)).x / 10.0;
    let (sx, sy) = (sx / (1.0 - (speed * 0.75).clamp(-0.2, 0.2)), sy * (1.0 - (speed * 0.25).clamp(-0.2, 0.2)));
    let p = ui.painter();
    let x = at.x.clamp(0.0, 1.0);
    let track = |a: f32, b: f32| if upright { Rect::from_min_max(pos2(r.center().x - 3.0, r.bottom() - b * long), pos2(r.center().x + 3.0, r.bottom() - a * long)) } else { Rect::from_min_max(pos2(r.left() + a * long, r.center().y - 3.0), pos2(r.left() + b * long, r.center().y + 3.0)) };
    p.rect_filled(track(0.0, 1.0), 3, see(Color32::from_rgb(0x78, 0x78, 0x80), 0.36));
    p.rect_filled(track(0.0, x), 3, k.p.accent);
    let (w, h) = (40.0, 24.0);
    let along = (x * long).clamp(w / 4.0, (long - w / 4.0).max(w / 4.0));
    let (middle, size) = if upright { (pos2(r.center().x, r.bottom() - along), vec2(h * sy, w * sx)) } else { (pos2(r.left() + along, r.center().y), vec2(w * sx, h * sy)) };
    let t = Rect::from_center_size(middle, size);
    if press > 0.01 { glass.drop = Some(Drop { rect: t, press }); } else {
        for i in 0..4 { p.rect_filled(t.translate(vec2(0.0, 0.5)).expand(i as f32), CornerRadius::same(24), Color32::from_black_alpha(10)); }
        p.rect_filled(t, CornerRadius::same((t.size().min_elem() / 2.0) as u8), Color32::WHITE);
    }
    ring(ui, k, &q, t, t.size().min_elem() / 2.0);
    out
}

/// A field to type in, the kit's `KField` (without the box when `bare`).
pub fn field(ui: &mut Ui, k: &Kit, r: Rect, id: Id, value: &mut String, hint: &str, bare: bool) -> Response {
    let focus = ui.memory(|m| m.has_focus(id));
    if !bare {
        ui.painter().rect_filled(r, CornerRadius::same(k.l.field as u8), see(k.p.raised, 0.5));
        rim(ui.painter(), r, k.l.field, if focus { 2.0 } else { 1.0 }, |_| if focus { k.p.accent } else { white(0.16) });
    }
    let inner = if bare { r } else { r.shrink2(vec2(14.0, 0.0)) };
    let q = ui.put(inner, egui::TextEdit::singleline(value).id(id).hint_text(egui::RichText::new(hint).color(k.p.muted)).font(FontId::proportional(15.0)).frame(egui::Frame::NONE).align(egui::Align2::LEFT_CENTER).desired_width(inner.width()).margin(egui::Margin::ZERO));
    let enabled = ui.is_enabled();
    let now = value.clone();
    q.widget_info(|| WidgetInfo { label: Some(hint.into()), ..WidgetInfo::text_edit(enabled, &now, &now, hint) });
    q
}
