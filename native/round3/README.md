# Round three: the core test

One Rust core (`core/`) holds the state, what each action does, every label and colour, and how things move.
Two painters draw it with their own widgets: egui on Linux (`egui/`) and Jetpack Compose on Android (`android/`).
Between Rust and Kotlin there is `jni/` and `android/src/main/kotlin/turbo/Core.kt`; data crosses as JSON and an array of floats.

```
cargo test -p turbo-app                      # behaviour of the core
cargo run --release -p turbo-core-egui       # the Linux program
```

The APK is built in GitHub Actions (`.github/workflows/native-core.yml`), which is also where it is run on an emulator.
