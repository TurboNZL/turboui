#!/bin/sh
# screenshot.sh <out-prefix> <program> [menu-x menu-y]: runs the program under Xvfb, shoots it, right-clicks, shoots again.
set -u
out=$1; bin=$2; x=${3:-560}; y=${4:-250}
export DISPLAY=:93; unset WAYLAND_DISPLAY
Xvfb :93 -screen 0 900x600x24 >/dev/null 2>&1 & server=$!
sleep 1
"$bin" >"$out.log" 2>&1 & app=$!
sleep 5
import -window root "$out.png"
xdotool mousemove "$x" "$y" click 3; sleep 2
import -window root "$out-menu.png"
kill -0 "$app" 2>/dev/null; alive=$?
kill "$app" "$server" 2>/dev/null; wait
cat "$out.log"
exit $alive
