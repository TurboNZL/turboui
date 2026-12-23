//! The Slint version: the markup is in ui/app.slint; this file feeds it the shared tokens and app description.

use serde_json::Value;
use slint::{Color, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::rc::Rc;

slint::include_modules!();

#[derive(Default, Clone, Copy)]
struct State {
    palette: usize,
    clear: bool,
    tint: Option<f32>,
}

fn colour(p: &Value, key: &str) -> Color {
    let n = u32::from_str_radix(p[key].as_str().and_then(|s| s.strip_prefix('#')).unwrap_or("ff00ff"), 16).unwrap_or(0xff00ff);
    Color::from_rgb_u8((n >> 16) as u8, (n >> 8) as u8, n as u8)
}

fn main() -> Result<(), slint::PlatformError> {
    let tokens: Rc<Value> = Rc::new(serde_json::from_str(include_str!("../../shared/tokens.json")).expect("tokens.json"));
    let app: Value = serde_json::from_str(include_str!("../../shared/app.json")).expect("app.json");
    let words = |key: &str| -> ModelRc<SharedString> { ModelRc::new(app[key].as_array().into_iter().flatten().filter_map(Value::as_str).map(SharedString::from).collect::<VecModel<_>>()) };

    let ui = Main::new()?;
    ui.set_app_title(app["title"].as_str().unwrap_or("Turbo").into());
    ui.set_rows(words("rows"));
    ui.set_menu_items(words("menu"));

    let state = Rc::new(RefCell::new(State::default()));
    let show = {
        let (weak, tokens, state) = (ui.as_weak(), tokens.clone(), state.clone());
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let s = *state.borrow();
            let all = tokens["palettes"].as_array().expect("palettes");
            let p = &all[s.palette];
            let dark = p["mode"] == "dark";
            let glass = |k: &str| tokens["glass"][k].as_f64().unwrap_or(0.0) as f32;
            ui.set_bg(colour(p, "bg"));
            ui.set_surface(colour(p, "surface"));
            ui.set_fg(colour(p, "fg"));
            ui.set_muted(colour(p, "muted"));
            ui.set_accent(colour(p, "accent"));
            ui.set_accent_fg(colour(p, "accent_fg"));
            ui.set_dark(dark);
            ui.set_clear(s.clear);
            ui.set_palette(s.palette as i32);
            ui.set_fill(if s.clear { glass("clear_fill") } else { s.tint.unwrap_or(glass(if dark { "fill_dark" } else { "fill_light" })) });
            let swatches: VecModel<Swatch> = all.iter().enumerate().filter(|(_, q)| q["mode"] == p["mode"]).map(|(i, q)| Swatch { colour: colour(q, "accent"), index: i as i32 }).collect();
            ui.set_swatches(ModelRc::new(swatches));
        }
    };
    show();

    ui.on_pick_palette({
        let (state, show) = (state.clone(), show.clone());
        move |i| {
            *state.borrow_mut() = State { palette: i as usize, tint: None, ..*state.borrow() };
            show();
        }
    });
    ui.on_tint({
        let (state, show) = (state.clone(), show.clone());
        move |v| {
            state.borrow_mut().tint = Some(v);
            show();
        }
    });
    ui.on_menu_picked({
        let (weak, state, tokens) = (ui.as_weak(), state.clone(), tokens.clone());
        move |item| {
            let all = tokens["palettes"].as_array().expect("palettes");
            let mut s = *state.borrow();
            match item {
                0 => s.palette = (1..=all.len()).map(|i| (s.palette + i) % all.len()).find(|&i| all[i]["mode"] == all[s.palette]["mode"]).unwrap_or(0),
                1 => {
                    let id = all[s.palette]["id"].as_str().unwrap_or("");
                    let twin = id.strip_suffix("-light").map(str::to_string).unwrap_or_else(|| format!("{id}-light"));
                    if let Some(i) = all.iter().position(|p| p["id"] == twin.as_str()) {
                        (s.palette, s.tint) = (i, None);
                    }
                }
                2 => s.clear = !s.clear,
                3 => {
                    s = State::default();
                    if let Some(ui) = weak.upgrade() {
                        ui.set_clicks(0);
                        ui.set_selected(0);
                    }
                }
                _ => {
                    let _ = slint::quit_event_loop();
                }
            }
            *state.borrow_mut() = s;
            show();
        }
    });
    ui.run()
}
