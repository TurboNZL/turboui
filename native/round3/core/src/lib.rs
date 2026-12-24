//! The whole app, with nothing on screen: state, what each action does, every label and colour, and how things move.
//! A painter sends [`Action`]s, reads [`App::snapshot`] when something changed and [`App::motion`] every frame.
//! It works in JSON and plain numbers so that any language can be on the other side.

use serde_json::{Value, json};
use std::sync::LazyLock;

static TOKENS: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../../shared/tokens.json")).expect("tokens.json"));
static MOTION: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../../shared/motion.json")).expect("motion.json"));

pub const MENU: [&str; 6] = ["Next look", "Next colour", "Light / dark", "Clear / real glass", "Reset", "Quit"];
const NAMED: [&str; 4] = ["Servers", "Backups", "Mods and plugins", "Network"];
/// Buttons that squeeze when pressed, by the number [`Action::Press`] uses.
pub const PRESSABLE: usize = 7;

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Look(usize),
    Click,
    Mode,
    Clear(bool),
    Tint(f32),
    Colour(usize),
    Add(String),
    Select(usize),
    OpenMenu(f32, f32),
    CloseMenu,
    Pick(usize),
    Press(usize, bool),
    /// The window (re)opened on a process that was already running.
    Started,
}

impl Action {
    /// The same action as numbers and a string, for callers on the far side of a C or JNI boundary.
    pub fn decode(code: i32, i: i32, x: f32, y: f32, text: String) -> Option<Action> {
        let n = i.max(0) as usize;
        Some(match code {
            0 => Action::Look(n),
            1 => Action::Click,
            2 => Action::Mode,
            3 => Action::Clear(i != 0),
            4 => Action::Tint(x),
            5 => Action::Colour(n),
            6 => Action::Add(text),
            7 => Action::Select(n),
            8 => Action::OpenMenu(x, y),
            9 => Action::CloseMenu,
            10 => Action::Pick(n),
            11 => Action::Press(n, x != 0.0),
            12 => Action::Started,
            _ => return None,
        })
    }
}

/// Where everything that moves is at one moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Motion {
    /// the card arriving: opacity, size, and how far below its place it still is
    pub card_alpha: f32,
    pub card_scale: f32,
    pub card_rise: f32,
    /// zero once the menu is gone
    pub menu_alpha: f32,
    pub menu_scale: f32,
    /// the highlight behind the chosen row, in rows from the top
    pub row_mark: f32,
    /// the ring round the chosen swatch, in swatches from the left
    pub ring: f32,
    pub press: [f32; PRESSABLE],
}

impl Motion {
    pub fn to_vec(&self) -> Vec<f32> {
        let mut v = vec![self.card_alpha, self.card_scale, self.card_rise, self.menu_alpha, self.menu_scale, self.row_mark, self.ring];
        v.extend(self.press);
        v
    }
}

