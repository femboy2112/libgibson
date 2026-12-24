# Android headless probe — experimental

**Experimental ARM64 and x86_64 builds.** The core remains 1.0 Linux x86-64, ABI v1. This generic proof uses the existing stable headless C ABI, Android NDK and a tiny JNI facade; no terminal, embedded webview, raw Rust ABI, graphics library or new crate dependency. Linux's versioned SONAME remains unchanged; Android uses the filename expected in an APK.

The probe creates one bounded context (up to 80 × 40), optionally injects a typed A/B event and verifies its receipt, paints an actual Unicode/RGB frame, reads all cells in one bulk operation, recovers full truncated glyphs, encodes an explicit bounded little-endian GBP1 packet, and destroys the context. No native handles persist across JNI calls. The Java decoder rejects malformed, oversized and invalid UTF-8; it does not deserialize raw C structs. A fixture Canvas view renders background and glyph cells and uses native buttons for input. It is a one-shot demonstrator, not a production renderer, terminal emulator, general gesture/IME service, or accessibility implementation.

## Local gates
Use an isolated local build slot, a designated external Cargo target directory, Rust 1.85.1 or qualified later compiler, installed `aarch64-linux-android` and `x86_64-linux-android` standard libraries, verified cargo vendor/locked cache, Android NDK r30 and GCC/JDK on Linux x86-64. On the shared workshop host use its authorized Furnace wrapper; do not invoke builds concurrently.

```sh
# Set absolute paths outside the checkout; no toolchain downloads by these scripts.
export CARGO_TARGET_DIR=/path/to/designated/cargo-cache
export ANDROID_NDK_HOME=/path/to/android-ndk-r30
export GIBSON_PROBE_OUT=/path/to/temporary/probe-output
bash bindings/android/probe/qualify.sh
# Optional SDK API 36 / Build Tools 36.0.0 package gate:
export ANDROID_PLATFORM_JAR=/path/to/android-36/android.jar
export ANDROID_BUILD_TOOLS=/path/to/build-tools/36.0.0
bash bindings/android/probe/package-demo.sh
```

The package gate strips debug sections in a separate copy, checks ABI symbols and ELF load alignment, compiles a tiny permission-free local Android Activity, produces DEX/resources, stores two native libraries per ABI under `lib/arm64-v8a` and `lib/x86_64`, applies 16 KiB zip alignment, signs with a disposable test-only debug key and verifies the signature and APK alignment. Never commit APKs, keys, caches, credentials or personal paths. The package is not a production or Play release. A separately generated signing key will not update an already-installed build.

## Evidence and next acceptance
- [Dual-ABI receipt](../../../docs/receipts/android-dual-abi-qualification.txt) and [original ARM64 receipt](../../../docs/receipts/android-headless-bringup.txt).
- Both targets cross-compile and link at API 24. The qualification checks the ELF machine and loader dependencies, 67 C ABI symbol names and 16 KiB ELF LOAD alignment per ABI. The same native source runs on host JVM under `-Xcheck:jni`. Selected Linux regressions pass.
- Android APK package/signature and alignment passed; no Android emulator, real handset, installation, Canvas glyph raster or on-device performance was tested. Host JVM/ELF checks are not Android runtime or C ABI layout proof on device.
- On a trusted x86_64 emulator and separately an ARM64 device, install only this disposable debug probe, open it, check status and actual rendered text/Unicode, tap Inject A/B, observe changed glyph and event receipt, rotate, background/resume, reopen and uninstall. Record build SHA, APK digest, ABI/API and sanitized logs, no actual device identifiers. Exercise 4 KiB and 16 KiB devices/emulators and compare complete frame packets to the host reference. Add on-device ABI-layout and lifecycle/capture tests; no unsupported platform promise.
- Preserve original Linux SDK ABI, tags, MSRV, pins and performance. Optional Android APIs can expand only after the exact acceptance evidence. No hosted workflows.
