//! Covers: fetched and made small on their own threads, newest wish first, and only as many kept as a few screens hold.

use crate::{demo, net::Client};
use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};

type Key = (String, u32);
#[derive(Default)]
struct Wishes { list: Vec<Key>, client: Option<Client>, over: bool }
struct Kept { pic: Option<TextureHandle>, used: u64, since: f64 }

pub struct Covers { wishes: Arc<(Mutex<Wishes>, Condvar)>, done: Arc<Mutex<Vec<(Key, Option<ColorImage>)>>>, kept: HashMap<Key, Kept>, asked: HashSet<Key>, turn: u64, dir: PathBuf }

/// the most pictures kept at once
const MOST: usize = 160;

fn read(id: &str, side: u32, client: &Option<Client>, dir: &std::path::Path) -> Option<ColorImage> {
    if id.starts_with("demo-") { return demo::cover(id, side as usize).map(|p| ColorImage::from_rgba_unmultiplied([side as usize; 2], &p)); }
    // a hash and nothing else may become a file name or an address
    if id.is_empty() || id.len() > 128 || !id.bytes().all(|b| b.is_ascii_alphanumeric()) { return None; }
    let file = dir.join(id);
    let bytes = match std::fs::read(&file) { Ok(b) => b, Err(_) => { let b = client.as_ref()?.file(id).ok()?; let _ = std::fs::create_dir_all(dir); let _ = std::fs::write(&file, &b); b } };
    let mut r = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut most = image::Limits::default();
    most.max_alloc = Some(256 << 20);
    r.limits(most);
    let p = r.decode().ok()?.resize_to_fill(side, side, image::imageops::FilterType::Triangle).to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied([side as usize; 2], &p))
}

impl Covers {
    pub fn new(ctx: &Context, dir: PathBuf) -> Covers {
        let wishes: Arc<(Mutex<Wishes>, Condvar)> = Default::default();
        let done: Arc<Mutex<Vec<_>>> = Default::default();
        for _ in 0..4 {
            let (w, d, ctx, dir) = (wishes.clone(), done.clone(), ctx.clone(), dir.clone());
            let _ = std::thread::Builder::new().name("covers".into()).spawn(move || loop {
                let (key, client) = {
                    let mut q = w.0.lock().expect("covers");
                    loop { if q.over { return; } if let Some(k) = q.list.pop() { break (k, q.client.clone()); } q = w.1.wait(q).expect("covers"); }
                };
                let pic = read(&key.0, key.1, &client, &dir);
                d.lock().expect("covers").push((key, pic));
                ctx.request_repaint();
            });
        }
        Covers { wishes, done, kept: HashMap::new(), asked: HashSet::new(), turn: 0, dir }
    }
    pub fn client(&mut self, client: Option<Client>) { let mut q = self.wishes.0.lock().expect("covers"); q.client = client; q.list.clear(); drop(q); self.asked.clear(); self.kept.retain(|_, k| k.pic.is_some()); }
    /// Once a picture: what has arrived is taken in, what was not looked at for long goes.
    pub fn turn(&mut self, ctx: &Context) {
        self.turn += 1;
        let now = ctx.input(|i| i.time);
        for (key, pic) in std::mem::take(&mut *self.done.lock().expect("covers")) {
            self.asked.remove(&key);
            let pic = pic.map(|p| ctx.load_texture(&key.0, p, TextureOptions::LINEAR));
            self.kept.insert(key, Kept { pic, used: self.turn, since: now });
        }
        while self.kept.len() > MOST {
            let Some(old) = self.kept.iter().filter(|k| k.1.used + 2 < self.turn).min_by_key(|k| k.1.used).map(|k| k.0.clone()) else { break };
            self.kept.remove(&old);
        }
        // what scrolled past before its turn came is not fetched any more
        let mut q = self.wishes.0.lock().expect("covers");
        if q.list.len() > 60 { let n = q.list.len() - 60; for k in q.list.drain(..n) { self.asked.remove(&k); } }
    }
    /// The picture, and how long it has been here. None: not here (yet).
    pub fn get(&mut self, id: &str, side: u32, now: f64) -> Option<(egui::TextureId, f32)> {
        let key = (id.to_owned(), side);
        if let Some(k) = self.kept.get_mut(&key) { k.used = self.turn; return k.pic.as_ref().map(|p| (p.id(), (now - k.since) as f32)); }
        if self.asked.insert(key.clone()) { self.wishes.0.lock().expect("covers").list.push(key); self.wishes.1.notify_one(); }
        None
    }
    /// The cover as a file, for the desktop's own player panel.
    pub fn file(&self, id: &str) -> Option<PathBuf> { let f = self.dir.join(id); (!id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') && f.exists()).then_some(f) }
}
impl Drop for Covers { fn drop(&mut self) { self.wishes.0.lock().expect("covers").over = true; self.wishes.1.notify_all(); } }
