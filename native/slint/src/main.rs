//! The Slint version (M3 Expressive): the markup is in ui/app.slint; this file feeds it the shared tokens and app description.

use serde_json::Value;
use slint::{Color, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::rc::Rc;

slint::include_modules!();

#[derive(Default, Clone, Copy)]
struct State {
    palette: usize,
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
    ui.set_menu_items(words("menu_solid"));

    let state = Rc::new(RefCell::new(State::default()));
    let show = {
        let (weak, tokens, state) = (ui.as_weak(), tokens.clone(), state.clone());
        move || {
            let Some(ui) = weak.upgrade() else { return };
            let s = *state.borrow();
            let all = tokens["palettes"].as_array().expect("palettes");
            let p = &all[s.palette];
            let m3 = ui.global::<M3>();
            m3.set_bg(colour(p, "bg"));
            m3.set_fg(colour(p, "fg"));
            m3.set_muted(colour(p, "muted"));
            m3.set_accent(colour(p, "accent"));
            m3.set_accent_fg(colour(p, "accent_fg"));
            let tone = &p["m3e"];
            m3.set_pc(colour(tone, "pc"));
            m3.set_on_pc(colour(tone, "on_pc"));
            m3.set_sc(colour(tone, "sc"));
            m3.set_on_sc(colour(tone, "on_sc"));
            m3.set_s1(colour(tone, "s1"));
            m3.set_s2(colour(tone, "s2"));
            m3.set_s3(colour(tone, "s3"));
            ui.set_dark(p["mode"] == "dark");
            ui.set_palette(s.palette as i32);
            let swatches: VecModel<Swatch> = all.iter().enumerate().filter(|(_, q)| q["mode"] == p["mode"]).map(|(i, q)| Swatch { colour: colour(q, "accent"), index: i as i32 }).collect();
            ui.set_swatches(ModelRc::new(swatches));
        }
    };
    show();

    ui.on_pick_palette({
        let (state, show) = (state.clone(), show.clone());
        move |i| {
            state.borrow_mut().palette = i as usize;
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
                    s.palette = all.iter().position(|p| p["id"] == twin.as_str()).unwrap_or(s.palette);
                }
                2 => {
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
