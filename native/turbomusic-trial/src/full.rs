//! The full-screen player: the cover, the song and its keys on the left, its words or the queue on the right, all of it straight on the cover's own colours.
//! Only the few controls at the edges are glass. It takes one tint for everything from the background, not the app's accent.

use super::*;
use crate::kit::{Full as Backdrop, Patch, Spring, Verse, calm};
use crate::lyrics::{self, Words};
use crate::mood;
use egui::{LayerId, Role};

#[derive(Clone, Copy, PartialEq)]
enum Half { Words, Queue }

/// how long the words stay where they were scrolled to by hand
const REST: f64 = 4.0;
/// the background moves this often: it is so slow and soft that more would not be seen
const PACE: f64 = 1.0 / 20.0;

struct Row { y: Spring, blur: f32, strong: f32, white: f32 }
pub(super) struct Full {
    pub open: bool, /** where the small cover is in the player bar */ pub home: Rect, back: Option<Id>, side: Option<Half>,
    /// how far the background has moved, and its colours as they are now
    drift: f32, last: f64, inks: Option<[([f32; 3], f32); 6]>,
    made: (String, usize, u32, u32), rows: Vec<Row>, tops: Vec<f32>, high: Vec<f32>, hand: Option<f64>, scroll: f32, since: f64, /** how far it is pulled by hand */ hand_over: Option<f32>, /** how far the volume's slider is out */ loud: f32,
}
impl Default for Full { fn default() -> Full { Full { open: false, home: Rect::from_min_size(Pos2::ZERO, Vec2::splat(56.0)), back: None, side: Some(Half::Words), drift: 0.0, last: 0.0, inks: None, made: Default::default(), rows: Vec::new(), tops: Vec::new(), high: Vec::new(), hand: None, scroll: 0.0, since: 0.0, hand_over: None, loud: 0.0 } } }

fn mix(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }
fn between(a: Rect, b: Rect, t: f32) -> Rect { Rect::from_min_max(a.min.lerp(b.min, t), a.max.lerp(b.max, t)) }
fn colour(c: [f32; 3]) -> Color32 { let [r, g, b] = c.map(|x| (x.clamp(0.0, 1.0) * 255.0).round() as u8); Color32::from_rgb(r, g, b) }

