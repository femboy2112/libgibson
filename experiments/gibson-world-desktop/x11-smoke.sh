#!/usr/bin/env bash
# Run an already built synthetic fixture on an available 1x X11 desktop.
# Usage: x11-smoke.sh /path/to/gibson-world-desktop /path/to/new/receipts
set -euo pipefail
export LC_ALL=C

if [[ $# != 2 || ! -x ${1-} ]]; then
  printf 'Usage: %s /path/to/gibson-world-desktop /path/to/new/receipts\n' "$0" >&2
  exit 64
fi
binary=$(realpath -- "$1")
output=$(realpath -m -- "$2")
xdotool=${XDOTOOL:-xdotool}
[[ -n ${DISPLAY:-} ]] || { printf 'An X11 DISPLAY is required\n' >&2; exit 69; }
for command in "$xdotool" xwininfo import identify convert timeout sha256sum; do
  command -v "$command" >/dev/null || { printf 'Missing tool %s\n' "$command" >&2; exit 69; }
done
# Refuse to replace a prior receipt directory.
mkdir -- "$output"
probe="$output/.probe.png"
title='^Gibson World · Native fixture$'
pid=''
window=''
route=''
draft='amethyst smoke draft'
width=1000
height=600

cleanup() {
  local status=$?
  trap - EXIT
  if [[ -n $pid ]]; then
    kill "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
  fi
  rm -f -- "$probe"
  exit "$status"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

fail() {
  printf 'X11 fixture %s failed: %s\n' "$route" "$*" >&2
  if [[ -f $output/$route.log ]]; then
    cat -- "$output/$route.log" >&2
  fi
  exit 1
}

focused_window() {
  [[ $(timeout 3 "$xdotool" getwindowfocus) == "$window" ]] || fail 'fixture lost X11 focus'
}

key() {
  focused_window
  timeout 3 "$xdotool" key --clearmodifiers --delay 90 "$@"
}

click() {
  focused_window
  timeout 3 "$xdotool" mousemove --sync --window "$window" "$1" "$2" click 1
}

capture() {
  timeout 3 import -window "$window" +repage -strip "png24:$1"
}

wait_pixel() {
  local description=$1 expected_width=$2 expected_height=$3 x=$4 y=$5 color=$6
  local size='' pixel='' attempt
  for ((attempt = 0; attempt < 40; attempt++)); do
    kill -0 "$pid" 2>/dev/null || fail "fixture exited while waiting for $description"
    if capture "$probe" 2>/dev/null; then
      size=$(identify -format '%w %h' "$probe")
      if [[ $size == "$expected_width $expected_height" ]]; then
        pixel=$(convert "$probe" -format "%[hex:p{$x,$y}]" info:)
        [[ ${pixel^^} == "$color" ]] && return
      fi
    fi
    sleep 0.05
  done
  fail "$description expected ${expected_width}x${expected_height} color $color at ($x,$y), got $size color $pixel"
}

snapshot() {
  # wait_pixel already captured an actual drawable in the required state.
  cp -- "$probe" "$output/$route-$1.png"
}

open_fixture() {
  route=$1
  # X11-only fixture build; 1x makes the pixel oracle and input coordinates exact.
  WINIT_X11_SCALE_FACTOR=1 "$binary" --native >"$output/$route.log" 2>&1 &
  pid=$!
  window=''
  local attempt
  for ((attempt = 0; attempt < 60; attempt++)); do
    kill -0 "$pid" 2>/dev/null || fail 'fixture exited before mapping its window'
    if window=$(timeout 3 "$xdotool" search --all --onlyvisible --pid "$pid" --name "$title" 2>/dev/null); then
      break
    fi
    sleep 0.05
  done
  [[ $window =~ ^[0-9]+$ ]] || fail 'expected exactly one mapped fixture window for the new process'
  timeout 4 "$xdotool" windowactivate --sync "$window" || fail 'window manager refused focus'
  focused_window
  timeout 4 "$xdotool" windowsize --sync "$window" "$width" "$height" || fail 'wide resize failed'
  wait_pixel 'wide frame' "$width" "$height" 0 0 15121D
  printf 'window_id=%s wide=%sx%s compact=640x400\n' "$window" "$width" "$height" >"$output/$route-x11.txt"
}

close_fixture() {
  local attempt receipt
  # Ask the window manager to close the fixture through its normal close event.
  key Alt+F4
  for ((attempt = 0; attempt < 40; attempt++)); do
    if ! kill -0 "$pid" 2>/dev/null; then
      wait "$pid" || fail 'fixture returned an error on close'
      if timeout 3 xwininfo -id "$window" >/dev/null 2>&1; then
        fail 'fixture drawable still exists after process exit'
      fi
      pid=''
      receipt=$(grep -E '^fixture destination=' "$output/$route.log") || fail 'fixture receipt missing'
      [[ $receipt =~ ^fixture\ destination=Inspection\ draft_bytes=${#draft}\ sent_bytes=0\ declined=true\ contrast=false\ frames=[1-9][0-9]*$ ]] ||
        fail "unexpected fixture receipt: $receipt"
      printf '%s\n' "$receipt" >"$output/$route-receipt.txt"
      return
    fi
    sleep 0.05
  done
  fail 'window manager close did not exit the fixture'
}

enter_draft_and_resize() {
  if [[ $route == pointer ]]; then
    click 95 510
  else
    key Tab Tab Tab Tab
  fi
  wait_pixel 'draft focus' "$width" "$height" 38 491 F3CF8F
  focused_window
  timeout 8 "$xdotool" type --clearmodifiers --delay 75 "$draft"
  timeout 4 "$xdotool" windowsize --sync "$window" 640 400 || fail 'compact resize failed'
  wait_pixel 'compact draft focus' 640 400 14 345 F3CF8F
  snapshot compact-draft
  timeout 4 "$xdotool" windowsize --sync "$window" "$width" "$height" || fail 'wide restore failed'
  wait_pixel 'restored draft focus' "$width" "$height" 38 491 F3CF8F
  snapshot restored-draft
}

open_fixture pointer
snapshot wide
enter_draft_and_resize
click 165 98
wait_pixel 'Inspect selection' "$width" "$height" 129 80 473464
click 85 363
wait_pixel 'decision frame' "$width" "$height" 257 387 C3A2FF
snapshot decision
click 71 98
wait_pixel 'modal blocks background navigation' "$width" "$height" 257 387 C3A2FF
click 323 352
wait_pixel 'decision closed by pointer' "$width" "$height" 257 387 15121D
snapshot declined
close_fixture

open_fixture keyboard
enter_draft_and_resize
key Shift+Tab Shift+Tab Shift+Tab Return
wait_pixel 'Inspect selection' "$width" "$height" 129 80 473464
key Tab Tab Tab Return
wait_pixel 'decision frame' "$width" "$height" 257 387 C3A2FF
snapshot decision
key Return
wait_pixel 'decision closed by keyboard' "$width" "$height" 257 387 15121D
snapshot declined
close_fixture

# Rendering cadence may differ between equivalent input sequences.
diff -u <(sed -E 's/ frames=[0-9]+$//' "$output/pointer-receipt.txt") \
  <(sed -E 's/ frames=[0-9]+$//' "$output/keyboard-receipt.txt")
(
  cd -- "$output"
  sha256sum -- ./*.png ./*-receipt.txt >SHA256SUMS
)
printf 'X11 pointer and keyboard fixture receipts agree. Captures saved in %s\n' "$output"
