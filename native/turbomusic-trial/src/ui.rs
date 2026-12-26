//! What is on the screen: the pages (albums, one album, songs, the queue, the settings), the player bar and the dock, and the sheet for the sound.
//! Only one thing lies over the page at a time: whatever opens closes what it would cover (`clear`).
//! The full-screen player is in full.rs.
//! The page is in egui's Background order, everything on glass in Middle, a menu in Foreground (see glass.rs).

#[path = "full.rs"]
mod full;

use crate::app::{App, Part, clock, day};
use crate::dock::{self, Dock, Tab};
use crate::eq;
use crate::goo::Goo;
use crate::icons as ic;
use crate::kit::{self, Glass, GooShape, Kit, Palette, blend, see, white};
use crate::net::Server;
use crate::player::Heard;
use crate::times;
use crate::wheel::Wheel;
use egui::{Align2, Color32, Context, CornerRadius, Id, Order, Pos2, Rect, Response, ScrollArea, Sense, Ui, UiBuilder, Vec2, pos2, vec2};
use std::sync::Arc;
use turbomusic_client::pages;
use turbomusic_core::queue::Source;

#[derive(Clone)]
pub enum Act { Open(String), Album(String, bool), Song(Arc<Vec<String>>, String, Source), /** the songs, what they come from, and whether at the front */ Queue(Vec<String>, Option<String>, bool), Thumb(String, bool), Remember(String, i32), Order(&'static str), Flip(bool), Preset(usize), Drop(Part, usize), Motion(&'static str) }
#[derive(Clone)]
pub struct Item { label: String, icon: Option<&'static str>, on: bool, act: Act }
fn item(label: &str, icon: &'static str, act: Act) -> Item { Item { label: label.into(), icon: Some(icon), on: false, act } }
fn choice(label: &str, on: bool, act: Act) -> Item { Item { label: label.into(), icon: None, on, act } }

struct Menu { goo: Goo, worn: Id, face: Option<&'static str>, title: String, items: Vec<Item>, back: Option<Id>, fresh: bool }
/// what asked for a menu; it opens once everything is drawn
struct Ask { from: Rect, worn: Id, face: Option<&'static str>, glass: bool, title: String, items: Vec<Item>, keyboard: bool, /** asked for on the sheet, which then stays */ sheet: bool }
#[derive(Clone, Copy, PartialEq)]
pub enum Sheet { Sound, Queue, Dock }

const WIDE: f32 = 236.0;
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page { Albums, Songs, Queue, Settings }
/// What can be in the dock: the library as one page, any page of it on its own, the queue, the settings.
const PLACES: [(&str, Tab); 5] = [("library", Tab { icon: ic::LIBRARY, label: "Library" }), ("albums", Tab { icon: ic::DISC, label: "Albums" }), ("songs", Tab { icon: ic::SONGS, label: "Songs" }), ("queue", Tab { icon: ic::QUEUE, label: "Queue" }), ("settings", Tab { icon: ic::SETTINGS, label: "Settings" })];
/// The pages of the library, as the switch at the top shows them.
const SUBS: [(Page, &str, &str); 2] = [(Page::Albums, "albums", "Albums"), (Page::Songs, "songs", "Songs")];
/// The dock as it is set, without what is unknown; the settings and a way to the music are always in it.
fn places(set: &[String]) -> Vec<&'static str> {
    let mut v: Vec<&'static str> = Vec::new();
    for s in set { if let Some(p) = PLACES.iter().find(|p| p.0 == s) && !v.contains(&p.0) { v.push(p.0); } }
    if !v.iter().any(|p| matches!(*p, "library" | "albums" | "songs")) { v.insert(0, "library"); }
    if !v.contains(&"settings") { v.push("settings"); }
    v
}

const ROW: f32 = 44.0;
const BAR: f32 = 80.0;
/// where a page starts and what it leaves free at its end
const HEAD: f32 = 24.0 + TOP + 18.0;
const EDGE: f32 = 12.0;
/// the block of thumbs, rating and memories
const BLOCK: f32 = 131.0;
/// how far the volume's slider comes out
const OUT: f32 = 136.0;
const TOP: f32 = 50.0;

pub struct View {
    k: Kit, dressed: String, pub palettes: Vec<(String, Palette)>,
    words: String, album: Option<String>, since: f64, list: (Vec<String>, Arc<Vec<String>>), made_for: (u64, String, String, bool), of: u64, fresh_page: bool,
    pub page: Page, dock: Dock, /** where the open album was opened from */ from: Page, songs: Arc<Vec<String>>, songs_for: (u64, String, String, bool), fresh_songs: bool, fresh_queue: bool, fresh_settings: bool, full: full::Full,
    /// how the grid lay last: how far down, the first album seen, how many in a row, how high a row; and that album when the list changed under it
    lay: (f32, usize, usize, f32), hold: Option<String>, pub wheel: Wheel, down: bool, noted: (bool, bool), copied: f64,
    menu: Option<Menu>, ask: Option<Ask>, sheet: Option<Sheet>, code: String, code_error: bool,
    scrub: Option<(f32, f64)>, drag: Option<Drag>, drags: u64,
    /// what the sheet shows, also while it goes; the page of the dock it was opened from; how far the player bar has come; lineups that are folded
    shown: Sheet, on_sheet: bool, via: &'static str, up: f32, folded: std::collections::HashSet<String>, mover: Option<Drag>,
}
struct Drag { from: usize, grab: f32, y: f32 }
/// How the queue is laid out: in a column of the page, in a half of the player or on the small sheet, which leaves out the names in its headings.
struct Lay { r: Rect, head: f32, foot: f32, wide: f32, name: f32, cards: bool, small: bool }

fn dim(ctx: &Context) -> f32 { ctx.data(|d| d.get_temp(Id::unique("dim"))).unwrap_or(1.0) }
fn layer<R>(ctx: &Context, id: &str, order: Order, r: Rect, f: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Area::new(Id::unique(id)).order(order).fixed_pos(r.min).constrain(false).fade_in(false).show(ctx, |ui| {
        ui.set_clip_rect(ctx.content_rect());
        ui.allocate_rect(r, Sense::click_and_drag());
        // what goes away while the full-screen player comes
        ui.multiply_opacity(dim(ctx));
        f(ui)
    }).inner
}
/// a part of the page on its own, for what fades or is cut off
fn part<R>(ui: &mut Ui, r: Rect, id: impl std::hash::Hash + std::fmt::Debug, f: impl FnOnce(&mut Ui) -> R) -> R { ui.scope_builder(UiBuilder::new().max_rect(r).id_salt(id), f).inner }
/// how far a spring (damping .7, stiffness 420) that started `t` seconds ago has come
fn came(t: f32) -> f32 { if t <= 0.0 { return 0.0; } let (z, w) = (0.7f32, 420f32.sqrt()); let d = w * (1.0 - z * z).sqrt(); 1.0 - (-z * w * t).exp() * ((d * t).cos() + z * w / d * (d * t).sin()) }
/// a low window has a shorter equaliser, so that nothing has to be scrolled to
fn sound_less(r: Rect) -> f32 { (396.0 - r.height()).clamp(0.0, 66.0) }
fn plural(n: usize) -> String { if n == 1 { "1 song".into() } else { format!("{n} songs") } }

impl View {
    pub fn new(ctx: &Context, app: &App) -> View {
        kit::fonts(ctx);
        let k = Kit::new(&app.set.palette);
        k.dress(ctx);
        ctx.set_zoom_factor(app.set.zoom);
        View { k, dressed: app.set.palette.clone(), palettes: Palette::all().into_iter().filter(|p| p.1.dark).collect(), words: String::new(), album: None, since: 0.0, list: Default::default(), made_for: (u64::MAX, String::new(), String::new(), false), of: 0, fresh_page: true, page: Page::Albums, dock: Dock::default(), from: Page::Albums, songs: Default::default(), songs_for: (u64::MAX, String::new(), String::new(), false), fresh_songs: true, fresh_queue: true, fresh_settings: true, full: Default::default(), lay: (0.0, 0, 1, 1.0), hold: None, wheel: Wheel::default(), down: true, noted: (false, false), copied: -9.0, menu: None, ask: None, sheet: None, code: String::new(), code_error: false, scrub: None, drag: None, drags: 0, shown: Sheet::Sound, on_sheet: false, via: "library", up: 0.0, folded: Default::default(), mover: None }
    }
    /// what is open, for tries by script
    pub fn open(&self) -> String { format!("page {:?}{}, open: {}", self.page, if self.album.is_some() && self.page == Page::Albums { " (one album)" } else { "" }, [(self.sheet == Some(Sheet::Sound), "sound"), (self.sheet == Some(Sheet::Queue), "queue"), (self.sheet == Some(Sheet::Dock), "pages"), (self.menu.as_ref().is_some_and(|m| !m.goo.closing()), "menu"), (self.full.open, "player")].iter().filter(|x| x.0).map(|x| x.1).collect::<Vec<_>>().join(" + ")) }
    /// what the player bar and the dock take at the foot of the window
    fn low(&self) -> f32 { EDGE + dock::HIGH + (8.0 + BAR) * self.up }
    fn foot(&self) -> f32 { self.low() + EDGE + 8.0 }
    pub fn palette(&self) -> &Palette { &self.k.p }

    pub fn draw(&mut self, ui: &mut Ui, app: &mut App) -> Glass {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        if app.set.palette != self.dressed { self.k = Kit::new(&app.set.palette); self.k.dress(&ctx); self.dressed = app.set.palette.clone(); }
        app.set.zoom = ctx.zoom_factor();
        kit::CALM.store(match app.set.motion.as_str() { "less" => true, "full" => false, _ => crate::calm::STILL.load(std::sync::atomic::Ordering::Relaxed) }, std::sync::atomic::Ordering::Relaxed);
        let heard = app.tick(now);
        // the wheel's way in this picture; egui hands it to whatever lies under the pointer
        let by = if ctx.current_pass_index() == 0 { let (dt, scale) = ctx.input(|i| (i.stable_dt, i.pixels_per_point)); self.wheel.step(dt.min(0.05), scale) } else { 0.0 };
        if by != 0.0 { ctx.input_mut(|i| i.smooth_scroll_delta.y += by); }
        if self.wheel.busy() { ctx.request_repaint(); }
        app.covers.turn(&ctx, self.wheel.busy() || ctx.input(|i| i.smooth_scroll_delta.y != 0.0));
        if self.since == 0.0 { self.since = now; }
        let mut glass = Glass::default();
        let all = ctx.content_rect();
        self.keys(&ctx, app);
        // egui hides an area in the first picture it is ever in; what opens later is shown to it now, empty
        if !self.noted.0 { for (id, order) in [("menu", Order::Foreground), ("full player", Order::Middle), ("a sheet", Order::Middle), ("back", Order::Middle), ("notice", Order::Middle)] { egui::Area::new(Id::unique(id)).order(order).fixed_pos(all.min).constrain(false).interactable(false).show(&ctx, |_| {}); } }

        let made = (app.version, self.words.clone(), app.set.sort.clone(), app.set.down);
        if self.made_for != made {
            // another order or server lets the list come in again; new words, and what is new on the server, change it in place
            let again = self.of != app.which() || self.list.0.is_empty() || (&self.made_for.2, self.made_for.3) != (&made.2, made.3);
            if self.made_for.1 == made.1 { if again { self.since = now; self.fresh_page = true; } else if self.lay.0 > self.lay.3 / 2.0 { self.hold = self.list.0.get(self.lay.1).cloned(); } }
            let (albums, songs) = app.shown(&self.words);
            self.list = (albums, Arc::new(songs));
            (self.made_for, self.of) = (made, app.which());
        }
        if self.album.as_ref().is_some_and(|a| app.lib.album(a).is_none()) { self.album = None; }

        // without a song there is no player bar
        self.up = kit::spring(&ctx, Id::unique("player bar up"), if app.current().is_some() { 1.0 } else { 0.0 }, (0.86, 340.0)).x;
        if app.current().is_none() && matches!(self.sheet, Some(Sheet::Sound | Sheet::Queue)) { self.sheet = None; }

        // the full-screen player over it: 0 closed, 1 open. While it covers everything, the page and its bars are not drawn at all.
        let over = self.full.come(&ctx, app);
        if over < 1.0 {
            part(ui, all, "page", |ui| {
                if over > 0.0 { ui.disable(); ui.set_opacity(1.0); }
                match (self.page, self.album.clone()) { (Page::Albums, Some(a)) => self.album_page(ui, app, all, &a, now), (Page::Albums, None) => self.grid(ui, app, all, now), (Page::Songs, _) => self.song_page(ui, app, all, now), (Page::Queue, _) => self.queue_page(ui, app, all), (Page::Settings, _) => self.settings_page(ui, app, all, now) }
            });
        }
        crate::glass::mark(&ctx, Order::Background);

        if over < 1.0 {
            // they are gone before the player's own controls come
            glass.dim = (1.0 - over * 2.4).max(0.0);
            ctx.data_mut(|d| d.insert_temp(Id::unique("dim"), glass.dim));
            self.top(&ctx, app, &mut glass, all);
            self.bar(&ctx, app, &mut glass, all, &heard, now);
            self.docked(&ctx, app, &mut glass, all);
            self.sheets(&ctx, app, &mut glass, all);
            glass.dim = 1.0;
            ctx.data_mut(|d| d.insert_temp(Id::unique("dim"), 1f32));
        }
        if over > 0.0 { self.player(&ctx, app, &mut glass, all, &heard, now, over); }
        self.pill(&ctx, app, &mut glass, all);
        crate::glass::mark(&ctx, Order::Middle);
        self.menus(&ctx, app, &mut glass, all);
        crate::glass::mark(&ctx, Order::Foreground);
        crate::glass::mark(&ctx, Order::Tooltip);

        app.covers.ask();
        if let Some(s) = app.covers.again(now) { ctx.request_repaint_after_secs(s as f32); }
        if !std::mem::replace(&mut self.noted.0, true) { times::note("The window is drawn"); }
        if app.ready && !std::mem::replace(&mut self.noted.1, true) { times::note(format!("The albums are on the screen: {}", times::thousands(self.list.0.len()))); }

        // while a song plays the time goes on; nothing else redraws by itself
        if app.playing() { ctx.request_repaint_after_secs(0.25); }
        if app.notice.is_some() || app.unsaved() { ctx.request_repaint_after_secs(0.8); }
        glass
    }

    fn keys(&mut self, ctx: &Context, app: &mut App) {
        use egui::{Key, Modifiers};
        let typing = ctx.egui_wants_keyboard_input();
        let idle = ctx.memory(|m| m.focused().is_none());
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) { self.clear(ctx); self.full.close(ctx); ctx.memory_mut(|m| m.request_focus(Id::unique("search"))); }
        if ctx.input_mut(|i| i.key_pressed(Key::Escape)) {
            if let Some(m) = &mut self.menu { m.goo.close(); } else if self.drag.take().is_some() {} else if self.full.open { self.full.close(ctx); } else if self.sheet.is_some() { self.sheet = None; } else if !self.words.is_empty() { self.words.clear(); } else if self.page == Page::Albums && self.album.is_some() { self.leave(ctx); }
        }
        if idle && !typing && self.menu.is_none() && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Space)) { app.toggle(); }
        if !typing { if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::ArrowRight)) { app.skip(); } if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::ArrowLeft)) { app.back(); } }
    }
    fn leave(&mut self, ctx: &Context) { self.wheel.stop(); self.album = None; self.page = self.from; self.since = ctx.input(|i| i.time); }
    /// Something else opens: what lies over the page goes.
    fn clear(&mut self, ctx: &Context) { self.sheet = None; (self.drag, self.mover) = (None, None); self.ask = None; if let Some(m) = &mut self.menu && !m.goo.closing() { m.goo.close(); ctx.request_repaint(); } }
    /// Which of the dock's places is open.
    fn spot(&self, dock: &[&str]) -> &'static str {
        let own = match self.page { Page::Queue => "queue", Page::Settings => "settings", Page::Songs => "songs", Page::Albums => "albums" };
        if matches!(self.page, Page::Albums | Page::Songs) {
            if (self.via == "library" || self.via == own) && dock.contains(&self.via) { return self.via; }
            if dock.contains(&"library") { return "library"; }
        }
        own
    }
    /// A place of the dock, or the start of it when it is open.
    fn go(&mut self, ctx: &Context, app: &mut App, place: &'static str) {
        let dock = places(&app.set.dock);
        let here = self.spot(&dock) == place;
        let page = match place { "library" if here => self.page, "library" => SUBS.iter().find(|x| x.1 == app.set.sub).map_or(Page::Albums, |x| x.0), "songs" => Page::Songs, "queue" => Page::Queue, "settings" => Page::Settings, _ => Page::Albums };
        self.via = place;
        self.visit(ctx, page, here);
    }
    fn visit(&mut self, ctx: &Context, p: Page, again: bool) {
        self.wheel.stop();
        self.since = ctx.input(|i| i.time);
        self.clear(ctx);
        if p != self.page || !again { self.page = p; if p == Page::Albums && !again && self.album.is_some() && self.from != Page::Albums { self.album = None; self.from = Page::Albums; } return; }
        match p { Page::Albums if self.album.is_some() => { self.album = None; self.from = Page::Albums; } Page::Albums => self.fresh_page = true, Page::Songs => self.fresh_songs = true, Page::Queue => self.fresh_queue = true, Page::Settings => self.fresh_settings = true }
    }
    fn open_album(&mut self, ctx: &Context, id: &str) { self.clear(ctx); self.full.close(ctx); if self.page != Page::Albums || self.album.is_none() { self.from = self.page; } self.page = Page::Albums; self.wheel.stop(); self.album = Some(id.into()); self.since = ctx.input(|i| i.time); self.fresh_page = true; }

    fn act(&mut self, ctx: &Context, app: &mut App, a: Act) {
        match a {
            Act::Open(id) => { if self.page == Page::Albums { self.words.clear(); } self.open_album(ctx, &id); }
            Act::Album(id, mixed) => app.play_album(&id, None, mixed),
            Act::Song(list, id, source) => app.play_list(&list, Some(&id), source, false),
            Act::Queue(ids, from, first) => app.enqueue(&ids, from.as_deref(), first),
            Act::Thumb(id, up) => app.thumb(&id, up),
            Act::Remember(id, by) => app.remember(&id, by),
            Act::Order(o) if self.page == Page::Songs => { if app.set.song_sort != o { app.set.song_down = matches!(o, "released" | "rating"); } app.set.song_sort = o.into(); }
            Act::Flip(d) if self.page == Page::Songs => app.set.song_down = d,
            Act::Order(o) => { if app.set.sort != o { app.set.down = matches!(o, "released" | "rating" | "tracks"); } app.set.sort = o.into(); }
            Act::Flip(d) => app.set.down = d,
            Act::Preset(i) => app.bands(eq::PRESETS[i].1),
            Act::Motion(m) => app.set.motion = m.into(),
            Act::Drop(p, i) => app.clear(p, i, 1),
        }
    }

    fn cover(&self, ui: &Ui, app: &mut App, id: Option<&str>, r: Rect, round: f32, big: bool) { self.cover_of(ui, app, id, r, round, if big { 640 } else { 256 }); }
    fn cover_of(&self, ui: &Ui, app: &mut App, id: Option<&str>, r: Rect, round: f32, side: u32) {
        let p = ui.painter();
        let now = ui.input(|i| i.time);
        let got = id.and_then(|c| app.covers.get(c, side, now).or_else(|| (side > 256).then(|| app.covers.get(c, 256, now)).flatten()));
        let seen = got.map_or(0.0, |g| (g.1 / 0.18).min(1.0));
        if seen < 1.0 {
            kit::fill(p, r, round, see(self.k.p.raised, 0.8));
            if got.is_none() { ic::draw(p, ic::DISC, Rect::from_center_size(r.center(), Vec2::splat(r.width() * 0.32)), see(self.k.p.muted, 0.6)); } else { ui.ctx().request_repaint(); }
        }
        if let Some((tex, _)) = got { p.add(egui::epaint::RectShape::filled(r, CornerRadius::same(round as u8), white(seen)).with_texture(tex, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)))); }
    }

    /// A right click, or the menu key's stand-in on the keyboard.
    fn context(&mut self, ui: &Ui, q: &Response, title: &str, items: impl FnOnce() -> Vec<Item>) {
        let keyboard = q.has_focus() && ui.input(|i| i.modifiers.shift && i.key_pressed(egui::Key::F10));
        if !q.secondary_clicked() && !keyboard { return; }
        let at = if keyboard { q.rect.center() } else { q.interact_pointer_pos().unwrap_or(q.rect.center()) };
        self.ask = Some(Ask { from: Rect::from_center_size(at, Vec2::splat(14.0)), worn: q.id, face: None, glass: false, title: title.into(), items: items(), keyboard, sheet: self.on_sheet });
    }
    fn from_key(&mut self, q: &Response, face: &'static str, glass: bool, title: &str, items: Vec<Item>) {
        self.ask = Some(Ask { from: Rect::from_center_size(q.rect.center(), q.rect.size()), worn: q.id, face: Some(face), glass, title: title.into(), items, keyboard: q.has_focus(), sheet: false });
    }
    fn worn(&self, id: Id) -> bool { self.menu.as_ref().is_some_and(|m| m.worn == id && m.face.is_some()) }
    /// a key that opens a menu: its face lies on the menu's glass while that hangs on it
    fn menu_key(&self, ui: &Ui, at: Pos2, size: f32, icon: &'static str, label: &str) -> Response {
        let id = ui.scope_id().with(("key", label));
        if self.worn(id) { return kit::press(ui, Rect::from_center_size(at, Vec2::splat(size)), id, label); }
        kit::key(ui, &self.k, at, size, icon, label, false, true)
    }

    // ---- the page

    /// A page with nothing on it says why.
    fn nothing(&self, ui: &Ui, all: Rect, say: &str) {
        let wide = (all.width() - 80.0).min(520.0);
        let mut j = kit::wrapped(say, 17.0, 500.0, self.k.p.muted, wide);
        j.halign = egui::Align::Center;
        let g = ui.painter().layout_job(j);
        ui.painter().galley(pos2(all.center().x, (all.top() + HEAD + all.bottom() - self.foot() - g.size().y) / 2.0), g, self.k.p.muted);
    }

    fn grid(&mut self, ui: &mut Ui, app: &mut App, all: Rect, now: f64) {
        let lib = app.lib.clone();
        let k = self.k.clone();
        if !app.ready || (self.list.0.is_empty() && self.list.1.is_empty()) {
            let say = if !app.ready && app.status.is_empty() { "Opening your library…".into() } else if !app.ready { app.status.clone() } else if self.words.is_empty() { "There are no albums here".into() } else { format!("Nothing called “{}”", self.words.trim()) };
            return self.nothing(ui, all, &say);
        }
        let side = 24.0;
        let gap = 14.0;
        let wide = all.width() - side * 2.0;
        let cols = ((wide + gap) / (176.0 + gap)).floor().max(2.0) as usize;
        let tile = (wide - gap * (cols as f32 - 1.0)) / cols as f32;
        let high = tile + 51.0;
        let rows = self.list.0.len().div_ceil(cols);
        let head = HEAD;
        let albums = rows as f32 * (high + gap);
        let songs = if self.list.1.is_empty() { 0.0 } else { 44.0 + self.list.1.len() as f32 * 52.0 + 24.0 };
        let foot = self.foot();
        let mut s = ScrollArea::vertical().id_salt("albums").auto_shrink(false);
        let held = self.hold.take().and_then(|id| self.list.0.iter().position(|a| *a == id));
        if std::mem::take(&mut self.fresh_page) { self.wheel.stop(); s = s.vertical_scroll_offset(0.0); }
        // albums came in above: the one that was looked at stays where it is
        else if let Some(i) = held { let rows = (i / cols) as f32 - (self.lay.1 / self.lay.2) as f32; if rows != 0.0 { s = s.vertical_scroll_offset((self.lay.0 + rows * (high + gap)).max(0.0)); } }
        s.show_viewport(ui, |ui, view| {
            let (r, _) = ui.allocate_exact_size(vec2(all.width(), head + albums + songs + foot), Sense::hover());
            let at = |i: usize| Rect::from_min_size(pos2(r.left() + side + (i % cols) as f32 * (tile + gap), r.top() + head + (i / cols) as f32 * (high + gap)), vec2(tile, high));
            // one row more than is seen, so that the keyboard can go on
            let first = (((view.top() - head) / (high + gap)).floor() as isize - 1).max(0) as usize;
            let last = ((view.bottom() - head) / (high + gap)).ceil().max(0.0) as usize + 1;
            let seen = ((view.top() - head) / (high + gap)).floor().max(0.0) as usize * cols;
            for i in first * cols..(last * cols).min(self.list.0.len()) {
                let id = self.list.0[i].clone();
                let Some(a) = lib.album(&id) else { continue };
                let g = came((now - self.since) as f32 - 0.024 * i.saturating_sub(seen).min(11) as f32);
                if g < 0.999 && now - self.since < 1.5 { ui.ctx().request_repaint(); }
                let home = at(i);
                let r = Rect::from_center_size(home.center() + vec2(0.0, (1.0 - g) * 34.0), home.size() * (0.92 + 0.08 * g));
                part(ui, r, ("tile", &id), |ui| {
                    ui.multiply_opacity((g * 1.4).min(1.0));
                    let q = kit::press(ui, home, Id::unique(("album", &id)), &format!("{}, {}", a.title, a.artist_name));
                    if q.gained_focus() { ui.scroll_to_rect(home.expand2(vec2(0.0, 90.0)), None); }
                    let s = kit::squeeze(ui, &q, 0.96);
                    let r = Rect::from_center_size(r.center(), r.size() * s);
                    kit::card(ui.painter(), &k, r, k.l.card);
                    let pic = Rect::from_min_size(r.min + Vec2::splat(8.0), Vec2::splat(r.width() - 16.0));
                    self.cover(ui, app, a.cover.as_deref(), pic, k.l.card - 8.0, false);
                    let p = ui.painter();
                    let rw = a.rating.and_then(pages::average).map_or(0.0, |v| kit::badge(p, &k, r.right() - 10.0, pic.bottom() + 36.0, &v, true, 0) + 4.0);
                    kit::text(p, pos2(r.left() + 14.0, pic.bottom() + 9.0), Align2::LEFT_TOP, &a.title, 15.0, 600.0, k.p.fg, r.width() - 28.0);
                    kit::text(p, pos2(r.left() + 14.0, pic.bottom() + 29.0), Align2::LEFT_TOP, &a.artist_name, 13.0, 400.0, k.p.muted, r.width() - 28.0 - rw);
                    kit::glow(ui, &k, &q, r, k.l.card);
                    kit::ring(ui, &k, &q, r, k.l.card);
                    let over = ui.rect_contains_pointer(home) && self.menu.is_none();
                    let show = kit::ease(ui.ctx(), q.id.with("play"), over, 0.12, 0.16);
                    if show > 0.0 {
                        let mut played = false;
                        part(ui, r, "play", |ui| { ui.multiply_opacity(show); played = kit::key(ui, &k, pic.max - Vec2::splat(27.0), 40.0, ic::PLAY, &format!("Play {}", a.title), true, false).clicked(); });
                        if played { app.play_album(&id, None, false); }
                    }
                    if q.clicked() { self.open_album(ui.ctx(), &id); }
                    self.context(ui, &q, &a.title, || vec![item("Play", ic::PLAY, Act::Album(id.clone(), false)), item("Shuffle", ic::SHUFFLE, Act::Album(id.clone(), true)), item("Play next", ic::PLAY_NEXT, Act::Queue(a.track_ids.clone(), Some(format!("Album: {}", a.title)), true)), item("Play last", ic::PLAY_LAST, Act::Queue(a.track_ids.clone(), Some(format!("Album: {}", a.title)), false)), item("Open", ic::DISC, Act::Open(id.clone()))]);
                });
            }
            // what comes next: a screen and a quarter ahead, nearest first, and half a screen behind
            if view.top() != self.lay.0 { self.down = view.top() > self.lay.0; }
            self.lay = (view.top(), seen, cols, high + gap);
            let row = |y: f32| ((y - head) / (high + gap)).max(0.0) as usize;
            let (from, to) = (row(view.top()), row(view.bottom()));
            let ahead = |down: bool, far: f32| -> Vec<usize> { if down { (to + 1..=row(view.bottom() + far)).collect() } else { (row(view.top() - far)..from).rev().collect() } };
            for i in ahead(self.down, view.height() * 1.25).into_iter().chain(ahead(!self.down, view.height() * 0.5)) {
                for id in self.list.0.iter().skip(i * cols).take(cols) { if let Some(c) = lib.album(id).and_then(|a| a.cover.as_deref()) { app.covers.soon(c, now); } }
            }
            if songs > 0.0 {
                let y = r.top() + head + albums;
                kit::text(ui.painter(), pos2(r.left() + side + 4.0, y + 12.0), Align2::LEFT_TOP, "Songs", 17.0, 650.0, k.p.fg, wide);
                let ids = self.list.1.clone();
                let box_ = Rect::from_min_size(pos2(r.left() + side, y + 44.0), vec2(wide, ids.len() as f32 * 52.0 + 12.0));
                self.songs(ui, app, box_, &ids, Source { kind: "search".into(), id: Some(self.words.trim().into()) }, true);
            }
        });
    }

    /// Every song there is, or those that match the words in the search box.
    fn song_page(&mut self, ui: &mut Ui, app: &mut App, all: Rect, now: f64) {
        let made = (app.version, self.words.clone(), app.set.song_sort.clone(), app.set.song_down);
        if self.songs_for != made {
            if (&self.songs_for.1, &self.songs_for.2, self.songs_for.3) != (&made.1, &made.2, made.3) { self.fresh_songs = true; }
            self.songs = Arc::new(app.songs(&self.words));
            self.songs_for = made;
        }
        if !app.ready || self.songs.is_empty() {
            let say = if !app.ready && app.status.is_empty() { "Opening your library…".into() } else if !app.ready { app.status.clone() } else if self.words.is_empty() { "There are no songs here".into() } else { format!("Nothing called “{}”", self.words.trim()) };
            return self.nothing(ui, all, &say);
        }
        let ids = self.songs.clone();
        let mut s = ScrollArea::vertical().id_salt("songs").auto_shrink(false);
        if std::mem::take(&mut self.fresh_songs) { self.wheel.stop(); s = s.vertical_scroll_offset(0.0); }
        s.show(ui, |ui| {
            let wide = (all.width() - 48.0).min(980.0);
            let high = ids.len() as f32 * 52.0 + 12.0;
            let (r, _) = ui.allocate_exact_size(vec2(all.width(), HEAD + high + self.foot()), Sense::hover());
            let g = came((now - self.since) as f32);
            if g < 0.999 && now - self.since < 1.5 { ui.ctx().request_repaint(); }
            part(ui, r, "all songs", |ui| {
                ui.multiply_opacity((g * 1.4).min(1.0));
                let card = Rect::from_min_size(pos2(r.center().x - wide / 2.0, r.top() + HEAD + (1.0 - g) * 34.0), vec2(wide, high));
                let source = if self.words.trim().is_empty() { Source { kind: "songs".into(), id: None } } else { Source { kind: "search".into(), id: Some(self.words.trim().into()) } };
                self.songs(ui, app, card, &ids, source, true);
            });
        });
    }

    /// A card with a row for each song.
    fn songs(&mut self, ui: &mut Ui, app: &mut App, r: Rect, ids: &Arc<Vec<String>>, source: Source, covers: bool) {
        let k = self.k.clone();
        let lib = app.lib.clone();
        kit::card(ui.painter(), &k, r, k.l.card);
        let (high, seen) = ((r.height() - 12.0) / ids.len().max(1) as f32, ui.clip_rect().expand(60.0));
        // only those that are seen: there can be many thousands
        let first = ((seen.top() - r.top() - 6.0) / high).floor().max(0.0) as usize;
        let many = (seen.height() / high).ceil() as usize + 2;
        for (i, id) in ids.iter().enumerate().skip(first).take(many) {
            let row = Rect::from_min_size(pos2(r.left() + 6.0, r.top() + 6.0 + i as f32 * high), vec2(r.width() - 12.0, high));
            let Some(t) = lib.track(id) else { continue };
            if !seen.intersects(row) { continue; }
            let has = app.can_play(id);
            let now = app.line.state.current_id.as_deref() == Some(id);
            let q = kit::named(ui, row, Id::unique(("song", covers, i, id)), &format!("{}{}, {}{}", if covers { String::new() } else { format!("{}. ", i + 1) }, t.title, t.artist_name, if has { "" } else { ", no sound file" }), Some(now), Sense::click());
            if q.gained_focus() { ui.scroll_to_rect(row.expand(90.0), None); }
            kit::glow(ui, &k, &q, row, k.l.card - 6.0);
            let ink = if now { k.p.accent } else if has { k.p.fg } else { see(k.p.muted, 0.7) };
            let y = row.center().y;
            let mut x = row.left() + 12.0;
            if covers { self.cover(ui, app, t.cover.as_deref(), Rect::from_min_size(pos2(x - 4.0, y - 19.0), Vec2::splat(38.0)), 9.0, false); x += 46.0; }
            else if now { ic::draw(ui.painter(), if app.playing() { ic::VOLUME } else { ic::PAUSE }, Rect::from_center_size(pos2(x + 9.0, y), Vec2::splat(16.0)), ink); x += 34.0; }
            else { kit::text(ui.painter(), pos2(x + 9.0, y), Align2::CENTER_CENTER, &format!("{}", i + 1), 13.0, 500.0, k.p.muted, 34.0); x += 34.0; }
            let end = row.right() - 48.0;
            let rw = kit::badge(ui.painter(), &k, end, y, &pages::badge(t), false, app.mark(id).thumbs) + 12.0;
            kit::text(ui.painter(), pos2(x, y - 9.0), Align2::LEFT_CENTER, &t.title, 15.0, 550.0, ink, end - x - rw);
            let under = if has { t.artist_name.clone() } else { format!("{} · no sound file", t.artist_name) };
            kit::text(ui.painter(), pos2(x, y + 10.0), Align2::LEFT_CENTER, &under, 12.5, 400.0, k.p.muted, end - x - rw);
            kit::ring(ui, &k, &q, row.shrink(3.0), k.l.card - 9.0);
            let list = || Act::Song(ids.clone(), id.clone(), source.clone());
            let items = || { let mut v = vec![item("Play", ic::PLAY, list()), item("Play next", ic::PLAY_NEXT, Act::Queue(vec![id.clone()], None, true)), item("Play last", ic::PLAY_LAST, Act::Queue(vec![id.clone()], None, false))]; if let Some(a) = t.album_id.clone().filter(|a| self.page != Page::Albums || self.album.as_ref() != Some(a)) { v.push(item("Go to album", ic::DISC, Act::Open(a))); } v };
            let made = items();
            let more = self.menu_key(ui, pos2(row.right() - 24.0, y), 36.0, ic::MORE, &format!("More for {}", t.title));
            if more.clicked() { self.from_key(&more, ic::MORE, false, &t.title, made); } else { self.context(ui, &q, &t.title, || made); }
            if q.clicked() { if now { app.toggle(); } else { app.play_list(ids, Some(id), source.clone(), false); } }
        }
    }

    fn album_page(&mut self, ui: &mut Ui, app: &mut App, all: Rect, id: &str, now: f64) {
        let lib = app.lib.clone();
        let Some(a) = lib.album(id) else { return };
        let k = self.k.clone();
        let mut s = ScrollArea::vertical().id_salt(("one album", id)).auto_shrink(false);
        if std::mem::take(&mut self.fresh_page) { s = s.vertical_scroll_offset(0.0); }
        s.show(ui, |ui| {
            let wide = (all.width() - 48.0).min(980.0);
            let head = HEAD + 4.0;
            let pic = (wide * 0.27).clamp(150.0, 260.0);
            let list = a.track_ids.len() as f32 * 52.0 + 12.0;
            let (r, _) = ui.allocate_exact_size(vec2(all.width(), head + pic + 26.0 + list + self.foot() + 8.0), Sense::hover());
            let left = r.center().x - wide / 2.0;
            let g = |i: f32| { let g = came((now - self.since) as f32 - 0.024 * i); if g < 0.999 && now - self.since < 1.5 { ui.ctx().request_repaint(); } g };
            let (g0, g1, g2) = (g(0.0), g(1.0), g(3.0));
            let home = Rect::from_min_size(pos2(left, r.top() + head), Vec2::splat(pic));
            part(ui, r, "cover", |ui| {
                ui.multiply_opacity((g0 * 1.4).min(1.0));
                let c = Rect::from_center_size(home.center() + vec2(0.0, (1.0 - g0) * 34.0), home.size() * (0.92 + 0.08 * g0));
                for i in 1..9 { kit::fill(ui.painter(), c.translate(vec2(0.0, 6.0)).expand(i as f32 * 2.0), k.l.card + i as f32 * 2.0, Color32::from_black_alpha(9)); }
                self.cover(ui, app, a.cover.as_deref(), c, k.l.card, true);
                kit::rim(ui.painter(), c, k.l.card, 1.0, |t| white(0.22 - 0.18 * t));
            });
            part(ui, r, "words", |ui| {
                ui.multiply_opacity((g1 * 1.4).min(1.0));
                let (x, room) = (home.right() + 26.0, left + wide - home.right() - 26.0);
                let y0 = home.top() + (1.0 - g1) * 34.0;
                let mut j = kit::job(&a.title, k.l.title, k.l.title_weight, k.p.fg, room);
                j.wrap.max_rows = 2; j.wrap.break_anywhere = false;
                let title = ui.painter().layout_job(j);
                let h = title.size().y;
                let total = h + 6.0 + 22.0 + 4.0 + 18.0 + 18.0 + 44.0;
                let mut y = y0 + ((pic - total) / 2.0).max(0.0);
                ui.painter().galley(pos2(x, y), title, k.p.fg);
                y += h + 6.0;
                kit::text(ui.painter(), pos2(x, y), Align2::LEFT_TOP, &a.artist_name, 17.0, 500.0, blend(k.p.muted, k.p.fg, 0.45), room);
                y += 26.0;
                let facts: Vec<String> = [a.release_date.as_deref().map(day), Some(plural(a.track_ids.len()))].into_iter().flatten().collect();
                let r = kit::text(ui.painter(), pos2(x, y), Align2::LEFT_TOP, &facts.join(" · "), 14.0, 400.0, k.p.muted, room);
                if let Some(v) = a.rating.and_then(pages::average) { kit::badge(ui.painter(), &k, r.right() + 82.0, r.center().y, &v, true, 0); }
                y += 36.0;
                let (play, end) = kit::button(ui, &k, pos2(x, y), "Play", Some(ic::PLAY), true);
                let (mix, end) = kit::button(ui, &k, pos2(end + 8.0, y), "Shuffle", Some(ic::SHUFFLE), false);
                if play.clicked() { app.play_album(id, None, false); }
                if mix.clicked() { app.play_album(id, None, true); }
                let more = self.menu_key(ui, pos2(end + 8.0 + 22.0, y + 22.0), 44.0, ic::MORE, "More for this album");
                if more.clicked() { self.from_key(&more, ic::MORE, false, &a.title, vec![item("Play next", ic::PLAY_NEXT, Act::Queue(a.track_ids.clone(), Some(format!("Album: {}", a.title)), true)), item("Play last", ic::PLAY_LAST, Act::Queue(a.track_ids.clone(), Some(format!("Album: {}", a.title)), false))]); }
            });
            part(ui, r, "songs", |ui| {
                ui.multiply_opacity((g2 * 1.4).min(1.0));
                let card = Rect::from_min_size(pos2(left, home.bottom() + 26.0 + (1.0 - g2) * 34.0), vec2(wide, list));
                if !a.track_ids.is_empty() { self.songs(ui, app, card, &Arc::new(a.track_ids.clone()), Source { kind: "album".into(), id: Some(id.into()) }, false); }
            });
        });
    }

    // ---- on glass

    fn top(&mut self, ctx: &Context, app: &mut App, glass: &mut Glass, all: Rect) {
        let k = self.k.clone();
        let y = all.top() + EDGE;
        let mut left = all.left() + EDGE;
        if self.page == Page::Albums && self.album.is_some() {
            let r = Rect::from_min_size(pos2(left, y), Vec2::splat(TOP));
            glass.bar(&k, r, 100.0);
            if layer(ctx, "back", Order::Middle, r, |ui| kit::key(ui, &k, r.center(), TOP, ic::LEFT, match self.from { Page::Albums => "Back to the albums", Page::Songs => "Back to the songs", Page::Queue => "Back to the queue", Page::Settings => "Back to the settings" }, false, true)).clicked() { self.leave(ctx); }
            left += TOP + 8.0;
        }
        else if matches!(self.page, Page::Albums | Page::Songs) && self.spot(&places(&app.set.dock)) == "library" {
            let each = 74.0;
            let r = Rect::from_min_size(pos2(left, y), vec2(each * SUBS.len() as f32 + 8.0, TOP));
            glass.bar(&k, r, 100.0);
            let on = SUBS.iter().position(|x| x.0 == self.page).unwrap_or(0);
            let got = layer(ctx, "library pages", Order::Middle, r, |ui| {
                let x = kit::spring(ctx, Id::unique("library page"), on as f32, (0.78, 420.0)).x;
                let lit = Rect::from_min_size(pos2(r.left() + 4.0 + x * each, r.top() + 4.0), vec2(each, TOP - 8.0));
                kit::fill(ui.painter(), lit, 100.0, see(k.p.fg, 0.13));
                kit::rim(ui.painter(), lit, 100.0, 1.0, |t| white(0.22 - 0.16 * t));
                let mut got = None;
                for (i, s) in SUBS.iter().enumerate() {
                    let b = Rect::from_min_size(pos2(r.left() + 4.0 + i as f32 * each, r.top() + 4.0), vec2(each, TOP - 8.0));
                    let q = kit::named(ui, b, Id::unique(("library page", i)), s.2, Some(i == on), Sense::click());
                    if i != on { kit::glow(ui, &k, &q, b, 100.0); }
                    let near = (1.0 - (x - i as f32).abs()).clamp(0.0, 1.0);
                    kit::text(ui.painter(), b.center(), Align2::CENTER_CENTER, s.2, 14.0, 600.0, blend(k.p.muted, k.p.fg, near), each);
                    kit::ring(ui, &k, &q, b, 100.0);
                    if q.clicked() { got = Some(i); }
                }
                got
            });
            if let Some(i) = got { app.set.sub = SUBS[i].1.into(); self.via = "library"; self.visit(ctx, SUBS[i].0, i == on); }
            left += r.width() + 8.0;
        }
        let mut right = all.right() - EDGE;
        // the queue has the order you give it
        if matches!(self.page, Page::Albums | Page::Songs) {
            let r = Rect::from_min_size(pos2(right - TOP, y), Vec2::splat(TOP));
            right -= TOP + 8.0;
            let q = layer(ctx, "order", Order::Middle, r, |ui| {
                if !self.worn(ui.scope_id().with(("key", "Order"))) { glass.bar(&k, r, 100.0); }
                self.menu_key(ui, r.center(), TOP, ic::SORT, "Order")
            });
            if q.clicked() {
                let songs = self.page == Page::Songs;
                let (now, down) = if songs { (app.set.song_sort.clone(), app.set.song_down) } else { (app.set.sort.clone(), app.set.down) };
                let mut v: Vec<Item> = [("Release date", "released"), ("Title", "title"), ("Artist", "artist"), ("Rating", "rating"), if songs { ("Album", "album") } else { ("Songs", "tracks") }].map(|(l, o)| choice(l, now == o, Act::Order(o))).into();
                v.push(item("Turn the order round", ic::SORT, Act::Flip(!down)));
                self.from_key(&q, ic::SORT, true, "Order", v);
            }
        }
        let r = Rect::from_min_max(pos2(left, y), pos2(right.min(left + 620.0), y + TOP));
        glass.bar(&k, r, 100.0);
        layer(ctx, "search bar", Order::Middle, r, |ui| {
            ic::draw(ui.painter(), ic::SEARCH, Rect::from_center_size(pos2(r.left() + 25.0, r.center().y), Vec2::splat(18.0)), k.p.muted);
            let id = Id::unique("search");
            let q = kit::field(ui, &k, Rect::from_min_max(pos2(r.left() + 46.0, r.top()), pos2(r.right() - 48.0, r.bottom())), id, &mut self.words, "Search albums and songs", true);
            if q.changed() { self.album = None; self.fresh_page = true; if matches!(self.page, Page::Queue | Page::Settings) { self.visit(ui.ctx(), Page::Albums, false); } }
            if !self.words.is_empty() && kit::key(ui, &k, pos2(r.right() - 25.0, r.center().y), 38.0, ic::CLOSE, "Clear the search", false, true).clicked() { self.words.clear(); self.fresh_page = true; ui.memory_mut(|m| m.request_focus(id)); }
        });
    }
    fn flip(&mut self, ctx: &Context, s: Sheet) { let open = self.sheet != Some(s); self.clear(ctx); if open { self.sheet = Some(s); } }

    /// The volume, as TurboMusic has it (VolumeButton.tsx): a click mutes and nothing comes out; held and pulled sideways it is a slider for as long as it is held.
    /// The keyboard opens it too. Answers how far the slider has come out to its left.
    fn volume(&self, ui: &mut Ui, app: &mut App, k: &Kit, glass: &mut Glass, at: Pos2, size: f32) -> f32 {
        #[derive(Clone, Copy)] struct Hold { x: f32, from: f32, moved: bool }
        let v = app.set.volume;
        let id = ui.scope_id().with("volume");
        let (hold_id, slider) = (id.with("hold"), id.with("slider"));
        let label = if v > 0.0 { "Mute" } else { "Unmute" };
        let r = Rect::from_center_size(at, Vec2::splat(size));
        let q = ui.interact(r, id, Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::PointingHand);
        q.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        let mut hold: Option<Hold> = ui.data(|d| d.get_temp(hold_id)).flatten();
        let (down, x) = (q.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down()), ui.input(|i| i.pointer.latest_pos()).map(|p| p.x));
        let mut mute = false;
        match (&mut hold, down, x) {
            (None, true, Some(x)) => hold = Some(Hold { x, from: v, moved: false }),
            (Some(h), true, Some(x)) => { h.moved |= (x - h.x).abs() >= 8.0; if h.moved { app.volume((h.from + (x - h.x) / 112.0).clamp(0.0, 1.0)); } }
            (Some(h), false, _) => { mute = !h.moved && q.contains_pointer(); hold = None; }
            // Enter, Space or a screen reader
            (None, ..) => mute = q.clicked() && !ui.input(|i| i.pointer.any_released()),
            _ => {}
        }
        ui.data_mut(|d| d.insert_temp(hold_id, hold));
        if mute { View::mute(ui.ctx(), app); }
        let pulled = hold.is_some_and(|h| h.moved);
        let out = kit::ease(ui.ctx(), id.with("out"), pulled || q.has_focus() || ui.memory(|m| m.has_focus(slider)), 0.2, 0.2);
        let s = kit::squeeze(ui, &q, if pulled { 1.0 } else { 0.88 });
        let round = Rect::from_center_size(at, Vec2::splat(size * s));
        kit::glow(ui, k, &q, round, size / 2.0 * s);
        let now = app.set.volume;
        let icon = if now == 0.0 { ic::MUTED } else if now < 0.5 { ic::QUIET } else { ic::VOLUME };
        ic::draw(ui.painter(), icon, Rect::from_center_size(at, Vec2::splat(size * 0.46 * s)), if pulled || q.hovered() { k.p.fg } else { blend(k.p.muted, k.p.fg, 0.35) });
        kit::ring(ui, k, &q, round, size / 2.0);
        if out > 0.0 {
            let far = r.left() - 14.0;
            let line = Rect::from_min_max(pos2(far - (OUT - 30.0) * out, at.y - 14.0), pos2(far, at.y + 14.0));
            part(ui, line, "volume out", |ui| {
                ui.multiply_opacity(out);
                if let Some(s) = kit::slider(ui, k, glass, line, slider, now, "Volume", &|v| format!("{:.0}%", v * 100.0), 0.05, false) { app.volume(s.value); }
            });
        }
        out
    }
    fn docked(&mut self, ctx: &Context, app: &mut App, glass: &mut Glass, all: Rect) {
        let k = self.k.clone();
        let dock = places(&app.set.dock);
        let r = Rect::from_center_size(pos2(all.center().x, all.bottom() - EDGE - dock::HIGH / 2.0), vec2((all.width() - EDGE * 2.0).min(130.0 * dock.len() as f32), dock::HIGH));
        let spot = self.spot(&dock);
        let at = dock.iter().position(|p| *p == spot).unwrap_or(0);
        let tabs: Vec<Tab> = dock.iter().filter_map(|p| PLACES.iter().find(|x| x.0 == *p)).map(|x| Tab { icon: x.1.icon, label: x.1.label }).collect();
        let got = layer(ctx, "dock", Order::Middle, r, |ui| self.dock.draw(ui, &k, glass, r, at, &tabs));
        if let Some(i) = got { self.go(ctx, app, dock[i]); }
        if std::mem::take(&mut self.dock.asked) { self.flip(ctx, Sheet::Dock); }
    }
    /// Which pages are in the dock, and their order.
    fn dock_sheet(&mut self, ui: &mut Ui, app: &mut App, at: Pos2, wide: f32) {
        const HIGH: f32 = 50.0;
        let k = self.k.clone();
        let mut on = places(&app.set.dock);
        let n = on.len();
        let list: Vec<&'static str> = on.iter().copied().chain(PLACES.iter().map(|p| p.0).filter(|p| !on.contains(p))).collect();
        let (mut done, mut into) = (None, None);
        if let (Some(d), Some(p)) = (&mut self.mover, ui.input(|i| i.pointer.latest_pos())) { d.y = p.y - at.y - d.grab; into = Some(((d.y / HIGH).round().max(0.0) as usize).min(n - 1)); }
        let held = self.mover.as_ref().map(|d| (d.from, d.y));
        for i in (0..list.len()).filter(|i| held.is_none_or(|h| h.0 != *i)).chain(held.map(|h| h.0)) {
            let id = list[i];
            let Some((_, tab)) = PLACES.iter().find(|p| p.0 == id) else { continue };
            let mine = held.is_some_and(|h| h.0 == i);
            let to = match (held, into) { (Some((f, _)), Some(t)) if !mine && i < n => if f < i && i <= t { i - 1 } else if t <= i && i < f { i + 1 } else { i }, _ => i };
            let y = if mine { held.map_or(0.0, |h| h.1) } else { kit::spring(ui.ctx(), Id::unique(("dock page", id)), to as f32 * HIGH, (0.75, 500.0)).x };
            let row = Rect::from_min_size(pos2(at.x, at.y + y), vec2(wide, HIGH));
            let chosen = i < n;
            // the settings and one way to the music stay
            let fixed = id == "settings" || (chosen && id != "queue" && on.iter().filter(|p| matches!(**p, "library" | "albums" | "songs")).count() == 1);
            let q = kit::named(ui, row, Id::unique(("dock choice", id)), &format!("{}{}", tab.label, if fixed { ", always in the dock" } else { "" }), Some(chosen), if fixed { Sense::hover() } else { Sense::click() });
            if mine { kit::fill(ui.painter(), row, 16.0, blend(k.p.surface, k.p.fg, 0.10)); kit::rim(ui.painter(), row, 16.0, 1.0, |t| white(0.28 - 0.2 * t)); } else if !fixed { kit::glow(ui, &k, &q, row, 16.0); }
            let ink = if chosen { k.p.fg } else { k.p.muted };
            ic::draw(ui.painter(), tab.icon, Rect::from_center_size(pos2(row.left() + 24.0, row.center().y), Vec2::splat(20.0)), ink);
            kit::text(ui.painter(), pos2(row.left() + 48.0, row.center().y), Align2::LEFT_CENTER, tab.label, 15.0, 550.0, ink, 160.0);
            if chosen { ic::draw(ui.painter(), ic::CHECK, Rect::from_center_size(pos2(row.right() - 66.0, row.center().y), Vec2::splat(18.0)), if fixed { see(k.p.muted, 0.6) } else { k.p.accent }); }
            kit::ring(ui, &k, &q, row.shrink(3.0), 13.0);
            if q.clicked() { if chosen { on.retain(|p| *p != id); } else { let at = if on.last() == Some(&"settings") { n - 1 } else { n }; on.insert(at, id); } app.set.dock = on.iter().map(|p| p.to_string()).collect(); }
            if chosen {
                let grip = Rect::from_center_size(pos2(row.right() - 24.0, row.center().y), vec2(40.0, HIGH - 6.0));
                let g = kit::named(ui, grip, Id::unique(("dock grip", id)), &format!("Move {}: drag, or Alt and an arrow key", tab.label), None, Sense::drag()).on_hover_cursor(egui::CursorIcon::Grab);
                ic::draw(ui.painter(), ic::GRIP, Rect::from_center_size(grip.center(), Vec2::splat(18.0)), if mine || g.hovered() { k.p.fg } else { k.p.muted });
                kit::ring(ui, &k, &g, grip, 14.0);
                if g.drag_started() { let p = g.interact_pointer_pos().unwrap_or(row.center()); self.mover = Some(Drag { from: i, grab: p.y - row.top(), y: i as f32 * HIGH }); ui.ctx().request_repaint(); }
                if g.drag_stopped() && let (Some(d), Some(t)) = (self.mover.take(), into) { done = Some((d.from, t)); }
                if g.has_focus() || q.has_focus() {
                    let by = ui.input_mut(|k| k.consume_key(egui::Modifiers::ALT, egui::Key::ArrowDown) as isize - k.consume_key(egui::Modifiers::ALT, egui::Key::ArrowUp) as isize);
                    if by != 0 && (0..n as isize).contains(&(i as isize + by)) { done = Some((i, (i as isize + by) as usize)); }
                }
            }
        }
        if self.mover.is_some() && !ui.input(|i| i.pointer.any_down()) { self.mover = None; }
        if let Some((f, t)) = done { let p = on.remove(f); on.insert(t, p); app.set.dock = on.iter().map(|p| p.to_string()).collect(); }
    }
    /// Thumb down, the rating, thumb up; and the memories, over them in the same width or beside them.
    fn rate(&mut self, ui: &mut Ui, app: &mut App, k: &Kit, id: &str, at: Pos2, big: f32, beside: bool) {
        let lib = app.lib.clone();
        let Some(t) = lib.track(id) else { return };
        let m = app.mark(id);
        let half = BLOCK / 2.0 * big;
        let (thumbs, counter) = if beside { (at - vec2(half + 14.0 * big, 0.0), at + vec2(half + 14.0 * big, 0.0)) } else { (at + vec2(0.0, 15.0), at - vec2(0.0, 15.0)) };
        let end = half - 15.0 * big;
        for (x, icon, label, up, ink) in [(-end, ic::THUMB_DOWN, "Thumbs down", false, self.k.p.bad), (end, ic::THUMB_UP, "Thumbs up", true, self.k.p.good)] {
            let on = m.last == if up { 1 } else { -1 };
            let mut k = k.clone();
            if on { k.p.accent = ink; }
            // each press gives a little jump
            let jump = kit::spring(ui.ctx(), Id::unique(("thumb", up, beside)), if on { m.thumbs as f32 } else { 0.0 }, (0.35, 500.0));
            let q = kit::key(ui, &k, thumbs + vec2(x, -(jump.v * 0.12).clamp(-3.0, 3.0)), 30.0 * big, icon, label, on, true);
            if q.clicked() { app.thumb(id, up); }
        }
        // the badge has one size everywhere; its colours are the app's own on any background
        kit::badge(ui.painter(), &self.k, thumbs.x + kit::BADGE / 2.0, thumbs.y, &pages::badge(t), false, m.thumbs);
        let n = app.memories(id);
        ui.add_enabled_ui(n > 0, |ui| if kit::key(ui, k, counter - vec2(end, 0.0), 28.0 * big, ic::MINUS, "Remove a memory", false, true).clicked() { app.remember(id, -1); });
        let r = kit::text(ui.painter(), counter, Align2::CENTER_CENTER, &n.to_string(), 13.0 * big, 650.0, k.p.fg, 60.0);
        ui.interact(r.expand(6.0), Id::unique(("memories", beside)), Sense::hover()).on_hover_text("Memories").widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{n} memories")));
        if kit::key(ui, k, counter + vec2(end, 0.0), 28.0 * big, ic::PLUS, "Add a memory", false, true).clicked() { app.remember(id, 1); }
    }
    fn mute(ctx: &Context, app: &mut App) {
        let was = Id::unique("loud before");
        let v = app.set.volume;
        if v > 0.0 { ctx.data_mut(|d| d.insert_temp(was, v)); app.volume(0.0); } else { let b = ctx.data(|d| d.get_temp(was)).unwrap_or(0.7); app.volume(b); }
    }

    fn bar(&mut self, ctx: &Context, app: &mut App, glass: &mut Glass, all: Rect, h: &Heard, now: f64) {
        let Some(t) = app.current().cloned() else { return };
        let k = self.k.clone();
        let r = Rect::from_min_size(pos2(all.left() + EDGE, all.bottom() - EDGE - dock::HIGH - 8.0 - BAR + (1.0 - self.up) * 40.0), vec2(all.width() - EDGE * 2.0, BAR));
        let seen = std::mem::replace(&mut glass.dim, 0.0);
        glass.dim = seen * self.up.clamp(0.0, 1.0);
        glass.bar(&k, r, k.l.bar);
        layer(ctx, "player", Order::Middle, r, |ui| {
            ui.multiply_opacity(self.up.clamp(0.0, 1.0));
            // pulled or scrolled up it becomes the full-screen player; what lies on it takes its own presses
            let pull = ui.interact(r, Id::unique("pull the bar"), Sense::drag());
            if pull.drag_started() { self.full.fresh(); }
            if (pull.dragged() || pull.drag_stopped()) && self.full.pulled(ctx, &pull, all.height(), false) && (self.sheet.is_some() || self.menu.is_some()) { self.clear(ctx); }
            if ui.rect_contains_pointer(r) && ctx.input(|i| i.smooth_scroll_delta.y) > 6.0 && !self.full.open { self.wheel.stop(); self.clear(ctx); self.full.show(None); ctx.request_repaint(); }
            let y = r.center().y;
            let side = (r.width() * 0.22).clamp(170.0, 330.0);
            let block = r.width() >= 960.0;
            let pic = Rect::from_min_size(pos2(r.left() + 12.0, y - 28.0), Vec2::splat(56.0));
            self.full.home = pic;
            // while the player opens or closes, the cover is on its way there
            if seen >= 1.0 { self.cover(ui, app, t.cover.as_deref(), pic, 16.0, false); }
            let area = Rect::from_min_max(pic.min, pos2(r.left() + side, pic.bottom()));
            let q = kit::press(ui, area, ui.scope_id().with("now"), &format!("Now playing: {}, {}. Open the player", t.title, t.artist_name));
            let x = pic.right() + 13.0;
            kit::text(ui.painter(), pos2(x, y - 10.0), Align2::LEFT_CENTER, &t.title, 15.0, 600.0, k.p.fg, area.right() - x);
            kit::text(ui.painter(), pos2(x, y + 11.0), Align2::LEFT_CENTER, &t.artist_name, 13.0, 400.0, k.p.muted, area.right() - x);
            kit::ring(ui, &k, &q, area, 16.0);
            if q.clicked() { self.clear(ctx); self.full.show(q.has_focus().then_some(q.id)); ctx.request_repaint(); }
            self.context(ui, &q, &t.title, || {
                let mut v = Vec::new();
                if !block { v.extend([item("Thumbs up", ic::THUMB_UP, Act::Thumb(t.id.clone(), true)), item("Thumbs down", ic::THUMB_DOWN, Act::Thumb(t.id.clone(), false)), item("Add a memory", ic::PLUS, Act::Remember(t.id.clone(), 1)), item("Remove a memory", ic::MINUS, Act::Remember(t.id.clone(), -1))]); }
                if let Some(a) = t.album_id.clone() { v.push(item("Go to album", ic::DISC, Act::Open(a))); }
                v
            });
            if block { self.rate(ui, app, &k, &t.id, pos2(r.left() + side + 12.0 + BLOCK / 2.0, y), 1.0, false); }
            // the right end
            let mut x = r.right() - 12.0 - 21.0;
            if kit::key(ui, &k, pos2(x, y), 42.0, ic::SOUND, "Sound", self.sheet == Some(Sheet::Sound), true).clicked() { self.flip(ctx, Sheet::Sound); }
            x -= 44.0;
            if kit::key(ui, &k, pos2(x, y), 42.0, ic::QUEUE, "Queue", self.sheet == Some(Sheet::Queue), true).clicked() { self.flip(ctx, Sheet::Queue); }
            let line = if r.width() > 860.0 { 104.0 } else { 70.0 };
            let v = app.set.volume;
            let end = x - 21.0 - 12.0;
            if let Some(s) = kit::slider(ui, &k, glass, Rect::from_min_max(pos2(end - line, y - 14.0), pos2(end, y + 14.0)), Id::unique("bar volume"), v, "Volume", &|v| format!("{:.0}%", v * 100.0), 0.05, false) { app.volume(s.value); }
            x = end - line - 12.0 - 18.0;
            if kit::key(ui, &k, pos2(x, y), 36.0, if v == 0.0 { ic::MUTED } else if v < 0.5 { ic::QUIET } else { ic::VOLUME }, if v > 0.0 { "Mute" } else { "Unmute" }, false, true).clicked() { View::mute(ctx, app); }
            x -= 18.0;
            // the middle: the same way from both sides where there is room
            let (lo, hi) = (r.left() + side + 14.0 + if block { BLOCK + 12.0 } else { 0.0 }, x - 8.0);
            let mid = if r.center().x > lo + 130.0 && r.center().x < hi - 130.0 { r.center().x } else { (lo + hi) / 2.0 };
            let half = (mid - lo).min(hi - mid).min(290.0);
            let up = y - 12.0;
            if kit::key(ui, &k, pos2(mid - 52.0, up), 40.0, ic::BACK, "Previous", false, true).clicked() { app.back(); }
            let on = app.playing();
            if kit::key(ui, &k, pos2(mid, up), 44.0, if on { ic::PAUSE } else { ic::PLAY }, if on { "Pause" } else { "Play" }, true, false).clicked() { app.toggle(); }
            if kit::key(ui, &k, pos2(mid + 52.0, up), 40.0, ic::NEXT, "Next", false, true).clicked() { app.skip(); }
            let y = r.bottom() - 18.0;
            let long = if app.over { 0.0 } else { h.length };
            // a moment after letting go the player still says the old place
            if self.scrub.is_some_and(|s| s.1 > 0.0 && (now - s.1 > 0.6 || (h.pos / long.max(0.1) - s.0 as f64).abs() < 0.01)) { self.scrub = None; }
            let at = self.scrub.map_or(if long > 0.0 { (h.pos / long) as f32 } else { 0.0 }, |s| s.0).clamp(0.0, 1.0);
            let t = Rect::from_min_max(pos2(mid - half + 54.0, y - 14.0), pos2(mid + half - 54.0, y + 14.0));
            kit::text(ui.painter(), pos2(t.left() - 18.0, y), Align2::RIGHT_CENTER, &clock(at as f64 * long), 12.0, 500.0, k.p.muted, 50.0);
            kit::text(ui.painter(), pos2(t.right() + 18.0, y), Align2::LEFT_CENTER, &if h.loading && !app.over { "…".into() } else { clock(long) }, 12.0, 500.0, k.p.muted, 50.0);
            ui.add_enabled_ui(long > 0.0, |ui| {
                if let Some(s) = kit::slider(ui, &k, glass, t, Id::unique("seek"), at, "Place in the song", &|v| format!("{} of {}", clock(v as f64 * long), clock(long)), if long > 0.0 { (5.0 / long) as f32 } else { 0.05 }, false) {
                    if s.done { app.seek(s.value as f64 * long); self.scrub = Some((s.value, now)); } else { self.scrub = Some((s.value, 0.0)); }
                }
            });
        });
        glass.dim = seen;
    }

    fn pill(&mut self, ctx: &Context, app: &mut App, glass: &mut Glass, all: Rect) {
        // while the library comes in for the first time, that is said quietly
        let quiet = app.notice.is_none();
        let s = match &app.notice { Some((s, _)) => s.clone(), None if app.ready && app.reading && self.sheet.is_none() && self.page != Page::Settings => app.status.clone(), _ => return };
        let k = self.k.clone();
        let ink = if quiet { k.p.muted } else { k.p.fg };
        let g = ctx.fonts_mut(|f| f.layout_job(kit::job(&s, if quiet { 13.0 } else { 14.0 }, 550.0, ink, all.width() - 100.0)));
        let r = Rect::from_center_size(pos2(all.center().x, if self.full.open { all.bottom() - 34.0 } else { all.bottom() - self.low() - 30.0 - if self.sheet == Some(Sheet::Dock) { 74.0 + PLACES.len() as f32 * 50.0 + 4.0 } else { 0.0 } }), vec2(g.size().x + 40.0, 40.0));
        glass.bar(&k, r, 100.0);
        layer(ctx, "notice", Order::Middle, r, |ui| {
            let q = ui.interact(r, ui.scope_id().with("text"), Sense::hover());
            q.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &s));
            ui.painter().galley(r.center() - g.size() / 2.0, g, ink);
        });
    }

    fn sheets(&mut self, ctx: &Context, app: &mut App, glass: &mut Glass, all: Rect) {
        let open = self.sheet.is_some();
        let id = Id::unique("sheet");
        // it springs in and goes quickly
        let g = if open { kit::spring(ctx, id, 1.0, (0.78, 420.0)).x } else {
            let mut x: f32 = ctx.data_mut(|d| d.get_temp_mut_or(id, kit::Spring { x: 0.0, v: 0.0 }).x).min(1.0);
            x = (x - kit::dt(ctx) / 0.21).max(0.0);
            ctx.data_mut(|d| d.insert_temp(id, kit::Spring { x, v: 0.0 }));
            if x > 0.0 { ctx.request_repaint(); }
            x
        };
        if g <= 0.001 { return; }
        if let Some(s) = self.sheet { self.shown = s; }
        let what = self.shown;
        let wide = 388f32.min(all.width() - EDGE * 2.0);
        let top = all.top() + EDGE + TOP + 8.0;
        let foot = all.bottom() - self.low() - 8.0;
        let high = match what { Sheet::Sound => 396f32, Sheet::Queue => 560.0, Sheet::Dock => 74.0 + PLACES.len() as f32 * 50.0 }.min(foot - top);
        // the pages of the dock are chosen over the dock, the rest over the end of the player bar
        let x = if what == Sheet::Dock { all.center().x - wide / 2.0 } else { all.right() - EDGE - wide };
        let home = Rect::from_min_size(pos2(x, foot - high), vec2(wide, high));
        let r = home.translate(vec2(0.0, (1.0 - g) * 60.0));
        let seen = (g * 1.3).clamp(0.0, 1.0);
        glass.sheet(&self.k, r, 34.0, seen);
        let mut shut = false;
        layer(ctx, "a sheet", Order::Middle, r, |ui| {
            ui.multiply_opacity(seen);
            ui.set_clip_rect(r);
            let k = self.k.clone();
            kit::text(ui.painter(), pos2(r.left() + 24.0, r.top() + 34.0), Align2::LEFT_CENTER, match what { Sheet::Sound => "Sound", Sheet::Queue => "Queue", Sheet::Dock => "Pages in the dock" }, 20.0, 700.0, k.p.fg, r.width() - 130.0);
            shut = kit::key(ui, &k, pos2(r.right() - 32.0, r.top() + 34.0), 40.0, ic::CLOSE, "Close", false, true).clicked();
            self.on_sheet = true;
            if what == Sheet::Queue {
                let r = Rect::from_min_max(pos2(r.left(), r.top() + 58.0), pos2(r.right(), r.bottom() - 3.0));
                self.queue(ui, app, &k, Lay { r, head: 0.0, foot: 8.0, wide: r.width() - 20.0, name: 40.0, cards: false, small: true });
            } else if what == Sheet::Dock {
                self.dock_sheet(ui, app, pos2(r.left() + 12.0, r.top() + 62.0), r.width() - 24.0);
            } else {
                // on a small window the rest is scrolled to
                let body = Rect::from_min_max(pos2(r.left(), r.top() + 58.0), pos2(r.right(), r.bottom() - 6.0));
                let need = 334.0 - sound_less(r);
                part(ui, body, "body", |ui| { ui.set_clip_rect(body); ScrollArea::vertical().id_salt("sheet").auto_shrink(false).show(ui, |ui| {
                    let (b, _) = ui.allocate_exact_size(vec2(body.width(), need), Sense::hover());
                    let r = Rect::from_min_size(b.min - vec2(0.0, 58.0), r.size());
                    self.sound(ui, app, glass, r);
                }) });
            }
            self.on_sheet = false;
        });
        if shut { self.sheet = None; }
    }

    fn queue_page(&mut self, ui: &mut Ui, app: &mut App, all: Rect) {
        let k = self.k.clone();
        self.queue(ui, app, &k, Lay { r: all, head: HEAD, foot: self.foot(), wide: (all.width() - 48.0).min(980.0), name: 48.0, cards: true, small: false });
    }
    /// What comes next, in `lay.r`. Used by the page and by the full-screen player.
    fn queue(&mut self, ui: &mut Ui, app: &mut App, k: &Kit, lay: Lay) {
        const HIGH: f32 = 52.0;
        // a card is a little larger than the rows on it, and the next heading stands clear of it
        let (pad, apart) = if lay.cards { (6.0, 18.0) } else { (0.0, 0.0) };
        let lib = app.lib.clone();
        let body = lay.r;
        let groups = app.lineups();
        if groups.is_empty() {
            let say = "Nothing is queued after this song";
            if lay.cards { self.nothing(ui, body, if app.current().is_some() { say } else { "The queue is empty" }); }
            else { kit::text(ui.painter(), body.center(), Align2::CENTER_CENTER, say, 15.0, 500.0, k.p.muted, body.width()); }
            return;
        }
        // where everything is: each lineup has a heading, and its songs unless it is folded
        struct Group { y: f32, open: f32, fold: String }
        let (mut heads, mut rows, mut end) = (Vec::with_capacity(groups.len()), Vec::new(), 0.0);
        let mut twice = std::collections::HashMap::new();
        for (gi, g) in groups.iter().enumerate() {
            if gi > 0 { end += apart; }
            let of = format!("{} {}", g.heading(false), g.name);
            let nth = twice.entry(of.clone()).and_modify(|n| *n += 1).or_insert(0);
            let fold = format!("{of} {nth}");
            let open = kit::ease(ui.ctx(), Id::unique(("fold", lay.cards, lay.small, &fold)), !self.folded.contains(&fold), 0.18, 0.18);
            let open = open * open * (3.0 - 2.0 * open);
            heads.push(Group { y: end, open, fold });
            end += lay.name;
            if open > 0.0 { rows.extend((0..g.ids.len()).map(|j| (end + pad + j as f32 * HIGH, gi, j))); }
            end += (g.ids.len() as f32 * HIGH + pad * 2.0) * open;
        }
        let all = rows.len();
        let place = |i: usize| rows[i].0;
        let split = |i: usize| { let (_, g, j) = rows[i]; (groups[g].part, groups[g].from + j) };
        let (mut done, mut act, mut mix, mut clear, mut fold, mut open) = (None, None, None, None, None, None);
        let salt = (lay.cards, lay.small);
        part(ui, body, ("queue", salt), |ui| {
            ui.set_clip_rect(body.intersect(ui.clip_rect()));
            let mut s = ScrollArea::vertical().id_salt(("queue", salt)).auto_shrink(false);
            if lay.cards && std::mem::take(&mut self.fresh_queue) { self.wheel.stop(); s = s.vertical_scroll_offset(0.0); }
            s.show(ui, |ui| {
                let (r, _) = ui.allocate_exact_size(vec2(body.width(), lay.head + end + 12.0 + lay.foot), Sense::hover());
                let r = Rect::from_min_size(pos2(r.center().x - lay.wide / 2.0, r.top() + lay.head), vec2(lay.wide, end));
                let window = ui.clip_rect();
                for (gi, (h, g)) in heads.iter().zip(groups.iter()).enumerate() {
                    let top = Rect::from_min_size(pos2(r.left(), r.top() + h.y), vec2(r.width(), lay.name));
                    if lay.cards && h.open > 0.0 { let high = (g.ids.len() as f32 * HIGH + pad * 2.0) * h.open; if high > 8.0 { kit::card(ui.painter(), k, Rect::from_min_size(top.left_bottom(), vec2(r.width(), high)), k.l.card.min(high / 2.0)); } }
                    if !window.intersects(top) { continue; }
                    part(ui, top, ("lineup", gi), |ui| {
                        let many = g.ids.len() > 1;
                        let y = top.center().y;
                        let words = g.heading(lay.small);
                        let q = kit::named(ui, top.with_max_x(top.right() - if many { 84.0 } else { 44.0 }), Id::unique(("lineup", salt, gi)), &format!("{words} {}, {}", if lay.small { "" } else { &g.name }, plural(g.ids.len())), Some(h.open > 0.5), Sense::click());
                        // the arrow turns as the lineup folds
                        let (c, turn) = (pos2(top.left() + 14.0, y), egui::emath::Rot2::from_angle((h.open - 1.0) * std::f32::consts::FRAC_PI_2));
                        let ink = if q.hovered() { k.p.fg } else { k.p.muted };
                        ui.painter().add(egui::Shape::line([vec2(-4.2, -2.1), vec2(0.0, 2.1), vec2(4.2, -2.1)].map(|v| c + turn * v).into(), egui::Stroke::new(1.6, ink)));
                        let w = kit::text(ui.painter(), pos2(top.left() + 28.0, y), Align2::LEFT_CENTER, &words, 11.5, 650.0, ink, q.rect.right() - top.left() - 34.0);
                        if !lay.small {
                            let room = q.rect.right() - w.right() - 8.0;
                            let to = if g.kind.as_deref() == Some("Album") { g.ids.first().and_then(|i| lib.track(i)).and_then(|t| t.album_id.clone()).filter(|a| lib.album(a).is_some_and(|a| a.title == g.name)) } else { None };
                            let n = kit::text(ui.painter(), pos2(w.right() + 7.0, y), Align2::LEFT_CENTER, &g.name, 14.5, 600.0, k.p.fg, room);
                            if let Some(a) = to {
                                let l = kit::press(ui, n.expand2(vec2(4.0, 8.0)), Id::unique(("lineup from", salt, gi)), &format!("Go to {}", g.name));
                                if l.hovered() || l.has_focus() { ui.painter().hline(n.x_range(), n.bottom() - 1.0, egui::Stroke::new(1.0, k.p.fg)); }
                                if l.clicked() { open = Some(a); }
                            }
                        }
                        kit::ring(ui, k, &q, q.rect.shrink(4.0), 12.0);
                        if q.clicked() { fold = Some(h.fold.clone()); }
                        if many && kit::key(ui, k, pos2(top.right() - 62.0, y), 38.0, ic::SHUFFLE, "Shuffle this lineup", false, true).clicked() { mix = Some(gi); }
                        if kit::key(ui, k, pos2(top.right() - 22.0, y), 38.0, ic::REMOVE, "Clear this lineup", false, true).clicked() { clear = Some(gi); }
                    });
                }
                let pointer = ui.input(|i| i.pointer.latest_pos());
                let mut into = None;
                if let (Some(d), Some(p)) = (&mut self.drag, pointer) {
                    d.y = p.y - r.top() - d.grab;
                    let c = d.y + HIGH / 2.0;
                    into = (0..all).min_by(|a, b| (place(*a) + HIGH / 2.0 - c).abs().total_cmp(&(place(*b) + HIGH / 2.0 - c).abs()));
                    // near an edge the list goes along
                    let (hi, lo) = (body.top() + lay.head.min(80.0) + 40.0, body.bottom() - lay.foot * 0.9 - 40.0);
                    let pull = ((hi - p.y).max(0.0) - (p.y - lo).max(0.0)).clamp(-40.0, 40.0);
                    if pull != 0.0 { ui.scroll_with_delta(vec2(0.0, pull * 14.0 * kit::dt(ui.ctx()))); ui.ctx().request_repaint(); }
                }
                let held = self.drag.as_ref().map(|d| (d.from, d.y));
                // only those that are seen: there can be many thousands
                let first = rows.partition_point(|x| r.top() + x.0 < window.top() - HIGH * 2.0);
                let last = rows.partition_point(|x| r.top() + x.0 < window.bottom() + HIGH);
                let order: Vec<usize> = (first..last).filter(|i| held.is_none_or(|h| h.0 != *i)).chain(held.map(|h| h.0).filter(|h| *h < all)).collect();
                for i in order {
                    let (p, j) = split(i);
                    let (_, gi, at) = rows[i];
                    let id = groups[gi].ids[at].clone();
                    let mine = held.is_some_and(|h| h.0 == i);
                    // the others make room
                    let to = match (held, into) { (Some((f, _)), Some(t)) if !mine => if f < i && i <= t { place(i - 1) } else if t <= i && i < f { place(i + 1) } else { place(i) }, _ => place(i) } - place(i);
                    let off = kit::spring(ui.ctx(), Id::unique(("queue row", salt, self.drags, i)), to, (0.75, 500.0)).x;
                    let y = if mine { held.map_or(0.0, |h| h.1) } else { place(i) + off };
                    let row = Rect::from_min_size(pos2(r.left() + pad, r.top() + y), vec2(r.width() - pad * 2.0, HIGH));
                    if !mine && !body.expand(HIGH).intersects(row) { continue; }
                    let Some(t) = lib.track(&id) else { continue };
                    let h = &heads[gi];
                    ui.set_clip_rect(if h.open < 1.0 { let top = r.top() + h.y + lay.name; window.intersect(Rect::from_x_y_ranges(window.x_range(), top..=top + (groups[gi].ids.len() as f32 * HIGH + pad * 2.0) * h.open)) } else { window });
                    let q = kit::press(ui, row, Id::unique(("queue song", salt, i)), &format!("{}, {}, number {} in the queue", t.title, t.artist_name, i + 1));
                    if q.gained_focus() { ui.scroll_to_rect(row.expand2(vec2(0.0, 90.0)), None); }
                    if mine { for i in 1..6 { kit::fill(ui.painter(), row.translate(vec2(0.0, 3.0)).expand(i as f32 * 2.0), 16.0 + i as f32 * 2.0, Color32::from_black_alpha(14)); } kit::fill(ui.painter(), row, 16.0, blend(k.p.surface, k.p.fg, 0.10)); kit::rim(ui.painter(), row, 16.0, 1.0, |t| white(0.28 - 0.2 * t)); } else { kit::glow(ui, k, &q, row, 16.0); }
                    self.cover(ui, app, t.cover.as_deref(), Rect::from_min_size(pos2(row.left() + 7.0, row.center().y - 19.0), Vec2::splat(38.0)), 9.0, false);
                    let x = row.left() + 56.0;
                    kit::text(ui.painter(), pos2(x, row.center().y - 9.0), Align2::LEFT_CENTER, &t.title, 14.5, 550.0, k.p.fg, row.right() - 48.0 - x);
                    kit::text(ui.painter(), pos2(x, row.center().y + 10.0), Align2::LEFT_CENTER, &t.artist_name, 12.5, 400.0, k.p.muted, row.right() - 48.0 - x);
                    kit::ring(ui, k, &q, row.shrink(3.0), 13.0);
                    let grip = Rect::from_center_size(pos2(row.right() - 24.0, row.center().y), vec2(40.0, HIGH - 6.0));
                    let g = kit::named(ui, grip, Id::unique(("grip", salt, i)), &format!("Move {}: drag, or Alt and an arrow key", t.title), None, Sense::drag()).on_hover_cursor(if held.is_some() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
                    ic::draw(ui.painter(), ic::GRIP, Rect::from_center_size(grip.center(), Vec2::splat(18.0)), if mine || g.hovered() { k.p.fg } else { k.p.muted });
                    kit::ring(ui, k, &g, grip, 14.0);
                    if g.drag_started() { let p = g.interact_pointer_pos().unwrap_or(row.center()); self.drag = Some(Drag { from: i, grab: p.y - row.top(), y: place(i) }); ui.ctx().request_repaint(); }
                    if g.drag_stopped() { if let (Some(d), Some(t)) = (self.drag.take(), into) { done = Some((d.from, t)); ui.memory_mut(|m| m.request_focus(Id::unique(("grip", salt, t)))); } }
                    if (q.has_focus() || g.has_focus()) && self.menu.is_none() {
                        let by = ui.input_mut(|k| k.consume_key(egui::Modifiers::ALT, egui::Key::ArrowDown) as isize - k.consume_key(egui::Modifiers::ALT, egui::Key::ArrowUp) as isize);
                        let to = i as isize + by;
                        if by != 0 && (0..all as isize).contains(&to) { done = Some((i, to as usize)); let id = Id::unique((if g.has_focus() { "grip" } else { "queue song" }, salt, to as usize)); ui.memory_mut(|m| m.request_focus(id)); }
                    }
                    if q.clicked() { act = Some((p, j)); }
                    self.context(ui, &q, &t.title, || { let mut v = vec![item("Remove from the queue", ic::REMOVE, Act::Drop(p, j))]; if let Some(a) = t.album_id.clone() { v.push(item("Go to album", ic::DISC, Act::Open(a))); } v });
                }
                ui.set_clip_rect(window);
            });
        });
        if let Some(f) = fold && !self.folded.remove(&f) { self.folded.insert(f); }
        if let Some(g) = mix.map(|i| &groups[i]) { app.mix(g.part, g.from, g.ids.len()); self.drags += 1; }
        if let Some(g) = clear.map(|i| &groups[i]) { app.clear(g.part, g.from, g.ids.len()); self.drags += 1; }
        if let Some(a) = open { self.open_album(ui.ctx(), &a); }
        if self.drag.is_some() && !ui.input(|i| i.pointer.any_down()) { self.drag = None; self.drags += 1; }
        // counted without the song itself, in the lineup of the one it goes before or after
        if let Some((f, t)) = done { self.drags += 1; let (a, b) = (split(f), split(t)); app.shift(a, (b.0, b.1 + usize::from(a.0 != b.0 && t > f))); }
        if let Some((p, j)) = act { app.jump(p, j); self.drags += 1; }
    }

    fn sound(&mut self, ui: &mut Ui, app: &mut App, glass: &mut Glass, r: Rect) {
        let k = self.k.clone();
        let bands = app.set.bands;
        let now = eq::PRESETS.iter().position(|p| p.1 == bands);
        let name = now.map_or("Your own", |i| eq::PRESETS[i].0);
        let (q, _) = kit::button(ui, &k, pos2(r.left() + 20.0, r.top() + 64.0), &format!("Equaliser: {name}"), Some(ic::SOUND), false);
        if q.clicked() { self.ask = Some(Ask { from: q.rect, worn: q.id, face: None, glass: false, title: "Equaliser".into(), items: eq::PRESETS.iter().enumerate().map(|(i, p)| choice(p.0, now == Some(i), Act::Preset(i))).collect(), keyboard: q.has_focus(), sheet: true }); }
        let step = (r.width() - 36.0) / 10.0;
        let less = sound_less(r).min(44.0);
        let last = sound_less(r) < 1.0;
        let (top, low) = (r.top() + 142.0, r.top() + 264.0 - less);
        let mut new = bands;
        for i in 0..10 {
            let x = r.left() + 18.0 + step * (i as f32 + 0.5);
            let hz = eq::FREQS[i];
            let says = |v: f32| format!("{:+.1} dB", (v * 2.0 - 1.0) * eq::RANGE);
            let label = if hz >= 1000.0 { format!("{}k", hz / 1000.0) } else { format!("{hz}") };
            if let Some(s) = kit::slider(ui, &k, glass, Rect::from_min_max(pos2(x - 15.0, top), pos2(x + 15.0, low)), Id::unique(("band", i)), bands[i] / eq::RANGE / 2.0 + 0.5, &format!("{hz} hertz"), &says, 0.5 / 24.0, true) {
                let db = (s.value * 2.0 - 1.0) * eq::RANGE;
                new[i] = if db.abs() < 0.4 { 0.0 } else { (db * 2.0).round() / 2.0 };
            }
            kit::text(ui.painter(), pos2(x, top - 14.0), Align2::CENTER_CENTER, &if new[i] == 0.0 { "0".into() } else { format!("{:+}", new[i]) }, 11.0, 550.0, if new[i] == 0.0 { k.p.muted } else { k.p.fg }, step);
            kit::text(ui.painter(), pos2(x, low + 16.0), Align2::CENTER_CENTER, &label, 11.0, 500.0, k.p.muted, step);
        }
        if new != bands { app.bands(new); }
        let y = r.top() + 312.0 - less;
        kit::text(ui.painter(), pos2(r.left() + 24.0, y), Align2::LEFT_CENTER, "Crossfade", 15.0, 600.0, k.p.fg, 200.0);
        let sec = app.set.crossfade;
        let says = |v: f32| { let s = (v * 24.0).round() / 2.0; if s == 0.0 { "Off, songs follow without a gap".to_string() } else { format!("{s} s") } };
        kit::text(ui.painter(), pos2(r.right() - 24.0, y), Align2::RIGHT_CENTER, &says(sec as f32 / 12.0), 13.0, 500.0, k.p.muted, 230.0);
        if let Some(s) = kit::slider(ui, &k, glass, Rect::from_min_max(pos2(r.left() + 30.0, y + 14.0), pos2(r.right() - 30.0, y + 42.0)), Id::unique("crossfade"), sec as f32 / 12.0, "Crossfade", &says, 1.0 / 24.0, false) { let v = (s.value as f64 * 24.0).round() / 2.0; if v != sec { app.crossfade(v); } }
        let d = app.player.device();
        if last { kit::text(ui.painter(), pos2(r.left() + 24.0, y + 60.0), Align2::LEFT_CENTER, &if d.is_empty() { "The sound card is opened when something plays".into() } else if d.starts_with("no sound") { "No sound card was found: songs run in silence".into() } else { format!("Playing through {d}") }, 12.0, 400.0, k.p.muted, r.width() - 48.0); }
    }

    fn settings_page(&mut self, ui: &mut Ui, app: &mut App, all: Rect, now: f64) {
        let k = self.k.clone();
        let wide = (all.width() - 48.0).min(620.0);
        let g = came((now - self.since) as f32);
        if g < 0.999 && now - self.since < 1.5 { ui.ctx().request_repaint(); }
        let mut s = ScrollArea::vertical().id_salt("settings").auto_shrink(false);
        if std::mem::take(&mut self.fresh_settings) { self.wheel.stop(); s = s.vertical_scroll_offset(0.0); }
        s.show(ui, |ui| {
            let size = Id::unique("how high the settings are");
            let mut highs: [f32; 3] = ui.data(|d| d.get_temp(size)).unwrap_or([150.0, 220.0, 260.0]);
            let was = highs;
            let (r, _) = ui.allocate_exact_size(vec2(all.width(), HEAD + highs.iter().sum::<f32>() + 28.0 + self.foot()), Sense::hover());
            let x = r.center().x - wide / 2.0;
            let mut y = r.top() + HEAD + (1.0 - g) * 34.0;
            part(ui, r, "settings", |ui| {
                ui.multiply_opacity((g * 1.4).min(1.0));
                for i in 0..3 {
                    kit::card(ui.painter(), &k, Rect::from_min_size(pos2(x, y), vec2(wide, highs[i])), k.l.card);
                    let (from, room) = (pos2(x + 22.0, y + 20.0), wide - 44.0);
                    let end = match i { 0 => self.server(ui, app, from, room), 1 => self.looks(ui, app, from, room), _ => self.times(ui, app, from, room) };
                    let high = end - y + 20.0;
                    y += highs[i] + 14.0;
                    highs[i] = high;
                }
            });
            // a card is as high as what lay on it in the picture before
            if highs.iter().zip(was).any(|(a, b)| (a - b).abs() > 0.5) { ui.data_mut(|d| d.insert_temp(size, highs)); ui.ctx().request_repaint(); }
        });
    }
    /// Each part of the settings starts at `at` and answers where it ends.
    fn server(&mut self, ui: &mut Ui, app: &mut App, at: Pos2, wide: f32) -> f32 {
        let k = self.k.clone();
        let (x, mut y) = (at.x, at.y);
        if let Some(s) = app.set.server.clone() {
            let host = s.url.split("//").nth(1).unwrap_or(&s.url).to_owned();
            kit::text(ui.painter(), pos2(x, y), Align2::LEFT_TOP, &host, 16.0, 600.0, k.p.fg, wide);
            y += 25.0;
            let n = times::thousands;
            let say = if app.status.is_empty() { format!("{} albums, {} songs", n(app.lib.albums.len()), n(app.lib.tracks().count())) } else { app.status.clone() };
            y += kit::lines(ui.painter(), pos2(x, y), &say, 14.0, 400.0, k.p.muted, wide) + 14.0;
            if kit::button(ui, &k, pos2(x, y), "Go back to the demo", Some(ic::DISC), false).0.clicked() { app.connect(None); self.album = None; }
            y + 44.0
        } else {
            kit::text(ui.painter(), pos2(x, y), Align2::LEFT_TOP, "Your server", 16.0, 600.0, k.p.fg, wide);
            y += 25.0;
            y += kit::lines(ui.painter(), pos2(x, y), "Paste a pairing code from TurboMusic: Settings, Server, Pair a device.", 14.0, 400.0, k.p.muted, wide) + 12.0;
            let q = kit::field(ui, &k, Rect::from_min_size(pos2(x, y), vec2(wide - 112.0, 46.0)), Id::unique("pairing code"), &mut self.code, "Pairing code", false);
            if q.changed() { self.code_error = false; }
            let enter = q.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if kit::button(ui, &k, pos2(x + wide - 100.0, y + 1.0), "Connect", None, true).0.clicked() || enter {
                match Server::from_code(&self.code) { Some(s) => { app.connect(Some(s)); self.code.clear(); self.album = None; self.words.clear(); } None => self.code_error = true }
            }
            y += 46.0;
            if self.code_error { kit::text(ui.painter(), pos2(x, y + 9.0), Align2::LEFT_TOP, "This is not a pairing code: it starts with CUR1-", 13.0, 500.0, k.p.bad, wide); y += 26.0; }
            y
        }
    }
    fn looks(&mut self, ui: &mut Ui, app: &mut App, at: Pos2, wide: f32) -> f32 {
        let k = self.k.clone();
        let x = at.x;
        const ROW: f32 = 54.0;
        let mut y = at.y - 6.0 + ROW / 2.0;
        kit::text(ui.painter(), pos2(x, y), Align2::LEFT_CENTER, "Colour", 15.0, 550.0, k.p.fg, wide);
        let room = wide - 90.0;
        let step = (room / self.palettes.len() as f32).min(38.0);
        for (i, (id, p)) in self.palettes.clone().iter().enumerate() {
            let c = pos2(x + wide - step * (self.palettes.len() - i) as f32 + step / 2.0, y);
            let on = app.set.palette == *id;
            let q = kit::named(ui, Rect::from_center_size(c, vec2(step, 34.0)), Id::unique(("colour", i)), &format!("Colour {}", i + 1), Some(on), Sense::click());
            let s = kit::squeeze(ui, &q, 0.85) * (step / 34.0).min(1.0);
            ui.painter().circle_filled(c, 11.0 * s, p.accent);
            if on { ui.painter().circle_stroke(c, 14.5 * s, egui::Stroke::new(2.0, k.p.fg)); }
            kit::ring(ui, &k, &q, Rect::from_center_size(c, Vec2::splat(26.0)), 13.0);
            if q.clicked() { app.set.palette = id.clone(); }
        }
        y += ROW;
        kit::text(ui.painter(), pos2(x, y), Align2::LEFT_CENTER, "Size", 15.0, 550.0, k.p.fg, wide);
        let z = app.set.zoom;
        kit::text(ui.painter(), pos2(x + wide - 66.0, y), Align2::CENTER_CENTER, &format!("{:.0}%", z * 100.0), 14.0, 550.0, k.p.fg, 60.0);
        for (dx, words, label, by) in [(112.0, "−", "Smaller", -0.1), (20.0, "+", "Larger", 0.1)] {
            let q = kit::key(ui, &k, pos2(x + wide - dx, y), 40.0, "", label, false, false);
            kit::text(ui.painter(), q.rect.center(), Align2::CENTER_CENTER, words, 19.0, 500.0, k.p.fg, 30.0);
            if q.clicked() { ui.ctx().set_zoom_factor(((z + by) * 10.0).round().clamp(5.0, 25.0) / 10.0); }
        }
        y += ROW;
        let m = app.set.motion.clone();
        let name = |m: &str| match m { "less" => "Less, and no blur", "full" => "All of it", _ => "As on your desktop" };
        kit::text(ui.painter(), pos2(x, y), Align2::LEFT_CENTER, "Movement", 15.0, 550.0, k.p.fg, wide);
        let long = ui.painter().layout_job(kit::job(name(&m), 14.0, 600.0, k.p.fg, 400.0)).size().x + 40.0;
        let q = kit::button(ui, &k, pos2(x + wide - long, y - 22.0), name(&m), None, false).0;
        if q.clicked() { self.ask = Some(Ask { from: q.rect, worn: q.id, face: None, glass: false, title: "Movement".into(), items: ["desktop", "full", "less"].map(|o| choice(name(o), m == o, Act::Motion(o))).into(), keyboard: q.has_focus(), sheet: false }); }
        y += ROW;
        kit::text(ui.painter(), pos2(x, y), Align2::LEFT_CENTER, "Dock", 15.0, 550.0, k.p.fg, wide);
        let long = ui.painter().layout_job(kit::job("Choose its pages", 14.0, 600.0, k.p.fg, 400.0)).size().x + 40.0;
        if kit::button(ui, &k, pos2(x + wide - long, y - 22.0), "Choose its pages", None, false).0.clicked() { self.flip(ui.ctx(), Sheet::Dock); }
        y + ROW / 2.0 - 6.0
    }

    /// How long things took and what came, to read or to copy.
    fn times(&mut self, ui: &mut Ui, app: &App, at: Pos2, wide: f32) -> f32 {
        let k = self.k.clone();
        let (x, mut y) = (at.x, at.y);
        kit::text(ui.painter(), pos2(x, y), Align2::LEFT_TOP, "Loading times", 16.0, 600.0, k.p.fg, wide);
        y += 30.0;
        let mut lines = times::lines();
        if app.covers.gone() > 0 { lines.push(format!("Covers that could not be had so far: {}", times::thousands(app.covers.gone()))); }
        for l in &lines { y += kit::lines(ui.painter(), pos2(x, y), l, 13.0, 450.0, k.p.muted, wide) + 6.0; }
        let now = ui.input(|i| i.time);
        let fresh = now - self.copied < 2.0;
        if fresh { ui.ctx().request_repaint_after_secs(0.5); }
        let (q, end) = kit::button(ui, &k, pos2(x, y + 8.0), if fresh { "Copied" } else { "Copy" }, None, false);
        if q.clicked() { ui.ctx().copy_text(lines.join("\n")); self.copied = now; }
        if app.set.server.is_some() && !app.reading && kit::button(ui, &k, pos2(end + 8.0, y + 8.0), "Read everything again", None, false).0.clicked() { crate::app::AGAIN.store(true, std::sync::atomic::Ordering::Relaxed); }
        y + 52.0
    }

    fn menus(&mut self, ctx: &Context, app: &mut App, glass: &mut Glass, all: Rect) {
        let ask = self.ask.take();
        if ask.as_ref().is_some_and(|a| !a.sheet) { self.sheet = None; self.drag = None; }
        // pressed again while it goes back: it turns round where it is
        if let (Some(a), Some(m)) = (&ask, &mut self.menu) && m.goo.closing() { if m.worn == a.worn && m.face.is_some() { m.goo.again(); m.items = a.items.clone(); } else { self.menu = None; } }
        if let (Some(a), None) = (ask, &self.menu) {
            let high = 14.0 + if a.title.is_empty() { 0.0 } else { 32.0 } + a.items.len() as f32 * ROW;
            let (edge, gap) = (10.0, 10.0);
            let (below, above) = (all.bottom() - edge - a.from.bottom() - gap, a.from.top() - gap - all.top() - edge);
            let down = high <= below || below >= above;
            let x = (if a.from.center().x > all.center().x { a.from.right() - WIDE } else { a.from.left() }).clamp(edge, (all.right() - WIDE - edge).max(edge));
            let y = (if down { a.from.bottom() + gap } else { a.from.top() - gap - high }).clamp(all.top() + edge, (all.bottom() - edge - high).max(all.top() + edge));
            let panel = Rect::from_min_size(pos2(x, y), vec2(WIDE, high.min(all.height() - edge * 2.0)));
            self.menu = Some(Menu { goo: Goo::new(a.from, panel, self.k.l.menu, a.glass), worn: a.worn, face: a.face, title: a.title, items: a.items, back: a.keyboard.then_some(a.worn), fresh: a.keyboard });
            ctx.request_repaint();
        }
        let Some(mut m) = self.menu.take() else { return };
        if !m.goo.step(kit::dt(ctx)) { if let Some(b) = m.back { ctx.memory_mut(|x| x.request_focus(b)); } ctx.request_repaint(); return; }
        if m.goo.moving() { ctx.request_repaint(); }
        let k = self.k.clone();
        glass.goo = Some(GooShape { body: m.goo.tail, menu: m.goo.menu, neck: m.goo.neck, fill: see(k.p.surface, 0.62) });
        let mut chosen = None;
        let mut out = false;
        egui::Area::new(Id::unique("menu")).order(Order::Foreground).fixed_pos(all.min).constrain(false).fade_in(false).interactable(!m.goo.closing()).show(ctx, |ui| {
            let layer = ui.layer_id();
            // on its way back it is no longer in the way of anything
            let open = !m.goo.closing();
            if open { ctx.memory_mut(|x| x.set_modal_layer(layer)); }
            ui.set_clip_rect(all);
            let q = ui.allocate_rect(all, if open { Sense::click() } else { Sense::hover() });
            out = q.clicked() || q.secondary_clicked();
            // what lay on the button goes along and fades
            if let Some(f) = m.face && m.goo.face() > 0.0 { ic::draw(ui.painter(), f, Rect::from_center_size(m.goo.home() + m.goo.along(), Vec2::splat(m.goo.size() * 0.46)), see(k.p.fg, m.goo.face())); }
            let p = m.goo.panel;
            if open { ui.interact(p, ui.scope_id().with("panel"), Sense::click()); }
            ui.set_clip_rect(m.goo.menu_rect().intersect(all));
            let mut y = p.top() + 7.0;
            if !m.title.is_empty() { kit::text(ui.painter(), pos2(p.left() + 19.0, y + 16.0), Align2::LEFT_CENTER, &m.title, 12.0, 550.0, see(k.p.muted, m.goo.row(0)), WIDE - 38.0); y += 32.0; }
            for (i, it) in m.items.iter().enumerate() {
                let g = m.goo.row(i);
                let r = Rect::from_min_size(pos2(p.left() + 7.0, y), vec2(WIDE - 14.0, ROW));
                y += ROW;
                let q = kit::named(ui, r, Id::unique(("menu row", i)), &it.label, it.icon.is_none().then_some(it.on), Sense::click());
                if std::mem::take(&mut m.fresh) { q.request_focus(); }
                part(ui, r, i, |ui| {
                    ui.set_clip_rect(m.goo.menu_rect().intersect(all));
                    ui.multiply_opacity(g);
                    let s = kit::squeeze(ui, &q, 0.97);
                    let r = Rect::from_center_size(r.center() + vec2(0.0, (1.0 - g) * 6.0), r.size() * s);
                    let round = k.l.menu - 7.0;
                    if it.on { kit::fill(ui.painter(), r, round, see(k.p.accent, 0.22)); }
                    kit::glow(ui, &k, &q, r, round);
                    let mut x = r.left() + 12.0;
                    if let Some(i) = it.icon { ic::draw(ui.painter(), i, Rect::from_center_size(pos2(x + 9.0, r.center().y), Vec2::splat(18.0)), k.p.fg); x += 28.0; }
                    kit::text(ui.painter(), pos2(x, r.center().y), Align2::LEFT_CENTER, &it.label, 15.0, 450.0, k.p.fg, r.right() - 36.0 - x);
                    if it.on { ic::draw(ui.painter(), ic::CHECK, Rect::from_center_size(pos2(r.right() - 20.0, r.center().y), Vec2::splat(17.0)), k.p.accent); }
                    kit::ring(ui, &k, &q, r.shrink(3.0), round - 3.0);
                });
                if q.clicked() && !m.goo.closing() { chosen = Some(it.act.clone()); }
            }
        });
        if out || chosen.is_some() { m.goo.close(); ctx.request_repaint(); }
        self.menu = Some(m);
        if let Some(a) = chosen { self.act(ctx, app, a); }
    }
}
