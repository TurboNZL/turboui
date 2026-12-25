//! The user's own server, READ ONLY: this file is the only one that talks to it and it has nothing but GET in it.

use base64::Engine;
use serde_json::{Value, json};
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use symphonia::core::io::MediaSource;

/// What a pairing code holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Server { pub url: String, pub token: String, /** Cloudflare Access service token: id and secret */ pub access: Option<(String, String)> }

impl Server {
    /// A code (`CUR1-...`), or the link that carries one (`?pair=...`). Spaces and line breaks from a messenger are ignored.
    pub fn from_code(raw: &str) -> Option<Server> {
        let raw: String = raw.split_whitespace().collect();
        let code = &raw[raw.find("CUR1-")? + 5..];
        let code = code.split(['&', '#', '=', '%']).next()?;
        let j: Value = serde_json::from_slice(&base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(code).ok()?).ok()?;
        let text = |k: &str| j[k].as_str().filter(|s| !s.is_empty()).map(str::to_owned);
        // a code made in a browser on the server's own address can leave the address out; then the link says it
        let url = text("u").map(|u| u.trim().trim_end_matches('/').to_owned()).or_else(|| raw.split_once("/?pair=").map(|l| l.0.to_owned()))?;
        if !url.starts_with("http://") && !url.starts_with("https://") { return None; }
        Some(Server { url, token: text("t")?, access: text("i").zip(text("s")) })
    }
    pub fn json(&self) -> Value { json!({ "url": self.url, "token": self.token, "access": self.access }) }
    pub fn read(v: &Value) -> Option<Server> {
        Some(Server { url: v["url"].as_str()?.into(), token: v["token"].as_str()?.into(), access: v["access"][0].as_str().zip(v["access"][1].as_str()).map(|(a, b)| (a.into(), b.into())) })
    }
}

/// An answer that says nothing for this long will not go on: a connection can die half way without a word.
const STALLED: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 25 });

#[derive(Clone)]
pub struct Client { agent: ureq::Agent, server: Arc<Server> }

impl Client {
    pub fn new(server: Server) -> Client {
        let agent = ureq::Agent::config_builder().timeout_connect(Some(Duration::from_secs(10))).timeout_recv_response(Some(Duration::from_secs(30))).timeout_per_read(Some(STALLED)).max_redirects(3).build().into();
        Client { agent, server: Arc::new(server) }
    }
    fn get(&self, path: &str, from: Option<u64>) -> Result<ureq::http::Response<ureq::Body>, String> {
        let mut r = self.agent.get(format!("{}{path}", self.server.url)).header("Authorization", format!("Bearer {}", self.server.token));
        if let Some((id, secret)) = &self.server.access { r = r.header("CF-Access-Client-Id", id).header("CF-Access-Client-Secret", secret); }
        if let Some(from) = from { r = r.header("Range", format!("bytes={from}-")); }
        r.call().map_err(|e| match e {
            ureq::Error::StatusCode(401 | 403) => "the server refused the pairing code".into(),
            ureq::Error::StatusCode(404) => "the server does not have this file".into(),
            ureq::Error::StatusCode(n) => format!("the server answered {n}"),
            e => format!("the server cannot be reached ({e})"),
        })
    }
    /// A page of records after `since`.
    pub fn pull(&self, since: u64, most: usize) -> Result<Value, String> {
        let mut r = self.get(&format!("/api/sync/pull?since={since}&limit={most}"), None)?;
        let html = r.headers().get("content-type").is_some_and(|t| t.to_str().is_ok_and(|t| t.starts_with("text/html")));
        if html { return Err("a sign-in page answered instead of the server: the code needs the Cloudflare Access service token".into()); }
        serde_json::from_reader(io::BufReader::new(r.body_mut().as_reader())).map_err(|e| format!("the server's answer cannot be read ({e})"))
    }
    /// The number of the last change on the server.
    pub fn last(&self) -> Result<u64, String> {
        let v: Value = serde_json::from_reader(io::BufReader::new(self.get("/api/status", None)?.body_mut().as_reader().take(1 << 20))).map_err(|_| "the server's answer cannot be read".to_string())?;
        v["cursor"].as_u64().ok_or_else(|| "the server does not say how far it is".into())
    }
    /// The words of a song. The server looks them up and keeps nothing on disk.
    pub fn lyrics(&self, s: &crate::lyrics::Song) -> Result<Value, String> {
        let mut path = format!("/api/lyrics?artist={}&title={}", encoded(&s.artist), encoded(&crate::lyrics::asked(&s.title)));
        if let Some(a) = &s.album { path += &format!("&album={}", encoded(a)); }
        if s.seconds > 0.0 { path += &format!("&duration={}", s.seconds.round()); }
        serde_json::from_reader(io::BufReader::new(self.get(&path, None)?.body_mut().as_reader().take(4 << 20))).map_err(|_| "the server's answer cannot be read".into())
    }
    pub fn file(&self, hash: &str) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        self.get(&format!("/api/files/{hash}"), None)?.body_mut().as_reader().take(32 << 20).read_to_end(&mut out).map_err(|e| e.to_string())?;
        Ok(out)
    }
    pub fn stream(&self, hash: &str) -> Result<Stream, String> { Stream::open(self.clone(), format!("/api/files/{hash}")) }
}

