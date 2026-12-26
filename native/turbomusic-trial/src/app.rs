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
use turbomusic_client::lineup::Lineup;
pub use turbomusic_client::lineup::Part;
use turbomusic_core::library::lineups;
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
pub struct Settings { pub volume: f32, pub crossfade: f64, pub bands: Bands, pub sort: String, pub down: bool, /** the same for the page of songs */ pub song_sort: String, pub song_down: bool, /** "desktop", "full" or "less" */ pub motion: String, pub zoom: f32, pub palette: String, /** the pages in the dock, in their order */ pub dock: Vec<String>, /** which page of the library was open last */ pub sub: String, pub server: Option<Server> }
impl Settings {
    fn file() -> PathBuf { folder("XDG_CONFIG_HOME", ".config").join("settings.json") }
    fn read() -> Settings {
        let v: Value = std::fs::read(Settings::file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let n = |k: &str, or: f64, lo: f64, hi: f64| v[k].as_f64().unwrap_or(or).clamp(lo, hi);
        let mut bands = [0.0; 10];
        for (i, b) in bands.iter_mut().enumerate() { *b = v["bands"][i].as_f64().unwrap_or(0.0).clamp(-12.0, 12.0) as f32; }
        Settings { volume: n("volume", 0.8, 0.0, 1.0) as f32, crossfade: n("crossfade", 0.0, 0.0, 12.0), bands, sort: v["sort"].as_str().unwrap_or("released").into(), down: v["down"].as_bool().unwrap_or(true), song_sort: v["songSort"].as_str().unwrap_or("rating").into(), song_down: v["songDown"].as_bool().unwrap_or(true), motion: v["motion"].as_str().unwrap_or("desktop").into(), zoom: n("zoom", 1.0, 0.5, 2.5) as f32, palette: v["palette"].as_str().unwrap_or("purple").into(), dock: v["dock"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect()).unwrap_or_else(dock), sub: v["sub"].as_str().unwrap_or("albums").into(), server: Server::read(&v["server"]) }
    }
    fn write(&self) {
        let v = json!({ "volume": self.volume, "crossfade": self.crossfade, "bands": self.bands, "sort": self.sort, "down": self.down, "songSort": self.song_sort, "songDown": self.song_down, "motion": self.motion, "zoom": self.zoom, "palette": self.palette, "dock": self.dock, "sub": self.sub, "server": self.server.as_ref().map(Server::json) });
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
/// The library out of what is saved. None: there is no album or song in it yet. Also how long reading and building took.
fn from(store: &Store, without: &[&str]) -> Option<((Library, Vec<Rule>), f64, f64)> {
    let t0 = Instant::now();
    let names = store.tables();
    if !names.iter().any(|n| n == "albums" || n == "tracks") { return None; }
    let t = Tables(names.into_iter().filter(|n| !without.contains(&n.as_str())).map(|n| { let rows = store.rows(&n); (n, rows) }).collect());
    let read = t0.elapsed().as_secs_f64();
    let made = build(t);
    Some((made, read, t0.elapsed().as_secs_f64() - read))
}
/// The copy an earlier build kept as one large file is taken over once, and goes when that is done. It says it is complete, but it may not be:
/// after a failed request those builds went on from where they were with nothing in their hands. So it is shown, and everything is read again.
fn adopt(store: &mut Store, old: &Path) -> Result<(), String> {
    let mut v: Value = serde_json::from_slice(&std::fs::read(old).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let records: Vec<Record> = match v["records"].take() { Value::Array(a) => a.iter().filter_map(sync::read).collect(), _ => Vec::new() };
    store.save(&records, 0).map(|_| ()).map_err(|e| e.to_string())
}

/// What the server sent since the beginning, song by song and album by album, to compare with what is kept.
#[derive(Default)]
struct Tally(std::collections::HashMap<(String, String), bool>);
/// what is counted, and what people call it
const COUNTED: [(&str, &str); 3] = [("albums", "albums"), ("tracks", "songs"), ("artists", "artists")];
impl Tally {
    fn add(&mut self, r: &Value) { if let (Some(t), Some(id)) = (r["table"].as_str().filter(|t| COUNTED.iter().any(|c| c.0 == *t)), r["id"].as_str()) { self.0.insert((t.into(), id.into()), r["deleted"].as_bool() != Some(true)); } }
    fn live(&self, table: &str) -> usize { self.0.iter().filter(|((t, _), live)| t == table && **live).count() }
}

const MOST: usize = 5000;
/// Set by the button in Loading times: read everything once more.
pub static AGAIN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn follow(server: Server, me: u64, live: Arc<AtomicU64>, tx: Sender<News>, wake: Wake) {
    let name: String = server.url.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)).to_string();
    let file = folder("XDG_DATA_HOME", ".local/share").join(format!("library-{name}.db"));
    let (t, w) = (tx.clone(), wake.clone());
    // a library that cannot be put together must not look like one that is still loading
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || keep_up(server, file, me, live, tx, wake, Duration::from_secs(1)))).is_err() {
        times::note("Reading the library broke off with an error in the app");
        let _ = t.send(News::Status(me, "Something in your library could not be read. Loading times in the settings say more.".into(), true)); w();
    }
}

