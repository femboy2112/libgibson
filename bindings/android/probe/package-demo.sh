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
# These libraries are the just-qualified ARM64 outputs, not host libraries.
test -s "$out/android/libgibson.so"
test -s "$out/android/libgibson_android_probe.so"
for library in libgibson.so libgibson_android_probe.so; do
    "$ndkbin/llvm-strip" --strip-debug -o "$out/apk-libs/$library" "$out/android/$library"
    "$ndkbin/llvm-readelf" -lW "$out/apk-libs/$library" | awk '/LOAD / {count++; if ($NF != "0x4000" && $NF != "0x10000") bad=1} END {if (!count || bad) exit 1}'
done
"$ndkbin/llvm-nm" --dynamic --defined-only "$out/apk-libs/libgibson.so" | awk '{print $NF}' | grep '^gibson_' | sort > "$out/apk-symbols.txt"
diff -u "$out/expected-symbols.txt" "$out/apk-symbols.txt"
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
    for p in sorted((out/"apk-libs").glob("*.so")):
        z.write(p,"lib/arm64-v8a/"+p.name,compress_type=zipfile.ZIP_STORED)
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
    --ks-pass pass:android --key-pass pass:android --out "$out/gibson-headless-arm64-debug.apk" "$out/probe-aligned.apk"
"$ANDROID_BUILD_TOOLS/apksigner" verify --verbose "$out/gibson-headless-arm64-debug.apk"
"$ANDROID_BUILD_TOOLS/zipalign" -c -P 16 4 "$out/gibson-headless-arm64-debug.apk"
echo "APK 16 KB zip alignment: PASS"
"$ANDROID_BUILD_TOOLS/aapt2" dump permissions "$out/gibson-headless-arm64-debug.apk"
"$ANDROID_BUILD_TOOLS/aapt2" dump badging "$out/gibson-headless-arm64-debug.apk" | grep -E '^(package:|sdkVersion:|targetSdkVersion:|native-code:)'
(cd "$out" && sha256sum gibson-headless-arm64-debug.apk)
