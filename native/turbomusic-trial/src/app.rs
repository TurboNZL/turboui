//! What the app knows and does. The library, the order of the queue and the ratings come from TurboMusic's own core; nothing is ever sent to the server.

use crate::covers::Covers;
use crate::eq::Bands;
use crate::net::{Client, Server};
use crate::player::{Fade, Heard, Player, Song};
use crate::lyrics::{self, Book, Words};
use crate::store::Store;
use crate::{demo, times};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::Arc;
use std::time::{Duration, Instant};
use turbomusic_core::library::{Library, Tables, filters, sort};
use turbomusic_core::queue::{self, Rule, Source, State};
use turbomusic_core::sync::{self, Record};

type Wake = Arc<dyn Fn() + Send + Sync>;

fn folder(var: &str, home: &str) -> PathBuf {
    let base = std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(home));
    base.join("turbomusic-egui-trial")
}
/// Written beside it first, so that a crash never leaves half a file. Only the user can read it.
fn save(file: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    if let Some(d) = file.parent() { std::fs::create_dir_all(d)?; }
    let tmp = file.with_extension("new");
    let _ = std::fs::remove_file(&tmp);
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    std::fs::rename(tmp, file)
}

#[derive(Clone, PartialEq)]
pub struct Settings { pub volume: f32, pub crossfade: f64, pub bands: Bands, pub sort: String, pub down: bool, /** the same for the page of songs */ pub song_sort: String, pub song_down: bool, /** "desktop", "full" or "less" */ pub motion: String, pub zoom: f32, pub palette: String, pub server: Option<Server> }
impl Settings {
    fn file() -> PathBuf { folder("XDG_CONFIG_HOME", ".config").join("settings.json") }
    fn read() -> Settings {
        let v: Value = std::fs::read(Settings::file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let n = |k: &str, or: f64, lo: f64, hi: f64| v[k].as_f64().unwrap_or(or).clamp(lo, hi);
        let mut bands = [0.0; 10];
        for (i, b) in bands.iter_mut().enumerate() { *b = v["bands"][i].as_f64().unwrap_or(0.0).clamp(-12.0, 12.0) as f32; }
        Settings { volume: n("volume", 0.8, 0.0, 1.0) as f32, crossfade: n("crossfade", 0.0, 0.0, 12.0), bands, sort: v["sort"].as_str().unwrap_or("released").into(), down: v["down"].as_bool().unwrap_or(true), song_sort: v["songSort"].as_str().unwrap_or("rating").into(), song_down: v["songDown"].as_bool().unwrap_or(true), motion: v["motion"].as_str().unwrap_or("desktop").into(), zoom: n("zoom", 1.0, 0.5, 2.5) as f32, palette: v["palette"].as_str().unwrap_or("purple").into(), server: Server::read(&v["server"]) }
    }
    fn write(&self) {
        let v = json!({ "volume": self.volume, "crossfade": self.crossfade, "bands": self.bands, "sort": self.sort, "down": self.down, "songSort": self.song_sort, "songDown": self.song_down, "motion": self.motion, "zoom": self.zoom, "palette": self.palette, "server": self.server.as_ref().map(Server::json) });
        if let Err(e) = save(&Settings::file(), v.to_string().as_bytes()) { eprintln!("settings: {e}"); }
    }
}

/// `Status`: what to say, and whether the library is still being read for the first time.
enum News { Library(u64, Box<Library>, Vec<Rule>), Status(u64, String, bool) }

/// Kept, but not taken into the library: nothing here shows them, and there are more of these than of everything else.
const LEFT_OUT: [&str; 2] = ["playbackLogs", "memoryLogs"];

fn build(t: Tables) -> (Library, Vec<Rule>) {
    let lib = Library::build(t);
    let rules = lib.profile.as_ref().and_then(|p| p.data.get("playbackRules")).and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|r| serde_json::from_value(r.clone()).ok()).collect()).unwrap_or_default();
    (lib, rules)
}
fn build_from(v: Value) -> (Library, Vec<Rule>) {
    let mut t = Tables::default();
    for r in v.as_array().into_iter().flatten().filter_map(sync::read).filter(|r| !r.deleted) { t.add(&r.table, &r.id, &r.data); }
    build(t)
}
/// The library out of what is saved. None: there is no album in it yet. Also how long reading and building took.
fn from(store: &Store, without: &[&str]) -> Option<((Library, Vec<Rule>), f64, f64)> {
    let t0 = Instant::now();
    let names = store.tables();
    if !names.iter().any(|n| n == "albums") { return None; }
    let t = Tables(names.into_iter().filter(|n| !without.contains(&n.as_str())).map(|n| { let rows = store.rows(&n); (n, rows) }).collect());
    let read = t0.elapsed().as_secs_f64();
    let made = build(t);
    Some((made, read, t0.elapsed().as_secs_f64() - read))
}
/// The copy an earlier build kept as one large file is taken over once, and goes when that is done.
fn adopt(store: &mut Store, old: &Path) -> Result<(), String> {
    let mut v: Value = serde_json::from_slice(&std::fs::read(old).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let records: Vec<Record> = match v["records"].take() { Value::Array(a) => a.iter().filter_map(sync::read).collect(), _ => Vec::new() };
    // it was only ever written once everything had arrived
    store.save(&records, v["cursor"].as_u64().unwrap_or(0)).and_then(|_| store.done()).map_err(|e| e.to_string())
}

/// Keeps a copy of the server's library on this computer and follows it. Runs until another server is chosen.
/// Every page is saved as it comes, with the place it reaches to, so that closing half way loses nothing.
fn follow(server: Server, me: u64, live: Arc<AtomicU64>, tx: Sender<News>, wake: Wake) {
    let on = || live.load(Relaxed) == me;
    let rest = |s: u32| { for _ in 0..s { if !on() { return; } std::thread::sleep(Duration::from_secs(1)); } };
    let tell = |s: String, reading: bool| { let _ = tx.send(News::Status(me, s, reading)); wake(); };
    let name: String = server.url.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)).to_string();
    let file = folder("XDG_DATA_HOME", ".local/share").join(format!("library-{name}.db"));
    let client = Client::new(server);
    let (mut store, kept) = match Store::open(&file) { Ok(s) => (s, true), Err(e) => { eprintln!("library: {e}"); times::note("No copy can be kept on this computer"); (Store::memory(), false) } };
    let old = file.with_extension("json");
    if old.exists() {
        let t = Instant::now();
        if store.cursor() == 0 { match adopt(&mut store, &old) { Ok(()) => times::note(format!("The copy of the earlier build was taken over in {:.2} s", t.elapsed().as_secs_f64())), Err(e) => eprintln!("library: {e}") } }
        if kept { let _ = std::fs::remove_file(&old); }
    }
    let mut cursor = store.cursor();
    let mut records = store.count();
    times::note(if records == 0 { "No saved copy yet".into() } else { format!("Found a saved copy with {} records", times::thousands(records)) });
    let show = |store: &Store, without: &[&str], what: Option<&str>| -> f64 {
        let Some((made, read, built)) = from(store, without) else { return 0.0 };
        if let Some(w) = what { times::note(format!("{w}: read in {read:.2} s, put together in {built:.2} s")); }
        if on() { let _ = tx.send(News::Library(me, Box::new(made.0), made.1)); wake(); }
        read + built
    };
    let mut cost = if records > 0 { show(&store, &LEFT_OUT, Some("Library from the saved copy")) } else { 0.0 };
    // the first time everything is on its way, the albums that are here already are shown now and then
    let (mut whole, mut stale, mut shown, mut any) = (store.whole(), false, Instant::now(), records > 0);
    if !whole { tell("Reading your library…".into(), true); }
    while on() {
        let t = Instant::now();
        let mut page = match client.pull(cursor) { Ok(p) => p, Err(e) => { times::failed(); tell(e, false); rest(30); continue; } };
        let got: Vec<Record> = match page["records"].take() { Value::Array(a) => a.iter().filter_map(sync::read).collect(), _ => Vec::new() };
        times::pulled(got.len(), t.elapsed().as_secs_f64());
        let next = page["cursor"].as_u64().unwrap_or(cursor);
        let end = got.is_empty() || next <= cursor;
        if !end {
            let t = Instant::now();
            match store.save(&got, next) {
                Ok(changed) => { cursor = next; stale |= changed.iter().any(|c| !LEFT_OUT.contains(&c.as_str())); }
                Err(e) => { eprintln!("library: {e}"); tell("The library cannot be saved: is the disk full?".into(), false); rest(30); continue; }
            }
            times::saved(t.elapsed().as_secs_f64());
            records += got.len();
        }
        let due = if whole { true } else { !any || shown.elapsed().as_secs_f64() > (cost * 5.0).max(1.5) };
        if stale && (end || (!whole && due)) {
            let c = show(&store, &LEFT_OUT, if end && !whole { Some("The whole library") } else if !any { Some("First albums") } else { None });
            if c > 0.0 { (cost, any) = (c, true); }
            (stale, shown) = (false, Instant::now());
        }
        if end {
            if !whole {
                times::note(format!("Everything has arrived: {} records", times::thousands(store.count())));
                if let Err(e) = store.done() { eprintln!("library: {e}"); }
                // a library without a single album is one all the same
                if !any { let _ = tx.send(News::Library(me, Box::new(Library::build(Tables::default())), Vec::new())); }
                whole = true;
            }
            tell(String::new(), false);
            rest(60);
        } else if !whole { tell(format!("Reading your library… {} records", times::thousands(records)), true); }
    }
}

