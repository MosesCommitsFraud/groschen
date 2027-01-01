#!/bin/sh
# Builds Groschen.app and a disk image in target/mac, for the processor of this Mac. Signed only for this computer
# ("ad hoc"): on another Mac it has to be allowed once in the system settings.
#   scripts/mac-app.sh [release|dev]
set -eu
cd "$(dirname "$0")/.."
profile=${1:-release}
version=$(sed -n 's/^version = "\([0-9.]*\)"$/\1/p' Cargo.toml | head -1)
target=$(cargo metadata --no-deps --format-version 1 | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')
exe=$(cargo build -p groschen --bin groschen --profile "$profile" --locked --message-format=json-render-diagnostics | sed -n 's/.*"executable":"\([^"]*\/groschen\)".*/\1/p' | tail -1)
out=$target/mac
app=$out/Groschen.app
rm -rf "$app" "$out/dmg"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/Lizenzen" "$out/dmg"
cp "$exe" "$app/Contents/MacOS/Groschen"
cp assets/icon.icns "$app/Contents/Resources/"
cp LICENSE "$app/Contents/Resources/Lizenzen/"
cp crates/app/assets/icons/LICENSE.txt "$app/Contents/Resources/Lizenzen/Phosphor Icons.txt"
cp crates/export/fonts/OFL-IBMPlexSans.txt "$app/Contents/Resources/Lizenzen/IBM Plex Sans.txt"
cp crates/app/assets/fonts/OFL-FamiljenGrotesk.txt "$app/Contents/Resources/Lizenzen/Familjen Grotesk.txt"
cp crates/app/assets/fonts/OFL-GeistMono.txt "$app/Contents/Resources/Lizenzen/Geist Mono.txt"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>Groschen</string>
    <key>CFBundleDisplayName</key><string>Groschen</string>
    <key>CFBundleIdentifier</key><string>io.github.mosescommitsfraud.groschen.desktop</string>
    <key>CFBundleExecutable</key><string>Groschen</string>
    <key>CFBundleIconFile</key><string>icon</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>CFBundleDevelopmentRegion</key><string>de</string>
    <key>LSMinimumSystemVersion</key><string>13.0</string>
    <key>LSApplicationCategoryType</key><string>public.app-category.finance</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSMicrophoneUsageDescription</key><string>Zum Diktieren von Belegen.</string>
    <key>CFBundleURLTypes</key>
    <array><dict>
        <key>CFBundleURLName</key><string>Groschen</string>
        <key>CFBundleURLSchemes</key><array><string>groschen</string></array>
    </dict></array>
</dict>
</plist>
PLIST
plutil -lint -s "$app/Contents/Info.plist"
codesign --force --sign - --timestamp=none "$app"
codesign --verify --strict "$app"
cp -R "$app" "$out/dmg/"
ln -s /Applications "$out/dmg/Programme"
hdiutil create -quiet -ov -fs HFS+ -volname "Groschen" -srcfolder "$out/dmg" -format UDZO "$out/Groschen-$version.dmg"
rm -rf "$out/dmg"
echo "$out/Groschen-$version.dmg"
