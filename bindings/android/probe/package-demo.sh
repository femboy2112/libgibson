#!/usr/bin/env bash
# Package-only local proof. Caller first ran qualify.sh under serialized build lease.
set -euo pipefail
cd "$(dirname "$0")/../../.."
: "${ANDROID_PLATFORM_JAR:?Pinned Android API 36 android.jar}"
: "${ANDROID_BUILD_TOOLS:?Pinned Android 36 build-tools directory}"
: "${ANDROID_NDK_HOME:?Pinned Android NDK directory}"
: "${GIBSON_PROBE_OUT:?Output directory outside checkout}"
out="$(cd "$GIBSON_PROBE_OUT" && pwd)"
probe=bindings/android/probe
app="$probe/android-app"
mkdir -p "$out/app-classes" "$out/dex" "$out/apk-libs"
ndkbin="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
# Reject swapped, missing or unaligned inputs before packaging either ABI.
for abi in arm64-v8a x86_64; do
    case "$abi" in
        arm64-v8a) machine=AArch64 ;;
        x86_64) machine=X86-64 ;;
    esac
    dest="$out/apk-libs/$abi"
    mkdir -p "$dest"
    for library in libgibson.so libgibson_android_probe.so; do
        source="$out/android/$abi/$library"
        test -s "$source"
        "$ndkbin/llvm-readelf" -h "$source" | grep "Machine:.*$machine"
        "$ndkbin/llvm-strip" --strip-debug -o "$dest/$library" "$source"
        "$ndkbin/llvm-readelf" -lW "$dest/$library" | awk '/LOAD / { count++; if ($NF != "0x4000" && $NF != "0x10000") bad=1 } END { if (!count || bad) exit 1 }'
    done
    "$ndkbin/llvm-readelf" -d "$dest/libgibson.so" | grep -F 'Library soname: [libgibson.so]'
    "$ndkbin/llvm-readelf" -d "$dest/libgibson_android_probe.so" | grep -F 'Shared library: [libgibson.so]'
    "$ndkbin/llvm-nm" --dynamic --defined-only "$dest/libgibson.so" | awk '{print $NF}' | grep '^gibson_' | sort > "$dest/apk-symbols.txt"
    diff -u "$out/expected-symbols.txt" "$dest/apk-symbols.txt"
done
if command -v javac >/dev/null; then
    javac -source 8 -target 8 -bootclasspath "$ANDROID_PLATFORM_JAR" -d "$out/app-classes" \
        "$probe/src/org/libgibson/probe/GibsonProbe.java" "$app/src/org/libgibson/probe/ProbeActivity.java"
else
    java -m jdk.compiler/com.sun.tools.javac.Main -source 8 -target 8 -bootclasspath "$ANDROID_PLATFORM_JAR" \
        -d "$out/app-classes" "$probe/src/org/libgibson/probe/GibsonProbe.java" "$app/src/org/libgibson/probe/ProbeActivity.java"
fi
python3 - "$out" <<'PY'
import pathlib, sys, zipfile
out=pathlib.Path(sys.argv[1])
with zipfile.ZipFile(out/"app-classes.jar","w",zipfile.ZIP_DEFLATED) as z:
    for p in sorted((out/"app-classes").rglob("*.class")):
        z.write(p,p.relative_to(out/"app-classes"))
PY
"$ANDROID_BUILD_TOOLS/d8" --min-api 24 --lib "$ANDROID_PLATFORM_JAR" \
    --output "$out/dex" "$out/app-classes.jar"
"$ANDROID_BUILD_TOOLS/aapt2" link -I "$ANDROID_PLATFORM_JAR" --manifest "$app/AndroidManifest.xml" \
    --min-sdk-version 24 --target-sdk-version 36 -o "$out/probe-unsigned.apk"
python3 - "$out" <<'PY'
import pathlib, sys, zipfile
out=pathlib.Path(sys.argv[1])
with zipfile.ZipFile(out/"probe-unsigned.apk","a") as z:
    z.write(out/"dex/classes.dex","classes.dex",compress_type=zipfile.ZIP_DEFLATED)
    for abi in ("arm64-v8a", "x86_64"):
        for library in ("libgibson.so", "libgibson_android_probe.so"):
            p = out / "apk-libs" / abi / library
            z.write(p, f"lib/{abi}/{library}", compress_type=zipfile.ZIP_STORED)
PY
"$ANDROID_BUILD_TOOLS/zipalign" -P 16 -f 4 "$out/probe-unsigned.apk" "$out/probe-aligned.apk"
# Use only a disposable local debug key (public debug password), never a release identity.
# No signing key or binary is committed. A subsequent independent key cannot update this APK.
if [ ! -f "$out/demo-debug.jks" ]; then
    keytool -genkeypair -keystore "$out/demo-debug.jks" -storetype PKCS12 \
        -alias gibson-probe-debug -storepass android -keypass android \
        -keyalg RSA -keysize 2048 -validity 365 -dname 'CN=Gibson Probe Debug' >/dev/null 2>&1
fi
"$ANDROID_BUILD_TOOLS/apksigner" sign --ks "$out/demo-debug.jks" --ks-key-alias gibson-probe-debug \
    --ks-pass pass:android --key-pass pass:android --out "$out/gibson-headless-dual-abi-debug.apk" "$out/probe-aligned.apk"
"$ANDROID_BUILD_TOOLS/apksigner" verify --verbose "$out/gibson-headless-dual-abi-debug.apk"
"$ANDROID_BUILD_TOOLS/zipalign" -c -P 16 4 "$out/gibson-headless-dual-abi-debug.apk"
echo "APK 16 KB zip alignment: PASS"
python3 "$probe/verify-apk-layout.py" "$out/gibson-headless-dual-abi-debug.apk"
"$ANDROID_BUILD_TOOLS/aapt2" dump permissions "$out/gibson-headless-dual-abi-debug.apk"
"$ANDROID_BUILD_TOOLS/aapt2" dump badging "$out/gibson-headless-dual-abi-debug.apk" | grep -E '^(package:|sdkVersion:|targetSdkVersion:|native-code:)'
(cd "$out" && sha256sum gibson-headless-dual-abi-debug.apk)
