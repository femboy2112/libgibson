#!/usr/bin/env bash
# Caller: own a serialized local build slot, install pinned Rust target + NDK,
# and stage Cargo dependencies (cargo vendor or preverified locked cache).
set -euo pipefail
cd "$(dirname "$0")/../../.."
: "${CARGO_TARGET_DIR:?Set an external, designated Cargo cache}"
: "${ANDROID_NDK_HOME:?Set the qualified Android NDK directory}"
: "${GIBSON_PROBE_OUT:?Output directory outside the checkout}"
api="${GIBSON_ANDROID_API:-24}"
target=aarch64-linux-android
host=x86_64-unknown-linux-gnu
toolchain="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64"
clang="$toolchain/bin/${target}${api}-clang"
readelf="$toolchain/bin/llvm-readelf"
nm="$toolchain/bin/llvm-nm"
probe=bindings/android/probe
mkdir -p "$GIBSON_PROBE_OUT"/{android,host,classes,jni-header}
out="$(cd "$GIBSON_PROBE_OUT" && pwd)"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$clang"
cargo build --locked --offline --lib --no-default-features --target "$target"
cargo build --locked --offline --lib --no-default-features --target "$host"

android_lib="$CARGO_TARGET_DIR/$target/debug/libgibson.so"
host_lib="$CARGO_TARGET_DIR/$host/debug/libgibson.so"
cp "$android_lib" "$out/android/libgibson.so"
cp "$host_lib" "$out/host/libgibson.so"
ln -sfn libgibson.so "$out/host/libgibson.so.1"

# Link the exact headless C ABI, not private Rust symbols. Strict DT_NEEDED checks.
"$clang" -std=c11 -Wall -Wextra -Werror -fPIC -shared -fvisibility=hidden \
    -Iinclude "$probe/frame_probe.c" "$probe/jni_probe.c" \
    -L"$out/android" -lgibson -Wl,-z,defs -Wl,-z,max-page-size=16384 \
    -Wl,-soname,libgibson_android_probe.so -o "$out/android/libgibson_android_probe.so"

"$readelf" -h "$out/android/libgibson.so" | grep -q 'Machine:.*AArch64'
"$readelf" -d "$out/android/libgibson.so" | grep -F 'Library soname: [libgibson.so]'
"$readelf" -d "$out/android/libgibson_android_probe.so" | grep -F 'Shared library: [libgibson.so]'
if "$readelf" -d "$out/android/libgibson_android_probe.so" | grep -F 'libgibson.so.1'; then
    echo 'FAIL: Linux SONAME dependency in Android probe' >&2; exit 1
fi
"$readelf" -d "$out/host/libgibson.so" | grep -F 'Library soname: [libgibson.so.1]'
grep -v '^#' abi/gibson-abi-v1.symbols | grep '^gibson_' | sort > "$out/expected-symbols.txt"
"$nm" --dynamic --defined-only "$out/android/libgibson.so" | awk '{print $NF}' | grep '^gibson_' | sort > "$out/runtime-symbols.txt"
diff -u "$out/expected-symbols.txt" "$out/runtime-symbols.txt"
echo "ABI symbols: $(wc -l < "$out/runtime-symbols.txt") exact match"
"$nm" --dynamic --defined-only "$out/android/libgibson_android_probe.so" | grep 'Java_org_libgibson_probe_GibsonProbe_nativeFrame'
for lib in "$out/android/"*.so; do
    "$readelf" -lW "$lib" | awk '/LOAD / {
        count++; print; if ($NF != "0x4000" && $NF != "0x10000") bad=1
    } END { if (!count || bad) exit 1 }'
done
echo '16 KB ELF LOAD alignment: PASS (not APK zip alignment or device runtime)'

# Host JVM proof using the same native code. Copy only JNI declarations, not
# Android sysroot headers, into the host compiler include path.
cp "$toolchain/sysroot/usr/include/jni.h" "$out/jni-header/"
"${CC:-cc}" -std=c11 -Wall -Wextra -Werror -fPIC -shared -fvisibility=hidden \
    -Iinclude -I"$out/jni-header" "$probe/frame_probe.c" "$probe/jni_probe.c" \
    -L"$out/host" -lgibson -Wl,-z,defs -Wl,-soname,libgibson_android_probe.so \
    -o "$out/host/libgibson_android_probe.so"
# A JRE containing jdk.compiler is sufficient; ordinary javac also works.
if command -v javac >/dev/null; then
    javac --release 8 -d "$out/classes" "$probe"/src/org/libgibson/probe/*.java
else
    java -m jdk.compiler/com.sun.tools.javac.Main -source 8 -target 8 -Xlint:-options -d "$out/classes" "$probe"/src/org/libgibson/probe/*.java
fi
LD_LIBRARY_PATH="$out/host" java -Xcheck:jni -Djava.library.path="$out/host" \
    -cp "$out/classes" org.libgibson.probe.ProbeTest
echo 'Artifact hashes (local, not repo binaries):'
(cd "$out/android" && sha256sum ./*.so)