fn encoded(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }

/// A song that plays while it downloads. Jumping to a part that is not here yet asks the server for that part at once; the rest is filled in after.
pub struct Stream { shared: Arc<(Mutex<Bytes>, Condvar)>, at: u64, len: u64 }
struct Bytes { data: Vec<u8>, /** what is here: sorted, never touching */ have: Vec<(u64, u64)>, want: u64, gone: bool, error: Option<String> }

impl Bytes {
    fn here(&self, at: u64) -> u64 { self.have.iter().find(|r| r.0 <= at && at < r.1).map_or(0, |r| r.1 - at) }
    fn add(&mut self, from: u64, to: u64) {
        self.have.push((from, to));
        self.have.sort_unstable();
        self.have.dedup_by(|b, a| b.0 <= a.1 && { a.1 = a.1.max(b.1); true });
    }
    /// The first byte that is missing, from what is being read on, else from the start.
    fn missing(&self) -> Option<u64> {
        let from = |at: u64| { let end = at + self.here(at); (end < self.data.len() as u64).then_some(end) };
        from(self.want).or_else(|| from(0))
    }
}

/// a jump further than this ahead of the download starts a new one
const NEAR: u64 = 256 << 10;

impl Stream {
    fn open(client: Client, path: String) -> Result<Stream, String> {
        let first = client.get(&path, Some(0))?;
        let head = |k: &str| first.headers().get(k).and_then(|v| v.to_str().ok()).map(str::to_owned);
        let len = head("content-range").and_then(|r| r.rsplit('/').next()?.parse().ok()).or_else(|| head("content-length")?.parse().ok()).ok_or("the server does not say how long the file is")?;
        if !(1..=2 << 30).contains(&len) { return Err("the file is empty or far too big".into()); }
        let shared = Arc::new((Mutex::new(Bytes { data: vec![0; len as usize], have: Vec::new(), want: 0, gone: false, error: None }), Condvar::new()));
        let s = shared.clone();
        std::thread::Builder::new().name("download".into()).spawn(move || download(client, path, first, &s)).map_err(|e| e.to_string())?;
        Ok(Stream { shared, at: 0, len })
    }
}

fn download(client: Client, path: String, first: ureq::http::Response<ureq::Body>, (bytes, news): &(Mutex<Bytes>, Condvar)) {
    let mut body = Some(first.into_body().into_reader());
    let (mut at, mut tries) = (0u64, 0);
    let mut buf = vec![0; 64 << 10];
    loop {
        let from = { let b = bytes.lock().expect("bytes"); if b.gone { return } match b.missing() { Some(m) => m, None => return } };
        if body.is_none() || from < at || from > at + NEAR {
            at = from;
            body = match client.get(&path, Some(at)) {
                // a server that ignores ranges would send the wrong part
                Ok(r) if at == 0 || r.status() == 206 => Some(r.into_body().into_reader()),
                Ok(_) => { fail(bytes, news, "the server cannot jump inside a song"); return; }
                Err(e) => { tries += 1; if tries > 5 { fail(bytes, news, &e); return; } std::thread::sleep(Duration::from_millis(300 << tries)); continue; }
            };
        }
        match body.as_mut().expect("just made").read(&mut buf) {
            Ok(n) if n > 0 => {
                tries = 0;
                let mut b = bytes.lock().expect("bytes");
                let n = n.min(b.data.len().saturating_sub(at as usize));
                b.data[at as usize..at as usize + n].copy_from_slice(&buf[..n]);
                b.add(at, at + n as u64);
                at += n as u64;
                news.notify_all();
            }
            // cut off, or at the end with a hole left before it
            _ => { body = None; tries += 1; if tries > 8 { fail(bytes, news, "the download keeps stopping"); return; } if tries > 1 { std::thread::sleep(Duration::from_millis(100 << tries)); } }
        }
    }
}
fn fail(bytes: &Mutex<Bytes>, news: &Condvar, why: &str) { bytes.lock().expect("bytes").error = Some(why.into()); news.notify_all(); }

impl Read for Stream {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.at >= self.len || out.is_empty() { return Ok(0); }
        let (bytes, news) = &*self.shared;
        let mut b = bytes.lock().expect("bytes");
        loop {
            b.want = self.at;
            let n = (b.here(self.at) as usize).min(out.len());
            if n > 0 { out[..n].copy_from_slice(&b.data[self.at as usize..][..n]); self.at += n as u64; return Ok(n); }
            if let Some(e) = &b.error { return Err(io::Error::other(e.clone())); }
            let (next, late) = news.wait_timeout(b, Duration::from_secs(30)).expect("bytes");
            b = next;
            if late.timed_out() { return Err(io::Error::other("the download stopped")); }
        }
    }
}
impl Seek for Stream {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let at = match to { SeekFrom::Start(n) => n as i64, SeekFrom::End(n) => self.len as i64 + n, SeekFrom::Current(n) => self.at as i64 + n };
        if at < 0 { return Err(io::ErrorKind::InvalidInput.into()); }
        self.at = at as u64;
        Ok(self.at)
    }
}
impl MediaSource for Stream { fn is_seekable(&self) -> bool { true } fn byte_len(&self) -> Option<u64> { Some(self.len) } }
impl Drop for Stream { fn drop(&mut self) { self.shared.0.lock().expect("bytes").gone = true; } }

