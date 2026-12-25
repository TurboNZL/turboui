//! What is heard. A thread of its own decodes, joins and crossfades songs into a short buffer; the sound card takes from that buffer.
//! It knows nothing of the library or the queue: it is given the song to play and the one after it.

use crate::decode::{Decoder, Frame};
use crate::eq::{Bands, Equaliser};
use crate::resample::Resampler;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use symphonia::core::io::MediaSource;

pub type Opener = Box<dyn FnOnce() -> Result<Box<dyn MediaSource>, String> + Send>;
/// `key`: never 0, and another one each time a song is played.
pub struct Song { pub key: u64, pub open: Opener }
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fade { pub seconds: f64, pub shift: f64, pub fade_out: bool, pub fade_in: bool }

/// A song being read.
pub struct Deck { key: u64, dec: Decoder, raw: VecDeque<Frame>, rs: Resampler, out: VecDeque<Frame>, over: bool, flushed: bool, at: f64, error: Option<String> }

impl Deck {
    pub fn new(key: u64, dec: Decoder, rate: u32) -> Deck {
        let rs = Resampler::new(dec.rate, rate);
        Deck { key, dec, raw: VecDeque::new(), rs, out: VecDeque::new(), over: false, flushed: false, at: 0.0, error: None }
    }
    fn seek(&mut self, at: f64) {
        self.error = self.dec.seek(at).err();
        self.rs = Resampler::new(self.dec.rate, self.rs.rates().1);
        self.raw.clear();
        self.out.clear();
        (self.over, self.flushed, self.at) = (self.error.is_some(), false, at);
    }
    /// Makes `n` frames ready if there are that many. `joined`: the next song goes on from this one's last sample, so nothing is added at the end.
    fn ready(&mut self, n: usize, joined: bool) -> usize {
        while self.out.len() < n {
            if self.raw.is_empty() && !self.over {
                match self.dec.next(&mut self.raw) { Ok(more) => self.over = !more, Err(e) => { self.error = Some(e); self.over = true } }
            }
            if self.raw.is_empty() && self.over {
                if !joined && !self.flushed { self.flushed = true; self.rs.end(&mut self.out); }
                break;
            }
            self.rs.push(self.raw.drain(..), &mut self.out);
        }
        self.out.len().min(n)
    }
    fn take(&mut self, n: usize) -> impl Iterator<Item = Frame> + '_ { self.at += n as f64 / self.rs.rates().1 as f64; self.out.drain(..n) }
    fn left(&self) -> Option<f64> { (self.dec.length > 0.0).then_some(self.dec.length - self.at) }
}

struct Crossing { old: Deck, done: usize, total: usize, how: Fade }

/// Joins songs. Pure: no threads, no sound card.
pub struct Mixer { rate: u32, now: Option<Deck>, next: Option<(Deck, Fade)>, crossing: Option<Crossing>, /** songs that began, at which frame of all that was made */ started: Vec<(u64, u64, f64)>, made: u64, pub failed: Vec<(u64, String)> }

impl Mixer {
    pub fn new(rate: u32) -> Mixer { Mixer { rate, now: None, next: None, crossing: None, started: Vec::new(), made: 0, failed: Vec::new() } }
    pub fn play(&mut self, deck: Option<Deck>) {
        (self.next, self.crossing) = (None, None);
        self.begin(deck);
    }
    fn begin(&mut self, deck: Option<Deck>) {
        self.started.push((self.made, deck.as_ref().map_or(0, |d| d.key), deck.as_ref().map_or(0.0, |d| d.at)));
        self.now = deck;
    }
    pub fn follow(&mut self, next: Option<(Deck, Fade)>) { self.next = next; }
    pub fn seek(&mut self, at: f64) {
        self.crossing = None;
        if let Some(d) = &mut self.now { d.seek(at); self.started.push((self.made, d.key, at)); }
    }

