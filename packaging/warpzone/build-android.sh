#!/usr/bin/env bash
# Builds the Android asset of a Warpzone release:
#   packaging/warpzone/build-android.sh <version>   e.g. 0.4.3-wz.38
#   -> dist-warpzone/vera20k-<version>-android.apk
# Toolchain: JAVA_HOME, ANDROID_HOME and ANDROID_NDK_HOME from the
# environment, else .toolchain/android (packaging/warpzone/fetch-android.sh);
# cargo-ndk and the aarch64-linux-android Rust target. The APK's versionName
# is the release version (the Warpzone launcher compares it with the
# release's), its versionCode 20500 + the wz number (rising; above upstream's
# 207), signed with VERA_ANDROID_KEYSTORE (default
# .state/android-keystore/debug.keystore; an update needs the same key).
# libwarpzone.so is linked from WZ_DIR, the unpacked aarch64-linux-android
# libwarpzone package (default .state/libwarpzone-aarch64-linux-android).
# Features as the desktop packages (default dev-overlays + profiler): the
# same network build identity, so Android and desktop players meet online.
set -euo pipefail
version=$1
root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"
[ -f env.sh ] && . ./env.sh >/dev/null
wz=${version##*-wz.}
case "$wz" in ''|*[!0-9]*) echo "version must end in -wz.<n>" >&2; exit 2 ;; esac
code=$((20500 + wz))
A="$root/.toolchain/android"
if [ -d "$A" ]; then
  export JAVA_HOME="$A/jdk" ANDROID_HOME="$A/sdk" ANDROID_SDK_ROOT="$A/sdk"
  export GRADLE_USER_HOME="$root/.state/gradle"
  export ANDROID_NDK_HOME=$(ls -d "$A"/sdk/ndk/* | tail -n 1)
fi
export PATH="$JAVA_HOME/bin:$PATH"
ndk=$ANDROID_NDK_HOME
mkdir -p android/.android
cp "${VERA_ANDROID_KEYSTORE:-.state/android-keystore/debug.keystore}" android/.android/debug.keystore
# libwarpzone.so from the static library (Android loads it by name).
jni=android/app/src/main/jniLibs/arm64-v8a
mkdir -p "$jni"
wzlib=${WZ_DIR:-.state/libwarpzone-aarch64-linux-android}/lib/libwarpzone.a
"$ndk"/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android26-clang -shared \
  -o "$jni/libwarpzone.so" -Wl,-soname,libwarpzone.so -Wl,--whole-archive "$wzlib" \
  -Wl,--no-whole-archive -llog -ldl -lm -lc -Wl,-z,max-page-size=16384
"$ndk"/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-strip --strip-unneeded "$jni/libwarpzone.so"
# Thin LTO: the shipping profile's fat LTO needs more memory than 12 GB
# at the link and gets a 12 GB build machine killed.
VERA_WZ_VERSION="$version" CARGO_PROFILE_SHIPPING_STRIP=symbols \
  CARGO_PROFILE_SHIPPING_LTO=thin CARGO_PROFILE_SHIPPING_CODEGEN_UNITS=16 \
  cargo ndk -t arm64-v8a --platform 26 -o android/app/src/main/jniLibs build \
  --profile shipping -p vera20k-android --no-default-features --features dev-overlays,profiler
# The map-picture helper's library (upstream, 2026-12-01: menus' HD map previews).
VERA_WZ_VERSION="$version" CARGO_PROFILE_SHIPPING_STRIP=symbols \
  CARGO_PROFILE_SHIPPING_LTO=thin CARGO_PROFILE_SHIPPING_CODEGEN_UNITS=16 \
  cargo ndk -t arm64-v8a --platform 26 -o android/app/src/main/jniLibs build \
  --profile shipping -p vera20k-mappic
# A fresh package: the incremental APK writer kept 73 MB of dead space once.
rm -rf android/app/build/outputs/apk android/app/build/intermediates/apk
./android/gradlew -p android :app:assembleDebug -PveraVersionName="$version" -PveraVersionCode="$code"
mkdir -p dist-warpzone
cp android/app/build/outputs/apk/debug/app-debug.apk "dist-warpzone/vera20k-$version-android.apk"
ls -l "dist-warpzone/vera20k-$version-android.apk"
