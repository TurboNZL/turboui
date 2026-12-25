//! One song's sound: any of the formats TurboMusic keeps (MP3, M4A, Opus, OGG, FLAC, WAV) as stereo frames, cut exactly where the music starts and ends.

use std::io::{Read, Seek, SeekFrom};
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Time, TimeBase};

pub type Frame = [f32; 2];

pub struct Decoder {
    format: Box<dyn FormatReader>,
    codec: Box<dyn AudioDecoder>,
    track: u32,
    base: TimeBase,
    pub rate: u32,
    /// in seconds; 0 = the file does not say
    pub length: f64,
    /// where the music starts in the file's own time, and where it stops: what M4A keeps in its edit list
    from: i64,
    until: Option<i64>,
    /// frames before this one are thrown away (after a seek the file starts a little early)
    want: i64,
    samples: Vec<f32>,
    ended: bool,
    opus: bool,
}

fn codecs() -> CodecRegistry {
    let mut r = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut r);
    r.register_audio_decoder::<symphonia_adapter_libopus::OpusDecoder>();
    r
}

impl Decoder {
    pub fn open(mut source: Box<dyn MediaSource>) -> Result<Decoder, String> {
        let edit = edit_list(&mut source);
        source.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
        let stream = MediaSourceStream::new(source, Default::default());
        let format = symphonia::default::get_probe()
            .probe(&Hint::new(), stream, FormatOptions::default(), MetadataOptions::default())
            .map_err(|e| format!("not a sound file this app knows ({e})"))?;
        let track = format.default_track(TrackType::Audio).ok_or("no sound in this file")?;
        let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or("no sound in this file")?;
        let codec = codecs().make_audio_decoder(params, &AudioDecoderOptions::default().gapless(true)).map_err(|e| e.to_string())?;
        let rate = params.sample_rate.ok_or("the file does not say its sample rate")?;
        let base = track.time_base.or(TimeBase::try_from_recip(rate)).ok_or("no time base")?;
        let id = track.id;
        // Opus counts the samples the encoder put before the music as part of the length
        let opus = params.codec == symphonia::core::codecs::audio::well_known::CODEC_ID_OPUS;
        let before = if opus { track.delay.unwrap_or(0) as f64 / 48000.0 } else { 0.0 };
        let duration = track.duration;
        let from = (edit.map_or(before, |e| e.0) * rate as f64).round() as i64;
        let length = edit.map(|e| e.1).or_else(|| duration.and_then(|d| base.calc_duration(d)).map(|t| t.as_secs_f64() - before)).unwrap_or(0.0);
        let mp4 = format.format_info().short_name == "isomp4";
        let until = (edit.is_some() || mp4 && length > 0.0).then(|| from + (length * rate as f64).round() as i64);
        Ok(Decoder { format, codec, track: id, base, rate, length, from, until, want: from, samples: Vec::new(), ended: false, opus })
    }