    /// Up to `n` more frames; fewer when nothing (more) is ready.
    pub fn fill(&mut self, n: usize, out: &mut Vec<Frame>) {
        let mut left = n;
        while left > 0 {
            let Some(now) = &mut self.now else { return };
            if let (None, Some((_, f)), Some(rest)) = (&self.crossing, &self.next, now.left()) {
                let long = f.seconds + f.shift;
                if long >= 0.05 && rest <= long && rest > 0.05 {
                    let (next, how) = self.next.take().expect("checked");
                    let total = (((rest - how.shift).min(how.seconds)).max(0.02) * self.rate as f64) as usize;
                    let old = self.now.take().expect("checked");
                    self.begin(Some(next));
                    self.crossing = Some(Crossing { old, done: 0, total, how });
                    continue;
                }
            }
            let joined = self.next.as_ref().is_some_and(|(d, _)| d.rs.rates() == now.rs.rates() && d.at == 0.0);
            let got = now.ready(left.min(256), joined);
            if let Some(e) = now.error.take() { self.failed.push((now.key, e)); }
            if got == 0 {
                // without a crossfade the next song's first sample follows this one's last
                let old = self.now.take().expect("checked");
                let mut next = self.next.take().map(|n| n.0);
                if joined { if let Some(d) = &mut next { d.rs = old.rs; } }
                let more = next.is_some();
                self.begin(next);
                if more { continue }
                return;
            }
            let from = out.len();
            out.extend(now.take(got));
            if let Some(c) = &mut self.crossing {
                let had = c.old.ready(got, false);
                let mut old: Vec<Frame> = c.old.take(had).collect();
                old.resize(got, [0.0; 2]);
                for (i, (f, o)) in out[from..].iter_mut().zip(old).enumerate() {
                    let p = ((c.done + i) as f32 / c.total as f32).min(1.0) * std::f32::consts::FRAC_PI_2;
                    let (a, b) = (if c.how.fade_in { p.sin() } else { 1.0 }, if c.how.fade_out { p.cos() } else { 1.0 });
                    *f = [f[0] * a + o[0] * b, f[1] * a + o[1] * b];
                }
                c.done += got;
                if had == 0 || (c.done >= c.total && c.how.fade_out) { self.crossing = None; }
            }
            left -= got;
            self.made += got as u64;
        }
    }
}

struct Mark { at: u64, key: u64, pos: f64, length: f64 }
#[derive(Default)]
struct Ring { frames: VecDeque<Frame>, played: u64, marks: VecDeque<Mark>, jumped: bool }

struct Shared { ring: Mutex<Ring>, rate: AtomicU32, paused: AtomicBool, volume: AtomicU32, bands: Mutex<Bands>, retuned: AtomicBool, broken: AtomicBool, status: Mutex<Told> }
#[derive(Default, Clone)]
struct Told { loading: bool, device: String, failed: Vec<(u64, String)> }

/// What is heard at this moment. `key` 0: nothing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Heard { pub key: u64, pub pos: f64, pub length: f64, pub loading: bool }

enum Cmd { Play(Song, f64), Next(Option<(Song, Fade)>), Seek(f64), Stop, Wake, Opened(u64, Result<Decoder, String>) }

pub struct Player { tx: Sender<Cmd>, shared: Arc<Shared> }

impl Player {
    /// `wake` is called from the sound thread when another song starts, a song failed or the last one ended.
    pub fn new(wake: impl Fn() + Send + 'static) -> Player {
        let (tx, rx) = channel();
        let shared = Arc::new(Shared { ring: Default::default(), rate: AtomicU32::new(48000), paused: AtomicBool::new(false), volume: AtomicU32::new(1f32.to_bits()), bands: Mutex::new([0.0; 10]), retuned: AtomicBool::new(true), broken: AtomicBool::new(false), status: Default::default() });
        let (s, t) = (shared.clone(), tx.clone());
        std::thread::Builder::new().name("sound".into()).spawn(move || Engine::new(s, t).run(rx, wake)).expect("thread");
        Player { tx, shared }
    }
    pub fn play(&self, song: Song, at: f64) { self.shared.paused.store(false, Relaxed); let _ = self.tx.send(Cmd::Play(song, at)); }
    /// The song after this one. The same key again only changes the crossfade.
    pub fn next(&self, next: Option<(Song, Fade)>) { let _ = self.tx.send(Cmd::Next(next)); }
    pub fn seek(&self, at: f64) { let _ = self.tx.send(Cmd::Seek(at)); }
    pub fn stop(&self) { let _ = self.tx.send(Cmd::Stop); }
    pub fn pause(&self, on: bool) { self.shared.paused.store(on, Relaxed); let _ = self.tx.send(Cmd::Wake); }
    pub fn paused(&self) -> bool { self.shared.paused.load(Relaxed) }
    pub fn volume(&self, v: f32) { self.shared.volume.store(v.clamp(0.0, 1.0).to_bits(), Relaxed); }
    pub fn bands(&self, b: Bands) { *self.shared.bands.lock().expect("bands") = b; self.shared.retuned.store(true, Relaxed); }
    pub fn device(&self) -> String { self.shared.status.lock().expect("status").device.clone() }
    pub fn failures(&self) -> Vec<(u64, String)> { std::mem::take(&mut self.shared.status.lock().expect("status").failed) }
    pub fn heard(&self) -> Heard {
        let loading = self.shared.status.lock().expect("status").loading;
        let mut r = self.shared.ring.lock().expect("ring");
        while r.marks.get(1).is_some_and(|m| m.at <= r.played) { r.marks.pop_front(); }
        let rate = self.shared.rate.load(Relaxed) as f64;
        r.marks.front().map_or(Heard { loading, ..Default::default() }, |m| Heard { key: m.key, pos: if m.key == 0 { 0.0 } else { m.pos + r.played.saturating_sub(m.at) as f64 / rate }, length: m.length, loading })
    }
}

