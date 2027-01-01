#!/bin/sh
# Build slate.app and zip it, as target/slate.app and target/slate-<version>-<arch>.zip.
set -eu
cd "$(dirname "$0")/.."

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app=target/slate.app
zip=target/slate-$version-$(uname -m).zip

cargo build --release --locked
rm -rf "$app" "$zip"
mkdir -p "$app/Contents/MacOS"
cp target/release/slate "$app/Contents/MacOS/slate"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>slate</string>
  <key>CFBundleIdentifier</key><string>com.tw050x.slate</string>
  <key>CFBundleName</key><string>slate</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
# Signed for no one in particular: enough to run, but not notarised by Apple.
codesign --force --sign - "$app"
ditto -c -k --keepParent "$app" "$zip"
echo "$zip"
