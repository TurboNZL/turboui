//! The page of SPEC.md, built from egui's own widgets.

use egui::{Align2, Color32, CornerRadius, FontFamily, FontId, Margin, Pos2, Rect, Stroke, StrokeKind, Vec2};
use turbo_core::{Rgba, Theme, palettes};

pub const MENU: [&str; 6] = ["Next look", "Next colour", "Light / dark", "Clear / real glass", "Reset", "Quit"];
const NAMED: [&str; 4] = ["Servers", "Backups", "Mods and plugins", "Network"];

fn colour(c: Rgba) -> Color32 {
    let [r, g, b, a] = c.0;
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

pub struct State {
    /// theme, palette, glass and tint: what the shared backdrop needs
    pub look: turbo_core::App,
    pub clicks: u32,
    pub draft: String,
    pub rows: Vec<String>,
    pub selected: usize,
    pub menu: Option<Pos2>,
    pub menu_rect: Rect,
    pub card: Rect,
    pub typing: bool,
    pub quit: bool,
    pub frame_ms: f32,
}

impl State {
    pub fn new() -> State {
        State { look: Default::default(), clicks: 0, draft: String::new(), rows: first_rows(), selected: 0, menu: None, menu_rect: Rect::NOTHING, card: Rect::NOTHING, typing: false, quit: false, frame_ms: 0.0 }
    }

    fn next_colour(&mut self) {
        let dark = self.look.colours().dark;
        let n = palettes().len();
        self.look.palette = (1..=n).map(|i| (self.look.palette + i) % n).find(|&i| palettes()[i].dark == dark).unwrap_or(0);
        self.look.tint = None;
    }

    fn toggle_mode(&mut self) {
        let id = &self.look.colours().id;
        let twin = id.strip_suffix("-light").map(str::to_string).unwrap_or_else(|| format!("{id}-light"));
        self.look.set_palette(&twin);
        self.look.tint = None;
    }

    fn pick(&mut self, item: usize) {
        match item {
            0 => self.look.theme = if self.look.theme == Theme::M3e { Theme::Ours } else { Theme::M3e },
            1 => self.next_colour(),
            2 => self.toggle_mode(),
            3 => self.look.clear = !self.look.clear,
            4 => {
                let theme = self.look.theme;
                *self = State { card: self.card, frame_ms: self.frame_ms, ..State::new() };
                self.look.theme = theme;
            }
            _ => self.quit = true,
        }
        self.menu = None;
    }

    pub fn key(&mut self, escape: bool, text: &str) {
        if escape {
            self.menu = None;
        } else if !self.typing {
            match text {
                "1" => self.look.theme = Theme::Ours,
                "2" => self.look.theme = Theme::M3e,
                _ => {}
            }
        }
    }

    fn add(&mut self) {
        let name = self.draft.trim();
        if !name.is_empty() {
            self.rows.insert(0, name.to_string());
            (self.selected, self.draft) = (0, String::new());
        }
    }
}

fn first_rows() -> Vec<String> {
    (0..1000).map(|i| NAMED.get(i).map_or_else(|| format!("Server {}", i + 1), |n| n.to_string())).collect()
}

pub fn fonts(ctx: &egui::Context) {
    let mut f = egui::FontDefinitions::default();
    for (name, data) in [("inter", &include_bytes!("../../../shared/fonts/Inter-Regular.ttf")[..]), ("inter-bold", include_bytes!("../../../shared/fonts/Inter-SemiBold.ttf")), ("roboto", include_bytes!("../../../shared/fonts/Roboto-Regular.ttf")), ("roboto-bold", include_bytes!("../../../shared/fonts/Roboto-Bold.ttf"))] {
        f.font_data.insert(name.into(), egui::FontData::from_static(data).into());
        f.families.insert(FontFamily::Name(name.into()), vec![name.into()]);
    }
    ctx.set_fonts(f);
}

/// egui has no Material or glass widgets: both looks are its own widgets with their visuals set.
fn style(ctx: &egui::Context, s: &State) {
    let p = s.look.colours();
    let m3 = s.look.theme == Theme::M3e;
    let soft = |a: f32| if p.dark { Color32::from_white_alpha((255.0 * a) as u8) } else { Color32::from_black_alpha((127.0 * a) as u8) };
    let mut v = if p.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.override_text_color = Some(colour(p.fg));
    v.selection.bg_fill = colour(p.accent);
    v.selection.stroke = Stroke::new(1.0, colour(p.accent_fg));
    v.text_cursor.stroke = Stroke::new(2.0, colour(p.accent));
    v.extreme_bg_color = if m3 { colour(p.s3) } else { soft(0.10) };
    v.slider_trailing_fill = true;
    for (w, a) in [(&mut v.widgets.inactive, 0.10), (&mut v.widgets.hovered, 0.18), (&mut v.widgets.active, 0.28)] {
        let fill = if m3 { colour(p.sc.a(1.0)) } else { soft(a) };
        (w.bg_fill, w.weak_bg_fill, w.bg_stroke, w.corner_radius) = (fill, fill, Stroke::NONE, CornerRadius::same(if m3 { 20 } else { 16 }));
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, soft(0.14));
    ctx.set_visuals(v);
    ctx.global_style_mut(|st| {
        st.spacing.button_padding = Vec2::new(16.0, 8.0);
        st.spacing.item_spacing = Vec2::new(8.0, 8.0);
        st.spacing.interact_size.y = 40.0;
        st.interaction.selectable_labels = false;
        let family = FontFamily::Name(if m3 { "roboto" } else { "inter" }.into());
        for font in st.text_styles.values_mut() {
            *font = FontId::new(15.0, family.clone());
        }
    });
}

/// A filled button when `on`, a tonal one otherwise; a hand over it either way.
fn button(ui: &mut egui::Ui, s: &State, label: &str, on: bool, width: f32) -> egui::Response {
    let p = s.look.colours();
    let mut b = egui::Button::new(if on { egui::RichText::new(label).color(colour(p.accent_fg)) } else { egui::RichText::new(label) }).min_size(Vec2::new(width, 40.0));
    if on {
        b = b.fill(colour(p.accent));
    }
    ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn page(ui: &mut egui::Ui, s: &mut State, top_inset: f32) {
    style(ui.ctx(), s);
    let p = s.look.colours();
    let m3 = s.look.theme == Theme::M3e;
    let screen = ui.ctx().content_rect();
    let width = (screen.width() - 16.0).min(440.0);
    s.card = Rect::from_min_max(Pos2::new(screen.center().x - width / 2.0, screen.top() + 16.0 + top_inset), Pos2::new(screen.center().x + width / 2.0, screen.bottom() - 16.0));
    if m3 {
        ui.painter().rect_filled(s.card, CornerRadius::same(32), colour(p.s1));
    }
    let inner = s.card.shrink(20.0);
    ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
        ui.set_clip_rect(s.card);
        let bold = FontFamily::Name(if m3 { "roboto-bold" } else { "inter-bold" }.into());
        ui.label(egui::RichText::new("Turbo native test").font(FontId::new(24.0, bold)));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let half = (inner.width() - 2.0) / 2.0;
            for (name, theme) in [("Our glass", Theme::Ours), ("M3 Expressive", Theme::M3e)] {
                if button(ui, s, name, s.look.theme == theme, half).clicked() {
                    s.look.theme = theme;
                }
            }
        });
        ui.horizontal(|ui| {
            if button(ui, s, "Click me", true, 100.0).clicked() {
                s.clicks += 1;
            }
            ui.label(format!("Clicked {} times", s.clicks));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if button(ui, s, if p.dark { "Light" } else { "Dark" }, false, 80.0).clicked() {
                    s.toggle_mode();
                }
            });
        });
        ui.add_enabled_ui(!m3, |ui| {
            ui.horizontal(|ui| {
                if button(ui, s, "Real glass", !s.look.clear, 120.0).clicked() {
                    s.look.clear = false;
                }
                if button(ui, s, "Clear glass", s.look.clear, 120.0).clicked() {
                    s.look.clear = true;
                }
            });
        });
        ui.horizontal(|ui| {
            let mut tint = s.look.tint.unwrap_or(s.look.fill());
            ui.spacing_mut().slider_width = inner.width() - 60.0;
            if ui.add(egui::Slider::new(&mut tint, 0.0..=0.9).show_value(false)).changed() {
                s.look.tint = Some(tint);
            }
            ui.label("Tint");
        });
        ui.horizontal_wrapped(|ui| {
            for (i, q) in palettes().iter().enumerate().filter(|(_, q)| q.dark == p.dark) {
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(26.0), egui::Sense::click());
                ui.painter().circle_filled(r.center(), if resp.hovered() { 12.5 } else { 11.0 }, colour(q.accent));
                if i == s.look.palette {
                    ui.painter().circle_stroke(r.center(), 13.0, Stroke::new(2.0, colour(p.fg)));
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    (s.look.palette, s.look.tint) = (i, None);
                }
            }
        });
        ui.horizontal(|ui| {
            let field = egui::TextEdit::singleline(&mut s.draft).hint_text("New server name").desired_width(inner.width() - 108.0).margin(Margin::symmetric(14, 11));
            let field = ui.add(field);
            s.typing = field.has_focus();
            let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if button(ui, s, "Add", true, 70.0).clicked() || entered {
                s.add();
            }
        });
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, 44.0, s.rows.len(), |ui, visible| {
            for i in visible {
                let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), egui::Sense::click());
                let on = i == s.selected;
                let row = r.shrink2(Vec2::new(0.0, 2.0));
                if on {
                    ui.painter().rect_filled(row, CornerRadius::same(20), colour(if m3 { p.pc } else { p.accent }));
                } else if resp.hovered() {
                    ui.painter().rect_filled(row, CornerRadius::same(20), colour(p.fg.a(0.08)));
                }
                let ink = if !on { p.fg } else if m3 { p.on_pc } else { p.accent_fg };
                ui.painter().text(row.left_center() + Vec2::new(16.0, 0.0), Align2::LEFT_CENTER, &s.rows[i], FontId::new(15.0, FontFamily::Name(if m3 { "roboto" } else { "inter" }.into())), colour(ink));
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    s.selected = i;
                }
            }
        });
    });
    let corner = screen.left_bottom() + Vec2::new(8.0, -4.0);
    ui.painter().text(corner, Align2::LEFT_BOTTOM, format!("{:.1} ms", s.frame_ms), FontId::new(11.0, FontFamily::Name("inter".into())), colour(p.fg));
}

