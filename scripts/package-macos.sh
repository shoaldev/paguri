#!/usr/bin/env bash
# Wraps a built paguri binary in Paguri.app and zips it.
# Usage: scripts/package-macos.sh <target-triple> <version> <out-dir>
# With PAGURI_SIGN_IDENTITY set (the release workflow: the SHA-1 of the
# self-signed Paguri certificate) the app is signed with it, so every release
# keeps the same identity and the keychain does not ask again after an update
# (011 research R2); otherwise it is signed ad hoc. Neither is a Developer
# ID and the app is not notarized: Gatekeeper still asks once, but the bundle
# is consistent, so macOS does not call it damaged.
set -euo pipefail

target=${1:?target}
version=${2:?version}
out=${3:?out dir}
root="$(git rev-parse --show-toplevel)"
bin="$root/target/$target/release/paguri"
arch=${target%%-*}

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app="$work/Paguri.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$bin" "$app/Contents/MacOS/paguri"

# App icon from the brand SVG (rsvg-convert: `brew install librsvg`).
command -v rsvg-convert >/dev/null || { echo "rsvg-convert is missing: the app would have no icon" >&2; exit 1; }
set_dir="$work/Paguri.iconset"
mkdir "$set_dir"
for size in 16 32 128 256 512; do
  rsvg-convert -w $size -h $size "$root/assets/brand/paguri-app-icon.svg" -o "$set_dir/icon_${size}x${size}.png"
  rsvg-convert -w $((size * 2)) -h $((size * 2)) "$root/assets/brand/paguri-app-icon.svg" -o "$set_dir/icon_${size}x${size}@2x.png"
done
iconutil -c icns "$set_dir" -o "$app/Contents/Resources/Paguri.icns"

short_version=${version%%-*}
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Paguri</string>
  <key>CFBundleDisplayName</key><string>Paguri</string>
  <key>CFBundleIdentifier</key><string>dev.shoal.Paguri</string>
  <key>CFBundleExecutable</key><string>paguri</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$short_version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>CFBundleIconFile</key><string>Paguri</string>
  <!-- Else macOS slows the clock of a hidden app and keys are renewed late (008). -->
  <key>LSAppNapIsDisabled</key><true/>
</dict>
</plist>
PLIST

# One signature over the whole bundle, after its last change.
codesign --force --deep --sign "${PAGURI_SIGN_IDENTITY:--}" "$app"
codesign --verify --deep --strict "$app"

mkdir -p "$out"
zip_name="paguri-$version-macos-$arch.zip"
ditto -c -k --keepParent "$app" "$out/$zip_name"
echo "$out/$zip_name"
