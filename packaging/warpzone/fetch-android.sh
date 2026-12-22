#!/bin/bash
# Android toolchain for VERA20k's Android build (android/android.md), kept in
# .toolchain/android so nothing is fetched twice: Temurin JDK 17, the SDK's
# command-line tools, platform 36, build-tools 36.1.0, NDK 28.2.13676358,
# cargo-ndk and the aarch64-linux-android Rust target.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
. "$ROOT/env.sh" >/dev/null
A="$ROOT/.toolchain/android"
mkdir -p "$A"
cd "$A"
if [ ! -x jdk/bin/java ]; then
  curl -fsSL -o jdk.tgz "https://api.adoptium.net/v3/binary/latest/17/ga/linux/x64/jdk/hotspot/normal/eclipse"
  mkdir -p jdk && tar xzf jdk.tgz -C jdk --strip-components=1 && rm jdk.tgz
fi
export JAVA_HOME="$A/jdk" PATH="$A/jdk/bin:$PATH"
if [ ! -x sdk/cmdline-tools/latest/bin/sdkmanager ]; then
  curl -fsSL -o clt.zip "https://dl.google.com/android/repository/commandlinetools-linux-13114758_latest.zip"
  mkdir -p sdk/cmdline-tools && python3 -c "import zipfile;zipfile.ZipFile('clt.zip').extractall('sdk/cmdline-tools')"
  mv sdk/cmdline-tools/cmdline-tools sdk/cmdline-tools/latest && rm clt.zip
  chmod +x sdk/cmdline-tools/latest/bin/*
fi
S="$A/sdk/cmdline-tools/latest/bin/sdkmanager"
yes | "$S" --sdk_root="$A/sdk" --licenses >/dev/null || true
"$S" --sdk_root="$A/sdk" "platforms;android-36" "build-tools;36.1.0" "ndk;28.2.13676358" "platform-tools" >/dev/null
rustup target add aarch64-linux-android
command -v cargo-ndk >/dev/null || CARGO_TARGET_DIR="$ROOT/.state/cargo-install" cargo install cargo-ndk --locked
echo "Android toolchain ready in $A"
