#!/usr/bin/env bash
# Run an already built synthetic fixture on an available 1x X11 desktop.
# Usage: x11-smoke.sh /path/to/gibson-world-desktop /path/to/new/receipts
set -euo pipefail
export LC_ALL=C.UTF-8 OMP_THREAD_LIMIT=1

if [[ $# != 2 || ! -x ${1-} ]]; then
  printf 'Usage: %s /path/to/gibson-world-desktop /path/to/new/receipts\n' "$0" >&2
  exit 64
fi
binary=$(realpath -- "$1")
output=$(realpath -m -- "$2")
xdotool=${XDOTOOL:-xdotool}
[[ -n ${DISPLAY:-} ]] || { printf 'An X11 DISPLAY is required\n' >&2; exit 69; }
for command in "$xdotool" xwininfo import identify convert tesseract timeout sha256sum; do
  command -v "$command" >/dev/null || { printf 'Missing tool %s\n' "$command" >&2; exit 69; }
done
# Refuse to replace a prior receipt directory.
mkdir -- "$output"
probe="$output/.probe.png"
title='Gibson World'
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
  rm -f -- "$probe" "$output/.ocr.txt"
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
  timeout 3 "$xdotool" mousemove --window "$window" "$1" "$2"
  sleep 0.08
  timeout 3 "$xdotool" click --delay 0 1
}

capture() {
  timeout 3 import -window "$window" +repage -strip "png24:$1"
}

wait_text() {
  local pattern=$1 expected_width=$2 expected_height=$3 crop=${4:-}
  local size='' attempt
  for ((attempt = 0; attempt < 30; attempt++)); do
    kill -0 "$pid" 2>/dev/null || fail "fixture exited while waiting for $pattern"
    if capture "$probe" 2>/dev/null; then
      size=$(identify -format '%w %h' "$probe")
      if [[ $size == "$expected_width $expected_height" ]]; then
        if [[ $crop ]]; then
          convert "$probe" -crop "$crop" +repage -resize 300% -colorspace Gray -negate png:- |
            tesseract stdin stdout --psm 6 2>/dev/null >"$output/.ocr.txt"
        else
          tesseract "$probe" stdout --psm 11 2>/dev/null >"$output/.ocr.txt"
        fi
        grep -qiE -- "$pattern" "$output/.ocr.txt" && return
      fi
    fi
    sleep 0.05
  done
  [[ ! -s $probe ]] || cp -- "$probe" "$output/$route-failed-frame.png"
  [[ ! -s $output/.ocr.txt ]] || cp -- "$output/.ocr.txt" "$output/$route-failed-ocr.txt"
  fail "expected $pattern at ${expected_width}x${expected_height}, got $size"
}

click_label() {
  local word=$1 position
  capture "$probe"
  position=$(tesseract "$probe" stdout --psm 11 tsv 2>/dev/null |
    awk -F '\t' -v word="$word" '$12 == word && !hit {print $7+int($9/2), $8+int($10/2); hit=1}')
  [[ $position =~ ^[0-9]+\ [0-9]+$ ]] || fail "could not locate visible label $word"
  read -r x y <<<"$position"
  printf '%s %s %s\n' "$word" "$x" "$y" >>"$output/$route-x11.txt"
  click "$x" "$y"
}

snapshot() {
  # wait_text captured the actual X11 drawable and confirmed its state.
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
    window=$(timeout 3 "$xdotool" search --all --onlyvisible --pid "$pid" --name "$title" 2>/dev/null || true)
    if [[ $window =~ ^[0-9]+$ ]]; then
      break
    fi
    sleep 0.05
  done
  [[ $window =~ ^[0-9]+$ ]] || fail 'expected exactly one mapped fixture window for the new process'
  timeout 4 "$xdotool" windowactivate --sync "$window" || fail 'window manager refused focus'
  focused_window
  timeout 4 "$xdotool" windowsize --sync "$window" "$width" "$height" || fail 'wide resize failed'
  wait_text 'Write a message' "$width" "$height"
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
      [[ $receipt =~ ^fixture\ destination=Inspection\ draft_bytes=${#draft}\ sent_bytes=0\ declined=true\ contrast=false$ ]] ||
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
    click_label Write
  else
    key Tab Tab Tab Tab
  fi
  focused_window
  timeout 10 "$xdotool" type --clearmodifiers --delay 75 "$draft"
  wait_text "$draft" "$width" "$height"
  timeout 4 "$xdotool" windowsize --sync "$window" 640 400 || fail 'compact resize failed'
  wait_text "$draft" 640 400
  snapshot compact-draft
  timeout 4 "$xdotool" windowsize --sync "$window" "$width" "$height" || fail 'wide restore failed'
  wait_text "$draft" "$width" "$height"
  snapshot restored-draft
}

open_fixture pointer
snapshot wide
enter_draft_and_resize
click_label Inspect
wait_text 'Awaiting a decision' "$width" "$height"
read -r background_x background_y < <(awk '$1 == "Inspect" {print $2, $3}' "$output/$route-x11.txt")
click_label Review
wait_text 'Decline' "$width" "$height" 61x24+280+323
snapshot decision
# Outside the modal, a real press/release leaves its decision intact.
click "$background_x" "$background_y"
wait_text 'Decline' "$width" "$height" 61x24+280+323
# Verify the visible label above before using its interior as the click point.
click 310 336
wait_text 'Decision recorded' "$width" "$height"
snapshot declined
close_fixture

open_fixture keyboard
enter_draft_and_resize
key Shift+Tab Shift+Tab Shift+Tab Return
wait_text 'Awaiting a decision' "$width" "$height"
key Tab Tab Tab Return
wait_text 'Decline' "$width" "$height" 61x24+280+323
snapshot decision
key Return
wait_text 'Decision recorded' "$width" "$height"
snapshot declined
close_fixture

diff -u "$output/pointer-receipt.txt" "$output/keyboard-receipt.txt"
(
  cd -- "$output"
  sha256sum -- ./*.png ./*-receipt.txt >SHA256SUMS
)
printf 'X11 pointer and keyboard fixture receipts agree. Captures saved in %s\n' "$output"