enum Waiting { Closed(Opener), Opening, Ready }
struct Engine { shared: Arc<Shared>, tx: Sender<Cmd>, mixer: Mixer, playing: Option<(u64, f64)>, next: Option<(u64, Fade, Waiting)>, stream: Option<cpal::Stream>, silent: Option<Instant>, idle: Instant }

/// how much is decoded ahead of the sound card
const AHEAD: f64 = 0.25;

impl Engine {
    fn new(shared: Arc<Shared>, tx: Sender<Cmd>) -> Engine { Engine { shared, tx, mixer: Mixer::new(48000), playing: None, next: None, stream: None, silent: None, idle: Instant::now() } }

    fn open(&self, key: u64, open: Opener) {
        let tx = self.tx.clone();
        let _ = std::thread::Builder::new().name("open song".into()).spawn(move || { let d = open().and_then(Decoder::open); let _ = tx.send(Cmd::Opened(key, d)); });
    }
    fn clear(&mut self) { let mut r = self.shared.ring.lock().expect("ring"); r.frames.clear(); r.marks.clear(); r.jumped = true; self.mixer.made = r.played; }
    fn loading(&self, on: bool) { self.shared.status.lock().expect("status").loading = on; }

    fn run(mut self, rx: Receiver<Cmd>, wake: impl Fn()) {
        let mut last = 0;
        loop {
            let active = self.mixer.now.is_some() || !self.shared.ring.lock().expect("ring").frames.is_empty();
            let paused = self.shared.paused.load(Relaxed);
            // asleep when there is nothing to do
            let cmd = if !active && self.stream.is_none() && self.silent.is_none() { rx.recv().ok() } else {
                match rx.recv_timeout(Duration::from_millis(if active && !paused { 50 } else { 1000 })) { Ok(c) => Some(c), Err(RecvTimeoutError::Timeout) => Some(Cmd::Wake), Err(RecvTimeoutError::Disconnected) => None }
            };
            let Some(cmd) = cmd else { return };
            self.obey(cmd);
            while let Ok(c) = rx.try_recv() { self.obey(c); }
            self.work();
            if active && !paused { self.idle = Instant::now(); }
            // the sound card is let go after a while, so that the computer can rest
            if self.idle.elapsed() > Duration::from_secs(5) { (self.stream, self.silent) = (None, None); }
            let heard = { let r = self.shared.ring.lock().expect("ring"); r.marks.iter().take_while(|m| m.at <= r.played).last().map_or(0, |m| m.key) };
            let failed = !self.mixer.failed.is_empty();
            if failed { self.shared.status.lock().expect("status").failed.append(&mut self.mixer.failed); }
            if heard != last || failed { last = heard; wake(); }
        }
    }