/// Keeps a copy of the server's library on this computer and follows it. Runs until another server is chosen.
/// Every page is saved as it comes, with the place it reaches to, so that closing half way loses nothing.
fn keep_up(server: Server, file: PathBuf, me: u64, live: Arc<AtomicU64>, tx: Sender<News>, wake: Wake, second: Duration) {
    let on = || live.load(Relaxed) == me;
    let rest = |s: u32| { for _ in 0..s { if !on() || AGAIN.load(Relaxed) { return; } std::thread::sleep(second); } };
    let tell = |s: String, reading: bool| { let _ = tx.send(News::Status(me, s, reading)); wake(); };
    let client = Client::new(server);
    let (mut store, kept) = match Store::open(&file) { Ok(s) => (s, true), Err(e) => { eprintln!("library: {e}"); times::note("No copy can be kept on this computer"); (Store::memory(), false) } };
    let old = file.with_extension("json");
    if old.exists() {
        let t = Instant::now();
        if store.count() == 0 { match adopt(&mut store, &old) { Ok(()) => times::note(format!("The copy of the earlier build was taken over in {:.2} s", t.elapsed().as_secs_f64())), Err(e) => eprintln!("library: {e}") } }
        if kept { let _ = std::fs::remove_file(&old); }
    }
    let show = |store: &Store, without: &[&str], what: Option<&str>| -> f64 {
        let Some((made, read, built)) = from(store, without) else { return 0.0 };
        if let Some(w) = what {
            times::note(format!("{w}: read in {read:.2} s, put together in {built:.2} s"));
            let (n, l) = (|n: usize| times::thousands(n), &made.0);
            let hidden = l.albums.iter().filter(|a| a.hidden()).count();
            times::note(format!("  {} albums ({} hidden by you), {} songs ({} on no album, {} without a sound file), {} pre-releases kept out of the lists", n(l.albums.len()), n(hidden), n(l.tracks().count()), n(l.singles().count()), n(l.tracks().filter(|t| t.file.is_none()).count()), n(l.pre_releases().count())));
        }
        if on() { let _ = tx.send(News::Library(me, Box::new(made.0), made.1)); wake(); }
        read + built
    };
    let had = store.count();
    times::note(if had == 0 { "No saved copy yet".into() } else { format!("Found a saved copy with {} records{}", times::thousands(had), if store.whole() { "" } else { ", not known to be complete" }) });
    let mut cost = if had > 0 { show(&store, &LEFT_OUT, Some("Library from the saved copy")) } else { 0.0 };
    let (mut any, mut most, mut asked) = (cost > 0.0, MOST, false);
    // counts only what is read from the very beginning
    let (mut tally, mut refused, mut records) = ((store.cursor() == 0).then(Tally::default), 0, if store.cursor() == 0 { 0 } else { had });
    // the first time everything is on its way, the albums that are here already are shown now and then
    let (mut whole, mut stale, mut shown) = (store.whole(), false, Instant::now());
    // with a library on the screen already this is a check, not the first reading
    let doing = |n: usize, any: bool| if had > 0 && any { format!("Checking your library… {} records", times::thousands(n)) } else if n == 0 { "Reading your library…".into() } else { format!("Reading your library… {} records", times::thousands(n)) };
    if !whole { tell(doing(records, any), true); }
    while on() {
        if AGAIN.swap(false, Relaxed) {
            if let Err(e) = store.again() { eprintln!("library: {e}"); }
            (whole, tally, refused, records, asked) = (false, Some(Tally::default()), 0, 0, false);
            times::note("Everything is read again");
            tell(doing(0, any), true);
        }
        let cursor = store.cursor();
        let t = Instant::now();
        let failed = |e: String, whole: bool| {
            times::failed(&e);
            // half a library never looks like a whole one
            tell(if whole { e } else { format!("Your library is not all here yet: {e}. Trying again…") }, !whole);
        };
        // a long answer over a poor connection may never get through: then ask for less at a time
        let mut page = match client.pull(cursor, most) { Ok(p) => p, Err(e) => { most = (most / 4).max(100); failed(e, whole); rest(if whole { 30 } else { 5 }); continue; } };
        let Value::Array(sent) = page["records"].take() else { failed("the server's answer has no records in it".into(), whole); rest(30); continue };
        let got: Vec<Record> = sent.iter().filter_map(sync::read).collect();
        times::pulled(sent.len(), t.elapsed().as_secs_f64());
        if got.len() < sent.len() { refused += sent.len() - got.len(); times::note(format!("{} records of a page could not be read", sent.len() - got.len())); }
        let next = page["cursor"].as_u64().unwrap_or(cursor);
        // Only an empty answer is the end. A page of which nothing can be used is still a page.
        let end = sent.is_empty();
        if !end && next <= cursor { failed("the server sends the same part again and again".into(), whole); rest(30); continue; }
        if !end {
            let t = Instant::now();
            match store.save(&got, next) {
                Ok(changed) => stale |= changed.iter().any(|c| !LEFT_OUT.contains(&c.as_str())),
                Err(e) => { eprintln!("library: {e}"); tell("The library cannot be saved: is the disk full?".into(), !whole); rest(30); continue; }
            }
            times::saved(t.elapsed().as_secs_f64());
            if let Some(t) = &mut tally { for r in &sent { t.add(r); } }
            records += sent.len();
            most = (most * 2).min(MOST);
        } else if !asked {
            // once a start: a server that was set up anew counts from the beginning, and would never send what is below our number
            match client.last() {
                Ok(last) if last < cursor => {
                    times::note("The server has another library than the one kept here: started again");
                    if let Err(e) = store.empty() { eprintln!("library: {e}"); rest(30); continue; }
                    (whole, tally, refused, records, any, asked) = (false, Some(Tally::default()), 0, 0, false, true);
                    let _ = tx.send(News::Library(me, Box::new(Library::build(Tables::default())), Vec::new()));
                    tell(doing(0, false), true);
                    continue;
                }
                Ok(last) if last > cursor => { asked = true; continue; } // something was added just now
                Ok(_) => { asked = true; times::note("Nothing is left on the server that is not here"); }
                Err(e) => { asked = true; eprintln!("library: {e}"); }
            }
        }
        let due = whole || !any || shown.elapsed().as_secs_f64() > (cost * 5.0).max(1.5);
        if stale && (end || (!whole && due)) {
            let c = show(&store, &LEFT_OUT, if end && !whole { Some("The whole library") } else if !any { Some("First albums") } else { None });
            if c > 0.0 { (cost, any) = (c, true); }
            (stale, shown) = (false, Instant::now());
        }
        if end {
            if !whole {
                times::note(format!("Everything has arrived: {} records", times::thousands(store.count())));
                if refused > 0 { times::note(format!("{} records could not be read", times::thousands(refused))); }
                if let Some(t) = tally.take() {
                    let each: Vec<_> = COUNTED.iter().map(|(t_, name)| (*name, t.live(t_), store.live(t_))).collect();
                    times::note(format!("On the server: {}. Here: {}", each.iter().map(|(n, a, _)| format!("{} {n}", times::thousands(*a))).collect::<Vec<_>>().join(", "), each.iter().map(|(n, _, b)| format!("{} {n}", times::thousands(*b))).collect::<Vec<_>>().join(", ")));
                }
                if let Err(e) = store.done() { eprintln!("library: {e}"); }
                // a library without a single album is one all the same
                if !any { let _ = tx.send(News::Library(me, Box::new(Library::build(Tables::default())), Vec::new())); }
                whole = true;
            }
            tell(String::new(), false);
            rest(60);
        } else if !whole { tell(doing(records, any), true); }
    }
}

