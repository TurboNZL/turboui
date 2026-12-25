//! Covers: what is on the screen first, then what is about to be. Small ones are kept on disk made small, so the next start only has to read them.
//! Reading and fetching have threads of their own: a slow server never holds up what is on this computer already.

use crate::{demo, mood::{self, Mood}, net::Client};
use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};

type Key = (String, u32);
/// `list`: what the last picture wanted, most wanted first. `busy`: being made, or made and not taken in yet. `far`: not on this computer.
#[derive(Default)]
struct Wishes { list: Vec<Key>, busy: HashSet<Key>, far: HashSet<String>, landed: VecDeque<(Key, Option<(ColorImage, Mood)>)>, client: Option<Client>, asked: u64, over: bool }
struct Kept { pic: Option<(TextureHandle, Mood)>, used: u64, since: f64 }

pub struct Covers { wishes: Arc<(Mutex<Wishes>, Condvar)>, kept: HashMap<Key, Kept>, /** how often each could not be had */ failed: HashMap<Key, u32>, /** when one that is on the screen is due again */ due: Option<f64>, near: Vec<Key>, ahead: Vec<Key>, turn: u64, dir: PathBuf, /** handed to the graphics card in this picture */ pub taken: u8, /** seen in this picture and not here yet */ pub missing: usize }

/// the side of a small cover, in pixels
pub const SMALL: u32 = 256;
/// the most pictures kept at once, beyond those in use
const MOST: usize = 160;
/// a cover that could not be had is asked for again after this long, and after twice that the next time, up to ten minutes
const AGAIN: f64 = 3.0;
fn later(tries: u32) -> f64 { (AGAIN * 2f64.powi(tries.min(10) as i32 - 1)).min(600.0) }

/// a hash and nothing else may become a file name or an address
fn plain(id: &str) -> bool { !id.is_empty() && id.len() <= 128 && id.bytes().all(|b| b.is_ascii_alphanumeric()) }
fn small(dir: &Path, id: &str) -> PathBuf { dir.join("small").join(id) }
fn open(bytes: &[u8]) -> Option<image::DynamicImage> {
    let mut r = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut most = image::Limits::default();
    most.max_alloc = Some(256 << 20);
    r.limits(most);
    r.decode().ok()
}
fn picture(p: &image::RgbaImage) -> ColorImage { ColorImage::from_rgba_unmultiplied([p.width() as usize, p.height() as usize], p) }
/// Written beside it first: a stop half way leaves no half cover.
fn keep(file: &Path, bytes: &[u8]) {
    let Some(d) = file.parent() else { return };
    let tmp = file.with_extension(format!("{:?}", std::thread::current().id()).replace(['(', ')'], ""));
    if std::fs::create_dir_all(d).and_then(|_| std::fs::write(&tmp, bytes)).and_then(|_| std::fs::rename(&tmp, file)).is_err() { let _ = std::fs::remove_file(&tmp); }
}
fn make(dir: &Path, id: &str, side: u32, original: &[u8]) -> Option<ColorImage> {
    let p = open(original)?.resize_to_fill(side, side, image::imageops::FilterType::Triangle).to_rgba8();
    if side == SMALL {
        let mut out = std::io::Cursor::new(Vec::new());
        let clear = p.pixels().any(|x| x[3] < 255);
        let ok = if clear { p.write_to(&mut out, image::ImageFormat::Png) } else { image::DynamicImage::ImageRgba8(p.clone()).to_rgb8().write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90)) };
        if ok.is_ok() { keep(&small(dir, id), &out.into_inner()); }
    }
    Some(picture(&p))
}
/// Err: it is not on this computer.
fn here(dir: &Path, (id, side): &Key) -> Result<Option<ColorImage>, ()> {
    if id.starts_with("demo-") { return Ok(demo::cover(id, *side as usize).map(|p| ColorImage::from_rgba_unmultiplied([*side as usize; 2], &p))); }
    if !plain(id) { return Ok(None); }
    if *side == SMALL && let Some(p) = std::fs::read(small(dir, id)).ok().and_then(|b| open(&b)) { return Ok(Some(picture(&p.to_rgba8()))); }
    let original = std::fs::read(dir.join(id)).map_err(|_| ())?;
    make(dir, id, *side, &original).map(Some).ok_or(())
}