    fn obey(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Wake => {}
            Cmd::Stop => { self.clear(); self.mixer.play(None); (self.playing, self.next) = (None, None); self.loading(false); }
            Cmd::Play(song, at) => {
                self.clear();
                self.mixer.play(None);
                self.mixer.started.clear();
                (self.playing, self.next) = (Some((song.key, at)), None);
                self.loading(true);
                self.open(song.key, song.open);
            }
            Cmd::Seek(at) => if self.mixer.now.is_some() { self.clear(); self.mixer.seek(at); } else if let Some(p) = &mut self.playing { p.1 = at; },
            Cmd::Next(None) => { self.next = None; self.mixer.follow(None); }
            Cmd::Next(Some((song, fade))) => match &mut self.next {
                Some((key, f, _)) if *key == song.key => { *f = fade; if let Some(n) = &mut self.mixer.next { n.1 = fade; } }
                _ => { self.mixer.follow(None); self.next = Some((song.key, fade, Waiting::Closed(song.open))); }
            },
            Cmd::Opened(key, got) => {
                let current = self.playing.is_some_and(|p| p.0 == key);
                let next = self.next.as_ref().is_some_and(|n| n.0 == key);
                if !current && !next { return; }
                match got {
                    Err(e) => { self.mixer.failed.push((key, e)); if current { self.playing = None; self.loading(false); } else { self.next = None; } }
                    Ok(dec) => {
                        self.output();
                        let mut deck = Deck::new(key, dec, self.mixer.rate);
                        if let (true, Some((_, at))) = (current, self.playing) {
                            if at > 0.0 { deck.seek(at); }
                            self.clear();
                            self.mixer.play(Some(deck));
                            self.loading(false);
                        } else if let Some((_, fade, state)) = &mut self.next {
                            *state = Waiting::Ready;
                            // the song before it is over already: it could not be read in time
                            if self.mixer.now.is_none() && self.playing.is_some() { self.playing = Some((key, 0.0)); self.next = None; self.mixer.play(Some(deck)); } else { self.mixer.next = Some((deck, *fade)); }
                        }
                    }
                }
            }
        }
    }

    fn work(&mut self) {
        // the next song is opened a while before it is needed
        if let Some((key, fade, state)) = &mut self.next {
            let soon = match &self.mixer.now { None => self.playing.is_none(), Some(d) => d.left().is_none_or(|l| l < fade.seconds + fade.shift + 20.0) };
            if soon && matches!(state, Waiting::Closed(_)) {
                let key = *key;
                if let Waiting::Closed(open) = std::mem::replace(state, Waiting::Opening) { self.open(key, open); }
            }
        }
        if self.shared.paused.load(Relaxed) { return; }
        if self.mixer.now.is_some() { self.output(); }
        let rate = self.mixer.rate as f64;
        if let Some(t) = &mut self.silent {
            // no sound card: time still passes
            let n = (t.elapsed().as_secs_f64() * rate) as usize;
            *t = Instant::now();
            let mut r = self.shared.ring.lock().expect("ring");
            let n = n.min(r.frames.len());
            r.frames.drain(..n);
            r.played += n as u64;
        }
        let have = self.shared.ring.lock().expect("ring").frames.len();
        let mut made = Vec::new();
        self.mixer.fill(((AHEAD * rate) as usize).saturating_sub(have), &mut made);
        let mut r = self.shared.ring.lock().expect("ring");
        r.frames.extend(made);
        for (at, key, pos) in self.mixer.started.drain(..) {
            let length = [self.mixer.now.as_ref(), self.mixer.crossing.as_ref().map(|c| &c.old)].into_iter().flatten().find(|d| d.key == key).map_or(0.0, |d| d.dec.length);
            r.marks.push_back(Mark { at, key, pos, length });
            if self.next.as_ref().is_some_and(|n| n.0 == key) { self.next = None; self.playing = Some((key, 0.0)); }
        }
    }

    /// Opens the sound card if it is not open. Without one, songs run in silence.
    fn output(&mut self) {
        if self.shared.broken.swap(false, Relaxed) { self.stream = None; }
        if self.stream.is_some() || self.silent.is_some() { return; }
        let (name, rate) = match card(&self.shared) {
            Ok((stream, name, rate)) => { self.stream = Some(stream); (name, rate) }
            Err(e) => { self.silent = Some(Instant::now()); (format!("no sound card ({e})"), self.mixer.rate) }
        };
        self.shared.status.lock().expect("status").device = name;
        if rate != self.mixer.rate {
            // another card with another rate: what is playing goes on from where it is
            self.shared.rate.store(rate, Relaxed);
            self.mixer.rate = rate;
            for d in [self.mixer.now.as_mut(), self.mixer.next.as_mut().map(|n| &mut n.0)].into_iter().flatten() { d.rs = Resampler::new(d.dec.rate, rate); d.out.clear(); }
        }
    }
}

