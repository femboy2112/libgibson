#!/usr/bin/env python3
"""Exercise two mapped X11 views on one synthetic world.

Run with an available 1x X11 desktop and no competing keyboard or pointer input.
"""

import argparse
import ctypes
import os
from pathlib import Path
import statistics
import subprocess
import time


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    args.output.mkdir(mode=0o700)
    env = dict(os.environ, WINIT_X11_SCALE_FACTOR="1", LC_ALL="C.UTF-8", OMP_THREAD_LIMIT="1")
    xdotool = os.environ.get("XDOTOOL", "xdotool")

    def run(*cmd):
        return subprocess.run(cmd, env=env, check=True, capture_output=True, timeout=8).stdout

    def x(*cmd):
        return run(xdotool, *map(str, cmd)).decode().strip()

    def until(probe, explanation, duration=8, interval=0.025):
        deadline = time.monotonic() + duration
        while time.monotonic() < deadline:
            try:
                result = probe()
                if result:
                    return result
            except subprocess.CalledProcessError:
                pass
            time.sleep(interval)
        raise AssertionError(explanation)

    def capture(window, filename=".probe.png"):
        path = args.output / filename
        run("import", "-silent", "-window", window, "+repage", "-strip", f"png24:{path}")
        return path

    def text(window):
        return run("tesseract", capture(window), "stdout", "--psm", "11").decode()

    def present(window, words):
        until(lambda: words.casefold() in text(window).casefold(), f"{words!r} missing from {window}")

    def point(window, label):
        blocks = run("tesseract", capture(window), "stdout", "--psm", "11", "tsv").decode()
        for line in blocks.splitlines()[1:]:
            cell = line.split("\t")
            if cell[-1] == label:
                left, top, width, height = map(int, cell[6:10])
                return left + width // 2, top + height // 2
        raise AssertionError(f"label {label!r} missing from {window}")

    def activate(window):
        x("windowactivate", "--sync", window)
        assert x("getwindowfocus") == window

    def click(window, label):
        activate(window)
        x("mousemove", "--window", window, *point(window, label), "click", 1)

    def metrics(pid):
        proc = Path("/proc") / str(pid)
        stat = (proc / "stat").read_text().rpartition(") ")[2].split()
        rss = next(row for row in (proc / "status").read_text().splitlines() if row.startswith("VmRSS:"))
        return int(stat[11]) + int(stat[12]), int(rss.split()[1])

    with (args.output / "fixture.log").open("wb") as log:
        process = subprocess.Popen([args.binary.resolve(), "--two-views"], env=env, stderr=log)
        try:
            a, b = [
                until(
                    lambda suffix=suffix: x(
                        "search", "--all", "--onlyvisible", "--pid", process.pid, "--name", f"fixture {suffix}$"
                    ),
                    f"window {suffix} did not map",
                )
                for suffix in ("A", "B")
            ]
            assert a.isdecimal() and b.isdecimal() and a != b
            x("windowmove", a, 20, 64)
            x("windowmove", b, 680, 64)
            present(a, "Observation arrived")
            present(b, "Observation arrived")
            before = metrics(process.pid)
            idle_start = time.monotonic()
            time.sleep(5)
            after = metrics(process.pid)
            print(f"idle {time.monotonic() - idle_start:.3f}s RSS {before[1]}→{after[1]} KiB "
                  f"CPU ticks {after[0] - before[0]} at {os.sysconf('SC_CLK_TCK')} Hz")
            capture(a, "01-view-a.png")
            capture(b, "01-view-b.png")

            activate(a)
            x("mousemove", "--window", a, *point(a, "Inspect"), "mousedown", 1)
            x("windowsize", "--sync", a, 590, 380)
            present(a, "What would you like")
            x("mouseup", 1)
            present(b, "What would you like")
            assert "awaiting a decision" not in text(a).casefold()
            capture(a, "02-resized-stale-press.png")

            click(a, "Inspect")
            present(b, "Awaiting a decision")
            click(b, "Review")
            present(a, "Decline")
            present(b, "Decline")
            capture(a, "03-shared-modal-a.png")
            capture(b, "03-shared-modal-b.png")

            activate(b)
            x("key", "--clearmodifiers", "Alt+F4")
            until(lambda: not window_exists(b, env), "closing B did not destroy only its view")
            assert process.poll() is None
            present(a, "Decline")
            activate(a)
            x("key", "--clearmodifiers", "Return")
            present(a, "Decision recorded")
            capture(a, "04-closed-peer-settled-denial.png")

            click(a, "Settings")
            present(a, "Display contrast")
            activate(a)
            x("mousemove", "--window", a, *point(a, "Toggle"))
            latencies = observe_contrast(a, xdotool, env, until)
            print(f"XTest launch to XGetImage {len(latencies)} alternations, ms "
                  f"p50={statistics.median(latencies):.2f} p95={sorted(latencies)[18]:.2f} "
                  f"max={max(latencies):.2f}, includes process and X11 observation overhead, 2 ms polling")
            x("key", "--clearmodifiers", "Alt+F4")
            assert process.wait(timeout=8) == 0
        finally:
            if process.poll() is None:
                process.terminate()
                process.wait(timeout=8)
            (args.output / ".probe.png").unlink(missing_ok=True)
    receipt = (args.output / "fixture.log").read_text().strip()
    assert receipt == "fixture destination=Settings draft_bytes=0 sent_bytes=0 declined=true contrast=false", receipt
    print(receipt)


def window_exists(window, env):
    return subprocess.run(
        ["xwininfo", "-id", window], env=env, stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL, timeout=3, check=False,
    ).returncode == 0


def observe_contrast(window, xdotool, env, until):
    """Read an X11 drawable pixel without screenshot file or OCR overhead."""
    lib = ctypes.CDLL("libX11.so.6")
    lib.XOpenDisplay.argtypes = [ctypes.c_char_p]
    lib.XOpenDisplay.restype = ctypes.c_void_p
    lib.XGetImage.argtypes = [
        ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_int,
        ctypes.c_uint, ctypes.c_uint, ctypes.c_ulong, ctypes.c_int,
    ]
    lib.XGetImage.restype = ctypes.c_void_p
    lib.XGetPixel.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int]
    lib.XGetPixel.restype = ctypes.c_ulong
    lib.XDestroyImage.argtypes = [ctypes.c_void_p]
    lib.XCloseDisplay.argtypes = [ctypes.c_void_p]
    connection = lib.XOpenDisplay(None)
    assert connection
    window = int(window)

    def pixel():
        picture = lib.XGetImage(connection, window, 0, 0, 1, 1, ctypes.c_ulong(-1).value, 2)
        assert picture
        try:
            return lib.XGetPixel(picture, 0, 0)
        finally:
            lib.XDestroyImage(picture)

    samples = []
    try:
        assert pixel() == 0x171A20
        for turn in range(20):
            target = [0, 0x171A20][turn % 2]
            started = time.monotonic()
            with subprocess.Popen([xdotool, "click", "1"], env=env) as input_process:
                until(lambda: pixel() == target, "contrast had no visible effect within two seconds", duration=2, interval=0.002)
                samples.append((time.monotonic() - started) * 1000)
                assert input_process.wait(timeout=2) == 0
    finally:
        lib.XCloseDisplay(connection)
    return samples


if __name__ == "__main__":
    main()