    /// The next piece, added to `out`. False when the song is over.
    pub fn next(&mut self, out: &mut impl Extend<Frame>) -> Result<bool, String> {
        // the M4A reader cannot go back once it has read past its last packet, so it is never asked to
        if self.ended { return Ok(false); }
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) => return Ok(false),
                // a file that was cut off ends where it ends
                Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(false),
                Err(e) => return Err(e.to_string()),
            };
            if packet.track_id != self.track { continue; }
            let at = (self.base.calc_time_saturating(packet.pts).as_secs_f64() * self.rate as f64).round() as i64;
            let (trim, long) = (packet.trim_start.get() as i64, packet.dur.get() as i64);
            let buffer = match self.codec.decode(&packet) {
                Ok(b) => b,
                Err(Error::DecodeError(_)) => continue,
                Err(e) => return Err(e.to_string()),
            };
            let (n, rate) = (buffer.num_planes(), buffer.spec().rate());
            if n == 0 || buffer.is_empty() { continue; }
            // an AAC file can say one rate and hold another
            if rate != self.rate { return Err(format!("the sample rate changes inside the file ({} to {rate})", self.rate)); }
            buffer.copy_to_vec_interleaved(&mut self.samples);
            let frames = (self.samples.len() / n) as i64;
            // the Opus decoder drops the lead-in by itself, so its first piece is shorter than its packet
            let first = at + if self.opus { (long - frames).max(0) } else { trim };
            let skip = (self.want - first).clamp(0, frames);
            let stop = self.until.map_or(frames, |u| (u - first).clamp(skip, frames));
            if self.until.is_some_and(|u| first + frames >= u) { self.ended = true; }
            if stop > skip {
                out.extend(self.samples[skip as usize * n..stop as usize * n].chunks_exact(n).map(|s| match n {
                    1 => [s[0], s[0]],
                    2 => [s[0], s[1]],
                    // the middle goes to both sides
                    _ => [(s[0] + 0.7 * s[2]) * 0.6, (s[1] + 0.7 * s[2]) * 0.6],
                }));
                return Ok(true);
            }
            if self.ended { return Ok(false); }
        }
    }

    /// To exactly `at` seconds.
    pub fn seek(&mut self, at: f64) -> Result<(), String> {
        let want = self.from + (at.max(0.0) * self.rate as f64).round() as i64;
        // Opus needs 80 ms to settle
        let start = if self.opus { (want - self.rate as i64 * 2 / 25).max(0) } else { want };
        let time = Time::try_from_secs_f64(start as f64 / self.rate as f64).ok_or("bad time")?;
        self.format.seek(SeekMode::Accurate, SeekTo::Time { time, track_id: Some(self.track) }).map_err(|e| e.to_string())?;
        self.codec.reset();
        self.want = want;
        self.ended = false;
        Ok(())
    }
}