pub fn menu(ui: &mut egui::Ui, s: &mut State) {
    let Some(at) = s.menu else {
        s.menu_rect = Rect::NOTHING;
        return;
    };
    style(ui.ctx(), s);
    let p = s.look.colours();
    let m3 = s.look.theme == Theme::M3e;
    let size = Vec2::new(220.0, MENU.len() as f32 * 40.0 + 16.0);
    let limit = ui.ctx().content_rect().max - size - Vec2::splat(8.0);
    s.menu_rect = Rect::from_min_size(at.min(limit).max(Pos2::new(8.0, 8.0)), size);
    let radius = CornerRadius::same(24);
    if m3 {
        ui.painter().rect_filled(s.menu_rect, radius, colour(p.s3));
    } else {
        ui.painter().rect_stroke(s.menu_rect, radius, Stroke::new(1.0, colour(p.fg.a(0.14))), StrokeKind::Inside);
    }
    let mut picked = None;
    ui.scope_builder(egui::UiBuilder::new().max_rect(s.menu_rect.shrink(8.0)), |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        for (i, item) in MENU.iter().enumerate() {
            let b = egui::Button::new(*item).right_text("").min_size(Vec2::new(204.0, 40.0));
            if ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                picked = Some(i);
            }
        }
    });
    if let Some(i) = picked {
        s.pick(i);
    }
}
