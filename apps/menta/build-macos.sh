#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
unset MENTA_PATCH MENTA_DATE
if [[ $# != 0 ]]; then
    if [[ $# != 2 || $1 != --paired || ! $2 =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}$ ]]; then
        echo "Usage: bash build-macos.sh [--paired YYYY-MM-DD]" >&2
        exit 2
    fi
    MENTA_PATCH=$(tr -d '\r\n' < build-number.txt)
    [[ $MENTA_PATCH =~ ^[1-9][0-9]{0,4}$ && $MENTA_PATCH -le 65535 ]]
    grep -Fxq "## 0.1.$MENTA_PATCH · $2" <(tr -d '\r' < CHANGELOG.md)
    # No etiquetar cambios pendientes con la versión anterior.
    if tr -d '\r' < CHANGELOG.md | sed -n '/^## Unreleased$/,/^## 0[.]/p' | grep -E '^-' >/dev/null; then
        echo "Unreleased changes found" >&2
        exit 1
    fi
    export MENTA_PATCH MENTA_DATE="$2"
fi
version="0.1.${MENTA_PATCH:-0}"
export MENTA_FFMPEG=/dev/null/disabled
export CMAKE_POLICY_VERSION_MINIMUM="${CMAKE_POLICY_VERSION_MINIMUM:-3.5}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-../../target}"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
# Use the same encoder sources as the Windows package.
echo "ddfe36cab873794038ae2c1210557ad34857a4b6bdc515785d1da9e175b1da1e  vendor/lame/lame-3.100.tar.gz" | shasum -a 256 -c -
tar -xzf vendor/lame/lame-3.100.tar.gz -C "$tmp"
encoder="$tmp/libmp3lame.dylib"
(
    cd "$tmp/lame-3.100"
    sed -i '' '/^lame_init_old$/d' include/libmp3lame.sym
    CFLAGS="-O3 -Wno-error=implicit-function-declaration -Wno-error=incompatible-pointer-types" \
        ./configure --build=aarch64-apple-darwin --disable-frontend --disable-decoder --disable-static --enable-shared --prefix="$tmp/install"
    make -C libmp3lame -j 3
    cp -L libmp3lame/.libs/libmp3lame.dylib "$encoder"
)
install_name_tool -id @rpath/libmp3lame.dylib "$encoder"
lipo -verify_arch arm64 "$encoder"
if otool -L "$encoder" | grep -E '/opt/homebrew|/usr/local'; then exit 1; fi
codesign --force --sign - "$encoder"
export MENTA_TEST_LAME="$encoder"
cargo test --locked --release
cargo build --locked --release

mkdir -p Menta
app="$tmp/Menta.app"
contents="$app/Contents"
mkdir -p "$contents/MacOS" "$contents/Resources" "$tmp/Menta.iconset"
cp "$CARGO_TARGET_DIR/release/menta" "$contents/MacOS/Menta"
cp ../../LICENSE "$contents/Resources/LICENSE.txt"
cp ../../crates/audio-engine/LICENSE "$contents/Resources/audio-engine-LICENSE.txt"
cp ../../vendor/cpal/LICENSE "$contents/Resources/CPAL-LICENSE.txt"
for license in LICENSE-APACHE LICENSE-MIT; do
    cp "../../vendor/plughost-helper/$license" "$contents/Resources/plughost-helper-$license.txt"
done
cp assets/*.txt assets/Symphonia-0.5.5-menta1.zip "$contents/Resources/"
for n in 16 32 128 256 512; do
    for scale in 1 2; do
        size=$((n * scale))
        suffix=""
        if [[ $scale == 2 ]]; then suffix="@2x"; fi
        sips -z "$size" "$size" assets/mac.png --out "$tmp/Menta.iconset/icon_${n}x${n}${suffix}.png" >/dev/null
    done
done
iconutil -c icns "$tmp/Menta.iconset" -o "$contents/Resources/Menta.icns"
cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>Menta</string>
<key>CFBundleName</key><string>Menta</string>
<key>CFBundleIconFile</key><string>Menta</string>
<key>CFBundleIdentifier</key><string>local.menta.editor</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSMicrophoneUsageDescription</key><string>Record audio into a new Menta document.</string>
</dict></plist>
PLIST
plutil -lint "$contents/Info.plist"
mkdir -p "$contents/Frameworks"
lib="$contents/Frameworks/libmp3lame.dylib"
cp "$encoder" "$lib"
cp vendor/lame/{LAME-LICENSE.txt,lame-3.100.tar.gz} "$contents/Resources/"
echo "LAME 3.100 (LGPL v2), built from bundled source without the obsolete lame_init_old export. See build-macos.sh. https://lame.sourceforge.io/" > "$contents/Resources/LAME-NOTICE.txt"
codesign --force --sign - "$lib"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
ditto -c -k --keepParent "$app" "$tmp/Menta-macOS.zip"
cp "$tmp/Menta-macOS.zip" Menta/Menta-macOS.zip
cmp "$tmp/Menta-macOS.zip" Menta/Menta-macOS.zip
echo "Menta/Menta-macOS.zip"