#[cfg(test)]
mod test {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A server that, like a bad connection, cuts every answer off after `cut` bytes. Says how many times it was asked, and by which method.
    fn server(body: Vec<u8>, cut: usize) -> (Server, Arc<AtomicUsize>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let asked = Arc::new(AtomicUsize::new(0));
        let n = asked.clone();
        std::thread::spawn(move || for c in l.incoming() {
            let (Ok(mut c), body, n) = (c, body.clone(), n.clone()) else { return };
            std::thread::spawn(move || {
                let (mut from, mut ok, mut r) = (0, false, BufReader::new(c.try_clone().unwrap()));
                let mut line = String::new();
                r.read_line(&mut line).unwrap();
                assert!(line.starts_with("GET "), "only reads: {line}");
                loop {
                    let mut h = String::new();
                    r.read_line(&mut h).unwrap();
                    let h = h.trim().to_lowercase();
                    if h.is_empty() { break; }
                    if let Some(x) = h.strip_prefix("range: bytes=") { from = x.trim_end_matches('-').parse().unwrap(); }
                    ok |= h == "authorization: bearer secret";
                }
                n.fetch_add(1, Ordering::Relaxed);
                if !ok { let _ = c.write_all(b"HTTP/1.1 401 No\r\ncontent-length: 0\r\n\r\n"); return; }
                let _ = write!(c, "HTTP/1.1 206 Part\r\ncontent-range: bytes {from}-{}/{}\r\ncontent-length: {}\r\n\r\n", body.len() - 1, body.len(), body.len() - from);
                for piece in body[from..from.saturating_add(cut).min(body.len())].chunks(20000) { if c.write_all(piece).is_err() { return; } std::thread::sleep(Duration::from_millis(1)); }
            });
        });
        (Server { url, token: "secret".into(), access: None }, asked)
    }

    #[test]
    fn a_song_arrives_whole_over_a_bad_connection() {
        let body: Vec<u8> = (0..900_000u32).map(|i| (i * 7 + i / 251) as u8).collect();
        let (s, _) = server(body.clone(), 400_000);
        let mut f = Client::new(s).stream("x").unwrap();
        let mut got = Vec::new();
        f.read_to_end(&mut got).unwrap();
        assert!(got == body);
    }

    #[test]
    fn a_jump_does_not_wait_for_the_whole_song() {
        let body: Vec<u8> = (0..40_000_000u32).map(|i| (i / 3) as u8).collect();
        let (s, asked) = server(body.clone(), usize::MAX);
        let mut f = Client::new(s).stream("x").unwrap();
        let mut b = [0; 100];
        f.seek(SeekFrom::Start(30_000_000)).unwrap();
        let t = std::time::Instant::now();
        f.read_exact(&mut b).unwrap();
        assert!(b[..] == body[30_000_000..30_000_100]);
        assert!(t.elapsed() < Duration::from_millis(700), "{:?}", t.elapsed());
        f.seek(SeekFrom::End(-100)).unwrap();
        f.read_exact(&mut b).unwrap();
        assert!(b[..] == body[body.len() - 100..]);
        f.seek(SeekFrom::Start(0)).unwrap();
        f.read_exact(&mut b).unwrap();
        assert!(b[..] == body[..100]);
        assert!(asked.load(Ordering::Relaxed) <= 4);
    }

    #[test]
    fn a_wrong_code_says_so() {
        let (mut s, _) = server(vec![1; 10], 10);
        s.token = "wrong".into();
        assert!(Client::new(s).stream("x").err().unwrap().contains("refused the pairing code"));
    }

    #[test]
    fn codes_are_read() {
        let code = |j: &str| format!("CUR1-{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(j));
        let c = code(r#"{"u":"https://music.example.org/","t":"abc","i":"id","s":"sec"}"#);
        let want = Server { url: "https://music.example.org".into(), token: "abc".into(), access: Some(("id".into(), "sec".into())) };
        assert_eq!(Server::from_code(&c), Some(want.clone()));
        assert_eq!(Server::from_code(&format!("https://music.example.org/?pair={c}")), Some(want.clone()));
        assert_eq!(Server::from_code(&format!("  {}\n{} ", &c[..20], &c[20..])), Some(want.clone()));
        assert_eq!(Server::read(&want.json()), Some(want));
        for bad in ["", "CUR1-", "CUR1-!!", "hello", &code(r#"{"u":"ftp://x","t":"a"}"#), &code(r#"{"u":"http://x"}"#)] { assert_eq!(Server::from_code(bad), None); }
    }
}
