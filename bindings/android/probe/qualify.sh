#!/usr/bin/env bash
# Caller: own a serialized local build slot, install pinned Rust target + NDK,
# and stage Cargo dependencies (cargo vendor or preverified locked cache).
set -euo pipefail
cd "$(dirname "$0")/../../.."
: "${CARGO_TARGET_DIR:?Set an external, designated Cargo cache}"
: "${ANDROID_NDK_HOME:?Set the qualified Android NDK directory}"
: "${GIBSON_PROBE_OUT:?Output directory outside the checkout}"
host=x86_64-unknown-linux-gnu
toolchain="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64"
readelf="$toolchain/bin/llvm-readelf"
nm="$toolchain/bin/llvm-nm"
probe=bindings/android/probe
mkdir -p "$GIBSON_PROBE_OUT"/{android,host,classes,jni-header}
out="$(cd "$GIBSON_PROBE_OUT" && pwd)"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$toolchain/bin/aarch64-linux-android24-clang"
export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$toolchain/bin/x86_64-linux-android24-clang"
grep -v '^#' abi/gibson-abi-v1.symbols | grep '^gibson_' | sort > "$out/expected-symbols.txt"

qualify_android() {
    local abi="$1" target="$2" machine="$3" dest="$out/android/$1"
    local clang="$toolchain/bin/${target}24-clang"
    mkdir -p "$dest"
    cargo build --locked --offline --lib --no-default-features --target "$target"
    cp "$CARGO_TARGET_DIR/$target/debug/libgibson.so" "$dest/libgibson.so"

    # Link the exact headless C ABI against the matching target.
    "$clang" -std=c11 -Wall -Wextra -Werror -fPIC -shared -fvisibility=hidden \
        -Iinclude "$probe/frame_probe.c" "$probe/jni_probe.c" \
        -L"$dest" -lgibson -Wl,-z,defs -Wl,-z,max-page-size=16384 \
        -Wl,-soname,libgibson_android_probe.so -o "$dest/libgibson_android_probe.so"

    "$readelf" -d "$dest/libgibson.so" | grep -F 'Library soname: [libgibson.so]'
    "$readelf" -d "$dest/libgibson_android_probe.so" | grep -F 'Shared library: [libgibson.so]'
    if "$readelf" -d "$dest/libgibson_android_probe.so" | grep -F 'libgibson.so.1'; then
        echo 'FAIL: Linux SONAME dependency in Android probe' >&2; exit 1
    fi
    "$nm" --dynamic --defined-only "$dest/libgibson.so" | awk '{print $NF}' | grep '^gibson_' | sort > "$dest/runtime-symbols.txt"
    diff -u "$out/expected-symbols.txt" "$dest/runtime-symbols.txt"
    "$nm" --dynamic --defined-only "$dest/libgibson_android_probe.so" | grep 'Java_org_libgibson_probe_GibsonProbe_nativeFrame$'
    for lib in "$dest/"*.so; do
        "$readelf" -h "$lib" | grep "Machine:.*$machine"
        "$readelf" -lW "$lib" | awk '/LOAD / {
            count++; print; if ($NF != "0x4000" && $NF != "0x10000") bad=1
        } END { if (!count || bad) exit 1 }'
    done
    echo "$abi: $(wc -l < "$dest/runtime-symbols.txt") exact ABI symbols, 16 KB ELF LOAD alignment PASS"
    (cd "$dest" && sha256sum ./*.so)
}

qualify_android arm64-v8a aarch64-linux-android AArch64
qualify_android x86_64 x86_64-linux-android 'X86-64'
cargo build --locked --offline --lib --no-default-features --target "$host"
cp "$CARGO_TARGET_DIR/$host/debug/libgibson.so" "$out/host/libgibson.so"
ln -sfn libgibson.so "$out/host/libgibson.so.1"
"$readelf" -d "$out/host/libgibson.so" | grep -F 'Library soname: [libgibson.so.1]'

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
