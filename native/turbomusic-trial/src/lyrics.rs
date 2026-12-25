//! The words of a song: asked from the user's server (GET /api/lyrics, which looks them up at LRCLIB and stores nothing), timed by line.

use crate::net::Client;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

/// A line lights up this much before its time, as in TurboMusic: it is read before it is sung.
pub const EARLY: f64 = 0.3;
/// what stands for a stretch without singing
pub const REST: &str = "• • •";
/// a stretch shorter than this is not shown
const LONG: f64 = 5.0;
/// after this many seconds a failed request may be made again
const AGAIN: f64 = 30.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Line { pub at: f64, pub text: String }
#[derive(Clone, Debug, PartialEq)]
pub enum Words { Timed(Vec<Line>), /** empty lines part the verses */ Plain(Vec<String>), Instrumental, Missing, Failed(String) }

/// `[mm:ss.xx]` at the start of what is left: the time and the rest
fn stamp(s: &str) -> Option<(f64, &str)> {
    let (inside, rest) = s.trim_start().strip_prefix('[')?.split_once(']')?;
    let (m, sec) = inside.split_once(':')?;
    let digits = |s: &str, lo: usize, hi: usize| (lo..=hi).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
    let (whole, part) = sec.split_once(['.', ':']).map_or((sec, ""), |p| p);
    if !digits(m, 1, 3) || !digits(whole, 2, 2) || !digits(part, 0, 3) { return None; }
    Some((m.parse::<f64>().ok()? * 60.0 + whole.parse::<f64>().ok()? + if part.is_empty() { 0.0 } else { format!("0.{part}").parse().ok()? }, rest))
}
/// Takes `[...]` and the word times `<mm:ss.xx>` out of a line.
fn bare(s: &str) -> String {
    let (mut out, mut rest) = (String::new(), s);
    while let Some(i) = rest.find(['[', '<']) {
        out.push_str(&rest[..i]);
        let end = if rest[i..].starts_with('[') { ']' } else { '>' };
        match rest[i..].find(end) {
            Some(n) if end == ']' || rest[i + 1..i + n].bytes().all(|b| b.is_ascii_digit() || matches!(b, b':' | b'.')) => rest = &rest[i + n + 1..],
            _ => { out.push_str(&rest[i..i + 1]); rest = &rest[i + 1..]; }
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}
/// LRC, in order of time. A long stretch without words becomes a line of its own, a short one goes.
pub fn timed(lrc: &str) -> Vec<Line> {
    let mut all: Vec<Line> = Vec::new();
    for raw in lrc.lines() {
        let (mut rest, mut at) = (raw, Vec::new());
        while let Some((t, r)) = stamp(rest) { at.push(t); rest = r; }
        let text = bare(rest);
        all.extend(at.into_iter().map(|at| Line { at, text: text.clone() }));
    }
    all.sort_by(|a, b| a.at.total_cmp(&b.at));
    if all.first().is_some_and(|l| l.at >= LONG && !l.text.is_empty()) { all.insert(0, Line { at: 0.0, text: String::new() }); }
    let next: Vec<Option<f64>> = (0..all.len()).map(|i| all[i + 1..].iter().find(|l| !l.text.is_empty()).map(|l| l.at)).collect();
    let mut out: Vec<Line> = Vec::new();
    for (l, next) in all.into_iter().zip(next) {
        if !l.text.is_empty() { out.push(l); } else if next.is_some_and(|n| n - l.at >= LONG) && out.last().is_none_or(|o| o.text != REST) { out.push(Line { at: l.at, text: REST.into() }); }
    }
    if out.iter().all(|l| l.text == REST) { out.clear(); }
    out
}
fn plain(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for l in s.lines().map(bare) { if !l.is_empty() || out.last().is_some_and(|o| !o.is_empty()) { out.push(l); } }
    while out.last().is_some_and(|l| l.is_empty()) { out.pop(); }
    out
}
/// What the server answered.
pub fn read(v: &Value) -> Words {
    let l = &v["lyrics"];
    let t = l["synced"].as_str().map(timed).unwrap_or_default();
    if !t.is_empty() { return Words::Timed(t); }
    let p = l["plain"].as_str().map(plain).unwrap_or_default();
    if !p.is_empty() { return Words::Plain(p); }
    if l["instrumental"] == true { Words::Instrumental } else { Words::Missing }
}
/// The line that is sung at this time; None before the first.
pub fn now(lines: &[Line], at: f64) -> Option<usize> { lines.partition_point(|l| l.at <= at).checked_sub(1) }

/// "Song (feat. Somebody)" is looked up as "Song", as TurboMusic does.
pub fn asked(title: &str) -> String {
    let (mut out, mut rest) = (String::new(), title);
    while let Some(i) = rest.find(['(', '[']) {
        let inside = rest[i + 1..].trim_start().to_lowercase();
        let feat = ["feat", "ft", "with"].iter().any(|w| inside.strip_prefix(w).is_some_and(|r| !r.starts_with(|c: char| c.is_alphanumeric())));
        match rest[i..].find([')', ']']) { Some(n) if feat => { out.push_str(rest[..i].trim_end()); rest = &rest[i + n + 1..]; } _ => { out.push_str(&rest[..i + 1]); rest = &rest[i + 1..]; } }
    }
    out.push_str(rest);
    let out = out.trim();
    if out.is_empty() { title.into() } else { out.into() }
}

pub struct Song { pub id: String, pub artist: String, pub title: String, pub album: Option<String>, pub seconds: f64 }

type Got = (u64, String, Words);
/// What has been asked for and what has come; only kept while the app runs.
pub struct Book { kept: HashMap<String, (Arc<Words>, f64)>, busy: HashSet<String>, turn: u64, tx: Sender<Got>, rx: Receiver<Got>, wake: Arc<dyn Fn() + Send + Sync> }
impl Book {
    pub fn new(wake: Arc<dyn Fn() + Send + Sync>) -> Book { let (tx, rx) = channel(); Book { kept: HashMap::new(), busy: HashSet::new(), turn: 0, tx, rx, wake } }
    /// another server
    pub fn clear(&mut self) { self.turn += 1; self.kept.clear(); self.busy.clear(); }
    pub fn put(&mut self, id: &str, w: Words, now: f64) { if self.kept.len() > 100 { self.kept.clear(); } self.kept.insert(id.into(), (Arc::new(w), now)); }
    /// None: not here yet. `ask` is only called when they have to be asked for.
    pub fn get(&mut self, id: &str, now: f64, ask: impl FnOnce() -> Option<(Client, Song)>) -> Option<Arc<Words>> {
        while let Ok((turn, id, w)) = self.rx.try_recv() { if turn == self.turn { self.busy.remove(&id); self.put(&id, w, now); } }
        if let Some((w, since)) = self.kept.get(id) { if !matches!(**w, Words::Failed(_)) || now - since < AGAIN { return Some(w.clone()); } }
        if !self.busy.contains(id) && let Some((client, song)) = ask() {
            self.kept.remove(id);
            self.busy.insert(id.into());
            let (tx, wake, turn) = (self.tx.clone(), self.wake.clone(), self.turn);
            let _ = std::thread::Builder::new().name("lyrics".into()).spawn(move || { let w = client.lyrics(&song).map_or_else(Words::Failed, |v| read(&v)); let _ = tx.send((turn, song.id, w)); wake(); });
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test] fn lines_and_their_times() {
        let l = timed("[ar:Nobody]\n[00:12.50]Second\n[00:01.2][01:00.25] Twice <00:01.40>here\n[00:03]\n[00:20.00]\n[00:40:10]After a rest\nno time\n[01:10.00]\n");
        assert_eq!(l.iter().map(|l| (l.at, l.text.as_str())).collect::<Vec<_>>(), [(1.2, "Twice here"), (3.0, REST), (12.5, "Second"), (20.0, REST), (40.1, "After a rest"), (60.25, "Twice here")]);
        assert_eq!((now(&l, 0.5), now(&l, 1.2), now(&l, 39.0), now(&l, 900.0)), (None, Some(0), Some(3), Some(5)));
        // a late first line has a rest before it; a short pause is none
        let l = timed("[00:08.00]a\n[00:10.00]\n[00:12.00]b");
        assert_eq!(l.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), [REST, "a", "b"]);
        assert!(timed("[00:01.00]\n[00:09.00]").is_empty());
        assert_eq!(bare("I <3 you [x] <00:01.2>so"), "I <3 you so");
    }
    #[test] fn what_a_server_can_answer() {
        assert_eq!(read(&json!({ "lyrics": null })), Words::Missing);
        assert_eq!(read(&json!({ "lyrics": { "synced": null, "plain": null, "instrumental": true } })), Words::Instrumental);
        assert_eq!(read(&json!({ "lyrics": { "synced": "no times in it", "plain": "\na\n\n\nb\n", "instrumental": false } })), Words::Plain(vec!["a".into(), "".into(), "b".into()]));
        assert!(matches!(read(&json!({ "lyrics": { "synced": "[00:01.00]a", "plain": "a", "instrumental": true } })), Words::Timed(_)));
        assert_eq!(read(&json!("nonsense")), Words::Missing);
    }
    #[test] fn what_is_asked() { assert_eq!(asked("Song (feat. A & B) [Live]"), "Song [Live]"); assert_eq!(asked("Without (Within)"), "Without (Within)"); assert_eq!(asked("(with You)"), "(with You)"); }
    /// The whole way: what is sent, and what becomes of the answer.
    #[test] fn a_server_is_asked_once() {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let seen = std::thread::spawn(move || { let (mut s, _) = l.accept().unwrap(); let mut b = [0; 4096]; let n = s.read(&mut b).unwrap(); let body = r#"{"lyrics":{"synced":"[00:01.00]Hi","plain":"Hi","instrumental":false,"source":"LRCLIB"}}"#; write!(s, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap(); String::from_utf8_lossy(&b[..n]).into_owned() });
        let client = Client::new(crate::net::Server { url, token: "t".into(), access: None });
        let mut book = Book::new(Arc::new(|| {}));
        let song = || Song { id: "x".into(), artist: "A & Ü".into(), title: "One (feat. B)".into(), album: Some("C/D".into()), seconds: 61.6 };
        let t = std::time::Instant::now();
        let got = loop { if let Some(w) = book.get("x", 0.0, || Some((client.clone(), song()))) { break w; } assert!(t.elapsed().as_secs() < 5); std::thread::sleep(std::time::Duration::from_millis(5)); };
        assert_eq!(*got, Words::Timed(vec![Line { at: 1.0, text: "Hi".into() }]));
        assert!(seen.join().unwrap().starts_with("GET /api/lyrics?artist=A%20%26%20%C3%9C&title=One&album=C%2FD&duration=62 HTTP/1.1"));
        // nobody listens any more: it says so, and only asks again after a while
        assert!(book.get("y", 0.0, || Some((client.clone(), Song { id: "y".into(), ..song() }))).is_none());
        let why = loop { if let Some(w) = book.get("y", 0.0, || panic!("asked twice")) { break w; } assert!(t.elapsed().as_secs() < 15); std::thread::sleep(std::time::Duration::from_millis(5)); };
        assert!(matches!(&*why, Words::Failed(_)));
        assert!(book.get("y", AGAIN + 1.0, || None).is_none());
    }
    #[test] fn the_demo_has_words() {
        for id in ["demo-0-0", "demo-0-5", "demo-2-0", "demo-3-1", "demo-5-2"] { assert!(matches!(crate::demo::words(id), Words::Timed(l) if l.len() > 3), "{id}"); }
        assert!(matches!(crate::demo::words("demo-6-1"), Words::Plain(_)));
        assert_eq!((crate::demo::words("demo-8-0"), crate::demo::words("demo-4-1")), (Words::Instrumental, Words::Missing));
    }
}
