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

start() {
  ./watched.py "$1/start" 7 xcrun simctl bootstatus "$device" -b || return
  for _ in {1..30}; do
    load=$(sysctl -n vm.loadavg | awk '{print int($2)}')
    [ "$load" -lt 6 ] && break
    sleep 10
  done
  echo "load when the tests begin: $load"
  # a machine this busy has never got through, whatever it was given to test
  [ "${load:-0}" -lt 60 ] || return 75
}
run() {
  start "$1" || return
  ./watched.py "$1" "$2" xcodebuild test-without-building -project Groschen.xcodeproj -scheme "$3" -derivedDataPath build/dd \
    -destination "id=$device" -parallel-testing-enabled NO -collect-test-diagnostics never ARCHS=arm64
}

run "$1" "$2" "$3"
code=$?
# 75: it stood still or was choked before anything of ours had run. Whatever fails or hangs in the app or in a test stays a failure.
if [ $code = 75 ]; then
  echo "::warning::The simulator never got to the app, once more with a fresh one"
  xcrun simctl erase "$device"
  run "$1/second" "$2" "$3"
  code=$?
fi
exit $code
