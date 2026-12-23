//! The page and its right-click menu. No GPU code here: it only says what is on screen and where the glass goes.

use egui::{Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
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
}

pub fn palettes() -> &'static [Palette] {
    static ALL: LazyLock<Vec<Palette>> = LazyLock::new(|| {
        TOKENS["palettes"].as_array().expect("palettes").iter().map(|p| {
            let c = |k: &str| Color32::from_hex(p[k].as_str().unwrap_or("#ff00ff")).unwrap_or(Color32::MAGENTA);
            Palette {
                id: p["id"].as_str().unwrap_or("").into(),
                dark: p["mode"] == "dark",
                bg: c("bg"), surface: c("surface"), fg: c("fg"), muted: c("muted"), accent: c("accent"), accent_fg: c("accent_fg"),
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

pub fn title() -> &'static str {
    APP["title"].as_str().unwrap_or("Turbo")
}

pub struct State {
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
}

impl State {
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
        State { palette: 0, clear: false, clicks: 0, tint: None, row: 0, menu: None, menu_rect: Rect::NOTHING, card_rect: Rect::NOTHING, frame_ms: 0.0, quit: false }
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
    s.card_rect = Rect::from_center_size(screen.center(), Vec2::new(440.0, 480.0).min(screen.size() - Vec2::splat(32.0)));
    let inner = s.card_rect.shrink(28.0);
    ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
        ui.heading(title());
        ui.colored_label(p.muted, "Right-click anywhere for the menu.");
        ui.horizontal(|ui| {
            let go = egui::Button::new(egui::RichText::new("Click me").color(p.accent_fg)).fill(p.accent);
            if ui.add(go).clicked() {
                s.clicks += 1;
            }
            ui.label(format!("Clicked {} times", s.clicks));
        });
        ui.horizontal(|ui| {
            if ui.selectable_label(!s.clear, "Real glass").clicked() {
                s.clear = false;
            }
            if ui.selectable_label(s.clear, "Clear glass").clicked() {
                s.clear = true;
            }
            if ui.button(if p.dark { "Light" } else { "Dark" }).clicked() {
                s.toggle_mode();
            }
        });
        let mut tint = s.fill();
        if ui.add_enabled(!s.clear, egui::Slider::new(&mut tint, 0.0..=0.9).text("Tint").show_value(false)).changed() {
            s.tint = Some(tint);
        }
        ui.horizontal_wrapped(|ui| {
            for (i, q) in palettes().iter().enumerate().filter(|(_, q)| q.dark == p.dark) {
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(24.0), egui::Sense::click());
                ui.painter().circle_filled(r.center(), 11.0, q.accent);
                if i == s.palette {
                    ui.painter().circle_stroke(r.center(), 13.0, Stroke::new(2.0, p.fg));
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    s.palette = i;
                    s.tint = None;
                }
            }
        });
        ui.separator();
        for (i, row) in words("rows").iter().enumerate() {
            if ui.add_sized([inner.width(), 30.0], egui::Button::selectable(s.row == i, *row)).clicked() {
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
    let Some(at) = s.menu else {
        s.menu_rect = Rect::NOTHING;
        return;
    };
    let p = s.colours();
    style(ui.ctx(), p);
    let items = words("menu");
    let size = Vec2::new(220.0, items.len() as f32 * 36.0 + 20.0);
    let max = ui.ctx().content_rect().max - size - Vec2::splat(8.0);
    s.menu_rect = Rect::from_min_size(at.min(max), size);
    ui.scope_builder(egui::UiBuilder::new().max_rect(s.menu_rect.shrink(10.0)), |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        for (i, item) in items.iter().enumerate() {
            if ui.add_sized([200.0, 32.0], egui::Button::new(*item).frame_when_inactive(false)).clicked() {
                match i {
                    0 => s.next_colour(),
                    1 => s.toggle_mode(),
                    2 => s.clear = !s.clear,
                    3 => *s = State { frame_ms: s.frame_ms, ..State::default() },
                    _ => s.quit = true,
                }
                s.menu = None;
            }
        }
    });
}
