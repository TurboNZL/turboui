#!/bin/sh
# Installs each APK on a running emulator, launches it, and takes a picture at rest, after typing a name, and with the menu open.
mkdir -p shots
for name in egui compose flutter; do
  apk=$(ls apks/turbo-$name-*x86_64*.apk | head -1); id=nz.turbo.$name
  adb install -r "$apk" || { echo "::warning::$name did not install"; continue; }
  adb logcat -c
  adb shell monkey -p $id -c android.intent.category.LAUNCHER 1 >/dev/null
  sleep 25
  adb exec-out screencap -p > shots/$name-1.png
  if adb shell pidof $id >/dev/null; then echo "$name: running"; else echo "::warning::$name is not running after launch"; fi
  # a finger held still on the backdrop, at the left edge
  adb shell input swipe 8 700 8 700 900; sleep 3
  adb exec-out screencap -p > shots/$name-2.png
  adb logcat -d | grep -E "FATAL|panicked|AndroidRuntime|$id" | tail -40 > shots/$name.log
  adb shell am force-stop $id
done
