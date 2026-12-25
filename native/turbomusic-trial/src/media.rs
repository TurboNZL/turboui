//! The media keys and the desktop's own player panel (MPRIS on Linux).
use crate::{app::App, player::Heard};
use souvlaki::{MediaControlEvent as Ev, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig, SeekDirection};
use std::time::Duration;

type Told = (String, bool, bool, u64, i64);
pub struct Media { controls: MediaControls, song: Option<(String, u64, Option<String>)>, told: Option<Told>, volume: f32 }

impl Media {
    pub fn new(send: impl Fn(Ev) + Send + 'static) -> Option<Media> {
        let mut controls = MediaControls::new(PlatformConfig { display_name: "TurboMusic (egui trial)", dbus_name: "turbomusic_egui_trial", hwnd: None }).map_err(|e| eprintln!("media keys: {e:?}")).ok()?;
        controls.attach(send).map_err(|e| eprintln!("media keys: {e:?}")).ok()?;
        Some(Media { controls, song: None, told: None, volume: -1.0 })
    }
    pub fn tell(&mut self, app: &App, h: &Heard) {
        let Some(t) = app.current() else { return };
        let long = h.length as u64;
        let cover = t.cover.as_deref().and_then(|c| app.covers.file(c)).map(|f| format!("file://{}", f.display()));
        let song = (t.id.clone(), long, cover);
        if self.song.as_ref() != Some(&song) {
            let _ = self.controls.set_metadata(MediaMetadata { title: Some(&t.title), artist: Some(&t.artist_name), album: t.album_title.as_deref(), cover_url: song.2.as_deref(), duration: (long > 0).then(|| Duration::from_secs_f64(h.length)) });
            self.song = Some(song);
        }
        // the panel counts by itself: it only has to hear of jumps
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
        let base = if app.playing() { ((now - h.pos) / 1.5).round() as i64 } else { (h.pos * 2.0) as i64 };
        let told = (t.id.clone(), app.playing(), app.over, long, base);
        let same = self.told.as_ref().is_some_and(|o| (&o.0, o.1, o.2, o.3) == (&told.0, told.1, told.2, told.3) && (o.4 - told.4).abs() <= 1);
        if !same {
            let at = Some(MediaPosition(Duration::from_secs_f64(h.pos.max(0.0))));
            let _ = self.controls.set_playback(if app.over { MediaPlayback::Stopped } else if app.playing() { MediaPlayback::Playing { progress: at } } else { MediaPlayback::Paused { progress: at } });
            self.told = Some(told);
        }
        #[cfg(target_os = "linux")]
        if self.volume != app.set.volume { self.volume = app.set.volume; let _ = self.controls.set_volume(self.volume as f64); }
    }
}
/// Answers true when the window should come to the front, None when the app should close.
pub fn obey(app: &mut App, e: Ev) -> Option<bool> {
    let by = |app: &mut App, d: SeekDirection, s: f64| { let p = app.player.heard().pos; app.seek(if d == SeekDirection::Forward { p + s } else { p - s }); };
    match e {
        Ev::Play => if !app.playing() { app.toggle() },
        Ev::Pause | Ev::Stop => if app.playing() { app.toggle() },
        Ev::Toggle => app.toggle(),
        Ev::Next => app.skip(),
        Ev::Previous => app.back(),
        Ev::Seek(d) => by(app, d, 10.0),
        Ev::SeekBy(d, t) => by(app, d, t.as_secs_f64()),
        Ev::SetPosition(p) => app.seek(p.0.as_secs_f64()),
        Ev::SetVolume(v) => app.volume(v.clamp(0.0, 1.0) as f32),
        Ev::Raise => return Some(true),
        Ev::Quit => return None,
        _ => {}
    }
    Some(false)
}