#[derive(Clone, Copy)]
struct Tween { from: f32, to: f32, start: f64, ms: f32, curve: &'static str }

impl Tween {
    fn still(at: f32) -> Tween {
        Tween { from: at, to: at, start: 0.0, ms: 1.0, curve: "ease" }
    }
    fn at(&self, now: f64) -> f32 {
        let t = (((now - self.start) * 1000.0) as f32 / self.ms).clamp(0.0, 1.0);
        self.from + (self.to - self.from) * ease(self.curve, t)
    }
    fn go(&mut self, to: f32, now: f64, ms: f32, curve: &'static str) {
        if to != self.to {
            *self = Tween { from: self.at(now), to, start: now, ms, curve };
        }
    }
}

fn motion_ms(key: &str) -> f32 {
    MOTION[key].as_f64().unwrap_or(200.0) as f32
}

/// The CSS `cubic-bezier()` named in motion.json, or one of M3 Expressive's springs, at time `x` (0..1).
fn ease(key: &str, x: f32) -> f32 {
    if x >= 1.0 {
        return 1.0;
    }
    let spring = |zeta: f32, stiffness: f32, seconds: f32| {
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

fn palettes() -> &'static [Value] {
    TOKENS["palettes"].as_array().expect("palettes")
}

fn dark(i: usize) -> bool {
    palettes()[i]["mode"] == "dark"
}

/// `0xAARRGGBB`.
fn argb(hex: &Value, alpha: f32) -> u32 {
    let rgb = u32::from_str_radix(hex.as_str().unwrap_or("#ff00ff").trim_start_matches('#'), 16).unwrap_or(0xff00ff);
    ((alpha * 255.0).round() as u32) << 24 | rgb
}

pub struct App {
    expressive: bool,
    palette: usize,
    clear: bool,
    tint: Option<f32>,
    clicks: u32,
    selected: usize,
    added: Vec<String>,
    menu: Option<(f32, f32)>,
    quit: bool,
    born: Option<f64>,
    menu_at: f64,
    menu_closing: bool,
    row_mark: Tween,
    ring: Tween,
    press: [Tween; PRESSABLE],
}

impl Default for App {
    fn default() -> App {
        App { expressive: false, palette: 0, clear: false, tint: None, clicks: 0, selected: 0, added: Vec::new(), menu: None, quit: false, born: None, menu_at: 0.0, menu_closing: false, row_mark: Tween::still(0.0), ring: Tween::still(0.0), press: [Tween::still(1.0); PRESSABLE] }
    }
}

impl App {
    pub fn rows(&self) -> usize {
        1000 + self.added.len()
    }

    /// What row `i` says: added names first, newest on top, then the starting thousand.
    pub fn row(&self, i: usize) -> String {
        match self.added.len().checked_sub(i + 1) {
            Some(n) => self.added[n].clone(),
            None => {
                let n = i - self.added.len();
                NAMED.get(n).map_or_else(|| format!("Server {}", n + 1), |s| s.to_string())
            }
        }
    }

    pub fn menu_open(&self) -> bool {
        self.menu.is_some() && !self.menu_closing
    }

    fn swatches(&self) -> impl Iterator<Item = usize> + '_ {
        (0..palettes().len()).filter(|&i| dark(i) == dark(self.palette))
    }

    fn fill(&self) -> f32 {
        let glass = |k: &str| TOKENS["glass"][k].as_f64().unwrap_or(0.3) as f32;
        if self.clear { glass("clear_fill") } else { self.tint.unwrap_or_else(|| glass(if dark(self.palette) { "fill_dark" } else { "fill_light" })) }
    }

    fn choose(&mut self, i: usize, now: f64) {
        if i < palettes().len() {
            (self.palette, self.tint) = (i, None);
            let place = self.swatches().position(|s| s == i).unwrap_or(0);
            self.ring.go(place as f32, now, motion_ms("indicator_ms"), if self.expressive { "ex-def" } else { "out_ease" });
        }
    }

    fn next_colour(&mut self, now: f64) {
        let n = palettes().len();
        if let Some(i) = (1..=n).map(|k| (self.palette + k) % n).find(|&i| dark(i) == dark(self.palette)) {
            self.choose(i, now);
        }
    }

    fn toggle_mode(&mut self, now: f64) {
        let id = palettes()[self.palette]["id"].as_str().unwrap_or("");
        let twin = id.strip_suffix("-light").map(str::to_string).unwrap_or_else(|| format!("{id}-light"));
        if let Some(i) = palettes().iter().position(|p| p["id"] == twin.as_str()) {
            self.choose(i, now);
        }
    }

    fn select(&mut self, i: usize, now: f64) {
        if i < self.rows() {
            self.selected = i;
            let (ms, curve) = if self.expressive { (500.0, "ex-def") } else { (motion_ms("indicator_ms"), "out_ease") };
            self.row_mark.go(i as f32, now, ms, curve);
        }
    }

    fn close_menu(&mut self, now: f64) {
        if self.menu_open() {
            (self.menu_closing, self.menu_at) = (true, now);
        }
    }

    pub fn act(&mut self, action: Action, now: f64) {
        match action {
            Action::Look(i) => self.expressive = i == 1,
            Action::Click => self.clicks += 1,
            Action::Mode => self.toggle_mode(now),
            Action::Clear(on) => {
                if !self.expressive {
                    self.clear = on;
                }
            }
            Action::Tint(v) => {
                if !self.clear {
                    self.tint = Some(v.clamp(0.0, 0.9));
                }
            }
            Action::Colour(i) => self.choose(i, now),
            Action::Add(name) => {
                let name = name.trim();
                if !name.is_empty() {
                    self.added.push(name.to_string());
                    // the list moved under the highlight, so it starts again from the row below
                    (self.selected, self.row_mark) = (0, Tween::still(1.0));
                    self.select(0, now);
                }
            }
            Action::Select(i) => self.select(i, now),
            Action::OpenMenu(x, y) => (self.menu, self.menu_at, self.menu_closing) = (Some((x, y)), now, false),
            Action::CloseMenu => self.close_menu(now),
            Action::Started => (self.quit, self.born, self.menu, self.menu_closing, self.press) = (false, None, None, false, [Tween::still(1.0); PRESSABLE]),
            Action::Pick(i) => {
                if !self.menu_open() {
                    return;
                }
                match i {
                    0 => self.expressive = !self.expressive,
                    1 => self.next_colour(now),
                    2 => self.toggle_mode(now),
                    3 => self.clear = !self.clear,
                    4 => *self = App { expressive: self.expressive, born: self.born, menu: self.menu, ..App::default() },
                    _ => self.quit = true,
                }
                self.close_menu(now);
            }
            Action::Press(id, down) => {
                if let Some(t) = self.press.get_mut(id) {
                    let to = if down { motion_ms("press_scale") } else { 1.0 };
                    let curve = match (down, self.expressive) { (true, _) => "ease", (false, true) => "ex-fast", (false, false) => "spring" };
                    t.go(to, now, motion_ms(if down { "press_ms" } else { "release_ms" }), curve);
                }
            }
        }
    }

    pub fn motion(&mut self, now: f64) -> Motion {
        let born = *self.born.get_or_insert(now);
        let k = ease("ease", (((now - born) * 1000.0) as f32 / motion_ms("card_in_ms")).clamp(0.0, 1.0));
        let from = motion_ms("card_in_scale");
        let (mut menu_alpha, mut menu_scale) = (0.0, 1.0);
        if self.menu.is_some() {
            let ms = ((now - self.menu_at) * 1000.0) as f32;
            if self.menu_closing {
                let t = (ms / motion_ms("menu_out_ms")).clamp(0.0, 1.0);
                if t >= 1.0 {
                    (self.menu, self.menu_closing) = (None, false);
                } else {
                    (menu_alpha, menu_scale) = (1.0 - t, 1.0 - (1.0 - motion_ms("menu_to_scale")) * t * t);
                }
            } else if self.expressive {
                menu_alpha = (ms / 150.0).clamp(0.0, 1.0);
                menu_scale = 0.86 + 0.14 * ease("ex-def", (ms / 500.0).clamp(0.0, 1.0));
            } else {
                // Liquid's lg-menu: 0.6 -> 1.012 at 70% -> 1, visible by 30%
                let t = (ms / motion_ms("menu_in_ms")).clamp(0.0, 1.0);
                let small = motion_ms("menu_from_scale");
                menu_scale = if t < 0.7 { small + (1.012 - small) * ease("out_ease", t / 0.7) } else { 1.012 - 0.012 * ease("out_ease", (t - 0.7) / 0.3) };
                menu_alpha = (t / 0.3).min(1.0);
            }
        }
        Motion {
            card_alpha: k,
            card_scale: from + (1.0 - from) * k,
            card_rise: motion_ms("card_in_y") * (1.0 - k),
            menu_alpha,
            menu_scale,
            row_mark: self.row_mark.at(now),
            ring: self.ring.at(now),
            press: self.press.map(|t| t.at(now)),
        }
    }

    /// Everything a painter shows. Colours are `0xAARRGGBB` and already chosen for the current look.
    pub fn snapshot(&self) -> Value {
        let p = &palettes()[self.palette];
        let m = &p["m3e"];
        let (m3, is_dark) = (self.expressive, dark(self.palette));
        let soft = |a: f32| if is_dark { argb(&json!("#ffffff"), a) } else { argb(&json!("#000000"), a / 2.0) };
        let solid = |v: &Value| argb(v, 1.0);
        json!({
            "expressive": m3,
            "dark": is_dark,
            "clear": self.clear,
            "glass_choice_enabled": !m3,
            "palette_id": p["id"],
            "fill": self.fill(),
            "blur": TOKENS["glass"][if self.clear { "clear_blur" } else { "blur" }],
            "title": "Turbo core test",
            "looks": ["Our glass", "M3 Expressive"],
            "click": "Click me",
            "count": format!("Clicked {} times", self.clicks),
            "mode": if is_dark { "Light" } else { "Dark" },
            "glass_choices": ["Real glass", "Clear glass"],
            "tint": "Tint",
            "hint": "New server name",
            "add": "Add",
            "menu_items": MENU,
            "swatches": self.swatches().map(|i| json!({ "id": i, "colour": solid(&palettes()[i]["accent"]) })).collect::<Vec<_>>(),
            "swatch": self.swatches().position(|i| i == self.palette),
            "rows": self.rows(),
            "rows_version": self.added.len(),
            "selected": self.selected,
            "menu": self.menu.map(|(x, y)| json!({ "x": x, "y": y, "open": !self.menu_closing })),
            "quit": self.quit,
            "colours": {
                "bg": solid(&p["bg"]),
                "surface": solid(&p["surface"]),
                "fg": solid(&p["fg"]),
                "accent": solid(&p["accent"]),
                "accent_ink": solid(&p["accent_fg"]),
                "tonal": if m3 { solid(&m["sc"]) } else { soft(0.10) },
                "tonal_ink": if m3 { solid(&m["on_sc"]) } else { solid(&p["fg"]) },
                "card": solid(&m["s1"]),
                "sheet": solid(&m["s3"]),
                "mark": if m3 { solid(&m["pc"]) } else { solid(&p["accent"]) },
                "mark_ink": if m3 { solid(&m["on_pc"]) } else { solid(&p["accent_fg"]) },
                "track": soft(0.16),
            },
        })
    }
}

/// Behaviour as data-like steps, so that a port of this core to another language can be held to the same results.
#[cfg(test)]
mod tests {
    use super::*;