fn card(shared: &Arc<Shared>) -> Result<(cpal::Stream, String, u32), String> {
    let device = cpal::default_host().default_output_device().ok_or("none found")?;
    let name = device.to_string();
    let all: Vec<_> = device.supported_output_configs().map_err(|e| e.to_string())?.filter(|c| c.channels() == 2).collect();
    let pick = |format, rate: u32| all.iter().find(|c| c.sample_format() == format && (c.min_sample_rate()..=c.max_sample_rate()).contains(&rate));
    use cpal::SampleFormat::{F32, I16, I32};
    // 48 kHz first: what PipeWire runs at by itself
    let (format, rate) = [48000, 44100].iter().flat_map(|&r| [F32, I32, I16].map(|f| (f, r))).find(|&(f, r)| pick(f, r).is_some()).ok_or("it takes no stereo sound this app can make")?;
    let config = cpal::StreamConfig { channels: 2, sample_rate: rate, buffer_size: cpal::BufferSize::Default };
    let mut head = Head::new(shared.clone(), rate as f32);
    let mut frames = Vec::new();
    let s = shared.clone();
    let failed = move |e: cpal::Error| { eprintln!("sound: {e}"); if e.kind() != cpal::ErrorKind::Xrun { s.broken.store(true, Relaxed); } };
    macro_rules! build { ($t:ty, $f:expr) => { device.build_output_stream(config, move |data: &mut [$t], _: &cpal::OutputCallbackInfo| {
        frames.resize(data.len() / 2, [0.0; 2]);
        head.run(&mut frames);
        for (d, f) in data.chunks_exact_mut(2).zip(&frames) { d[0] = $f(f[0]); d[1] = $f(f[1]); }
    }, failed, None) } }
    let stream = match format { F32 => build!(f32, |x: f32| x), I32 => build!(i32, |x: f32| (x as f64 * 2147483520.0) as i32), _ => build!(i16, |x: f32| (x * 32767.0) as i16) }.map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok((stream, name, rate))
}

