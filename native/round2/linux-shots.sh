#!/bin/sh
# linux-shots.sh <out-prefix> <program> <click-me x,y> <field x,y> <add x,y> <quit x,y>: real mouse and keys under Xvfb.
set -u
out=$1; bin=$2
export TURBO_SHOTS=1 DISPLAY=:93; unset WAYLAND_DISPLAY
Xvfb :93 -screen 0 900x700x24 >/dev/null 2>&1 & server=$!
sleep 1
"$bin" >"$out.log" 2>&1 & app=$!
sleep 8
# no window manager here, so the keyboard has to be given to the window by hand
xdotool search --name turbo- windowfocus 2>/dev/null
at() { xdotool mousemove "${1%,*}" "${1#*,}"; sleep 0.3; }
import -window root "$out-1.png"
at "$3"; xdotool click 1; sleep 0.5
at "$4"; xdotool click 1; sleep 0.5; xdotool type --delay 80 "My Pi"; sleep 0.5
at "$5"; xdotool click 1; sleep 1; import -window root "$out-2.png"
xdotool mousemove 450 600; xdotool click --repeat 6 5; sleep 1; import -window root "$out-3.png"
at 500,150; xdotool click 3; sleep 1.5; import -window root "$out-4.png"
at "$6"; xdotool click 1; sleep 2
if kill -0 "$app" 2>/dev/null; then echo "did not quit from the menu"; kill "$app"; else echo "quit from the menu"; fi
kill "$server"; wait
tail -20 "$out.log"