struct Next { key: u64, state: State, source: Option<Source> }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part { User, List }

pub struct App {
    pub lib: Arc<Library>, rules: Vec<Rule>, pub ready: bool, pub status: String, /** the library is on its way for the first time */ pub reading: bool, pub notice: Option<(String, f64)>,
    pub set: Settings, saved: Settings, dirty_since: Option<f64>, keep: bool,
    pub state: State, pub source: Source, history: Vec<String>,
    pub player: Player, playing: u64, next: Option<Next>, keys: u64, began: bool, pub over: bool,
    pub covers: Covers, client: Option<Client>,
    live: Arc<AtomicU64>, tx: Sender<News>, rx: Receiver<News>, wake: Wake,
    book: Book, dice: u64,
    /// goes up whenever the library changes
    pub version: u64,
}

impl App {
    pub fn new(ctx: &egui::Context, keep: bool) -> App {
        let set = if keep { Settings::read() } else { Settings { server: None, ..Settings::read_defaults() } };
        let (tx, rx) = channel();
        let c = ctx.clone();
        let wake: Wake = Arc::new(move || c.request_repaint());
        let w = wake.clone();
        let player = Player::new(move || w());
        player.volume(loud(set.volume));
        player.bands(set.bands);
        let covers = Covers::new(ctx, folder("XDG_CACHE_HOME", ".cache").join("covers"));
        let dice = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64) | 1;
        let mut me = App { lib: Arc::new(Library::build(Tables::default())), rules: Vec::new(), ready: false, status: String::new(), reading: false, notice: None, saved: set.clone(), set, dirty_since: None, keep, state: State::default(), source: Source { kind: "album".into(), id: None }, history: Vec::new(), player, playing: 0, next: None, keys: 0, began: false, over: true, covers, client: None, live: Arc::new(AtomicU64::new(0)), tx, rx, book: Book::new(wake.clone()), wake, dice, version: 0 };
        me.connect(me.set.server.clone());
        me
    }

    /// None: the demo library.
    pub fn connect(&mut self, server: Option<Server>) {
        let me = self.live.fetch_add(1, Relaxed) + 1;
        self.player.stop();
        (self.state, self.history, self.next, self.playing, self.over) = (State::default(), Vec::new(), None, 0, true);
        self.client = server.clone().map(Client::new);
        self.covers.client(self.client.clone());
        self.book.clear();
        (self.status, self.reading) = (String::new(), false);
        if me > 1 { times::again(); }
        self.ready = false;
        self.set.server = server.clone();
        let (live, tx, wake) = (self.live.clone(), self.tx.clone(), self.wake.clone());
        match server {
            None => { let (lib, rules) = build_from(Value::Array(demo::records())); self.take(lib, rules); }
            Some(s) => { self.lib = Arc::new(Library::build(Tables::default())); self.version += 1; let _ = std::thread::Builder::new().name("library".into()).spawn(move || follow(s, me, live, tx, wake)); }
        }
    }
    /// which library this is: another server is another one
    pub fn which(&self) -> u64 { self.live.load(Relaxed) }
    fn take(&mut self, lib: Library, rules: Vec<Rule>) {
        let old = std::mem::replace(&mut self.lib, Arc::new(lib));
        // letting go of a large one takes a while
        let _ = std::thread::Builder::new().name("old library".into()).spawn(move || drop(old));
        self.rules = rules; self.ready = true; self.version += 1; }

    fn key(&mut self) -> u64 { self.keys += 1; self.keys }
    fn chance(&mut self) -> f64 { self.dice ^= self.dice << 13; self.dice ^= self.dice >> 7; self.dice ^= self.dice << 17; (self.dice >> 11) as f64 / (1u64 << 53) as f64 }
    pub fn say(&mut self, s: impl Into<String>) { self.notice = Some((s.into(), -1.0)); (self.wake)(); }

    pub fn can_play(&self, id: &str) -> bool { self.lib.track(id).is_some_and(|t| t.file.is_some()) }
    fn song(&mut self, id: &str) -> Option<Song> {
        let file = self.lib.track(id)?.file.clone()?;
        let client = self.client.clone();
        Some(Song { key: self.key(), open: Box::new(move || match client { Some(c) => Ok(Box::new(c.stream(&file)?)), None => demo::song(&file) }) })
    }
    fn begin(&mut self, id: &str) {
        self.next = None;
        let Some(song) = self.song(id) else { return };
        (self.playing, self.began, self.over) = (song.key, false, false);
        self.player.play(song, 0.0);
        self.prepare();
    }
    /// Works out what comes after this song and hands it to the player, so that it can follow without a gap.
    fn prepare(&mut self) {
        if self.over { return; }
        let (mut s, mut source) = (self.state.clone(), None);
        loop {
            let (n, carried) = queue::advance(&s, &self.rules, Some(source.as_ref().map_or(&self.source.kind, |c: &Source| &c.kind)));
            s = n;
            if carried.is_some() { source = carried; }
            match &s.current_id { None => { self.next = None; self.player.next(None); return; } Some(id) if self.can_play(id) => break, _ => {} }
        }
        let (Some(from), Some(to)) = (self.state.current_id.clone(), s.current_id.clone()) else { return };
        let f = queue::crossfade(&self.rules, &from, &to, self.set.crossfade, Some(&self.source.kind));
        let fade = Fade { seconds: f.seconds, shift: f.shift, fade_out: f.fade_out, fade_in: f.fade_in };
        // the same song as before: only its fade can have changed
        let kept = self.next.as_ref().filter(|n| n.state.current_id == s.current_id).map(|n| n.key);
        let Some(mut song) = self.song(&to) else { return };
        if let Some(k) = kept { song.key = k; }
        self.next = Some(Next { key: song.key, state: s, source });
        self.player.next(Some((song, fade)));
    }
    fn arrive(&mut self, n: Next) {
        self.history = queue::push_history(&self.history, self.state.current_id.as_deref(), 200);
        if let Some(s) = n.source { self.source = s; }
        self.state = n.state;
        (self.playing, self.began) = (n.key, true);
        self.prepare();
    }

    /// Called often: follows what is heard. Answers what is heard now.
    pub fn tick(&mut self, now: f64) -> Heard {
        while let Ok(n) = self.rx.try_recv() {
            let me = self.live.load(Relaxed);
            match n { News::Library(g, lib, rules) if g == me => { self.take(*lib, rules); self.prepare(); } News::Status(g, s, reading) if g == me => (self.status, self.reading) = (s, reading), _ => {} }
        }
        for (key, why) in self.player.failures() {
            if self.over { continue; }
            if key == self.playing { let t = self.title(); self.say(format!("{t}: {why}")); self.skip(); }
            else if let Some(n) = self.next.take_if(|n| n.key == key) {
                let t = n.state.current_id.as_deref().and_then(|i| self.lib.track(i)).map_or(String::new(), |t| t.title.clone());
                self.say(format!("{t}: {why}"));
                // it is passed over: what follows it follows this one
                let cur = self.state.current_id.clone();
                if let Some(s) = n.source { self.source = s; }
                self.state = State { current_id: cur, ..n.state };
                self.prepare();
            }
        }
        let h = self.player.heard();
        if h.key != 0 && h.key == self.playing { self.began = true; }
        if let Some(n) = self.next.take_if(|n| n.key == h.key) { self.arrive(n); }
        else if h.key == 0 && !h.loading && self.began && !self.over && self.next.is_none() { self.over = true; }
        if let Some(n) = &mut self.notice { if n.1 < 0.0 { n.1 = now; } }
        if self.notice.as_ref().is_some_and(|n| now - n.1 > 6.0) { self.notice = None; }
        self.keep_settings(now);
        h
    }
    /// Settings are written a moment after the last change, not at every step of a slider.
    fn keep_settings(&mut self, now: f64) {
        if self.set == self.saved { self.dirty_since = None; return; }
        if *self.dirty_since.get_or_insert(now) + 0.7 < now { self.write_settings(); }
    }
    pub fn write_settings(&mut self) { if self.keep && self.set != self.saved { self.set.write(); } self.saved = self.set.clone(); self.dirty_since = None; }
    pub fn unsaved(&self) -> bool { self.dirty_since.is_some() }

    pub fn title(&self) -> String { self.current().map_or(String::new(), |t| t.title.clone()) }
    pub fn current(&self) -> Option<&turbomusic_core::library::Track> { self.lib.track(self.state.current_id.as_deref()?) }
    /// The words of the song that plays, asked for when they are not here. None: on their way.
    pub fn words(&mut self, now: f64, h: &Heard) -> Option<Arc<Words>> {
        let lib = self.lib.clone();
        let t = lib.track(self.state.current_id.as_deref()?)?;
        if self.client.is_none() { let w = demo::words(&t.id); if self.book.get(&t.id, now, || None).is_none() { self.book.put(&t.id, w, now); } }
        let client = self.client.clone();
        // the length helps to find the right recording: it is known a moment after the song starts
        let known = self.over || h.length > 0.0 && h.key == self.playing;
        self.book.get(&t.id, now, || known.then_some(client).flatten().map(|c| (c, lyrics::Song { id: t.id.clone(), artist: t.leads.first().map_or(t.artist_name.clone(), |l| l.name.clone()), title: t.title.clone(), album: t.album_title.clone(), seconds: if self.over { 0.0 } else { h.length } })))
    }
    pub fn playing(&self) -> bool { !self.over && !self.player.paused() }

    // ---- what the buttons do
    pub fn play_list(&mut self, list: &[String], at: Option<&str>, source: Source, shuffled: bool) {
        let mut ids: Vec<String> = list.iter().filter(|i| self.can_play(i)).cloned().collect();
        if ids.is_empty() { return self.say("None of these songs has a sound file"); }
        if shuffled { let mut rolls: Vec<f64> = (0..ids.len()).map(|_| self.chance()).collect(); ids = queue::shuffle(&ids, &self.rules, || rolls.pop().unwrap_or(0.0)); }
        let first = at.filter(|a| ids.iter().any(|i| i == a)).map_or(ids[0].clone(), str::to_owned);
        self.history = queue::push_history(&self.history, self.state.current_id.as_deref(), 200);
        self.state = queue::play_list(&self.state, &self.source, &first, &ids, &source, &self.rules, false);
        self.source = source;
        self.begin(&first);
    }
    pub fn play_album(&mut self, album: &str, at: Option<&str>, shuffled: bool) { if let Some(a) = self.lib.clone().album(album) { self.play_list(&a.track_ids, at, Source { kind: "album".into(), id: Some(album.into()) }, shuffled); } }
    pub fn play_next(&mut self, ids: &[String]) { let ids: Vec<String> = ids.iter().filter(|i| self.can_play(i)).cloned().collect(); if ids.is_empty() { return self.say("There is no sound file for this"); } self.state.user.splice(0..0, ids); self.queued("Plays next"); }
    pub fn play_last(&mut self, ids: &[String]) { for id in ids { if self.can_play(id) { self.state = queue::play_last(&self.state, id, None); } } self.queued("Added to the end of the queue"); }
    fn queued(&mut self, s: &str) { if self.over && self.state.current_id.is_none() { let (st, src) = queue::advance(&self.state, &self.rules, None); self.state = st; if let Some(s) = src { self.source = s; } if let Some(id) = self.state.current_id.clone() { self.begin(&id); } } else { self.say(s); self.prepare(); } }
    pub fn toggle(&mut self) {
        if self.over { if let Some(id) = self.state.current_id.clone() { self.begin(&id); } return; }
        let p = !self.player.paused();
        self.player.pause(p);
    }
    /// Next: at once, without the fade.
    pub fn skip(&mut self) {
        let Some(n) = self.next.take() else { self.player.stop(); self.over = true; return };
        let id = n.state.current_id.clone();
        self.history = queue::push_history(&self.history, self.state.current_id.as_deref(), 200);
        if let Some(s) = n.source { self.source = s; }
        self.state = n.state;
        if let Some(id) = id { self.begin(&id); }
    }
    pub fn back(&mut self) {
        if !self.over && self.player.heard().pos > 3.0 { return self.player.seek(0.0); }
        let kind = self.source.kind.clone();
        match queue::back(&self.state, &self.history, &self.rules, Some(&kind)) { Some((s, h)) => { (self.state, self.history) = (s, h); if let Some(id) = self.state.current_id.clone() { self.begin(&id); } } None => if self.over { self.toggle(); } else { self.player.seek(0.0); } }
    }
    pub fn seek(&mut self, at: f64) { if !self.over { self.player.seek(at.max(0.0)); } }
    pub fn volume(&mut self, v: f32) { self.set.volume = v; self.player.volume(loud(v)); }
    pub fn bands(&mut self, b: Bands) { self.set.bands = b; self.player.bands(b); }
    pub fn crossfade(&mut self, s: f64) { self.set.crossfade = s; self.prepare(); }

    // ---- the queue
    fn part(&mut self, p: Part) -> &mut Vec<String> { match p { Part::User => &mut self.state.user, Part::List => &mut self.state.active } }
    pub fn shift(&mut self, from: (Part, usize), to: (Part, usize)) {
        if from.1 >= self.part(from.0).len() { return; }
        let id = self.part(from.0).remove(from.1);
        let at = if from.0 == to.0 && to.1 > from.1 { to.1 - 1 } else { to.1 };
        let list = self.part(to.0);
        let at = at.min(list.len());
        list.insert(at, id);
        self.prepare();
    }
    pub fn drop_from_queue(&mut self, p: Part, i: usize) { if i < self.part(p).len() { self.part(p).remove(i); self.prepare(); } }
    pub fn jump(&mut self, p: Part, i: usize) {
        if i >= self.part(p).len() { return; }
        let id = self.part(p)[i].clone();
        self.history = queue::push_history(&self.history, self.state.current_id.as_deref(), 200);
        // a song you queued is taken out alone; one further down its list leaves the ones before it behind
        match p { Part::User => { self.state.user.remove(i); } Part::List => { self.state.active.drain(..=i); } }
        self.state.current_id = Some(id.clone());
        self.begin(&id);
    }
    pub fn mix_rest(&mut self) { let mut rolls: Vec<f64> = (0..self.state.active.len()).map(|_| self.chance()).collect(); self.state.active = queue::shuffle(&self.state.active, &self.rules, || rolls.pop().unwrap_or(0.0)); self.prepare(); }

    // ---- lists
    /// The albums to show, best answer of the core for these words, and the songs that match (none without words).
    pub fn songs(&self, words: &str) -> Vec<String> {
        let lib = &self.lib;
        let some: Vec<_> = if words.trim().is_empty() { lib.tracks().collect() } else { filters::search(lib, words, &[]).tracks.unwrap_or_default().iter().filter_map(|i| lib.track(i)).collect() };
        let ids = |v: Vec<&turbomusic_core::library::Track>| v.iter().map(|t| t.id.clone()).collect();
        sort::tracks(lib, some.clone(), &self.set.song_sort, self.set.song_down, &|_| 0.0).map(ids).unwrap_or_else(|| ids(some))
    }
    pub fn shown(&self, words: &str) -> (Vec<String>, Vec<String>) {
        let lib = &self.lib;
        let (albums, songs) = if words.trim().is_empty() { (lib.albums.iter().filter(|a| !a.hidden()).collect(), Vec::new()) } else {
            let f = filters::search(lib, words, &[]);
            (f.albums.unwrap_or_default().iter().filter_map(|i| lib.album(i)).filter(|a| !a.hidden()).collect::<Vec<_>>(), f.tracks.unwrap_or_default().into_iter().take(40).collect())
        };
        let ids = |v: Vec<&turbomusic_core::library::Album>| v.iter().map(|a| a.id.clone()).collect();
        (sort::albums(lib, albums.clone(), &self.set.sort, self.set.down).map(ids).unwrap_or_else(|| ids(albums)), songs)
    }
}
impl Settings { fn read_defaults() -> Settings { Settings { volume: 0.8, crossfade: 0.0, bands: [0.0; 10], sort: "released".into(), down: true, song_sort: "rating".into(), song_down: true, motion: "desktop".into(), zoom: 1.0, palette: "purple".into(), server: None } } }
/// a slider's middle sounds half as loud
fn loud(v: f32) -> f32 { v * v }

