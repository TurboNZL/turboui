//! The library that is built in, so that the app opens without a server. Its music and its covers are worked out by the app itself: nobody else's work is in it.

use serde_json::{Value, json};
use std::io::{self, Read, Seek, SeekFrom};
use symphonia::core::io::MediaSource;

const RATE: u32 = 44100;
struct Record { title: &'static str, artist: &'static str, date: &'static str, songs: &'static [&'static str] }
const RECORDS: [Record; 14] = [
    Record { title: "Every Format", artist: "Test Bench", date: "2026-12-01", songs: &["MP3", "M4A", "Opus", "OGG", "FLAC", "WAV"] },
    Record { title: "One Long Take", artist: "Test Bench", date: "2026-11-20", songs: &["Part one", "Part two", "Part three", "Part four"] },
    Record { title: "Harbour Lights", artist: "Marlow Quay", date: "2025-06-13", songs: &["Slipway", "Low Water", "Lantern Room", "Moorings", "Harbour Lights"] },
    Record { title: "Paper Satellites", artist: "Ines Okoro", date: "2024-09-27", songs: &["Launch Window", "Paper Satellites", "Apogee", "Static Garden"] },
    Record { title: "Slow Weather", artist: "Marlow Quay", date: "2021-02-05", songs: &["Barometer", "Slow Weather", "Clearing"] },
    Record { title: "Night Bus Home", artist: "Tavi & the Late Shift", date: "2023-11-10", songs: &["Stop Request", "Top Deck", "Night Bus Home", "Last One Off"] },
    Record { title: "Glasshouse", artist: "Ines Okoro", date: "2022-05-20", songs: &["Seedling", "Glasshouse", "Condensation"] },
    Record { title: "Copper Kites", artist: "Halden", date: "2020-08-14", songs: &["Tailwind", "Copper Kites", "Crosswind", "Reel It In"] },
    Record { title: "The Quiet Machine", artist: "Halden", date: "2026-03-06", songs: &["Idle", "The Quiet Machine", "Tolerance"] },
    Record { title: "Salt Roads", artist: "Dune Archive", date: "2019-04-26", songs: &["Caravan", "Salt Roads", "Mirage Season"] },
    Record { title: "Second Sunrise", artist: "Dune Archive", date: "2024-01-19", songs: &["Before Six", "Second Sunrise", "Warm Stone"] },
    Record { title: "Small Hours, Vol. 2", artist: "Tavi & the Late Shift", date: "2026-07-31", songs: &["Kettle", "Small Hours", "Fridge Hum", "Milk Float"] },
    Record { title: "Tidal Arithmetic", artist: "Orla Finch", date: "2025-10-03", songs: &["Remainder", "Tidal Arithmetic", "Carry the One"] },
    Record { title: "A Very Long Album Title That Has to Be Cut Off Somewhere", artist: "Orla Finch and the Extremely Patient Orchestra", date: "2018-12-07", songs: &["Overture", "Everything After the Overture"] },
];

/// The records a server would have sent.
pub fn records() -> Vec<Value> {
    let mut out = Vec::new();
    let mut put = |table: &str, id: String, data: Value| out.push(json!({ "table": table, "id": id, "updatedAt": 1, "deviceId": "demo", "deleted": false, "data": data }));
    let mut artists: Vec<&str> = Vec::new();
    let mut tracks = Vec::new();
    for (a, r) in RECORDS.iter().enumerate() {
        if !artists.contains(&r.artist) { artists.push(r.artist); put("artists", format!("artist-{}", artists.len() - 1), json!({ "name": r.artist, "image": null })); }
        let credits = json!([{ "artistId": format!("artist-{}", artists.iter().position(|x| *x == r.artist).unwrap_or(0)), "role": ["Lead artist"] }]);
        let ids: Vec<String> = (0..r.songs.len()).map(|s| format!("demo-{a}-{s}")).collect();
        put("albums", format!("album-{a}"), json!({ "title": r.title, "credits": credits, "genres": [], "cover": format!("demo-cover-{a}"), "coverPicked": true, "defaultReleaseId": format!("release-{a}") }));
        put("releases", format!("release-{a}"), json!({ "albumId": format!("album-{a}"), "title": "", "cover": null, "releaseDate": r.date, "trackIds": ids }));
        for (s, title) in r.songs.iter().enumerate() {
            put("tracks", ids[s].clone(), json!({ "title": title, "credits": credits, "genres": [], "albums": [{ "albumId": format!("album-{a}"), "order": s }], "syncWithAlbumCredits": true, "file": ids[s], "initialRating": null, "memories": 0, "spotifyUrl": null }));
        }
        tracks.extend(ids);
    }
    // votes, so that the core has ratings to work out
    let mut roll = 7u32;
    let mut dice = |n: usize| { roll = roll.wrapping_mul(1664525).wrapping_add(1013904223); (roll >> 8) as usize % n };
    let taste: Vec<usize> = tracks.iter().map(|_| dice(100)).collect();
    for v in 0..160 {
        let (a, b) = (dice(tracks.len()), dice(tracks.len()));
        if a == b { continue; }
        let winner = if taste[a] + dice(30) > taste[b] + dice(30) { a } else { b };
        put("votes", format!("vote-{v}"), json!({ "trackAId": tracks[a], "trackBId": tracks[b], "winnerId": tracks[winner], "isEqual": false, "timestamp": 1000 + v }));
    }
    out
}

/// Words made up for the demo: timed, untimed, a piece without singing, and songs nobody has the words of.
pub fn words(id: &str) -> crate::lyrics::Words {
    use crate::lyrics::{Words, read};
    const TIMED: [(&str, &str); 9] = [
        ("demo-0-0", "[00:00.40]This one is an MP3\n[00:03.20]It came through a very small door\n[00:06.40]And left the quiet parts behind\n[00:09.40]You will not miss them"),
        ("demo-0-1", "[00:00.40]M4A, tidy and thin\n[00:03.20]Folded like a map\n[00:06.20]It never folds back the same way\n[00:09.40]But it knows the road"),
        ("demo-0-2", "[00:00.40]Opus packs light\n[00:03.00]One coat, one song\n[00:06.00]Gone before the kettle\n[00:09.20]Has finished being wrong"),
        ("demo-0-3", "[00:00.40]Here comes the odd one\n[00:03.20]With the name of a cave\n[00:06.20]Nobody asked it to be free\n[00:09.20]It just behaved that way"),
        ("demo-0-4", "[00:00.40]Every grain of it\n[00:03.00]Nothing swept away\n[00:06.00]FLAC keeps the whole beach\n[00:09.00]And carries it all day"),
        ("demo-0-5", "[00:00.40]Plain as a plank\n[00:03.00]Heavy as one too\n[00:06.00]A wave is a wave is a wave\n[00:09.00]And this one is for you"),
        ("demo-2-0", "[00:06.00]Chain on the winch and the tide at the door\n[00:11.50]We painted her name where the old name was\n[00:17.00]Nobody said what the hurry was for\n[00:22.50]Nobody ever does\n[00:28.00]\n[00:35.00]Down the slipway\n[00:38.50]Slow as a yawn\n[00:42.00]Down the slipway\n[00:45.50]And the engine not on\n[00:51.00]Salt on the rope and a gull on the rail\n[00:56.50]You held the lamp though the morning had come\n[01:02.00]I knew every inch of the way she would sail\n[01:07.50]And you knew none\n[01:13.00]Down the slipway\n[01:16.50]Slow as a yawn"),
        ("demo-3-1", "[00:05.00]I folded the night into corners\n[00:10.00]And gave it a window or two\n[00:15.00]A stapled on dish for the whispers\n[00:20.00]A string leading back down to you\n[00:26.00]Paper satellites\n[00:29.50]Going round on a breath\n[00:33.00]Paper satellites\n[00:36.50]They have no idea how far there is left to go, and I have not had the heart to tell them\n[00:44.00]\n[00:52.00]You counted the ones that were falling\n[00:57.00]I counted the ones that were lit\n[01:02.00]We both got the same kind of number\n[01:07.00]We never did talk about it\n[01:13.00]Paper satellites\n[01:16.50]Going round on a breath\n[01:20.00]Paper satellites\n[01:24.00]Going round\n[01:28.00]Going round\n[01:32.00]Going round"),
        ("demo-5-2", "[00:03.00]Last one on and the heater is broken\n[00:08.00]Two seats back there's a man with a cake\n[00:13.00]He says it's for someone who said she'd be woken\n[00:18.00]He says it's her favourite mistake\n[00:24.00]Night bus home\n[00:27.00]All the lights are ours\n[00:30.50]Night bus home\n[00:33.50]Every stop is stars\n[00:38.00]Rain draws the town on the window in biro\n[00:43.00]Somebody's humming the end of a tune\n[00:48.00]The driver knows all of the words, and he won't show\n[00:53.00]That we should be there soon\n[00:59.00]Night bus home\n[01:02.00]All the lights are ours\n[01:05.50]Night bus home\n[01:08.50]Every stop is stars\n[01:14.00]Every stop is stars"),
    ];
    const PLAIN: &str = "We grew it from a cutting\nA splinter of July\nAnd stood it in the window\nTo argue with the sky\n\nGlasshouse, glasshouse\nEverything can see\nGlasshouse, glasshouse\nThe weather and me\n\nWe never threw a stone there\nWe never closed the door\nThe tomatoes knew our secrets\nAnd ripened all the more\n\nGlasshouse, glasshouse\nEverything can see\nGlasshouse, glasshouse\nThe weather and me";
    if let Some(t) = TIMED.iter().find(|t| t.0 == id) { return read(&json!({ "lyrics": { "synced": t.1 } })); }
    match id { "demo-6-1" => read(&json!({ "lyrics": { "plain": PLAIN } })), "demo-8-0" => Words::Instrumental, _ => Words::Missing }
}

fn parts(id: &str) -> Option<(usize, usize)> { let (a, s) = id.strip_prefix("demo-")?.split_once('-')?; Some((a.parse().ok()?, s.parse().ok()?)) }

const FORMATS: [&[u8]; 5] = [include_bytes!("../assets/demo-0.mp3"), include_bytes!("../assets/demo-1.m4a"), include_bytes!("../assets/demo-2.opus"), include_bytes!("../assets/demo-3.ogg"), include_bytes!("../assets/demo-4.flac")];
/// how long each song of "Every Format" is
pub const PIECE: f64 = 12.0;

pub fn song(id: &str) -> Result<Box<dyn MediaSource>, String> {
    let (a, s) = parts(id).ok_or("not in the demo")?;
    if a == 0 && s < FORMATS.len() { return Ok(Box::new(io::Cursor::new(FORMATS[s]))); }
    // the first two records are ONE piece of music each, cut into songs: a gap between them would be heard
    Ok(Box::new(match a {
        0 => Tune::new(1, s as f64 * PIECE, PIECE),
        1 => Tune::new(2, s as f64 * 40.0, 40.0),
        _ => Tune::new((a * 16 + s) as u32, 0.0, 75.0 + ((a * 7 + s * 13) % 50) as f64),
    }))
}

/// A WAV file that is worked out while it is read.
pub struct Tune { seed: u32, from: u64, frames: u64, head: [u8; 44], at: u64, whole: bool }
impl Tune {
    pub fn new(seed: u32, from: f64, seconds: f64) -> Tune {
        let frames = (seconds * RATE as f64) as u64;
        let mut head = [0; 44];
        let mut put = |i: usize, b: &[u8]| head[i..i + b.len()].copy_from_slice(b);
        let size = (frames * 4) as u32;
        put(0, b"RIFF"); put(4, &(size + 36).to_le_bytes()); put(8, b"WAVEfmt "); put(16, &16u32.to_le_bytes());
        put(20, &1u16.to_le_bytes()); put(22, &2u16.to_le_bytes()); put(24, &RATE.to_le_bytes()); put(28, &(RATE * 4).to_le_bytes()); put(32, &4u16.to_le_bytes()); put(34, &16u16.to_le_bytes());
        put(36, b"data"); put(40, &size.to_le_bytes());
        Tune { seed, from: (from * RATE as f64) as u64, frames, head, at: 0, whole: seed < 3 }
    }
    /// One frame of the music: a bass, a chord and a few plucked notes over it, chosen by the seed.
    pub fn frame(&self, n: u64) -> [f32; 2] {
        let t = (self.from + n) as f64 / RATE as f64;
        let hash = |x: u32| { let mut h = x.wrapping_add(self.seed.wrapping_mul(0x9E3779B9)); h ^= h >> 16; h = h.wrapping_mul(0x85EBCA6B); h ^= h >> 13; h = h.wrapping_mul(0xC2B2AE35); h ^ (h >> 16) };
        let beat = 0.30 + (hash(1) % 6) as f64 * 0.03;
        let root = 110.0 * 2f64.powf((hash(2) % 12) as f64 / 12.0);
        const SCALE: [i32; 5] = [0, 3, 5, 7, 10];
        const CHORDS: [[i32; 3]; 4] = [[0, 7, 15], [-4, 3, 12], [3, 10, 19], [-2, 5, 14]];
        let note = |semi: i32| root * 2f64.powf(semi as f64 / 12.0);
        let sine = |hz: f64| (std::f64::consts::TAU * (hz * t).fract()).sin();
        let bar = beat * 8.0;
        let chord = |i: u64| CHORDS[(hash(3) as u64 + i) as usize % 4];
        let (i, p) = ((t / bar) as u64, (t / bar).fract());
        // each chord swells and fades over the next, so the joins between bars are soft
        let pad = |c: [i32; 3]| c.iter().map(|&s| sine(note(s)) + 0.35 * sine(note(s) * 2.003)).sum::<f64>();
        let turn = ((p - 0.9) * 10.0).max(0.0);
        let mut mid = 0.085 * (pad(chord(i)) * (1.0 - turn) + pad(chord(i + 1)) * turn);
        mid += 0.16 * sine(note(chord(i)[0] - 12)) * (1.0 - turn) + 0.16 * sine(note(chord(i + 1)[0] - 12)) * turn;
        let mut side = 0.0;
        let step = (t / beat * 2.0) as u64;
        for back in 0..4u64.min(step + 1) {
            let k = (step - back) as u32;
            if hash(100 + k) % 5 < 2 { continue; }
            let age = t - (step - back) as f64 * beat / 2.0;
            let hz = note(24 + SCALE[hash(500 + k) as usize % 5] + if hash(900 + k) % 4 == 0 { 12 } else { 0 });
            let v = 0.13 * (-age * 5.0).exp() * (age * 400.0).min(1.0) * (std::f64::consts::TAU * hz * age).sin();
            let pan = (hash(1300 + k) % 100) as f64 / 100.0 - 0.5;
            mid += v; side += v * pan;
        }
        let ends = if self.whole { 1.0 } else { (n as f64 / RATE as f64 / 0.4).min((self.frames - n) as f64 / RATE as f64 / 2.5).min(1.0) };
        [((mid + side) * ends) as f32, ((mid - side) * ends) as f32]
    }
}
impl Read for Tune {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let mut n = 0;
        while n < out.len() && self.at < 44 + self.frames * 4 {
            if self.at < 44 { out[n] = self.head[self.at as usize]; n += 1; self.at += 1; continue; }
            let (i, skip) = ((self.at - 44) / 4, (self.at - 44) as usize % 4);
            let [l, r] = self.frame(i).map(|x| ((x * 32767.0) as i16).to_le_bytes());
            let bytes = [l[0], l[1], r[0], r[1]];
            let take = (4 - skip).min(out.len() - n);
            out[n..n + take].copy_from_slice(&bytes[skip..skip + take]);
            n += take;
            self.at += take as u64;
        }
        Ok(n)
    }
}
impl Seek for Tune {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let at = match to { SeekFrom::Start(n) => n as i64, SeekFrom::End(n) => (44 + self.frames * 4) as i64 + n, SeekFrom::Current(n) => self.at as i64 + n };
        if at < 0 { return Err(io::ErrorKind::InvalidInput.into()); }
        self.at = at as u64;
        Ok(self.at)
    }
}
impl MediaSource for Tune { fn is_seekable(&self) -> bool { true } fn byte_len(&self) -> Option<u64> { Some(44 + self.frames * 4) } }

