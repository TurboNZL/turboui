#!/bin/sh
# emulator-shots.sh <apk>: installs on a running emulator, then pictures at rest, after a click, after adding a name, with the menu, after a menu pick and in the other look.
mkdir -p shots
id=nz.turbo.coretest
adb install -r "$1" || exit 1
adb logcat -c
adb shell monkey -p $id -c android.intent.category.LAUNCHER 1 >/dev/null
sleep 25
adb exec-out screencap -p > shots/1-launch.png
# "Click me"; then a name typed into the field and sent with Enter (a string crossing into Rust and back)
adb shell input tap 191 539; sleep 3
adb exec-out screencap -p > shots/2-click.png
adb shell input tap 450 1078; sleep 3; adb shell input text MyPi; sleep 2; adb shell input keyevent 66; sleep 2
adb shell input keyevent 111; sleep 3
adb exec-out screencap -p > shots/3-added.png
# a finger held still on the backdrop, at the left edge; then "Light / dark" from the menu
adb shell input swipe 8 1200 8 1200 900; sleep 3
adb exec-out screencap -p > shots/4-menu.png
adb shell input tap 140 1537; sleep 3
adb exec-out screencap -p > shots/5-light.png
# the other look
adb shell input tap 772 391; sleep 3
adb exec-out screencap -p > shots/6-expressive.png
adb logcat -d | grep -E "FATAL|panicked|AndroidRuntime|UnsatisfiedLink|$id" | tail -40 > shots/logcat.txt
adb shell pidof $id >/dev/null || { echo "not running"; cat shots/logcat.txt; exit 1; }
