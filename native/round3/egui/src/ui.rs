//! The egui painter: shows the core's snapshot with egui's widgets and sends back what was done. No rules live here.

use egui::{Align2, Color32, CornerRadius, FontFamily, FontId, Margin, Pos2, Rect, Stroke, Vec2};
use serde_json::Value;
use turbo_app::{Action, Motion};

pub fn colour(v: &Value) -> Color32 {
    let n = v.as_u64().unwrap_or(0xffff00ff) as u32;
    Color32::from_rgba_unmultiplied((n >> 16) as u8, (n >> 8) as u8, n as u8, (n >> 24) as u8)
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}

/// What the painter itself has to remember: the text being typed, and where things were drawn.
pub struct View {
    pub draft: String,
    pub card: Rect,
    pub menu_rect: Rect,
    /// whether each button is held, so that only changes are sent
    held: [bool; turbo_app::PRESSABLE],
}

impl Default for View {
    fn default() -> View {
        View { draft: String::new(), card: Rect::NOTHING, menu_rect: Rect::NOTHING, held: Default::default() }
    }
}

pub fn fonts(ctx: &egui::Context) {
    let mut f = egui::FontDefinitions::default();
    for (name, data) in [("inter", &include_bytes!("../../../shared/fonts/Inter-Regular.ttf")[..]), ("inter-bold", include_bytes!("../../../shared/fonts/Inter-SemiBold.ttf")), ("roboto", include_bytes!("../../../shared/fonts/Roboto-Regular.ttf")), ("roboto-bold", include_bytes!("../../../shared/fonts/Roboto-Bold.ttf"))] {
        f.font_data.insert(name.into(), egui::FontData::from_static(data).into());
        f.families.insert(FontFamily::Name(name.into()), vec![name.into()]);
    }
    ctx.set_fonts(f);
}

fn face(s: &Value, bold: bool) -> FontFamily {
    let name = match (s["expressive"].as_bool(), bold) { (Some(true), false) => "roboto", (Some(true), true) => "roboto-bold", (_, false) => "inter", (_, true) => "inter-bold" };
    FontFamily::Name(name.into())
}

fn style(ctx: &egui::Context, s: &Value) {
    let c = &s["colours"];
    let mut v = if s["dark"] == true { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.override_text_color = Some(colour(&c["fg"]));
    v.selection.bg_fill = colour(&c["accent"]);
    v.selection.stroke = Stroke::new(1.0, colour(&c["accent_ink"]));
    v.text_cursor.stroke = Stroke::new(2.0, colour(&c["accent"]));
    v.extreme_bg_color = colour(&c["tonal"]);
    v.slider_trailing_fill = true;
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
        (w.bg_fill, w.weak_bg_fill, w.bg_stroke, w.corner_radius) = (colour(&c["track"]), colour(&c["tonal"]), Stroke::NONE, CornerRadius::same(16));
    }
    ctx.set_visuals(v);
    let family = face(s, false);
    ctx.global_style_mut(|st| {
        st.spacing.item_spacing = Vec2::new(8.0, 8.0);
        st.spacing.interact_size.y = 40.0;
        st.interaction.selectable_labels = false;
        for font in st.text_styles.values_mut() {
            *font = FontId::new(15.0, family.clone());
        }
    });
}

