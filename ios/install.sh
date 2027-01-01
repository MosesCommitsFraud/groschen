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
xcrun devicectl list devices --json-output $list >/dev/null 2>&1 || { echo "Xcode fehlt oder ist nicht eingerichtet." >&2; exit 1 }
# name, udid, developer mode: one iPhone per line
phones=$(python3 -I -c '
import json, sys
for d in json.load(open(sys.argv[1]))["result"]["devices"]:
    h, p, c = d.get("hardwareProperties", {}), d.get("deviceProperties", {}), d.get("connectionProperties", {})
    if h.get("deviceType") == "iPhone" and h.get("reality") == "physical" and c.get("pairingState") == "paired":
        print(p.get("name", "iPhone"), h.get("udid", ""), p.get("developerModeStatus") or "", sep="\t")
' $list)
if [[ "${1:-}" == --list ]]; then
  [[ -n "$phones" ]] && print -r -- "$phones" | cut -f1 || echo "Kein iPhone gekoppelt."
  exit
fi
if [[ -z "$phones" ]]; then
  echo "Kein iPhone gefunden. Mit dem Kabel anschließen, entsperren und „Diesem Computer vertrauen“ bestätigen." >&2
  exit 1
fi
if [[ -n "${1:-}" ]]; then
  phone=$(print -r -- "$phones" | awk -F'\t' -v n="$1" '$1 == n')
  [[ -n "$phone" ]] || { echo "Kein iPhone namens „$1“. Vorhanden:" >&2; print -r -- "$phones" | cut -f1 >&2; exit 1 }
elif [[ $(print -r -- "$phones" | wc -l) -gt 1 ]]; then
  echo "Mehrere iPhones, bitte eines nennen:" >&2
  print -r -- "$phones" | cut -f1 >&2
  exit 1
else
  phone=$phones
fi
name=${phone%%$'\t'*} udid=${${phone#*$'\t'}%%$'\t'*} mode=${phone##*$'\t'}
if [[ "$mode" != enabled ]]; then
  echo "Auf „$name“ ist der Entwicklermodus aus: Einstellungen, Datenschutz & Sicherheit, Entwicklermodus." >&2
  exit 1
fi
if ! grep -qE '^ *DEVELOPMENT_TEAM *= *[A-Z0-9]{10}' Config/Local.xcconfig 2>/dev/null || ! grep -qE '^ *GROSCHEN_BUNDLE_ID *= *[^ ]' Config/Local.xcconfig || grep -qE 'com\.example|ABCDE12345' Config/Local.xcconfig; then
  echo "Config/Local.xcconfig fehlt oder ist unvollständig, Vorlage: Config/Local.example.xcconfig" >&2
  exit 1
fi
for tool in cargo xcodegen; do
  command -v $tool >/dev/null || { echo "$tool fehlt. Was gebraucht wird, steht in docs/ANLEITUNG.md unter „iPhone“." >&2; exit 1; }
done
./build-core.sh
# left behind by a build in Xcode that failed; the project would stop at it
rm -f build/core-failed
xcodegen --quiet
echo "Baue für „$name“ …"
SKIP_CORE=1 xcodebuild build -quiet -project Groschen.xcodeproj -scheme Groschen -configuration Release -destination "id=$udid" \
  -derivedDataPath build/dd -allowProvisioningUpdates -allowProvisioningDeviceRegistration
app=build/dd/Build/Products/Release-iphoneos/Groschen.app
xcrun devicectl device install app --device $udid $app >/dev/null
id=$(/usr/libexec/PlistBuddy -c "Print :CFBundleIdentifier" $app/Info.plist)
# a locked iPhone takes the app but does not start it
xcrun devicectl device process launch --device $udid $id >/dev/null 2>&1 || echo "Installiert, aber nicht gestartet. Das iPhone entsperren; beim ersten Mal dort dem Entwickler vertrauen: Einstellungen, Allgemein, VPN & Geräteverwaltung."
echo "Groschen $(/usr/libexec/PlistBuddy -c "Print :CFBundleShortVersionString" $app/Info.plist) ist auf „$name“."