impl Covers {
    pub fn new(ctx: &Context, dir: PathBuf) -> Covers {
        let wishes: Arc<(Mutex<Wishes>, Condvar)> = Default::default();
        for i in 0..9 {
            // three read and make small, six fetch
            let fetches = i >= 3;
            let (w, ctx, dir) = (wishes.clone(), ctx.clone(), dir.clone());
            let _ = std::thread::Builder::new().name(if fetches { "fetch covers" } else { "covers" }.into()).spawn(move || loop {
                let (key, client, asked) = {
                    let mut q = w.0.lock().expect("covers");
                    loop {
                        if q.over { return; }
                        let at = q.list.iter().position(|k| !q.busy.contains(k) && q.far.contains(&k.0) == fetches && !(fetches && (q.client.is_none() || q.busy.iter().any(|b| b.0 == k.0))));
                        if let Some(i) = at { let k = q.list.remove(i); q.busy.insert(k.clone()); break (k, q.client.clone(), q.asked); }
                        q = w.1.wait(q).expect("covers");
                    }
                };
                let pic = if fetches { client.and_then(|c| c.file(&key.0).ok()).and_then(|b| { let p = make(&dir, &key.0, key.1, &b); if p.is_some() { keep(&dir.join(&key.0), &b); } p }) } else {
                    match here(&dir, &key) {
                        Ok(p) => p,
                        // it goes back to the front of the list, for those that fetch
                        Err(()) => { let mut q = w.0.lock().expect("covers"); q.busy.remove(&key); if q.asked == asked { q.far.insert(key.0.clone()); q.list.insert(0, key); } drop(q); w.1.notify_all(); continue; }
                    }
                };
                let pic = pic.map(|p| { let m = mood::of(&p.pixels(), p.resolution()); (p, m) });
                { let mut q = w.0.lock().expect("covers"); if q.asked == asked { if pic.is_some() { q.far.remove(&key.0); } q.landed.push_back((key, pic)); } else { q.busy.remove(&key); } }
                w.1.notify_all();
                ctx.request_repaint();
            });
        }
        Covers { wishes, kept: HashMap::new(), failed: HashMap::new(), due: None, near: Vec::new(), ahead: Vec::new(), turn: 0, dir, taken: 0, missing: 0 }
    }
    pub fn client(&mut self, client: Option<Client>) {
        let mut q = self.wishes.0.lock().expect("covers");
        q.client = client; q.asked += 1; q.list.clear(); q.far.clear();
        // what was made for the server before is let go; what is being made still frees itself
        for (k, _) in std::mem::take(&mut q.landed) { q.busy.remove(&k); }
        drop(q);
        self.kept.retain(|_, k| k.pic.is_some());
        self.failed.clear();
    }
    /// how many covers cannot be shown at the moment, of those that were asked for
    pub fn gone(&self) -> usize { self.failed.len() }
    /// in how many seconds a cover on the screen is to be asked for once more: nothing else may be moving then
    pub fn again(&self, now: f64) -> Option<f64> { self.due.map(|d| (d - now).max(0.05)) }
    /// Once a picture, before anything is drawn. Only a few are taken in at a time while the page moves, so that no picture comes late for them.
    pub fn turn(&mut self, ctx: &Context, moving: bool) {
        self.turn += 1;
        self.taken = 0;
        self.near.clear();
        self.ahead.clear();
        self.due = None;
        let now = ctx.input(|i| i.time);
        let mut room = if moving { 2 } else { 8 };
        let mut some = Vec::new();
        let more = {
            let mut q = self.wishes.0.lock().expect("covers");
            while room > 0 {
                let Some(l) = q.landed.pop_front() else { break };
                q.busy.remove(&l.0);
                // a large one weighs as much as several small ones
                room -= if l.0.1 > SMALL { room } else { 1 };
                some.push(l);
            }
            !q.landed.is_empty()
        };
        for (key, pic) in some {
            if pic.is_some() { self.failed.remove(&key); } else { *self.failed.entry(key.clone()).or_default() += 1; }
            let pic = pic.map(|(p, m)| { self.taken += 1; (ctx.load_texture(&key.0, p, TextureOptions::LINEAR), m) });
            self.kept.insert(key, Kept { pic, used: self.turn, since: now });
        }
        if more { ctx.request_repaint(); }
        while self.kept.len() > MOST {
            let Some(old) = self.kept.iter().filter(|k| k.1.used + 2 < self.turn).min_by_key(|k| k.1.used).map(|k| k.0.clone()) else { break };
            self.kept.remove(&old);
        }
    }
    /// After everything is drawn: what is still missing is asked for, what nobody wants any more is not.
    pub fn ask(&mut self) {
        self.missing = self.near.len();
        let mut q = self.wishes.0.lock().expect("covers");
        let list: Vec<Key> = self.near.drain(..).chain(self.ahead.drain(..)).filter(|k| !q.busy.contains(k)).collect();
        if q.list != list { q.list = list; if !q.list.is_empty() { self.wishes.1.notify_all(); } }
    }
    fn has(&mut self, key: &Key, now: f64) -> bool {
        if let Some(k) = self.kept.get(key).filter(|k| k.pic.is_none()) {
            let due = k.since + later(self.failed.get(key).copied().unwrap_or(1));
            if now >= due { self.kept.remove(key); } else { self.due = Some(self.due.map_or(due, |d| d.min(due))); }
        }
        match self.kept.get_mut(key) { Some(k) => { k.used = self.turn; true } None => false }
    }
    /// The picture, and how long it has been here. None: not here (yet).
    pub fn get(&mut self, id: &str, side: u32, now: f64) -> Option<(egui::TextureId, f32)> {
        let key = (id.to_owned(), side);
        if !self.has(&key, now) { if !self.near.contains(&key) { self.near.push(key); } return None; }
        let k = &self.kept[&key];
        k.pic.as_ref().map(|p| (p.0.id(), (now - k.since) as f32))
    }
    /// The colours of a small cover that is here.
    pub fn mood(&self, id: &str) -> Option<Mood> { self.kept.get(&(id.to_owned(), SMALL))?.pic.as_ref().map(|p| p.1) }
    /// This one is about to be seen: nearest first.
    pub fn soon(&mut self, id: &str, now: f64) { let key = (id.to_owned(), SMALL); if !self.has(&key, now) && !self.near.contains(&key) && !self.ahead.contains(&key) { self.ahead.push(key); } }
    /// The cover as a file, for the desktop's own player panel.
    pub fn file(&self, id: &str) -> Option<PathBuf> { if !plain(id) { return None; } [self.dir.join(id), small(&self.dir, id)].into_iter().find(|f| f.exists()) }
}
impl Drop for Covers { fn drop(&mut self) { self.wishes.0.lock().expect("covers").over = true; self.wishes.1.notify_all(); } }