struct Next { key: u64, state: State, source: Option<Source> }

/// What was pressed for a song in this run.
#[derive(Clone, Copy, Default)]
pub struct Mark { pub thumbs: u32, pub last: i8, pub memories: i32 }

pub struct App {
    pub lib: Arc<Library>, rules: Vec<Rule>, pub ready: bool, pub status: String, /** the library is on its way for the first time */ pub reading: bool, pub notice: Option<(String, f64)>,
    pub set: Settings, saved: Settings, dirty_since: Option<f64>, keep: bool,
    /** the queue, by the rules every app has */ pub line: Lineup, seen: Option<Arc<Vec<lineups::Lineup>>>,
    /// thumbs (up and down counted, and the last one) and memories given here: nothing is sent, so they last until the app closes
    marks: std::collections::HashMap<String, Mark>,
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
        let mut me = App { lib: Arc::new(Library::build(Tables::default())), rules: Vec::new(), ready: false, status: String::new(), reading: false, notice: None, saved: set.clone(), set, dirty_since: None, keep, line: Lineup::default(), seen: None, marks: Default::default(), player, playing: 0, next: None, keys: 0, began: false, over: true, covers, client: None, live: Arc::new(AtomicU64::new(0)), tx, rx, book: Book::new(wake.clone()), wake, dice, version: 0 };
        me.connect(me.set.server.clone());
        me
    }

    /// None: the demo library.
    pub fn connect(&mut self, server: Option<Server>) {
        let me = self.live.fetch_add(1, Relaxed) + 1;
        self.player.stop();
        (self.line, self.seen, self.next, self.playing, self.over) = (Lineup::default(), None, None, 0, true);
        self.marks.clear();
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
        self.rules = rules; self.ready = true; self.version += 1;
        let lib = self.lib.clone();
        self.line.tidy(&lib); self.seen = None; }

    fn key(&mut self) -> u64 { self.keys += 1; self.keys }
