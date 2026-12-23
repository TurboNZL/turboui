# Developer notes (Claude's side of the comparison)

Speed and looks are judged by running the apps. This is the other half: what each was like to build. One sitting each, on top of
a shared core, so these measure writing a painter, not writing an app. First-hand and small-sample.

| | Lines (painter) | Fixes before it compiled | Workarounds | What grated |
|---|---|---|---|---|
| egui | 219 | 0 | none for this page | nothing yet; it was also the only one where our shader just plugs in |
| GPUI | 235 (includes screenshot harness) | 1, plus missing system packages | no shader hook, so glass is read back and shown as a picture; old pictures must be handed back by hand | heavy build; live window can't be screenshotted in our sandbox |
| Slint | 171 (Rust + markup) | 1 (generated code took the name `Item`) | same picture trick | two languages and a generated layer between them |
| Blood | 218 + 131 for a C interface to the core | about 8 errors over several rounds | copied the app run loop to upload pictures and set the pointer; absolute positions faked with padded layers; patched its Linux host for right-click and the X11 pointer | little documentation, so I read its source; `$` in strings is special; native build fails on this machine, so only CI can prove it |

What only CI showed for Blood: the released `pkg/ui` was too old for the code, so the build pins a later commit; my patch landed
in a block the single-file build skips. Each try costs about 20 minutes. It also blends see-through fills differently, so its
translucent buttons look paler than the other three.

Release sizes (Linux x86-64): egui 15.5 MB, Slint 31 MB, GPUI 41 MB, Blood 1.4 MB plus the 6.7 MB core and 9.7 MB wgpu library.

For moving an app between languages: the core is about 1,100 lines of Rust (state, layout, motion, glass), so each painter is
roughly a fifth of that. Swapping a painter is cheap. Swapping the core is not.

Still unknown: real-GPU frame times, how the motion feels, Wayland, high-DPI, and anything involving text input or screen readers.

## Round two: own widgets, Linux and Android (`round2/`)

| | What it was like | Lines | Android APK | Linux |
|---|---|---|---|---|
| Compose | One compile error on desktop. Android wanted SDK 37.2. Real M3 Expressive components; our glass runs as a Skia / AGSL shader. One real bug: `awaitFirstDown` ignores the right mouse button. | about 520 Kotlin | 1.9 MB | 137 MB (bundles Java) |
| Flutter | Easy to write, one small round of errors. No Expressive components in its Material library. Emulator dies when it starts, unexplained. | about 460 Dart and GLSL | 17 MB | 24 MB |
| egui | Built first time on Linux, but has no Material or glass widgets, and needs its own window, touch, long-press and keyboard code, plus a hand-made APK wrapper. Android text entry is doubtful. | about 530 Rust | 12.8 MB | 17.5 MB |