#[cfg(test)]
mod tests {
    use super::*;
    fn png(side: u32) -> Vec<u8> { let mut o = std::io::Cursor::new(Vec::new()); image::RgbImage::from_fn(side, side, |x, y| image::Rgb([x as u8, y as u8, 90])).write_to(&mut o, image::ImageFormat::Png).unwrap(); o.into_inner() }
    #[test] fn a_small_cover_is_made_once() {
        let d = std::env::temp_dir().join(format!("tm-covers-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let key = ("abc123".to_string(), SMALL);
        assert!(here(&d, &key).is_err(), "not here: it has to be fetched");
        keep(&d.join("abc123"), &png(700));
        assert_eq!(here(&d, &key).unwrap().unwrap().resolution(), [256, 256]);
        // from now on the original is not needed for it
        std::fs::remove_file(d.join("abc123")).unwrap();
        assert_eq!(here(&d, &key).unwrap().unwrap().resolution(), [256, 256]);
        assert!(here(&d, &("abc123".into(), 640)).is_err());
        assert!(here(&d, &("../x".into(), SMALL)).unwrap().is_none(), "never a path");
        assert_eq!(std::fs::read_dir(d.join("small")).unwrap().count(), 1, "nothing left behind");
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test] fn what_is_seen_comes_before_what_is_ahead() {
        let ctx = Context::default();
        let mut c = Covers::new(&ctx, std::env::temp_dir().join("tm-covers-none"));
        c.wishes.0.lock().unwrap().over = true; c.wishes.1.notify_all();
        c.turn(&ctx, false);
        c.soon("a", 0.0); c.soon("b", 0.0);
        assert!(c.get("c", SMALL, 0.0).is_none());
        c.ask();
        let ids = |c: &Covers| c.wishes.0.lock().unwrap().list.iter().map(|k| k.0.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&c), ["c", "a", "b"]);
        // scrolled on: what is not wanted any more is dropped
        c.turn(&ctx, true);
        c.get("d", SMALL, 0.0);
        c.ask();
        assert_eq!(ids(&c), ["d"]);
    }
}
