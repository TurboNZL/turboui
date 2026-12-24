# Native app experiments: what has been tested

Record as of 2026-12-24. Code is on branch `claude/turbo-native`, folder `native/`; `main` is untouched.

## What we are looking for
A language and framework set that is easy to iterate on, easy to move off if something better turns up, fast and light, feels
nice on every platform, and keeps parity. Web code can be the starting draft. Visual appeal and speed are judged by hand by the
owner; Claude reports the developer side (effort, workarounds, frustrations).

## Tried
| What | Where | Result |
|---|---|---|
| Blood, a terminal effects demo | not in this repo | Ran cleanly. A first look at the language only. |
| Web draft (WebGPU, our glass) | `web/` | The starting point the native versions copy. |
| Round one: egui, Slint, GPUI, Blood on one shared Rust core | `core/`, `egui/`, `slint/`, `gpui/`, `blood/`, `ffi/` | Linux only. Painters draw what the core says. |
| Round two: egui, Compose Multiplatform, Flutter, own widgets | `round2/` | Linux and Android. No shared code between them beyond colour data. |

Looks compared: our glass, the liquid glass kit's glass (round one only), M3 Expressive.

## Verdicts (owner, by hand)
| Toolkit | Said |
|---|---|
| egui | Round one: "seems best". |
| Slint | Round one: "was good". Dropped after that. It is not only GPL: there is also a royalty-free licence with attribution. |
| GPUI | Round one: "a really weird offness to it". |
| Blood | Round one: text cursor everywhere, limited. "Maybe later if it gets more mature." |
| Compose | Round two: "amazing startup speed on mobile but not great on desktop"; window not centred. |
| Flutter | Round two: "wasn't bad but it switches fonts really slowly", which seems a bad omen. |

On direction: splitting by platform may be worth it "if we can keep the code out of the painters for the most part".

## Developer side
| | Round one (painter on the shared core) | Round two (own widgets) |
|---|---|---|
| egui | 219 lines, compiled first time, our shader plugs in | No Material or glass widgets; own window, touch, long-press and keyboard code; hand-made APK wrapper. Android typing doubtful. |
| Compose | not tried | Least work for the most: real M3 Expressive, glass as a Skia/AGSL shader. Needed Android SDK 37.2. `awaitFirstDown` ignores the right mouse button. |
| Flutter | not tried | Easy to write. Material library has no Expressive components, so that look is plain Material 3. |
| Slint | 171 lines, one name clash in generated code, glass passed in as a picture | dropped |
| GPUI | 235 lines, no shader hook (glass as a picture), missing system packages | dropped |
| Blood | By far the most: little documentation, a C interface to the core, a patch for right-click and the X11 pointer, a newer `pkg/ui` than the release, native build only in CI | dropped |

## Round three: the core test (`round3/`)

One Rust core behind Jetpack Compose on Android and egui on Linux, with the custom motion put back (card entrance, menu
pop, sliding row highlight and swatch ring, press squeeze). State, actions, labels, colours and motion timing are all in
the core; the painters only draw and report.

| Part | Lines of code (no blanks, comments or tests) |
|---|---|
| Core | 325 |
| Compose painter (`Painter.kt`, `MainActivity.kt`) | 280 |
| Compose glass shader and backdrop | 104 |
| egui painter (`ui.rs`) | 205 |
| egui window, GPU and glass (`main.rs`) | 197 |
| Rust to Kotlin (`jni/` + `Core.kt`) | 39 + 52 |

Developer side:
- The Rust to Kotlin link was small and worked first time: four functions, written by hand. State crosses as JSON,
  motion as an array of floats. It is all positional numbers (action codes, array places) kept in step by hand on both
  sides; a real app should generate them.
- Every action returns the whole snapshot as JSON and Kotlin parses it again, including on each step of a slider drag.
  Fine at this size; a large state would need it split or diffed.
- The core is one per process and outlives the Android activity, so reopening had to clear "quit" (`Action::Started`).
- The painters are not trivial: placing animated things (highlight, menu origin) is written once per painter.

Owner's measurement of round two on desktop (KDE system monitor, idle): egui 37.0 MiB and 1.8% CPU, Compose 267.2 MiB
and 1.5% CPU. For desktop the owner would pick egui.

Core test builds: release `native-core-test-1`. APK 2.3 MB (arm64), Linux 17.5 MB. CI checked behaviour, not how the
motion feels; the owner has not judged it yet.

## Sizes
| | Round one, Linux | Round two, Linux | Round two, Android arm64 |
|---|---|---|---|
| egui | 15.5 MB | 17.5 MB | 12.8 MB |
| Slint | 31 MB | | |
| GPUI | 41 MB | | |
| Blood | 1.4 MB + 6.7 MB core + 9.7 MB wgpu | | |
| Compose | | 137 MB, includes Java | 1.9 MB |
| Flutter | | 24 MB | 17 MB |

## What these tests do not show
- **Fluidity.** Round one had the core animate everything. Round two dropped most custom motion: card entrance, menu pop,
  sliding row highlight and swatch ring, press squeeze. What moves is the backdrop and whatever each toolkit's widgets do
  themselves (egui also keeps the light on the card's rim). Do not judge animation from round two.
- **Frame times**, on any real graphics card. CI has none, so no number from a screenshot means anything.
- **Startup time and memory**, measured. Only the owner's impression above.
- Wayland, high-DPI, screen readers, serious text input.
- Flutter on Android in CI: the emulator died as the app started, cause unknown.
- Flutter's slow font switch: not investigated. A likely cause is `MaterialApp` cross-fading themes and text styles
  (`themeAnimationDuration`), which would be our code rather than Flutter's speed. Unconfirmed.

## Not yet tried
- Rust against Blood for the core, using TurboMusic's rating and queue rules as the real workload.
- SwiftUI on Apple platforms; Dioxus Native.

## Getting the builds
GitHub Actions: `native.yml` (round one), `native-round2.yml` and `native-core.yml`. Each run uploads programs, APKs and screenshots; GitHub
deletes them after a while, so re-run the workflow if they are gone. `round2/test-signing.keystore` is a throwaway key for
these test apps only.
