//! How long things took, in words that can be read and copied. Never a name, an address or anything else out of the library.

use std::sync::{Mutex, OnceLock};
use std::time::Instant;

/// `--times` says each line at once as well
pub static ALOUD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static START: OnceLock<Instant> = OnceLock::new();
static LOG: Mutex<Log> = Mutex::new(Log { lines: Vec::new(), first: None, pulls: 0, waited: 0.0, saved: 0.0, records: 0, failed: 0 });
struct Log { lines: Vec<(f64, String)>, first: Option<f64>, pulls: u32, waited: f64, saved: f64, records: usize, failed: u32 }

pub fn start() { START.get_or_init(Instant::now); }
pub fn since_start() -> f64 { START.get_or_init(Instant::now).elapsed().as_secs_f64() }
/// Notes that something is done, with the seconds since the start.
pub fn note(what: impl Into<String>) { let (at, what) = (since_start(), what.into()); if ALOUD.load(std::sync::atomic::Ordering::Relaxed) { println!("{at:.2} s  {what}"); } let mut l = LOG.lock().expect("times"); if l.lines.len() < 40 { l.lines.push((at, what)); } }
/// Another server or library: its times start from nothing.
pub fn again() { *LOG.lock().expect("times") = Log { lines: vec![(since_start(), "Another library was chosen".into())], first: None, pulls: 0, waited: 0.0, saved: 0.0, records: 0, failed: 0 }; }
pub fn pulled(records: usize, waited: f64) { let mut l = LOG.lock().expect("times"); l.pulls += 1; l.waited += waited; l.records += records; l.first.get_or_insert(waited); }
pub fn saved(took: f64) { LOG.lock().expect("times").saved += took; }
pub fn failed() { LOG.lock().expect("times").failed += 1; }

pub fn thousands(n: usize) -> String { let s = n.to_string(); let mut out = String::new(); for (i, c) in s.chars().enumerate() { if i > 0 && (s.len() - i) % 3 == 0 { out.push(','); } out.push(c); } out }

/// One line for each thing, in the order it happened, then the server.
pub fn lines() -> Vec<String> {
    let l = LOG.lock().expect("times");
    let mut v = vec![format!("TurboMusic egui trial, build {}", option_env!("TRIAL_BUILD").unwrap_or("made by hand"))];
    v.extend(l.lines.iter().map(|(at, w)| format!("{at:.2} s  {w}")));
    match l.first {
        None => v.push("The server has not answered yet".into()),
        Some(f) => v.push(format!("Server: first answer took {f:.2} s; {} asked, {} records, {:.2} s waiting, {:.2} s saving", l.pulls, thousands(l.records), l.waited, l.saved)),
    }
    if l.failed > 0 { v.push(format!("Server: could not be reached {} times", l.failed)); }
    v
}

#[cfg(test)]
#[test] fn numbers_are_readable() { assert_eq!(thousands(1_234_567), "1,234,567"); assert_eq!(thousands(999), "999"); }
