#!/bin/zsh
# Builds Cleaner.app into ./dist (and with --install copies it to /Applications).
# TARGETS="aarch64-apple-darwin x86_64-apple-darwin" builds one universal app
# for those targets; without it the app is built for this Mac only.
set -euo pipefail
cd "$(dirname "$0")"

TARGETS=(${=TARGETS:-})
if (( ${#TARGETS} )); then
  cargo build --release --locked --target=${^TARGETS}
else
  cargo build --release --locked
fi

APP=dist/Cleaner.app
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
if (( ${#TARGETS} )); then
  lipo -create -output "$APP/Contents/MacOS/Cleaner" target/${^TARGETS}/release/cleaner
else
  cp target/release/cleaner "$APP/Contents/MacOS/Cleaner"
fi

# App icon: assets/icon.png (1024px, regenerate with `swift assets/make_icon.swift`) -> .icns
ICONSET=$(mktemp -d)/AppIcon.iconset
mkdir -p "$ICONSET"
for s in 16 32 128 256 512; do
  sips -z $s $s assets/icon.png --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  sips -z $((s*2)) $((s*2)) assets/icon.png --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Cleaner</string>
  <key>CFBundleDisplayName</key><string>Cleaner</string>
  <key>CFBundleIdentifier</key><string>local.cleaner</string>
  <key>CFBundleExecutable</key><string>Cleaner</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleVersion</key><string>$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)</string>
  <key>CFBundleShortVersionString</key><string>$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSAppleEventsUsageDescription</key><string>Cleaner asks Finder to empty the Trash, the same as the Empty Trash command.</string>
</dict>
</plist>
PLIST

# Signing. macOS ties the Full Disk Access grant to the app's signature:
# - with a real certificate the grant is tied to bundle id + certificate and
#   survives rebuilds;
# - with an ad-hoc signature ("-") it is tied to this exact build's hash, so it
#   has to be granted again after every rebuild.
# Override with CODESIGN_IDENTITY="..." (name or SHA-1 from
# `security find-identity -v -p codesigning`).
IDENTITY="${CODESIGN_IDENTITY:-$(security find-identity -v -p codesigning \
  | grep -E '"(Apple Development|Developer ID Application|Cleaner Self-Signed)' \
  | head -1 | awk '{print $2}' || true)}"
# A self-made certificate isn't trusted by macOS, so it is not among the valid ones (-v).
# It signs just as well, and keeps the grant.
if [[ -z "$IDENTITY" ]]; then
  IDENTITY="$(security find-identity -p codesigning | grep '"Cleaner Self-Signed"' | head -1 | awk '{print $2}' || true)"
fi
if [[ -z "$IDENTITY" ]]; then
  echo "warning: no code-signing certificate found, using ad-hoc signature" >&2
  IDENTITY="-"
fi
# The hardened runtime keeps other programs from loading their code into Cleaner and using its
# access to the disk. Asking Finder to empty the Trash has to be allowed explicitly then.
ENTITLEMENTS=$(mktemp)
cat > "$ENTITLEMENTS" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>com.apple.security.automation.apple-events</key><true/>
</dict>
</plist>
PLIST
codesign --force --deep --timestamp=none --options runtime --entitlements "$ENTITLEMENTS" --sign "$IDENTITY" "$APP"
rm -f "$ENTITLEMENTS"
codesign -d -r- "$APP" 2>&1 | grep designated

if [[ "${1:-}" == "--install" ]]; then
  rm -rf /Applications/Cleaner.app
  cp -R "$APP" /Applications/
  echo "Installed: /Applications/Cleaner.app"
else
  echo "Built: $PWD/$APP"
fi
