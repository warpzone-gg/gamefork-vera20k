#!/usr/bin/env bash
# Packs a build for Warpzone. Build first (VERA_WZ_VERSION=<version>):
#   Linux:   cargo build --profile fast --features profiler --bin vera20k
#   Windows: cargo build --profile fast --features profiler --bin vera20k --target x86_64-pc-windows-gnu
#            (CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc)
#   macOS:   the same for aarch64-apple-darwin and x86_64-apple-darwin, joined
#            with lipo; VERA_BIN names the universal binary.
# Usage: packaging/warpzone/package.sh <version> [linux|windows|macos]
#   -> dist-warpzone/vera20k-<version>-linux-x86_64.tar.gz
#   -> dist-warpzone/vera20k-<version>-windows-x86_64.zip
#   -> dist-warpzone/vera20k-<version>-macos-universal.tar.gz (VERA20K.app)
# Environment: VERA_BIN (the binary, default: the newest build here),
# WZ_DIR (an unpacked libwarpzone package for the platform, from the
# releases of github.com/warpzone-gg/warpzone; default .state/libwarpzone-<target>),
# UPSTREAM_REF (VERA20k's main, for warpzone.patch; default upstream/main,
# then origin/main).
# Build every platform from the same tree: online matches need the same
# network build identity (build.rs hashes the sources).
set -euo pipefail
version=$1
platform=${2:-linux}
root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"
case "$platform" in
  linux)
    bin=${VERA_BIN:-$( (ls -t target/owned-worktrees/*/fast/vera20k target/fast/vera20k 2>/dev/null || true) | head -n 1)}
    exe=vera20k; strip=strip; target=x86_64-linux-gnu; wzlib=libwarpzone.so; name="vera20k-$version-linux-x86_64" ;;
  windows)
    bin=${VERA_BIN:-$( (ls -t target/owned-worktrees/*/x86_64-pc-windows-gnu/fast/vera20k.exe target/x86_64-pc-windows-gnu/fast/vera20k.exe 2>/dev/null || true) | head -n 1)}
    exe=vera20k.exe; strip=x86_64-w64-mingw32-strip; target=x86_64-windows-gnu; wzlib=warpzone.dll; name="vera20k-$version-windows-x86_64" ;;
  macos)
    bin=${VERA_BIN:-}
    exe=VERA20K; strip="strip -x"; target=universal-apple-darwin; wzlib=libwarpzone.a; name="vera20k-$version-macos-universal" ;;
  *) echo "platform: linux, windows or macos" >&2; exit 2 ;;
esac
[ -n "$bin" ] && [ -f "$bin" ] || { echo "build first" >&2; exit 2; }
wz=${WZ_DIR:-$root/.state/libwarpzone-$target}
[ -f "$wz/lib/$wzlib" ] || { echo "no libwarpzone in $wz" >&2; exit 2; }
upstream=""
for ref in ${UPSTREAM_REF:-upstream/main origin/main}; do
  upstream=$(git merge-base HEAD "$ref" 2>/dev/null) && break
done
out="$root/dist-warpzone"
rm -rf "$out/$name"; mkdir -p "$out/$name"
dir="$out/$name"
if [ "$platform" = macos ]; then
  # The app bundle: the program, libwarpzone beside it, ad-hoc signed (not
  # notarized: the README tells how to open it the first time).
  app="$dir/VERA20K.app"
  dir="$app/Contents/MacOS"
  mkdir -p "$dir" "$app/Contents/Resources"
  sed -e "s/@VERSION@/${version%%-*}/g" -e "s/@BUILD@/$version/g" -e "s/@MINIMUM_MACOS@/11.0/g" \
    .github/release/macos/Info.plist.in > "$app/Contents/Info.plist"
  if command -v sips >/dev/null && command -v iconutil >/dev/null; then
    iconset=$(mktemp -d)/VERA20K.iconset; mkdir -p "$iconset"
    for size in 16 32 128 256 512; do
      sips -s format png -z "$size" "$size" .github/release/icon.png --out "$iconset/icon_${size}x${size}.png" >/dev/null
      sips -s format png -z $((size * 2)) $((size * 2)) .github/release/icon.png --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
    done
    iconutil -c icns -o "$app/Contents/Resources/VERA20K.icns" "$iconset"
  fi
  # libwarpzone's macOS package is a static library: the game loads it at
  # run time, so it becomes a dylib here.
  cc -dynamiclib -arch arm64 -arch x86_64 -mmacosx-version-min=11.0 \
    -install_name @rpath/libwarpzone.dylib -o "$dir/libwarpzone.dylib" \
    -Wl,-all_load "$wz/lib/libwarpzone.a" \
    $(head -n 1 "$wz/NATIVE_LIBS.txt" | sed 's/^native-static-libs: *//')
  docs="$app/Contents/Resources"
else
  docs="$dir"
  cp "$wz/lib/$wzlib" "$dir/"
fi
cp "$bin" "$dir/$exe"
$strip "$dir/$exe" 2>/dev/null || true
cp VERA.INI.example LICENSE-GPL "$docs/"; cp -r LICENSES "$docs/"
mkdir -p "$docs/licenses/libwarpzone"
cp "$wz/LICENSE-APACHE" "$wz/LICENSE-MIT" "$wz/THIRD-PARTY-NOTICES.html" "$docs/licenses/libwarpzone/"
sed -e "s/@VERSION@/$version/" -e "s/@UPSTREAM@/${upstream:-unknown}/" "packaging/warpzone/README-$platform.txt" > "$docs/README.txt"
[ -z "$upstream" ] || git diff "$upstream" HEAD > "$docs/warpzone.patch"
case "$platform" in
windows)
  # The mingw build links its C runtime statically except for these, which
  # Windows does not ship.
  for dll in $(x86_64-w64-mingw32-objdump -p "$dir/$exe" | grep -o 'lib[a-z0-9_+-]*\.dll' | sort -u); do
    src=$(x86_64-w64-mingw32-gcc -print-file-name="$dll")
    [ -f "$src" ] && cp "$src" "$dir/" || { echo "missing $dll" >&2; exit 2; }
  done
  rm -f "$out/$name.zip"
  python3 - "$out" "$name" <<'PY'
import os, sys, zipfile
out, name = sys.argv[1], sys.argv[2]
with zipfile.ZipFile(os.path.join(out, name + ".zip"), "w", zipfile.ZIP_DEFLATED) as z:
    for d, _, files in os.walk(os.path.join(out, name)):
        for f in sorted(files):
            p = os.path.join(d, f)
            z.write(p, os.path.relpath(p, out))
PY
  echo "$out/$name.zip" ;;
macos)
  codesign --force --sign - "$dir/libwarpzone.dylib"
  codesign --force --sign - "$out/$name/VERA20K.app"
  codesign --verify --strict "$out/$name/VERA20K.app"
  tar -C "$out" -czf "$out/$name.tar.gz" "$name"
  echo "$out/$name.tar.gz" ;;
*)
  tar -C "$out" -czf "$out/$name.tar.gz" "$name"
  echo "$out/$name.tar.gz" ;;
esac