impl Full {
    /// `back`: what gets the keyboard back when it closes.
    pub fn show(&mut self, back: Option<Id>) { self.open = true; self.back = back; self.fresh(); }
    pub fn fresh(&mut self) { self.hand = None; self.made.0.clear(); }
    /// It follows a hand that pulls it up or down, and goes on the way it was thrown, or to the nearer side. `was`: whether it was open.
    pub fn pulled(&mut self, ctx: &Context, q: &Response, high: f32, was: bool) -> bool {
        let id = Id::unique("pulled so far");
        let so: f32 = if q.drag_started() { 0.0 } else { ctx.data(|d| d.get_temp(id)).unwrap_or(0.0) };
        let far = so + q.drag_delta().y;
        ctx.data_mut(|d| d.insert_temp(id, far));
        // a press that hardly moves is no pull
        if self.hand_over.is_none() && far.abs() < 5.0 { return false; }
        let x = (if was { 1.0 } else { 0.0 } - far / (high * 0.8)).clamp(0.004, 0.996);
        if q.drag_stopped() {
            let v = ctx.input(|i| i.pointer.velocity().y) / high;
            self.hand_over = None;
            let open = if v.abs() > 0.5 { v < 0.0 } else if was { x > 0.8 } else { x > 0.2 };
            if open { self.open = true; } else { self.close(ctx); self.open = false; }
        } else { self.hand_over = Some(x); }
        ctx.request_repaint();
        true
    }
    pub fn close(&mut self, ctx: &Context) { if std::mem::take(&mut self.open) { if let Some(b) = self.back.take() { ctx.memory_mut(|m| m.request_focus(b)); } ctx.request_repaint(); } }
    /// How far it has come: 0 closed, 1 over everything.
    pub fn come(&mut self, ctx: &Context, app: &App) -> f32 {
        if self.open && app.current().is_none() { self.close(ctx); }
        if !ctx.input(|i| i.pointer.any_down() || i.pointer.any_released()) { self.hand_over = None; }
        if let Some(x) = self.hand_over { ctx.data_mut(|d| d.insert_temp(Id::unique("full player"), Spring::at(x))); return x; }
        let x = kit::spring(ctx, Id::unique("full player"), if self.open { 1.0 } else { 0.0 }, (1.0, 210.0)).x;
        if x < 0.002 { if !self.open { self.inks = None; } 0.0 } else if x > 0.998 { 1.0 } else { x }
    }
    /// The background as it is in this picture.
    fn patches(&mut self, ctx: &Context, app: &App, cover: Option<&str>, now: f64, contrast: bool) -> [Patch; 6] {
        let dt = (now - self.last).clamp(0.0, 0.1) as f32;
        self.last = now;
        let moves = app.playing() && !calm();
        if moves { self.drift += dt; ctx.request_repaint_after_secs(PACE as f32); }
        let most = if contrast { 0.05 } else { 0.105 };
        let to = cover.and_then(|c| app.covers.mood(c)).map(|m| m.map(|(c, w)| (mood::behind_text(c, most), w)));
        // another song: its colours come in slowly
        if let Some(to) = to {
            let is = self.inks.get_or_insert(to);
            let t = if calm() { 1.0 } else { 1.0 - (-dt * 3.0).exp() };
            let mut far = 0f32;
            for (a, b) in is.iter_mut().zip(to) { for i in 0..3 { a.0[i] += (b.0[i] - a.0[i]) * t; far = far.max((b.0[i] - a.0[i]).abs()); } a.1 += (b.1 - a.1) * t; }
            if far > 0.002 { ctx.request_repaint(); } else { *is = to; }
        }
        let is = self.inks.unwrap_or([(mood::behind_text([0.22, 0.22, 0.26], most), 0.2); 6]);
        // the largest colour lies across the middle, the others come in from the sides
        const AT: [[f32; 2]; 6] = [[0.36, 0.30], [0.90, 0.92], [0.98, 0.12], [0.04, 0.95], [0.62, 0.62], [0.05, 0.10]];
        std::array::from_fn(|i| {
            let (t, k) = (self.drift, i as f32);
            let way = |slow: f32, off: f32| (t / slow * std::f32::consts::TAU + off).sin();
            Patch { at: [AT[i][0] + 0.13 * way(31.0 + 5.0 * k, k * 1.9), AT[i][1] + 0.15 * way(43.0 - 4.0 * k, k * 2.7 + 1.0)], spread: 0.17 + 0.02 * way(27.0 + 3.0 * k, k), weight: 0.35 + is[i].1.sqrt(), ink: is[i].0 }
        })
    }
}

