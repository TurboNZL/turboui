#!/bin/sh
# screenshot.sh <out-prefix> <program>: the same real-mouse script for every app under Xvfb, with a picture after each step:
# 1 "Click me" twice, 2 right-click for the menu, 3 menu "Clear / real glass", 4 "Kit glass". Then menu "Quit" must end it.
set -u
out=$1; bin=$2
export DISPLAY=:93; unset WAYLAND_DISPLAY
Xvfb :93 -screen 0 900x600x24 >/dev/null 2>&1 & server=$!
sleep 1
"$bin" >"$out.log" 2>&1 & app=$!
sleep 6
xdotool mousemove 313 198 click 1; sleep 0.5; xdotool click 1; sleep 1; import -window root "$out-1.png"
xdotool mousemove 560 420 click 3; sleep 2; import -window root "$out-2.png"
xdotool mousemove 600 488 click 1; sleep 2; import -window root "$out-3.png"
xdotool mousemove 450 148 click 1; sleep 2; import -window root "$out-4.png"
xdotool mousemove 560 250 click 3; sleep 2; xdotool mousemove 600 466 click 1; sleep 2
if kill -0 "$app" 2>/dev/null; then quit=1; echo "did not quit from the menu"; kill "$app"; else quit=0; echo "quit from the menu"; fi
kill "$server"; wait
cat "$out.log"
exit $quit