pub fn say(&mut self, s: impl Into<String>) { self.notice = Some((s.into(), -1.0)); (self.wake)(); }

    pub fn can_play(&self, id: &str) -> bool { self.lib.track(id).is_some_and(|t| t.file.is_some()) }
    fn song(&mut self, id: &str) -> Option<Song> {
        let file = self.lib.track(id)?.file.clone()?;
        let client = self.client.clone();
        Some(Song { key: self.key(), open: Box::new(move || match client { Some(c) => Ok(Box::new(c.stream(&file)?)), None => demo::song(&file) }) })
    }
    fn begin(&mut self, id: &str) {
        (self.next, self.seen) = (None, None);
        let Some(song) = self.song(id) else { return };
        (self.playing, self.began, self.over) = (song.key, false, false);
        self.player.play(song, 0.0);
        self.prepare();
    }
    /// Works out what comes after this song and hands it to the player, so that it can follow without a gap.
    fn prepare(&mut self) {
        self.seen = None;
        if self.over { return; }
        let (mut s, mut source) = (self.line.state.clone(), None);
        loop {
            let (n, carried) = queue::advance(&s, &self.rules, Some(source.as_ref().map_or(&self.line.source.kind, |c: &Source| &c.kind)));
            s = n;
            if carried.is_some() { source = carried; }
            match &s.current_id { None => { self.next = None; self.player.next(None); return; } Some(id) if self.can_play(id) => break, _ => {} }
        }
        let (Some(from), Some(to)) = (self.line.state.current_id.clone(), s.current_id.clone()) else { return };
        let f = queue::crossfade(&self.rules, &from, &to, self.set.crossfade, Some(&self.line.source.kind));
        let fade = Fade { seconds: f.seconds, shift: f.shift, fade_out: f.fade_out, fade_in: f.fade_in };
        // the same song as before: only its fade can have changed
        let kept = self.next.as_ref().filter(|n| n.state.current_id == s.current_id).map(|n| n.key);
        let Some(mut song) = self.song(&to) else { return };
        if let Some(k) = kept { song.key = k; }
        self.next = Some(Next { key: song.key, state: s, source });
        self.player.next(Some((song, fade)));
    }
    fn arrive(&mut self, n: Next) {
        self.line.history = queue::push_history(&self.line.history, self.line.state.current_id.as_deref(), 200);
        if let Some(s) = n.source { self.line.source = s; }
        self.line.state = n.state;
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
                let cur = self.line.state.current_id.clone();
                if let Some(s) = n.source { self.line.source = s; }
                self.line.state = State { current_id: cur, ..n.state };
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
    pub fn current(&self) -> Option<&turbomusic_core::library::Track> { self.lib.track(self.line.state.current_id.as_deref()?) }
    /// The words of the song that plays, asked for when they are not here. None: on their way.
    pub fn words(&mut self, now: f64, h: &Heard) -> Option<Arc<Words>> {
        let lib = self.lib.clone();
        let t = lib.track(self.line.state.current_id.as_deref()?)?;
        if self.client.is_none() { let w = demo::words(&t.id); if self.book.get(&t.id, now, || None).is_none() { self.book.put(&t.id, w, now); } }
        let client = self.client.clone();
        // the length helps to find the right recording: it is known a moment after the song starts
        let known = self.over || h.length > 0.0 && h.key == self.playing;
        self.book.get(&t.id, now, || known.then_some(client).flatten().map(|c| (c, lyrics::Song { id: t.id.clone(), artist: t.leads.first().map_or(t.artist_name.clone(), |l| l.name.clone()), title: t.title.clone(), album: t.album_title.clone(), seconds: if self.over { 0.0 } else { h.length } })))
    }
    pub fn playing(&self) -> bool { !self.over && !self.player.paused() }

    // ---- what the buttons do
    pub fn play_list(&mut self, list: &[String], at: Option<&str>, source: Source, shuffled: bool) {
        let (lib, rules) = (self.lib.clone(), self.rules.clone());
        let mut dice = self.dice;
        let mut chance = || roll(&mut dice);
        let ok = self.line.play(&lib, &rules, list, at, source, false, if shuffled { Some(&mut chance) } else { None });
        self.dice = dice;
        if !ok { return self.say("None of these songs has a sound file"); }
        if let Some(id) = self.line.state.current_id.clone() { self.begin(&id); }
    }
    pub fn play_album(&mut self, album: &str, at: Option<&str>, shuffled: bool) { if let Some(a) = self.lib.clone().album(album) { self.play_list(&a.track_ids, at, Source { kind: "album".into(), id: Some(album.into()) }, shuffled); } }
    /// `from`: what they come from, "Album: X". None: each from its own album.
    pub fn enqueue(&mut self, ids: &[String], from: Option<&str>, first: bool) {
        if !ids.iter().any(|i| self.can_play(i)) { return self.say("There is no sound file for this"); }
        let (lib, rules) = (self.lib.clone(), self.rules.clone());
        let woke = if first { self.line.next(&lib, &rules, ids, from) } else { self.line.last(&lib, &rules, ids, from) };
        if woke { if let Some(id) = self.line.state.current_id.clone() { self.begin(&id); } } else { self.say(if first { "Plays next" } else { "Plays last" }); self.prepare(); }
    }
    pub fn toggle(&mut self) {
        if self.over { if let Some(id) = self.line.state.current_id.clone() { self.begin(&id); } return; }
        let p = !self.player.paused();
        self.player.pause(p);
    }
    /// Next: at once, without the fade.
    pub fn skip(&mut self) {
        let Some(n) = self.next.take() else { self.player.stop(); self.over = true; return };
        let id = n.state.current_id.clone();
        self.line.history = queue::push_history(&self.line.history, self.line.state.current_id.as_deref(), 200);
        if let Some(s) = n.source { self.line.source = s; }
        self.line.state = n.state;
        if let Some(id) = id { self.begin(&id); }
    }
    pub fn back(&mut self) {
        if !self.over && self.player.heard().pos > 3.0 { return self.player.seek(0.0); }
        let kind = self.line.source.kind.clone();
        match queue::back(&self.line.state, &self.line.history, &self.rules, Some(&kind)) { Some((s, h)) => { (self.line.state, self.line.history) = (s, h); if let Some(id) = self.line.state.current_id.clone() { self.begin(&id); } } None => if self.over { self.toggle(); } else { self.player.seek(0.0); } }
    }
    pub fn seek(&mut self, at: f64) { if !self.over { self.player.seek(at.max(0.0)); } }
    pub fn volume(&mut self, v: f32) { self.set.volume = v; self.player.volume(loud(v)); }
    pub fn bands(&mut self, b: Bands) { self.set.bands = b; self.player.bands(b); }
    pub fn crossfade(&mut self, s: f64) { self.set.crossfade = s; self.prepare(); }

    // ---- the queue
    /// Every lineup, in the order they play.
    pub fn lineups(&mut self) -> Arc<Vec<lineups::Lineup>> { let (line, lib) = (&self.line, &self.lib); self.seen.get_or_insert_with(|| Arc::new(line.lineups(lib))).clone() }
    /// `to` counts without the song itself.
    pub fn shift(&mut self, from: (Part, usize), to: (Part, usize)) { let lib = self.lib.clone(); self.line.shift(&lib, from, to); self.prepare(); }
    pub fn clear(&mut self, p: Part, from: usize, count: usize) { self.line.clear(p, from, count); self.prepare(); }
    pub fn jump(&mut self, p: Part, i: usize) { let rules = self.rules.clone(); if self.line.jump(&rules, p, i) && let Some(id) = self.line.state.current_id.clone() { self.begin(&id); } }
    pub fn mix(&mut self, p: Part, from: usize, count: usize) { let (rules, mut dice) = (self.rules.clone(), self.dice); self.line.mix(&rules, p, from, count, &mut || roll(&mut dice)); self.dice = dice; self.prepare(); }

    // ---- thumbs and memories
    pub fn mark(&self, id: &str) -> Mark { self.marks.get(id).copied().unwrap_or_default() }
    pub fn memories(&self, id: &str) -> i64 { (self.lib.track(id).map_or(0.0, |t| t.memories()) as i64 + self.mark(id).memories as i64).max(0) }
    pub fn thumb(&mut self, id: &str, up: bool) { let m = self.marks.entry(id.into()).or_default(); m.thumbs += 1; m.last = if up { 1 } else { -1 }; self.unkept(); }
    pub fn remember(&mut self, id: &str, by: i32) { if by < 0 && self.memories(id) < 1 { return; } self.marks.entry(id.into()).or_default().memories += by; self.unkept(); }
    fn unkept(&mut self) { self.say("This try-out only reads your library: thumbs and memories are not saved"); }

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
impl Settings { fn read_defaults() -> Settings { Settings { volume: 0.8, crossfade: 0.0, bands: [0.0; 10], sort: "released".into(), down: true, song_sort: "rating".into(), song_down: true, motion: "desktop".into(), zoom: 1.0, palette: "purple".into(), dock: dock(), sub: "albums".into(), server: None } } }
fn dock() -> Vec<String> { ["library", "settings"].map(String::from).into() }
fn roll(dice: &mut u64) -> f64 { *dice ^= *dice << 13; *dice ^= *dice >> 7; *dice ^= *dice << 17; (*dice >> 11) as f64 / (1u64 << 53) as f64 }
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
        wait(&mut a, 5.0, |a, h| h.key != 0 && a.line.state.current_id.as_deref() == Some("demo-0-4"));
        a.seek(11.0);
        wait(&mut a, 6.0, |a, h| a.line.state.current_id.as_deref() == Some("demo-0-5") && h.pos > 0.1);
        a.back(); // less than 3 s in: the song before
        wait(&mut a, 5.0, |a, h| a.line.state.current_id.as_deref() == Some("demo-0-4") && h.key == a.playing);
        a.skip();
        wait(&mut a, 5.0, |a, h| a.line.state.current_id.as_deref() == Some("demo-0-5") && h.key == a.playing);
        a.seek(11.5);
        wait(&mut a, 6.0, |a, _| a.over);
        a.toggle();
        wait(&mut a, 5.0, |a, h| !a.over && h.key == a.playing);
    }
    #[test] fn the_queue() {
        let mut a = app();
        a.play_album("album-2", None, false);
        a.enqueue(&["demo-3-0".into()], None, true);
        a.enqueue(&["demo-4-0".into()], None, false);
        assert_eq!(a.line.state.user, ["demo-3-0"]);
        a.shift((Part::List, 0), (Part::List, 2));
        assert_eq!(a.line.state.active, ["demo-2-2", "demo-2-3", "demo-2-1", "demo-2-4"]);
        a.shift((Part::List, 2), (Part::User, 0));
        assert_eq!(a.line.state.user, ["demo-2-1", "demo-3-0"]);
        a.jump(Part::List, 1);
        assert_eq!((a.line.state.current_id.as_deref(), a.line.state.active.len()), (Some("demo-2-3"), 1));
        a.play_album("album-5", None, true);
        assert_eq!(a.line.state.user, ["demo-2-1", "demo-3-0"]);
        assert_eq!(a.line.state.active.len(), 3);
    }
    /// A server with records in the order they changed. `faults` says what goes wrong with the first answers.
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Fault { None, /** cut off half way */ Cut, /** goes silent half way */ Silent, /** no answer at all */ Gone }
    fn fake(records: Vec<Value>, faults: Vec<Fault>) -> (Server, Arc<std::sync::Mutex<Vec<Value>>>) {
        use std::io::{BufRead, BufReader, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let all = Arc::new(std::sync::Mutex::new(records));
        let (list, faults) = (all.clone(), Arc::new(std::sync::Mutex::new(faults.into_iter())));
        std::thread::spawn(move || for c in l.incoming() {
            let (Ok(mut c), list, faults) = (c, list.clone(), faults.clone()) else { return };
            std::thread::spawn(move || {
                let mut r = BufReader::new(c.try_clone().unwrap());
                let mut line = String::new();
                r.read_line(&mut line).unwrap();
                loop { let mut h = String::new(); if r.read_line(&mut h).unwrap() == 0 || h.trim().is_empty() { break; } }
                let l = list.lock().unwrap().clone();
                let (mut fault, body) = (Fault::None, if line.contains("/api/status") { json!({ "cursor": l.len() }) } else {
                    let n = |k: &str| line.split(k).nth(1).unwrap().split(['&', ' ']).next().unwrap().parse::<usize>().unwrap();
                    let (since, most) = (n("since="), n("limit=").min(4));
                    let page: Vec<Value> = l.iter().skip(since).take(most).cloned().collect();
                    json!({ "cursor": since + page.len(), "more": since + page.len() < l.len(), "records": page })
                });
                if line.contains("pull") { fault = faults.lock().unwrap().next().unwrap_or(Fault::None); }
                let body = body.to_string();
                if fault == Fault::Gone { return; }
                let _ = write!(c, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len());
                let _ = c.write_all(&body.as_bytes()[..if fault == Fault::None { body.len() } else { body.len() / 2 }]);
                if fault == Fault::Silent { std::thread::sleep(Duration::from_secs(20)); }
            });
        });
        (Server { url, token: "x".into(), access: None }, all)
    }
    fn some(n: usize) -> Vec<Value> { (0..n).map(|i| if i % 5 == 0 { json!({ "table": "albums", "id": format!("a{i}"), "updatedAt": 5, "deviceId": "d", "data": { "title": "A" } }) } else { json!({ "table": "tracks", "id": format!("t{i}"), "updatedAt": 5, "deviceId": "d", "data": { "title": "T", "albums": [{ "albumId": format!("a{}", i / 5 * 5), "order": i }] } }) }).collect() }
    /// Follows until `done` likes what is shown, and answers the songs, the albums and what was said on the way.
    fn reads(server: Server, file: &Path, done: impl Fn(usize, usize, bool) -> bool) -> (usize, usize, Vec<String>) {
        let (tx, rx) = channel();
        let live = Arc::new(AtomicU64::new(1));
        let (l, f) = (live.clone(), file.to_owned());
        let t = std::thread::spawn(move || keep_up(server, f, 1, l, tx, Arc::new(|| {}), Duration::from_millis(5)));
        let (mut now, mut said, began) = ((0, 0, true), Vec::new(), Instant::now());
        while !done(now.0, now.1, now.2) {
            assert!(began.elapsed() < Duration::from_secs(25), "stopped at {now:?}: {said:?}");
            match rx.recv_timeout(Duration::from_millis(50)) { Ok(News::Library(_, l, _)) => (now.0, now.1) = (l.tracks().count(), l.albums.iter().map(|a| a.track_ids.len()).sum()), Ok(News::Status(_, s, r)) => { now.2 = r; said.push(s); } Err(_) => {} }
        }
        live.store(2, Relaxed);
        t.join().unwrap();
        (now.0, now.1, said)
    }
    fn place(name: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("tm-follow-{}-{name}", std::process::id())); let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap(); d.join("library.db") }

    #[test] fn all_songs_arrive_over_a_bad_connection() {
        let (s, _) = fake(some(50), vec![Fault::None, Fault::Gone, Fault::Cut, Fault::None, Fault::Silent, Fault::None, Fault::Cut]);
        let f = place("bad");
        let (songs, on_albums, said) = reads(s, &f, |_, _, reading| !reading);
        assert_eq!((songs, on_albums), (40, 40), "{said:?}");
        assert!(said.iter().any(|s| s.starts_with("Your library is not all here yet")), "{said:?}");
    }
    #[test] fn a_page_that_cannot_be_read_is_not_the_end() {
        let mut r = some(40);
        for x in &mut r[8..16] { x["updatedAt"] = json!("yesterday"); }
        let (s, _) = fake(r, vec![]);
        let (songs, ..) = reads(s, &place("refused"), |_, _, reading| !reading);
        assert_eq!(songs, 40 - 8 - 6);
    }
    #[test] fn holes_an_earlier_build_left_are_filled() {
        let (s, _) = fake(some(50), vec![]);
        let f = place("holes");
        // what trials 1 and 2 wrote after a failed request: the end of the library, and that this is all
        std::fs::write(f.with_extension("json"), json!({ "cursor": 50, "tables": ["albums", "tracks"], "records": some(50)[30..] }).to_string()).unwrap();
        let (songs, ..) = reads(s, &f, |_, _, reading| !reading);
        assert_eq!(songs, 40);
        assert!(!f.with_extension("json").exists());
    }
    #[test] fn a_server_that_was_set_up_anew_is_read_from_the_start() {
        let f = place("anew");
        let (s, all) = fake(some(50), vec![]);
        reads(s.clone(), &f, |_, _, reading| !reading);
        *all.lock().unwrap() = some(20).into_iter().map(|mut r| { r["id"] = json!(format!("n{}", r["id"].as_str().unwrap())); r }).collect();
        let (songs, ..) = reads(s, &f, |songs, _, reading| !reading && songs == 16);
        assert_eq!(songs, 16);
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