/// The last step, in the sound card's own thread: equaliser, volume, and a very short ramp wherever sound starts or stops, so that nothing clicks.
struct Head { shared: Arc<Shared>, eq: Equaliser, open: f32, volume: f32, ramp: f32 }
impl Head {
    fn new(shared: Arc<Shared>, rate: f32) -> Head { shared.retuned.store(true, Relaxed); Head { eq: Equaliser::new(rate), open: 0.0, volume: f32::from_bits(shared.volume.load(Relaxed)), shared, ramp: 1.0 / (0.012 * rate) } }
    fn run(&mut self, out: &mut [Frame]) {
        if self.shared.retuned.swap(false, Relaxed) { self.eq.set(*self.shared.bands.lock().expect("bands")); }
        let paused = self.shared.paused.load(Relaxed);
        let want = f32::from_bits(self.shared.volume.load(Relaxed));
        {
            let mut r = self.shared.ring.lock().expect("ring");
            if std::mem::take(&mut r.jumped) { self.open = 0.0; }
            for f in out.iter_mut() {
                self.open = if paused { (self.open - self.ramp).max(0.0) } else { (self.open + self.ramp).min(1.0) };
                *f = if paused && self.open == 0.0 { [0.0; 2] } else {
                    match r.frames.pop_front() { Some(x) => { r.played += 1; x.map(|v| v * self.open) } None => { self.open = 0.0; [0.0; 2] } }
                };
            }
        }
        self.eq.run(out);
        for f in out { self.volume += (want - self.volume) * 0.002; *f = f.map(|x| (x * self.volume).clamp(-1.0, 1.0)); }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::demo::{self, Tune};

    fn deck(key: u64, id: &str, rate: u32) -> Deck { Deck::new(key, Decoder::open(demo::song(id).unwrap()).unwrap(), rate) }

    #[test]
    fn an_album_that_is_one_piece_has_no_gap() {
        // "One Long Take": song two goes on from the last sample of song one
        for rate in [44100, 48000] {
            let mut m = Mixer::new(rate);
            m.play(Some(deck(1, "demo-1-0", rate)));
            m.follow(Some((deck(2, "demo-1-1", rate), Fade::default())));
            let mut got = Vec::new();
            while got.len() < rate as usize * 45 { m.fill(1000, &mut got); }
            let tune = Tune::new(2, 0.0, 46.0);
            let mut want = VecDeque::new();
            Resampler::new(44100, rate).push((0..46 * 44100).map(|n| tune.frame(n)), &mut want);
            let join = rate as usize * 40;
            let off = (join - 5000..join + 5000).map(|i| (got[i][0] - want[i][0]).abs()).fold(0.0, f32::max);
            assert!(off < 0.0005, "{rate}: off by {off} at the join");
            assert!(m.started[1].0.abs_diff(join as u64) < 300 && m.started[1].1 == 2);
        }
    }

    #[test]
    fn a_crossfade_keeps_the_loudness() {
        let rate = 44100;
        for (seconds, shift) in [(12.0, 0.0), (4.0, 2.0)] {
            let mut m = Mixer::new(rate);
            let (mut a, b) = (deck(1, "demo-1-0", rate), deck(2, "demo-2-0", rate));
            a.seek(20.0);
            m.play(Some(a));
            m.follow(Some((b, Fade { seconds, shift, fade_out: true, fade_in: true })));
            let mut got = Vec::new();
            for _ in 0..40 { m.fill(rate as usize, &mut got); }
            assert_eq!(m.started[1].0 as f64 / rate as f64, m.started[1].0 as f64 / rate as f64);
            let begins = m.started[1].0 as f64 / rate as f64;
            assert!((begins - (20.0 - seconds - shift)).abs() < 0.01, "the next song begins at {begins}");
            let loud = |s: f64| { let i = (s * rate as f64) as usize; (got[i..i + rate as usize * 2].iter().map(|f| f[0] * f[0]).sum::<f32>() / rate as f32 / 2.0).sqrt() };
            let (before, middle, after) = (loud(begins - 3.0), loud(begins + seconds / 2.0 - 1.0), loud(begins + seconds + 1.0));
            assert!(middle > before.min(after) * 0.6 && middle < before.max(after) * 1.4, "{before} {middle} {after}");
            assert!(m.crossing.is_none());
        }
    }

    #[test]
    fn the_last_song_ends() {
        let mut m = Mixer::new(48000);
        let mut d = deck(1, "demo-1-0", 48000);
        d.seek(39.0);
        m.play(Some(d));
        let mut got = Vec::new();
        for _ in 0..10 { m.fill(48000, &mut got); }
        assert!((got.len() as i64 - 48000).abs() < 100, "{}", got.len());
        assert_eq!(m.started.last().unwrap().1, 0);
    }

    #[test]
    fn the_player_plays_without_a_sound_card() {
        let p = Player::new(|| {});
        let song = |key, id: &'static str| Song { key, open: Box::new(move || demo::song(id)) };
        p.play(song(1, "demo-0-0"), 11.0);
        p.next(Some((song(2, "demo-0-1"), Fade::default())));
        let until = |what: &str, ok: &dyn Fn(&Heard) -> bool| { let t = Instant::now(); while !ok(&p.heard()) { assert!(t.elapsed() < Duration::from_secs(5), "{what}: {:?}", p.heard()); std::thread::sleep(Duration::from_millis(5)); } };
        until("starts at 11 s", &|h| h.key == 1 && h.pos >= 11.0 && (h.length - 12.0).abs() < 0.01);
        until("goes on to the next", &|h| h.key == 2 && h.pos < 1.0);
        p.seek(5.0);
        until("jumps", &|h| h.key == 2 && h.pos >= 5.0 && h.pos < 6.0);
        p.pause(true);
        std::thread::sleep(Duration::from_millis(100));
        let at = p.heard().pos;
        std::thread::sleep(Duration::from_millis(300));
        assert!((p.heard().pos - at).abs() < 0.02, "stands still when paused");
        p.pause(false);
        until("goes on", &|h| h.pos > at + 0.2);
        p.play(Song { key: 3, open: Box::new(|| Err("gone".into())) }, 0.0);
        let t = Instant::now();
        loop { let f = p.failures(); if !f.is_empty() { assert_eq!(f, [(3, "gone".to_string())]); break; } assert!(t.elapsed() < Duration::from_secs(5)); std::thread::sleep(Duration::from_millis(5)); }
    }
}