    fn run(steps: &[Action]) -> App {
        let mut app = App::default();
        for (i, a) in steps.iter().enumerate() {
            app.act(a.clone(), i as f64);
        }
        app
    }

    #[test]
    fn adding_puts_the_name_on_top_and_selects_it() {
        let app = run(&[Action::Select(3), Action::Add("  My Pi ".into()), Action::Add("".into())]);
        assert_eq!((app.rows(), app.row(0), app.row(1), app.snapshot()["selected"].clone()), (1001, "My Pi".into(), "Servers".into(), json!(0)));
        assert_eq!(app.row(1000), "Server 1000");
    }

    #[test]
    fn colours_stay_in_their_mode_and_light_has_a_twin() {
        let app = run(&[Action::Mode]);
        assert_eq!(app.snapshot()["palette_id"], "purple-light");
        let app = run(&[Action::Mode, Action::OpenMenu(1.0, 1.0), Action::Pick(1)]);
        assert_eq!(app.snapshot()["dark"], json!(false));
        assert_ne!(app.snapshot()["palette_id"], "purple-light");
    }

    #[test]
    fn a_closed_menu_takes_no_picks_and_reset_keeps_the_look() {
        let app = run(&[Action::Look(1), Action::Click, Action::Pick(4), Action::OpenMenu(1.0, 1.0), Action::Pick(4)]);
        assert_eq!((app.snapshot()["count"].clone(), app.snapshot()["expressive"].clone()), (json!("Clicked 0 times"), json!(true)));
    }

    #[test]
    fn opening_again_forgets_the_quit_but_keeps_the_work() {
        let app = run(&[Action::Click, Action::OpenMenu(1.0, 1.0), Action::Pick(5), Action::Started]);
        assert_eq!((app.snapshot()["quit"].clone(), app.snapshot()["count"].clone()), (json!(false), json!("Clicked 1 times")));
    }

    #[test]
    fn motion_starts_where_it_was_and_arrives() {
        let mut app = App::default();
        assert_eq!(app.motion(0.0).card_alpha, 0.0);
        app.act(Action::Select(2), 1.0);
        assert_eq!(app.motion(1.0).row_mark, 0.0);
        assert!(app.motion(1.2).row_mark > 0.5);
        assert_eq!(app.motion(5.0).row_mark, 2.0);
        app.act(Action::OpenMenu(0.0, 0.0), 5.0);
        app.act(Action::CloseMenu, 6.0);
        assert!(app.motion(6.1).menu_alpha > 0.0);
        assert_eq!(app.motion(7.0).menu_alpha, 0.0);
        assert_eq!(app.snapshot()["menu"], Value::Null);
    }
}