impl View {
    /// The kit in the background's colours.
    fn tinted(&self, patches: &[Patch; 6]) -> Kit {
        let all: f32 = patches.iter().map(|p| p.weight).sum();
        let mean: [f32; 3] = std::array::from_fn(|i| patches.iter().map(|p| p.ink[i] * p.weight).sum::<f32>() / all);
        let top = mean.iter().fold(0.01f32, |a, b| a.max(*b));
        let bright = colour(mean.map(|x| x / top));
        let mut k = self.k.clone();
        (k.p.fg, k.p.accent, k.p.muted) = (Color32::WHITE, Color32::WHITE, blend(bright, Color32::WHITE, 0.62));
        (k.p.bg, k.p.surface, k.p.accent_ink, k.p.raised, k.p.top) = (colour(mean), colour(mean), colour(mean.map(|x| x * 0.6)), blend(colour(mean), Color32::WHITE, 0.25), k.p.muted);
        k
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn player(&mut self, ctx: &Context, app: &mut App, glass: &mut Glass, all: Rect, h: &Heard, now: f64, over: f32) {
        let Some(t) = app.current().cloned() else { return };
        let contrast = crate::calm::CONTRAST.load(std::sync::atomic::Ordering::Relaxed);
        if let Some(c) = &t.cover { app.covers.get(c, crate::covers::SMALL, now); }
        let patches = self.full.patches(ctx, app, t.cover.as_deref(), now, contrast);
        let k = self.tinted(&patches);
        let words = if self.full.side == Some(Half::Words) { app.words(now, h) } else { None };
        // a song without words has the cover in the middle, and says so under it
        let note = match words.as_deref() { Some(Words::Missing) => "No lyrics were found for this song", Some(Words::Instrumental) => "Instrumental", _ => "" };
        let side = self.full.side.filter(|_| note.is_empty());
        let split = kit::spring(ctx, Id::unique("two halves"), if side.is_some() { 1.0 } else { 0.0 }, (1.0, 170.0)).x.clamp(0.0, 1.0);
        let two = all.width() >= 800.0;
        let (w, high) = (all.width(), all.height());

        // where everything is: with the cover in the middle, and with something beside it (or under it in a narrow window)
        let half = (high * 0.5).min(w * if two { 0.34 } else { 0.62 });
        // a large window has larger letters and keys
        let big = (half / 290.0).clamp(1.0, 1.6);
        let under = 212.0 * big;
        let pic = half.min(high - 106.0 - under).max(110.0);
        let one = |cx: f32| { let top = all.top() + ((high - pic - under) / 2.0).max(56.0); let c = Rect::from_min_size(pos2(all.left() + cx - pic / 2.0, top), Vec2::splat(pic)); let wide = pic.max(270.0); (c, Rect::from_min_size(pos2(c.center().x - wide / 2.0, c.bottom() + 16.0), vec2(wide, 42.0 * big)), pos2(c.center().x, c.bottom() + 16.0 + 68.0 * big), wide) };
        let a = one(w / 2.0);
        let b = if two { one(w * 0.255) } else {
            let c = Rect::from_min_size(pos2(all.left() + 24.0, all.top() + 66.0), Vec2::splat(60.0));
            (c, Rect::from_min_max(pos2(c.right() + 14.0, c.top() + 9.0), pos2(all.right() - 24.0, c.top() + 51.0)), pos2(all.center().x, all.bottom() - 138.0), (w - 48.0).min(460.0))
        };
        let (cover, title, line, long) = (between(a.0, b.0, split), between(a.1, b.1, split), a.2.lerp(b.2, split), mix(a.3, b.3, split));
        let beside = if two { let x = all.left() + w * 0.255 + pic.max(270.0) / 2.0 + (w * 0.065).max(34.0); Rect::from_min_max(pos2(x, all.top()), pos2(all.right() - (w * 0.045).max(30.0), all.bottom())) } else { Rect::from_min_max(pos2(all.left() + 28.0, cover.bottom()), pos2(all.right() - 28.0, line.y - 16.0)) };

        let mut back = Backdrop { veil: (over * 1.5).min(1.0), patches, ..Default::default() };
        glass.dim = ((over - 0.42) / 0.58).max(0.0);
        let keys = glass.dim;
        let (left, right, low) = (Rect::from_min_size(all.min + Vec2::splat(EDGE), Vec2::splat(44.0)), Rect::from_min_max(pos2(all.right() - EDGE - 44.0 - self.full.loud * OUT, all.top() + EDGE), pos2(all.right() - EDGE, all.top() + EDGE + 44.0)), Rect::from_min_size(all.max - vec2(EDGE + 88.0, EDGE + 44.0), vec2(88.0, 44.0)));
        for r in [left, right, low] { glass.bar(&k, r, 100.0); }

        let me = LayerId::new(Order::Middle, Id::unique("full player"));
        ctx.move_to_top(me);
        layer(ctx, "full player", Order::Middle, all, |ui| {
            // pulled down it goes back into the player bar; scrolled down too, where nothing else scrolls
            let pull = ui.interact(all, Id::unique("pull the player"), Sense::drag());
            if pull.dragged() || pull.drag_stopped() { self.full.pulled(ctx, &pull, high, true); }
            let free = side.is_none() || ctx.input(|i| i.pointer.latest_pos()).is_some_and(|p| if two { p.x < beside.left() - 24.0 } else { p.y < beside.top() || p.y > beside.bottom() });
            if self.full.open && over > 0.9 && free && self.menu.is_none() && ctx.input(|i| i.smooth_scroll_delta.y) < -6.0 { self.wheel.stop(); self.full.close(ctx); }
            // the words and the queue first: the keys at the edges lie over them
            let there = ((split - 0.4) / 0.6).max(0.0) * keys;
            match (side, words.as_deref()) {
                (Some(Half::Queue), _) => {
                    let r = if two { beside.with_min_y(all.top() + 68.0).with_max_y(all.bottom() - 68.0) } else { beside.with_min_y(beside.top() + 10.0) };
                    let k = k.clone();
                    part(ui, all, "beside", |ui| { ui.multiply_opacity(there); self.queue(ui, app, &k, Lay { r: r.expand2(vec2(24.0, 0.0)), head: 4.0, foot: 8.0, wide: r.width(), name: 42.0, cards: false, small: r.width() < 380.0 }); });
                }
                (Some(Half::Words), Some(Words::Failed(why))) => { kit::lines(ui.painter(), pos2(beside.left(), beside.center().y - 30.0), &format!("The lyrics cannot be had: {why}"), 17.0, 550.0, see(k.p.muted, there), beside.width()); }
                (Some(Half::Words), Some(w)) => self.words(ui, app, w, &t.id, beside, two, h, now, there, contrast, &mut back),
                (Some(Half::Words), None) => {
                    if self.full.made.0 != t.id { self.full.made = (t.id.clone(), 0, 0, 0); self.full.since = now; self.full.rows.clear(); }
                    if now - self.full.since > 0.7 { kit::text(ui.painter(), pos2(beside.left(), beside.center().y), Align2::LEFT_CENTER, "Looking for the lyrics…", 17.0, 550.0, see(k.p.muted, there), beside.width()); } else { ui.ctx().request_repaint_after_secs(0.2); }
                }
                _ => {}
            }

            // the cover comes out of the player bar and goes back into it
            let home = self.full.home;
            let c = between(home, cover, over);
            let round = mix(16.0, 10.0, over);
            let soft = (c.width() / 120.0).min(4.0);
            for i in 1..11 { kit::fill(ui.painter(), c.translate(vec2(0.0, 3.0 * soft * over)).expand(i as f32 * soft), round + i as f32 * soft, Color32::from_black_alpha((7.0 * over) as u8)); }
            let px = c.width() * ui.pixels_per_point();
            self.cover_of(ui, app, t.cover.as_deref(), c, round, if px > 700.0 { 1200 } else { 640 });

            ui.multiply_opacity(keys);
            ui.interact(title, Id::unique("song here"), Sense::hover()).widget_info(|| egui::WidgetInfo::labeled(Role::Label, true, format!("{}, {}{}{note}", t.title, t.artist_name, if note.is_empty() { "" } else { ". " })));
            let p = ui.painter();
            kit::text(p, pos2(title.left(), title.top() + 11.0 * big), Align2::LEFT_CENTER, &t.title, 17.0 * big, 650.0, k.p.fg, title.width());
            let from = t.album_title.as_deref().filter(|a| *a != t.title).map_or(t.artist_name.clone(), |a| format!("{} — {a}", t.artist_name));
            kit::text(p, pos2(title.left(), title.top() + 33.0 * big), Align2::LEFT_CENTER, &from, 14.5 * big, 450.0, k.p.muted, title.width());
            if !note.is_empty() { kit::text(p, pos2(all.center().x, all.bottom() - EDGE - 22.0), Align2::CENTER_CENTER, note, 13.5, 500.0, k.p.muted, w - 240.0); }

            let song = if app.over { 0.0 } else { h.length };
            if self.scrub.is_some_and(|s| s.1 > 0.0 && (now - s.1 > 0.6 || (h.pos / song.max(0.1) - s.0 as f64).abs() < 0.01)) { self.scrub = None; }
            let at = self.scrub.map_or(if song > 0.0 { (h.pos / song) as f32 } else { 0.0 }, |s| s.0).clamp(0.0, 1.0);
            let bar = Rect::from_center_size(line, vec2(long, 22.0));
            ui.add_enabled_ui(song > 0.0, |ui| {
                if let Some(s) = kit::thin(ui, &k, bar, Id::unique("seek here"), at, "Place in the song", &|v| format!("{} of {}", clock(v as f64 * song), clock(song)), if song > 0.0 { (5.0 / song) as f32 } else { 0.05 }) {
                    if s.done { app.seek(s.value as f64 * song); self.scrub = Some((s.value, now)); self.full.hand = None; } else { self.scrub = Some((s.value, 0.0)); }
                }
            });
            let p = ui.painter();
            kit::text(p, pos2(bar.left(), line.y + 17.0 * big), Align2::LEFT_CENTER, &clock(at as f64 * song), 12.0 * big, 500.0, k.p.muted, 90.0);
            kit::text(p, pos2(bar.right(), line.y + 17.0 * big), Align2::RIGHT_CENTER, &if h.loading && !app.over { "…".into() } else { format!("−{}", clock((1.0 - at as f64) * song)) }, 12.0 * big, 500.0, k.p.muted, 90.0);

            let y = line.y + 56.0 * big;
            let bare = |ui: &Ui, x: f32, size: f32, icon: &str, label: &str, strong: bool| { let mut k = k.clone(); if strong { k.p.muted = k.p.fg; } kit::key(ui, &k, pos2(line.x + x, y), size * big, icon, label, false, true) };
            let end = (long / 2.0 - 18.0).min(150.0 * big);
            if app.line.state.active.len() > 1 && bare(ui, -end, 42.0, ic::SHUFFLE, "Shuffle the rest of this lineup", false).clicked() { let n = app.line.state.active.len(); app.mix(Part::List, 0, n); self.drags += 1; }
            if bare(ui, -66.0 * big, 52.0, ic::BACK, "Previous", true).clicked() { app.back(); }
            let on = app.playing();
            if bare(ui, 0.0, 64.0, if on { ic::PAUSE } else { ic::PLAY }, if on { "Pause" } else { "Play" }, true).clicked() { app.toggle(); }
            if bare(ui, 66.0 * big, 52.0, ic::NEXT, "Next", true).clicked() { app.skip(); }
            if let Some(a) = &t.album_id && bare(ui, end, 42.0, ic::DISC, "Go to album", false).clicked() { self.act(ctx, app, Act::Open(a.clone())); }

            self.rate(ui, app, &k, &t.id, pos2(line.x, y + 50.0 * big), big.min(1.2), true);

            // the edges
            if kit::key(ui, &k, left.center(), 44.0, ic::CLOSE, "Close the player", false, true).clicked() { self.full.close(ctx); }
            self.full.loud = self.volume(ui, app, &k, glass, pos2(right.right() - 22.0, right.center().y), 44.0);
            // the light flows from one to the other, and fades when the one that is on is pressed again
            let any = kit::ease(ui.ctx(), Id::unique("half on"), self.full.side.is_some(), 0.14, 0.14);
            let to = match self.full.side { Some(Half::Words) => Some(low.left() + 22.0), Some(Half::Queue) => Some(low.right() - 22.0), None => None };
            let was: Id = Id::unique("half at");
            if let Some(to) = to && any < 0.2 { ui.data_mut(|d| d.insert_temp(was, Spring::at(to))); }
            let at = match to { Some(to) => kit::spring(ui.ctx(), was, to, (0.74, 460.0)), None => ui.data(|d| d.get_temp(was)).unwrap_or(Spring::at(low.left() + 22.0)) };
            // it stretches a little on its way
            let long = (at.v.abs() * 0.012).min(12.0);
            if any > 0.0 { kit::fill(ui.painter(), Rect::from_center_size(pos2(at.x, low.center().y), vec2(36.0 + long, 36.0 - long * 0.3)), 18.0, see(k.p.fg, 0.92 * any)); }
            for (x, icon, label, what) in [(low.left() + 22.0, ic::LYRICS, "Lyrics", Half::Words), (low.right() - 22.0, ic::LIST, "Queue", Half::Queue)] {
                let on = self.full.side == Some(what);
                let r = Rect::from_center_size(pos2(x, low.center().y), Vec2::splat(36.0));
                let q = kit::named(ui, r, Id::unique(("half", label)), label, Some(on), Sense::click());
                let s = kit::squeeze(ui, &q, 0.88);
                let lit = any * (1.0 - (at.x - x).abs() / 30.0).clamp(0.0, 1.0);
                if !on { kit::glow(ui, &k, &q, r, 18.0); }
                ic::draw(ui.painter(), icon, Rect::from_center_size(r.center(), Vec2::splat(18.0 * s)), blend(k.p.fg, k.p.accent_ink, lit));
                kit::ring(ui, &k, &q, r, 18.0);
                // once more puts it away: the cover takes the middle
                if q.clicked() { self.full.side = if on { None } else { Some(what) }; self.full.hand = None; self.drag = None; }
            }
        });
        glass.dim = 1.0;
        glass.full = Some(back);
    }

    #[allow(clippy::too_many_arguments)]
    fn words(&mut self, ui: &mut Ui, app: &mut App, words: &Words, id: &str, r: Rect, two: bool, h: &Heard, now: f64, there: f32, contrast: bool, back: &mut Backdrop) {
        let ctx = ui.ctx().clone();
        let texts: Vec<&String> = match words { Words::Timed(l) => l.iter().map(|l| &l.text).collect(), Words::Plain(l) => l.iter().collect(), _ => return };
        let lines = if let Words::Timed(l) = words { Some(l) } else { None };
        let size = (r.width() * if lines.is_some() { 0.064 } else { 0.048 }).min(r.height() * 0.115).clamp(19.0, 58.0).round();
        let gap = if lines.is_some() { size * 0.95 } else { size * 0.32 };
        let galley = |s: &str| { let mut j = kit::wrapped(s, size, 700.0, Color32::WHITE, r.width()); for s in &mut j.sections { s.format.line_height = Some(size * 1.24); } ctx.fonts_mut(|f| f.layout_job(j)) };
        // where a line stands when it is sung
        let (hold, fade) = if two { (r.top() + r.height() * 0.33, [r.top() + 40.0, r.top() + 120.0, r.bottom() - 130.0, r.bottom() - 56.0]) } else { (r.top() + r.height() * 0.25, [r.top() + 4.0, r.top() + 34.0, r.bottom() - 60.0, r.bottom() - 6.0]) };
        let hold = if lines.is_some() { hold } else { fade[1] + 6.0 };
        let at = lines.and_then(|l| lyrics::now(l, if app.over { 0.0 } else { h.pos } + lyrics::EARLY));
        // the next line lights up on time, not at the next of the four pictures a second
        if let (Some(l), true) = (lines, app.playing()) && let Some(n) = l.get(at.map_or(0, |i| i + 1)) { ctx.request_repaint_after_secs(((n.at - lyrics::EARLY - h.pos).max(0.0) + 0.004) as f32); }

        let f = &mut self.full;
        let made = (id.to_owned(), texts.len(), r.width().round() as u32, size as u32);
        let fresh = f.made != made || f.rows.len() != texts.len();
        if fresh {
            if f.made.0 != id { f.hand = None; }
            f.high = texts.iter().map(|t| if t.is_empty() { size * 0.7 } else { galley(t).size().y }).collect();
            f.tops = f.high.iter().scan(0.0, |y, h| { let top = *y; *y += h + gap; Some(top) }).collect();
            f.rows = texts.iter().map(|_| Row { y: Spring::default(), blur: 0.0, strong: 0.0, white: 0.0 }).collect();
            (f.made, f.since) = (made, now);
            if lines.is_none() { f.scroll = 0.0; }
        }
        let end = f.tops.last().copied().unwrap_or(0.0);
        // without times everything can be seen up to its last line
        let far = if lines.is_some() { end } else { (end + f.high.last().unwrap_or(&0.0) - (fade[2] - hold)).max(0.0) };
        let seat = at.map_or(0.0, |i| f.tops[i]);
        let mut by = 0.0;
        if ui.rect_contains_pointer(Rect::from_min_max(pos2(r.left() - 20.0, r.top()), pos2(ctx.content_rect().right(), r.bottom()))) && self.menu.is_none() { by -= ctx.input(|i| i.smooth_scroll_delta.y); }
        if ctx.memory(|m| m.focused().is_none()) { by += ctx.input_mut(|i| { use egui::{Key, Modifiers}; let n = |i: &mut egui::InputState, k| i.count_and_consume_key(Modifiers::NONE, k) as f32; let page = r.height() * 0.6; (n(i, Key::ArrowDown) - n(i, Key::ArrowUp)) * 60.0 + (n(i, Key::PageDown) - n(i, Key::PageUp)) * page }); }
        if by != 0.0 { if f.hand.is_none() && lines.is_some() { f.scroll = f.rows.get(at.unwrap_or(0)).map_or(seat, |row| hold + seat - row.y.x); } f.scroll = (f.scroll + by).clamp(0.0, far); f.hand = Some(now); }
        if let Some(t) = f.hand && lines.is_some() { if now - t > REST { f.hand = None; ctx.request_repaint(); } else { ctx.request_repaint_after_secs((REST - (now - t)) as f32 + 0.01); } }
        let hand = f.hand.is_some() || lines.is_none();
        let from = if hand { f.scroll } else { seat };

        let sheet = ctx.layer_painter(LayerId::new(Order::Debug, Id::unique("words")));
        let (dt, scale) = (kit::dt(&ctx), ctx.pixels_per_point());
        let quick = if calm() || fresh { 1.0 } else { 1.0 - (-dt * 9.0).exp() };
        // soft letters are left out where less movement or more contrast is wanted
        let soft = !calm() && !contrast;
        let came = if calm() { 1.0 } else { (((now - f.since) / 0.35) as f32).min(1.0) };
        if came < 1.0 { ctx.request_repaint(); }
        let mut key = std::hash::DefaultHasher::new();
        std::hash::Hash::hash(&f.made, &mut key);
        let (mut click, mut look, mut blurred) = (None, None, false);
        for (i, text) in texts.iter().enumerate() {
            let to = hold + f.tops[i] - from;
            let row = &mut f.rows[i];
            let off = |y: f32| y + f.high[i] < r.top() - 20.0 || y > r.bottom() + 20.0;
            // lines further down follow a little later
            let after = i as f32 - at.unwrap_or(0) as f32;
            if fresh || by != 0.0 || (hand && f.hand == Some(now)) || (off(to) && off(row.y.x)) { row.y = Spring::at(to); } else if row.y.step(to, (1.0, 130.0 / (1.0 + 0.16 * after.clamp(0.0, 8.0))), dt, 0.05) { ctx.request_repaint(); }
            if off(row.y.x) || text.is_empty() || back.lines.len() >= 24 { row.strong = 0.0; continue; }
            let y = (row.y.x * scale).round() / scale;
            let g = galley(text);
            let box_ = Rect::from_min_size(pos2(r.left(), y), vec2(g.size().x.max(40.0), f.high[i]));
            let mine = at == Some(i);
            let mut hot = false;
            // a line that has faded out is not there for the pointer either
            if box_.center().y > fade[0] && box_.center().y < fade[3] {
                let area = box_.expand2(vec2(10.0, gap * 0.4));
                if lines.is_some() && **text != lyrics::REST {
                    let q = kit::named(ui, area, Id::unique(("words", i)), text, Some(mine), Sense::click());
                    hot = q.hovered() || q.has_focus();
                    if q.gained_focus() { look = Some(f.tops[i]); }
                    if q.clicked() { click = Some(i); }
                    if q.has_focus() { kit::rim(ui.painter(), area.expand(2.0), 12.0, 2.0, |_| Color32::WHITE); }
                } else if lines.is_none() { let q = ui.interact(area, Id::unique(("words", i)), Sense::hover()); q.widget_info(|| egui::WidgetInfo::labeled(Role::Label, true, text)); }
            }
            let away = after.abs();
            let (blur, strong, white) = if lines.is_none() { (0.0, 0.92, 1.0) } else if mine { (0.0, 1.0, 1.0) }
                else if contrast { (0.0, 0.8, 1.0) } else if hot { (0.0, 0.95, 0.6) } else if hand || !soft { (0.0, 0.72, 0.0) }
                else { ((0.45 + 0.42 * away).min(2.0), (0.74 - 0.075 * away).max(0.36), 0.0) };
            let ease = |x: &mut f32, to: f32| { *x += (to - *x) * quick; if (*x - to).abs() < 0.004 { *x = to; } else { ctx.request_repaint(); } };
            ease(&mut row.blur, blur); ease(&mut row.strong, strong); ease(&mut row.white, white);
            blurred |= row.blur > 0.0;
            std::hash::Hash::hash(&(i, (y * scale).round() as i32), &mut key);
            sheet.galley(pos2(r.left(), y), g, Color32::WHITE);
            back.lines.push(Verse { rect: box_.expand2(vec2(size * 0.35, gap * 0.5)), blur: row.blur, strong: row.strong * there * came, white: row.white });
        }
        std::hash::Hash::hash(&blurred, &mut key);
        (back.fade, back.size, back.key) = (fade, size, std::hash::Hasher::finish(&key).max(1));
        if let Some(y) = look { (f.scroll, f.hand) = (y.min(far), Some(now)); ctx.request_repaint(); }
        if let (Some(i), Some(l)) = (click, lines) { app.seek(l[i].at.max(0.0)); f.hand = None; ctx.request_repaint(); }
    }
}