/// "2026-03-01" as people read it: 1 Mar 2026. A year or a month alone stays that.
pub fn day(s: &str) -> String {
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let mut p = s.get(..10).unwrap_or(s).split(['-', '/']);
    let (y, m, d) = (p.next().unwrap_or(""), p.next().and_then(|m| m.parse::<usize>().ok()).and_then(|m| M.get(m.wrapping_sub(1))), p.next().and_then(|d| d.parse::<u32>().ok()));
    match (m, d) { (Some(m), Some(d)) => format!("{d} {m} {y}"), (Some(m), None) => format!("{m} {y}"), _ => y.into() }
}
pub fn clock(s: f64) -> String { let s = s.max(0.0) as u64; if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) } }

#[cfg(test)]
mod tests {
    use super::*;
    fn app() -> App { App::new(&egui::Context::default(), false) }
    fn wait(a: &mut App, s: f64, ok: impl Fn(&App, &Heard) -> bool) -> Heard {
        let t = std::time::Instant::now();
        loop { let h = a.tick(t.elapsed().as_secs_f64()); if ok(a, &h) { return h; } assert!(t.elapsed().as_secs_f64() < s, "waited too long: {h:?}"); std::thread::sleep(Duration::from_millis(10)); }
    }
    #[test] fn dates_and_times() { assert_eq!(day("2026-03-01"), "1 Mar 2026"); assert_eq!(day("2026"), "2026"); assert_eq!(clock(75.4), "1:15"); assert_eq!(clock(3725.0), "1:02:05"); }
    #[test] fn songs_follow_each_other() {
        let mut a = app();
        a.play_album("album-0", Some("demo-0-4"), false);
        wait(&mut a, 5.0, |a, h| h.key != 0 && a.state.current_id.as_deref() == Some("demo-0-4"));
        a.seek(11.0);
        wait(&mut a, 6.0, |a, h| a.state.current_id.as_deref() == Some("demo-0-5") && h.pos > 0.1);
        a.back(); // less than 3 s in: the song before
        wait(&mut a, 5.0, |a, h| a.state.current_id.as_deref() == Some("demo-0-4") && h.key == a.playing);
        a.skip();
        wait(&mut a, 5.0, |a, h| a.state.current_id.as_deref() == Some("demo-0-5") && h.key == a.playing);
        a.seek(11.5);
        wait(&mut a, 6.0, |a, _| a.over);
        a.toggle();
        wait(&mut a, 5.0, |a, h| !a.over && h.key == a.playing);
    }
    #[test] fn the_queue() {
        let mut a = app();
        a.play_album("album-2", None, false);
        a.play_next(&["demo-3-0".into()]);
        a.play_last(&["demo-4-0".into()]);
        assert_eq!(a.state.user, ["demo-3-0"]);
        a.shift((Part::List, 0), (Part::List, 3));
        assert_eq!(a.state.active, ["demo-2-2", "demo-2-3", "demo-2-1", "demo-2-4"]);
        a.shift((Part::List, 2), (Part::User, 0));
        assert_eq!(a.state.user, ["demo-2-1", "demo-3-0"]);
        a.jump(Part::List, 1);
        assert_eq!((a.state.current_id.as_deref(), a.state.active.len()), (Some("demo-2-3"), 1));
        a.play_album("album-5", None, true);
        assert_eq!(a.state.user, ["demo-2-1", "demo-3-0"]);
        assert_eq!(a.state.active.len(), 3);
    }
    #[test] fn search_and_order() {
        let a = app();
        let (all, songs) = a.shown("");
        assert_eq!((all.len(), songs.len(), all[0].as_str()), (14, 0, "album-0"));
        let (some, songs) = a.shown("harb");
        assert_eq!((some, songs.len()), (vec!["album-2".to_string()], 5));
        assert_eq!((a.songs("").len(), a.songs("glasshouse").len()), (51, 3));
    }
}
