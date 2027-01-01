#!/bin/bash
# For the machines of the CI, which have three cores and little memory. Everything has to be built before.
#   ios/ci-test.sh <folder> <minutes> <scheme>
# The first start of a simulator keeps such a machine busy for minutes, and a test run that begins meanwhile may never get
# to the app. So: start it, wait until it is quiet, and only then test.
set -uo pipefail
[ -n "${CI:-}" ] || { echo "only for the CI: it stops every simulator"; exit 2; }
cd "$(dirname "$0")"
phones=$(xcrun simctl list devices available | grep -E "^ +iPhone")
echo "$phones"
# a small one, if there is one
line=$(grep -m1 -E "iPhone (SE|[0-9]+e) " <<< "$phones" || head -1 <<< "$phones")
device=$(grep -oE "[0-9A-F]{8}-[0-9A-F-]{27}" <<< "$line")
echo "taken: $line"

# What a fresh simulator does for itself after it has started. On three cores it can go on for a quarter of an hour, and
# meanwhile the tests are not even begun. None of it is needed to start the app: it is held, not ended, so nothing
# starts it again.
IDLE='siriactionsd|assistantd|maild|assetsd|axassetsd|cloudd|routined|passd|fitcored|geod|amsengagementd|healthd|mediaanalysisd|photoanalysisd|suggestd|spotlightknowledged'
calm() {
  pkill -STOP -f "simruntime/.*/($IDLE)( |\$)"
}
# How much of the processor is free, in percent. Not the load: it stays high for minutes after everything is quiet.
free() {
  top -l 2 -s 2 -n 0 | awk '/CPU usage/ { f = $7 } END { print int(f) }'
}
# The first start of a simulator leaves it busy for a quarter of an hour, the second one of the same is quiet almost at
# once. So it is not waited out: whatever is still busy after two minutes is started again.
start() {
  for round in $(seq "$2"); do
    ./watched.py "$1/start-$round" 7 xcrun simctl bootstatus "$device" -b || return
    for _ in {1..12}; do
      calm
      free=$(free)
      [ "$free" -ge 40 ] && break 2
      sleep 8
    done
    echo "start $round: only $free % of the processor is free"
    if [ "$round" -lt "$2" ]; then
      # the way watched.py does it: simctl may not answer on a machine like this
      sudo -n pkill -9 -f "[C]oreSimulator"
      sleep 5
    fi
  done
  echo "when the tests begin: $free % free, held: $(pgrep -f "simruntime/.*/($IDLE)( |\$)" | wc -l | tr -d ' ') processes of the simulator"
}
run() {
  start "$1" "$4" || return
  ./watched.py "$1" "$2" xcodebuild test-without-building -project Groschen.xcodeproj -scheme "$3" -derivedDataPath build/dd \
    -destination "id=$device" -parallel-testing-enabled NO -collect-test-diagnostics never ARCHS=arm64
}

run "$1" "$2" "$3" 3
code=$?
# 75: it was stopped before a test had begun. Whatever fails or hangs in a test stays a failure, and so does what happens twice.
if [ $code = 75 ]; then
  # not a fresh one: its first start is what takes so long
  echo "::warning::The simulator never got to the app, once more"
  run "$1/second" "$2" "$3" 2
  code=$?
fi
exit $code
