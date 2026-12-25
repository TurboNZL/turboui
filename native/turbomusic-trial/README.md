# TurboMusic, egui trial

Step 2 of TurboMusic's `docs/development/NATIVE_PLAN.md`: a throwaway-sized desktop app, so the owner can judge egui. Albums, Songs, Queue and Settings in a floating dock, a player bar, a full-screen player with lyrics, Liquid Glass in the dark. Nothing here is meant to be kept as it is.

- **Look:** copied from the Compose kit in turboengine (`modules/compose-kit`, `2096720`; the menu's motion from `0319855`). `assets/kit/looks.json` and `palettes.json` are the kit's own files, read by `src/kit.rs`. Do not retype their values; copy newer files over them.
- **Rules:** the library, the order of the queue and the ratings come from TurboMusic's `native/core` (`5dd17c4` in `Cargo.toml`).
- **Read only:** the app sends GET requests to the server and nothing else. No votes, plays or edits.
- **Lyrics:** `GET /api/lyrics`. The server asks lrclib.net with the artist, title, album and length, as it does for the web app. It keeps the answer in memory only: nothing is written to its disk or database.
- **Its own folders:** `~/.config`, `~/.local/share` and `~/.cache`, each under `turbomusic-egui-trial`. The access token from the pairing code is in `settings.json` there, readable by the user only. TurboMusic's own folders are never opened.
- **No updater.**

## Where things are
| File | What |
|---|---|
| `src/main.rs` | the window, when to redraw |
| `src/app.rs` | what the app knows and does: server, queue, playing |
| `src/ui.rs` | the pages, the sound sheet and menus; whatever opens closes what it would cover |
| `src/kit.rs`, `icons.rs`, `goo.rs` | the kit's parts in egui |
| `src/dock.rs` | the dock: the kit's `LiquidBottomTabs` and how its selection moves |
| `src/full.rs`, `mood.rs` | the full-screen player; its colours, taken from the cover |
| `src/lyrics.rs` | reading, asking for and keeping lyrics |
| `src/calm.rs` | less movement and more contrast, when the desktop asks for them |
| `src/glass.rs`, `glass.wgsl` | the glass: egui is drawn in layers, blurred and bent between them |
| `src/player.rs`, `decode.rs`, `resample.rs`, `eq.rs` | sound: MP3, M4A, Opus, OGG, FLAC, WAV; gapless, crossfade, ten bands |
| `src/store.rs` | the library's copy on this computer: SQLite, saved page by page with its cursor |
| `src/net.rs`, `covers.rs` | pairing code, library, streamed songs; covers, small ones kept on disk and asked for ahead |
| `src/wheel.rs` | how far a wheel step goes and how it eases |
| `src/times.rs` | how long loading took, and what came, for Settings > Loading times and `--times` |
| `src/media.rs` | media keys (MPRIS) |
| `src/demo.rs` | the built-in library; `scripts/demo.sh` makes its files |
| `src/shot.rs` | the app without a window, for pictures and repeatable tries |

## Building
Ubuntu packages: `libasound2-dev pkg-config cmake`. Then `cargo test --release`, `cargo build --release`, `scripts/deb.sh 0.1.1`.

    target/release/turbomusic-egui-trial --steps "wait 1; click 330,200; wait 1; png a.png; tree a.txt; say"

draws without a window. `--times` prints how long the start took. A push to `claude/turbomusic-desktop-trial` builds, tests and publishes a test build on this repository's releases.

## Measured
25 Dec 2026, all on one 8-core machine **with no graphics card and no sound card**: drawn in software (llvmpipe), made-up library of 500 albums, 5,000 songs and 8,000 votes, on a local server. Electron is the released TurboMusic 2026.12.162 with its own server part running, on the same display and the same library.

| | egui trial | Electron |
|---|---|---|
| Library on the screen | 0.26 s (0.58 s the first time, when it is fetched) | 0.72 s |
| Memory, album list open (PSS) | 239 MB, 1 process | 554 MB, 6 processes |
| Memory after scrolling | 260 MB | 732 MB |
| Memory while a song plays | 277 MB | not measured |
| The .deb | 10 MB | 111 MB |

The trial does far less than the real app, so part of the gap will close as it grows. Software drawing also adds memory a graphics card would not. Processor use is not compared: software drawing makes that meaningless.
The trial draws nothing while idle, and 4 pictures a second while a song plays.

### The full-screen player
25 Dec 2026, same machine, **still drawn in software**, at 907x573 points and 1.5x, with timed lyrics:

| | Pictures a second | One picture |
|---|---|---|
| Player open, a song plays | about 25 | 22 ms, slowest 31 to 40 ms |
| Player open, paused | 0 | |
| Less movement | 4 | |
| Player closed, a song plays | 4 | |

The app's own part of a picture is 0.1 to 0.2 ms; the rest is drawing, which here is the processor's work. At 1960x1100 points and 2x that is 121 ms a picture, so nothing here says how smooth it is on a graphics card. Blurred words are kept in a texture of their own and are redrawn only when they change.
Memory in a real X11 window with the demo library (PSS): 138 MB on the albums, 150 MB with the player open. That run had no lyrics on the screen.

### Starting with a large library
Same machine, a made-up library of 464,297 records (2,000 albums, 20,000 songs, about 40,000 votes, 400,000 plays) behind a link of 60 ms and 2.5 MB/s:

| | Trial 2 | Now |
|---|---|---|
| Albums on the screen, first start | 72.6 s | 1.0 s |
| Everything here, first start | 72.6 s | 71.5 s: the link sets this |
| Closed after 15 s, started again | all over again | 0.5 s, and it goes on where it was |
| Albums on the screen, later starts | 5.9 s | 0.6 s |
| Memory, later starts (PSS) | 2,943 MB | 546 MB |

Why it was slow: the copy was one large JSON file, written only when everything had arrived, and read and rebuilt whole, plays included, at every start. Plays are still saved, but not taken into the library, because nothing in the trial shows them. In the made-up library the albums come first; a server sends records in the order they last changed, so on a real one the first albums can take longer.

Scrolling through 2,000 different covers over the same link with nothing on disk, up to 80 wheel steps at ten a second: no picture had a cover missing.

A wheel step moves 120 points, as in Chromium 161 on the same machine (measured; one step in the trial under Weston: 120, four: 480).

## A library that never became whole
Trials 1 and 2 kept what they read in memory until the end. After one failed request they let go of it, went on from where they were, and saved the rest as if it were everything. Trial 3 took that copy over, so the songs before the failure never came. Now:
- A copy from an earlier build is shown at once and everything is read once more to fill its holes. Tried with 6,000 of 20,000 songs taken out of a copy: whole again after 6.2 s on a local server.
- Only an empty answer is the end. Records that cannot be read are counted and reported.
- An answer that goes silent is given up after 25 s and asked for again, in smaller parts.
- A server that was set up anew (its last change has a lower number than ours) is read from the start.
- While anything is missing the app says so, also after a failed request.
- Loading times compares the songs, albums and artists on the server with those here, and can read everything again.

Covers that fail are asked for again after 3 s, then 6, 12 and so on; before, only after 30 s and only if something else moved.

## A line across round buttons
egui 0.38.1's own fill of a box whose corners are as round as they can be sometimes lays parts of the shape over each other. See-through, that shows as a thin diagonal line. It depends on the place, the size and the scale. `kit::fill` draws these shapes instead, and a test looks for overlaps.

## Checked, and how
- **By test:** every format decodes to its exact length, jumps land on the exact sample, no gap between songs of one piece, crossfade, each equaliser band, a stream that is cut off and resumes, reading a library over a connection that breaks, is cut off or goes silent.
- **By script, without a window:** search, menus (also right-click and Shift+F10), dragging in the queue (its page and in the player) and Alt+arrows, the dock pressed, dragged and let go, lyrics that are timed, untimed, missing and instrumental, scrolling them by hand, jumping by click or Enter, narrow windows, less movement, more contrast, each thing that opens over another, the volume button by pointer and keyboard, the Songs page with 20,000 songs, a wrong pairing code, small and large windows, the names a screen reader gets.
- **In a real window here:** X11 (Xvfb) and Wayland (Weston), typing, Space, Ctrl+F, media keys over MPRIS, the full-screen player, Escape (X11), KDE's animation speed at Instant (its settings file, on X11).
- **By the owner, on Kubuntu:** the look, the sound on a real sound card, scrolling (smooth; the step was too short, which is changed since).
- **Not checked:** how smooth the dock and the full-screen player are on a real graphics card, the desktop portal's own reduced motion and contrast settings, lyrics that a real server found, KDE's scroll speed setting (the app follows the number of steps the desktop sends), a real screen reader (Orca), Cloudflare Access, the start with a real library.

## Known limits
- M4A is AAC-LC only; HE-AAC does not play.
- The song that plays is held in memory whole.
