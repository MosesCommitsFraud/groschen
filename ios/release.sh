#!/bin/zsh
# Archives the app for TestFlight. Uploads nothing: that is done by hand in Xcode, see docs/TESTFLIGHT.md.
#   ios/release.sh              signed, needs Config/Local.xcconfig
#   ios/release.sh --unsigned   only to see whether it builds
set -euo pipefail
cd "${0:A:h}"
signing=()
if [[ "${1:-}" == --unsigned ]]; then
  signing=(CODE_SIGNING_ALLOWED=NO)
elif ! grep -qE '^ *DEVELOPMENT_TEAM *= *[A-Z0-9]{10}' Config/Local.xcconfig 2>/dev/null || ! grep -qE '^ *GROSCHEN_BUNDLE_ID *= *[^ ]' Config/Local.xcconfig || grep -qE 'com\.example|ABCDE12345' Config/Local.xcconfig; then
  echo "Config/Local.xcconfig fehlt oder ist unvollständig, Vorlage: Config/Local.example.xcconfig" >&2
  exit 1
fi
if [[ -n "$(git status --porcelain)" ]]; then
  echo "Achtung: Es gibt Änderungen, die nicht im Git sind." >&2
fi
./build-core.sh
xcodegen --quiet
archive=build/Groschen.xcarchive
rm -rf $archive
SKIP_CORE=1 xcodebuild archive -quiet -project Groschen.xcodeproj -scheme Groschen -destination "generic/platform=iOS" \
  -derivedDataPath build/dd -archivePath $archive $signing
app=$archive/Products/Applications/Groschen.app
# no path from this Mac belongs into the app
for binary in $app/Groschen $app/PlugIns/*/GroschenShare(N) $app/PlugIns/*/GroschenWidget(N); do
  if strings - $binary | grep -q "$HOME"; then
    echo "$binary enthält Pfade von diesem Mac:" >&2
    strings - $binary | grep "$HOME" | head -3 >&2
    exit 1
  fi
done
value() { /usr/libexec/PlistBuddy -c "Print :$1" $app/Info.plist }
echo "Archiv: ${archive:A}"
echo "Version $(value CFBundleShortVersionString) ($(value CFBundleVersion)), $(value CFBundleIdentifier), $(du -sh $app | cut -f1)"
echo "Nichts wurde hochgeladen. Weiter mit: open $archive"
