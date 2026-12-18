#!/bin/sh
set -eu

project=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
version=$(python3 "$project/version.py")
build_root=${MARFIL_BUILD_ROOT:-"$project/build"}
app="$project/dist/Marfil Player.app/Contents"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$build_root/target}"
cmake -S "$project/native" -B "$build_root/native" -DCMAKE_BUILD_TYPE=Release
cmake --build "$build_root/native" --config Release --parallel
cargo build --release --locked --manifest-path "$project/Cargo.toml"
mkdir -p "$app/MacOS" "$app/Resources"
cmake --install "$build_root/native" --config Release --component MarfilRuntime --prefix "$app/MacOS"
cp "$CARGO_TARGET_DIR/release/marfil-player" "$app/MacOS/Marfil Player"
cp "$project/src/assets/marfil.icns" "$app/Resources/Marfil.icns"
cp "$project/src/assets/streamline/Material-Symbols-LICENSE.txt" "$app/Resources/Material-Symbols-LICENSE.txt"
cp "$project/src/assets/Barlow-OFL.txt" "$app/Resources/Barlow-OFL.txt"
cp "$project/src/assets/Bravura-LICENSE.txt" "$app/Resources/Bravura-LICENSE.txt"
cp "$project/LICENSE" "$app/Resources/LICENSE.txt"
cat > "$app/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Marfil Player</string>
  <key>CFBundleIdentifier</key><string>org.marfil.player</string>
  <key>CFBundleExecutable</key><string>Marfil Player</string>
  <key>CFBundleIconFile</key><string>Marfil.icns</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
codesign --force --sign - "$app/MacOS/libmarfil_host.dylib"
codesign --force --sign - "$app/.."
