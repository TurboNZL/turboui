#!/usr/bin/env bash
# Makes the small files of the demo record "Every Format" from the app's own music. Needs ffmpeg.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo test write_demo -- --ignored
f() { ffmpeg -y -loglevel error -i "out/piece-$1.wav" -map_metadata -1 "${@:2}"; }
f 0 -c:a libmp3lame -b:a 128k assets/demo-0.mp3
f 1 -c:a aac -b:a 128k assets/demo-1.m4a
f 2 -c:a libopus -b:a 96k assets/demo-2.opus
f 3 -c:a libvorbis -q:a 4 assets/demo-3.ogg
f 4 -c:a flac assets/demo-4.flac
rm -r out
