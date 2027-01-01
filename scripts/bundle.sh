#!/bin/sh
# Build slate as an app in target/, and zip it as target/slate-mac-<arch>.zip.
#
# SIGN_IDENTITY signs it with that certificate from the keychain, ready for Apple to notarise.
# Without it the app is "slate development", which macOS keeps apart from an installed slate. It
# runs on this Mac but isn't notarised, and never updates itself.
set -eu
cd "$(dirname "$0")/.."

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
if [ -n "${SIGN_IDENTITY:-}" ]; then
  name=slate id=com.tw050x.slate
else
  name="slate development" id=com.tw050x.slate.development
fi
app=target/$name.app
zip=target/slate-mac-$(uname -m).zip

cargo build --release --locked
rm -rf "$app" "$zip"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/slate "$app/Contents/MacOS/$name"
# The slate command, which src/cli.rs puts on the path of every pane.
mkdir "$app/Contents/Resources/bin"
ln -s "../../MacOS/$name" "$app/Contents/Resources/bin/slate"
cp assets/icon.icns "$app/Contents/Resources/icon.icns"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>$name</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundleIdentifier</key><string>$id</string>
  <key>CFBundleName</key><string>$name</string>
  <key>CFBundleDisplayName</key><string>$name</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSAppleEventsUsageDescription</key><string>A program running in slate wants to control another app.</string>
  <key>NSMicrophoneUsageDescription</key><string>A program running in slate wants to use the microphone.</string>
</dict>
</plist>
PLIST
if [ -n "${SIGN_IDENTITY:-}" ]; then
  codesign --force --options runtime --timestamp --entitlements assets/entitlements.plist \
    --sign "$SIGN_IDENTITY" "$app"
else
  codesign --force --sign - "$app"
fi
ditto -c -k --keepParent "$app" "$zip"
echo "$zip"