/// A cover: a few shapes over a slope of two colours.
pub fn cover(id: &str, side: usize) -> Option<Vec<u8>> {
    let a: u32 = id.strip_prefix("demo-cover-")?.parse().ok()?;
    let hash = |x: u32| { let mut h = (x + a * 97).wrapping_mul(0x9E3779B9); h ^= h >> 15; h = h.wrapping_mul(0x85EBCA6B); h ^ (h >> 13) };
    let hue = |h: f32, light: f32, much: f32| { let f = |n: f32| { let k = (n + h * 12.0) % 12.0; light - much * light.min(1.0 - light) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0) }; [f(0.0), f(8.0), f(4.0)] };
    let base = (a as f32 * 0.381966).fract();
    let (one, two, three) = (hue(base, 0.42, 0.75), hue((base + 0.13).fract(), 0.20, 0.7), hue((base + 0.52).fract(), 0.66, 0.85));
    let mut out = Vec::with_capacity(side * side * 4);
    for y in 0..side { for x in 0..side {
        let (u, v) = (x as f32 / side as f32, y as f32 / side as f32);
        let mix = |a: [f32; 3], b: [f32; 3], t: f32| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0.0, 1.0));
        let mut c: [f32; 3] = mix(one, two, (u * 0.4 + v * 0.8).clamp(0.0, 1.0));
        for s in 0..3 {
            let (cx, cy, r) = ((hash(s * 9 + 1) % 100) as f32 / 100.0, (hash(s * 9 + 2) % 100) as f32 / 100.0, 0.12 + (hash(s * 9 + 3) % 30) as f32 / 100.0);
            let d = match (a + s) % 3 { 0 => (u - cx).hypot(v - cy) - r, 1 => ((u - cx).hypot(v - cy) - r).abs() - 0.03, _ => ((u - v * 0.6 - cx + 0.3) * 0.86).abs() - r * 0.25 };
            c = mix(c, if s == 1 { [1.0; 3] } else { three }, (0.5 - d * side as f32 * 0.5).clamp(0.0, 1.0) * if s == 1 { 0.28 } else { 0.8 });
        }
        out.extend(c.map(|x| (x.clamp(0.0, 1.0) * 255.0) as u8));
        out.push(255);
    } }
    Some(out)
}

#[cfg(test)]
mod test {
    use super::*;
    /// `cargo test write_demo -- --ignored`, then `scripts/demo.sh` makes the files in `assets/` from these.
    #[test]
    #[ignore]
    fn write_demo() {
        std::fs::create_dir_all("out").unwrap();
        for i in 0..5 { let mut b = Vec::new(); Tune::new(1, i as f64 * PIECE, PIECE).read_to_end(&mut b).unwrap(); std::fs::write(format!("out/piece-{i}.wav"), b).unwrap(); }
    }
    #[test]
    fn the_demo_is_a_library() {
        let lib = crate::demo::records();
        assert!(lib.len() > 100);
        for a in 0..RECORDS.len() { assert_eq!(cover(&format!("demo-cover-{a}"), 16).unwrap().len(), 16 * 16 * 4); }
    }
}