impl View {
    /// A button that takes the core's squeeze. Returns true when clicked.
    #[allow(clippy::too_many_arguments)]
    fn button(&mut self, ui: &mut egui::Ui, s: &Value, m: &Motion, id: usize, label: &str, on: bool, width: f32, out: &mut Vec<Action>) -> bool {
        let c = &s["colours"];
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 40.0), egui::Sense::click());
        let down = resp.is_pointer_button_down_on();
        if down != self.held[id] {
            self.held[id] = down;
            out.push(Action::Press(id, down));
        }
        let shown = Rect::from_center_size(rect.center(), rect.size() * m.press[id]);
        let (fill, ink) = if on { (&c["accent"], &c["accent_ink"]) } else { (&c["tonal"], &c["tonal_ink"]) };
        let radius = CornerRadius::same(if s["expressive"] == true && down { 10 } else { 18 });
        ui.painter().rect_filled(shown, radius, colour(fill));
        if resp.hovered() {
            ui.painter().rect_filled(shown, radius, colour(&c["track"]).gamma_multiply(0.6));
        }
        ui.painter().text(shown.center(), Align2::CENTER_CENTER, label, FontId::new(15.0 * m.press[id], face(s, false)), colour(ink).gamma_multiply(ui.opacity()));
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }

    pub fn page(&mut self, ui: &mut egui::Ui, s: &Value, m: &Motion, rows: &dyn Fn(usize) -> String, out: &mut Vec<Action>) {
        style(ui.ctx(), s);
        let c = &s["colours"];
        let screen = ui.ctx().content_rect();
        let width = (screen.width() - 16.0).min(440.0);
        let settled = Rect::from_min_max(Pos2::new(screen.center().x - width / 2.0, screen.top() + 16.0), Pos2::new(screen.center().x + width / 2.0, screen.bottom() - 16.0));
        self.card = Rect::from_center_size(settled.center() + Vec2::new(0.0, m.card_rise), settled.size() * m.card_scale);
        if s["expressive"] == true {
            ui.painter().rect_filled(self.card, CornerRadius::same(32), colour(&c["card"]).gamma_multiply(m.card_alpha));
        }
        let inner = settled.shrink(20.0).translate(Vec2::new(0.0, m.card_rise));
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
            ui.set_clip_rect(self.card);
            ui.set_opacity(m.card_alpha);
            ui.label(egui::RichText::new(text(s, "title")).font(FontId::new(24.0, face(s, true))));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let half = (inner.width() - 2.0) / 2.0;
                for i in 0..2 {
                    let on = (s["expressive"] == true) == (i == 1);
                    if self.button(ui, s, m, i, s["looks"][i].as_str().unwrap_or(""), on, half, out) {
                        out.push(Action::Look(i));
                    }
                }
            });
            ui.horizontal(|ui| {
                if self.button(ui, s, m, 2, text(s, "click"), true, 100.0, out) {
                    out.push(Action::Click);
                }
                ui.label(text(s, "count"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.button(ui, s, m, 3, text(s, "mode"), false, 80.0, out) {
                        out.push(Action::Mode);
                    }
                });
            });
            ui.add_enabled_ui(s["glass_choice_enabled"] == true, |ui| {
                ui.horizontal(|ui| {
                    for i in 0..2 {
                        let on = (s["clear"] == true) == (i == 1);
                        if self.button(ui, s, m, 4 + i, s["glass_choices"][i].as_str().unwrap_or(""), on, 120.0, out) {
                            out.push(Action::Clear(i == 1));
                        }
                    }
                });
            });
            ui.horizontal(|ui| {
                let mut tint = s["fill"].as_f64().unwrap_or(0.3) as f32;
                ui.spacing_mut().slider_width = inner.width() - 60.0;
                if ui.add(egui::Slider::new(&mut tint, 0.0..=0.9).show_value(false)).changed() {
                    out.push(Action::Tint(tint));
                }
                ui.label(text(s, "tint"));
            });
            ui.horizontal(|ui| {
                let mut first = None;
                for q in s["swatches"].as_array().into_iter().flatten() {
                    let (r, resp) = ui.allocate_exact_size(Vec2::splat(26.0), egui::Sense::click());
                    first.get_or_insert(r.center());
                    ui.painter().circle_filled(r.center(), if resp.hovered() { 12.0 } else { 11.0 }, colour(&q["colour"]).gamma_multiply(ui.opacity()));
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        out.push(Action::Colour(q["id"].as_u64().unwrap_or(0) as usize));
                    }
                }
                if let Some(first) = first {
                    let at = first + Vec2::new(m.ring * (26.0 + ui.spacing().item_spacing.x), 0.0);
                    ui.painter().circle_stroke(at, 13.0, Stroke::new(2.0, colour(&c["fg"])));
                }
            });
            ui.horizontal(|ui| {
                let field = ui.add(egui::TextEdit::singleline(&mut self.draft).hint_text(text(s, "hint")).desired_width(inner.width() - 108.0).margin(Margin::symmetric(14, 11)));
                let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if self.button(ui, s, m, 6, text(s, "add"), true, 70.0, out) || entered {
                    out.push(Action::Add(std::mem::take(&mut self.draft)));
                }
            });
            ui.spacing_mut().item_spacing.y = 0.0;
            let count = s["rows"].as_u64().unwrap_or(0) as usize;
            let selected = s["selected"].as_u64().unwrap_or(0) as usize;
            egui::ScrollArea::vertical().auto_shrink(false).show_viewport(ui, |ui, view| {
                ui.set_height(count as f32 * 44.0);
                let top = ui.max_rect().top();
                let at = |i: f32| Rect::from_min_size(Pos2::new(ui.max_rect().left(), top + i * 44.0 + 2.0), Vec2::new(ui.max_rect().width(), 40.0));
                // the highlight goes under the words and slides between rows
                ui.painter().rect_filled(at(m.row_mark), CornerRadius::same(20), colour(&c["mark"]).gamma_multiply(ui.opacity()));
                let first = (view.min.y / 44.0) as usize;
                for i in first..count.min(first + (view.height() / 44.0) as usize + 2) {
                    let row = at(i as f32);
                    let resp = ui.interact(row, ui.scope_id().with(i), egui::Sense::click());
                    if resp.hovered() && i != selected {
                        ui.painter().rect_filled(row, CornerRadius::same(20), colour(&c["track"]).gamma_multiply(0.5));
                    }
                    let ink = if i == selected { &c["mark_ink"] } else { &c["fg"] };
                    ui.painter().text(row.left_center() + Vec2::new(16.0, 0.0), Align2::LEFT_CENTER, rows(i), FontId::new(15.0, face(s, false)), colour(ink).gamma_multiply(ui.opacity()));
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        out.push(Action::Select(i));
                    }
                }
            });
        });
    }

    pub fn menu(&mut self, ui: &mut egui::Ui, s: &Value, m: &Motion, out: &mut Vec<Action>) {
        self.menu_rect = Rect::NOTHING;
        let Some(menu) = s["menu"].as_object() else { return };
        style(ui.ctx(), s);
        let c = &s["colours"];
        let at = Pos2::new(menu["x"].as_f64().unwrap_or(0.0) as f32, menu["y"].as_f64().unwrap_or(0.0) as f32);
        let size = Vec2::new(220.0, 6.0 * 40.0 + 16.0);
        let limit = ui.ctx().content_rect().max - size - Vec2::splat(8.0);
        let full = Rect::from_min_size(at.min(limit).max(Pos2::new(8.0, 8.0)), size);
        // it grows out of the point nearest the pointer
        let origin = full.clamp(at);
        let about = egui::emath::TSTransform::new(origin.to_vec2() * (1.0 - m.menu_scale), m.menu_scale);
        self.menu_rect = about * full;
        if s["expressive"] == true {
            ui.painter().rect_filled(full, CornerRadius::same(24), colour(&c["sheet"]).gamma_multiply(m.menu_alpha));
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(full.shrink(8.0)), |ui| {
            ui.set_opacity(m.menu_alpha);
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
            for i in 0..6 {
                let item = egui::Button::new(s["menu_items"][i].as_str().unwrap_or("")).right_text("").min_size(Vec2::new(204.0, 40.0));
                if ui.add(item).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && menu["open"] == true {
                    out.push(Action::Pick(i));
                }
            }
        });
        let layer = ui.layer_id();
        ui.ctx().graphics_mut(|g| g.entry(layer).transform(about));
    }
}
