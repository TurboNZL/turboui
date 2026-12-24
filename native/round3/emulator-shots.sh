#!/bin/sh
# emulator-shots.sh <apk>: installs on a running emulator, then pictures at rest, after adding a name, and with the menu open.
mkdir -p shots
id=nz.turbo.coretest
adb install -r "$1" || exit 1
adb logcat -c
adb shell monkey -p $id -c android.intent.category.LAUNCHER 1 >/dev/null
sleep 25
adb exec-out screencap -p > shots/1-launch.png
# the "Click me" button, then a finger held still on the backdrop at the left edge
adb shell input tap 170 455; sleep 3
adb exec-out screencap -p > shots/2-click.png
adb shell input swipe 8 1200 8 1200 900; sleep 3
adb exec-out screencap -p > shots/3-menu.png
adb logcat -d | grep -E "FATAL|panicked|AndroidRuntime|UnsatisfiedLink|$id" | tail -40 > shots/logcat.txt
adb shell pidof $id >/dev/null || { echo "not running"; cat shots/logcat.txt; exit 1; }