/// M4A only: AAC starts with about 2,000 empty samples and ends with some, which would be heard as a gap between two songs. The file says how many in its
/// edit list (`moov/trak/edts/elst`), which the library that reads the file skips. (start, length) in seconds.
fn edit_list(f: &mut (impl Read + Seek + ?Sized)) -> Option<(f64, f64)> {
    let mut head = [0u8; 8];
    f.read_exact(&mut head).ok()?;
    if &head[4..] != b"ftyp" { return None; }
    let mut at = 0u64;
    let moov = loop {
        f.seek(SeekFrom::Start(at)).ok()?;
        let mut h = [0u8; 16];
        f.read_exact(&mut h).ok()?;
        let small = u32::from_be_bytes(h[..4].try_into().ok()?) as u64;
        let (head, size) = if small == 1 { (16, u64::from_be_bytes(h[8..].try_into().ok()?)) } else { (8, small) };
        if size < head { return None; }
        if &h[4..8] == b"moov" {
            if size > 64 << 20 { return None; }
            let mut body = vec![0; (size - head) as usize];
            f.seek(SeekFrom::Start(at + head)).ok()?;
            f.read_exact(&mut body).ok()?;
            break body;
        }
        at = at.checked_add(size)?;
    };
    fn find<'a>(mut b: &'a [u8], name: &[u8; 4]) -> Option<&'a [u8]> {
        while b.len() >= 8 {
            let size = u32::from_be_bytes(b[..4].try_into().ok()?) as usize;
            if size < 8 || size > b.len() { return None; }
            if &b[4..8] == name { return Some(&b[8..size]); }
            b = &b[size..];
        }
        None
    }
    let u32_at = |b: &[u8], i: usize| Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?));
    // both headers keep the time scale after two dates, which are longer in version 1
    let scale = |b: &[u8]| u32_at(b, if b.first() == Some(&1) { 20 } else { 12 }).filter(|s| *s > 0).map(f64::from);
    let trak = find(&moov, b"trak")?;
    let movie = scale(find(&moov, b"mvhd")?)?;
    let mdhd = find(find(trak, b"mdia")?, b"mdhd")?;
    let media = scale(mdhd)?;
    let e = find(find(trak, b"edts")?, b"elst")?;
    // one entry that plays the file from a point on; anything else is a real edit, which music files do not have
    if e.first() != Some(&0) || u32_at(e, 4)? != 1 { return None; }
    let (long, start) = (u32_at(e, 8)?, u32_at(e, 12)? as i32);
    if long == 0 || start < 0 { return None; }
    let (start, long) = (start as f64 / media, long as f64 / movie);
    // the edit list often counts in milliseconds; the track's own length counts in samples
    let exact = u32_at(mdhd, 16).filter(|_| mdhd.first() == Some(&0)).map(|d| d as f64 / media - start).filter(|d| (d - long).abs() < 0.0015);
    Some((start, exact.unwrap_or(long)))
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::demo;

    pub fn all(d: &mut Decoder) -> Vec<Frame> { let mut out = Vec::new(); while d.next(&mut out).unwrap() {} out }

    /// How alike two sounds are when one is moved by `lag` samples: 1 = the same.
    fn alike(a: &[Frame], b: &[Frame], lag: i64) -> f64 {
        let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
        for i in 5000..a.len().min(b.len()) - 5000 { let (x, y) = (a[i][0] as f64, b[(i as i64 + lag) as usize][0] as f64); ab += x * y; aa += x * x; bb += y * y; }
        ab / (aa * bb).sqrt()
    }

    #[test]
    fn every_format_is_cut_exactly() {
        for i in 0..6 {
            let mut d = Decoder::open(demo::song(&format!("demo-0-{i}")).unwrap()).unwrap();
            let got = all(&mut d);
            assert_eq!(got.len() as f64, demo::PIECE * d.rate as f64, "length of song {i}");
            assert!((d.length - demo::PIECE).abs() < 0.001, "song {i} says {} s", d.length);
            let tune = demo::Tune::new(1, i as f64 * demo::PIECE, demo::PIECE);
            let mut want: Vec<Frame> = (0..(demo::PIECE * 44100.0) as u64).map(|n| tune.frame(n)).collect();
            if d.rate != 44100 { let mut out = std::collections::VecDeque::new(); let mut rs = crate::resample::Resampler::new(44100, d.rate); rs.push(want.into_iter(), &mut out); rs.end(&mut out); want = out.into(); }
            let best = (-40..=40).max_by(|a, b| alike(&got, &want, *a).total_cmp(&alike(&got, &want, *b))).unwrap();
            println!("song {i}: {} Hz, best at {best}, alike {:.4}", d.rate, alike(&got, &want, 0));
            assert!(best.abs() <= 1 && alike(&got, &want, 0) > 0.97, "song {i} starts {best} samples off");
        }
    }

    #[test]
    fn a_jump_lands_on_the_sample() {
        for i in 0..6 {
            let mut d = Decoder::open(demo::song(&format!("demo-0-{i}")).unwrap()).unwrap();
            let whole = all(&mut d);
            for at in [7.3, 0.0, 2.01, 11.9] {
                d.seek(at).unwrap();
                let part = all(&mut d);
                let from = (at * d.rate as f64).round() as usize;
                assert_eq!(part.len(), whole.len() - from, "song {i} from {at}");
                // lossy formats need a moment to settle
                let off = part.iter().zip(&whole[from..]).skip(4000).map(|(a, b)| (a[0] - b[0]).abs()).fold(0.0, f32::max);
                assert!(off < 0.01, "song {i} from {at}: off by {off}");
            }
        }
    }

    #[test]
    fn what_is_not_music_is_refused() {
        for junk in [vec![], vec![0; 5000], b"<!doctype html><html>sign in</html>".to_vec()] { assert!(Decoder::open(Box::new(std::io::Cursor::new(junk))).is_err()); }
    }
}
