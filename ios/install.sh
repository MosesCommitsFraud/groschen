#!/bin/zsh
# Builds the app and puts it on an iPhone that is connected to this Mac, by cable or in the same network. No TestFlight.
#   ios/install.sh              the only iPhone there is
#   ios/install.sh "<name>"     the one with this name, as Xcode shows it
#   ios/install.sh --list       which iPhones this Mac knows
# Needs Config/Local.xcconfig with your team. The first time Xcode creates in the team what is missing: the three app ids,
# the app group and the profiles. On the iPhone the developer mode has to be on (Settings, Privacy & Security).
set -euo pipefail
cd "${0:A:h}"
list=$(mktemp)
trap 'rm -f $list' EXIT
xcrun devicectl list devices --json-output $list >/dev/null 2>&1 || { echo "Xcode is missing or not set up." >&2; exit 1 }
# name, udid, developer mode: one iPhone per line
phones=$(python3 -I -c '
import json, sys
for d in json.load(open(sys.argv[1]))["result"]["devices"]:
    h, p, c = d.get("hardwareProperties", {}), d.get("deviceProperties", {}), d.get("connectionProperties", {})
    if h.get("deviceType") == "iPhone" and h.get("reality") == "physical" and c.get("pairingState") == "paired":
        print(p.get("name", "iPhone"), h.get("udid", ""), p.get("developerModeStatus") or "", sep="\t")
' $list)
if [[ "${1:-}" == --list ]]; then
  [[ -n "$phones" ]] && print -r -- "$phones" | cut -f1 || echo "No iPhone is paired."
  exit
fi
if [[ -z "$phones" ]]; then
  echo "No iPhone found. Connect it by cable, unlock it and confirm “Trust This Computer”." >&2
  exit 1
fi
if [[ -n "${1:-}" ]]; then
  phone=$(print -r -- "$phones" | awk -F'\t' -v n="$1" '$1 == n')
  [[ -n "$phone" ]] || { echo "No iPhone named “$1”. Available:" >&2; print -r -- "$phones" | cut -f1 >&2; exit 1 }
elif [[ $(print -r -- "$phones" | wc -l) -gt 1 ]]; then
  echo "Several iPhones, please name one:" >&2
  print -r -- "$phones" | cut -f1 >&2
  exit 1
else
  phone=$phones
fi
name=${phone%%$'\t'*} udid=${${phone#*$'\t'}%%$'\t'*} mode=${phone##*$'\t'}
if [[ "$mode" != enabled ]]; then
  echo "Developer Mode is off on “$name”: Settings, Privacy & Security, Developer Mode." >&2
  exit 1
fi
if ! grep -qE '^ *DEVELOPMENT_TEAM *= *[A-Z0-9]{10}' Config/Local.xcconfig 2>/dev/null || ! grep -qE '^ *GROSCHEN_BUNDLE_ID *= *[^ ]' Config/Local.xcconfig || grep -qE 'com\.example|ABCDE12345' Config/Local.xcconfig; then
  echo "Config/Local.xcconfig is missing or incomplete, template: Config/Local.example.xcconfig" >&2
  exit 1
fi
for tool in cargo xcodegen; do
  command -v $tool >/dev/null || { echo "$tool is missing. What is needed is listed in docs/GUIDE.md under “iPhone”." >&2; exit 1; }
done
./build-core.sh
# left behind by a build in Xcode that failed; the project would stop at it
rm -f build/core-failed
xcodegen --quiet
echo "Building for “$name” …"
SKIP_CORE=1 xcodebuild build -quiet -project Groschen.xcodeproj -scheme Groschen -configuration Release -destination "id=$udid" \
  -derivedDataPath build/dd -allowProvisioningUpdates -allowProvisioningDeviceRegistration
app=build/dd/Build/Products/Release-iphoneos/Groschen.app
xcrun devicectl device install app --device $udid $app >/dev/null
id=$(/usr/libexec/PlistBuddy -c "Print :CFBundleIdentifier" $app/Info.plist)
# a locked iPhone takes the app but does not start it
xcrun devicectl device process launch --device $udid $id >/dev/null 2>&1 || echo "Installed but not started. Unlock the iPhone; the first time, trust the developer there: Settings, General, VPN & Device Management."
echo "Groschen $(/usr/libexec/PlistBuddy -c "Print :CFBundleShortVersionString" $app/Info.plist) is on “$name”."
