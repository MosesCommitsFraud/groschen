#!/bin/zsh
# Builds crates/mobile for iPhone and simulator and writes the Swift side of it into ios/GroschenCore.
#   ios/build-core.sh          both, optimized (needed for a real iPhone and for releases)
#   ios/build-core.sh sim      simulator only, quick to build
# The Xcode scheme builds what is needed by itself, see project.yml.
set -euo pipefail
cd "${0:A:h}/.."
export IPHONEOS_DEPLOYMENT_TARGET=26.0
# error messages in the app name source files; without this they would contain the user name
export RUSTFLAGS="--remap-path-prefix=$HOME=/home"
out=ios/GroschenCore
# the build folder may be shared between worktrees or set by CARGO_TARGET_DIR: cargo knows
target=$(cargo metadata --no-deps --format-version 1 | python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')
if [[ "${1:-}" == sim ]]; then
  targets=(aarch64-apple-ios-sim) profile=dev folder=debug
else
  targets=(aarch64-apple-ios aarch64-apple-ios-sim) profile=ios folder=ios
fi
for t in $targets; do
  cargo rustc -p groschen-mobile --lib --crate-type staticlib --profile $profile --target $t
done
# of its own: Xcode and a terminal may build at the same time
gen=ios/build/core-$$
trap 'rm -rf $gen' EXIT
mkdir -p $gen/headers/groschen_mobileFFI
lib=$target/$targets[1]/$folder/libgroschen_mobile.a
bindgen() { env -u RUSTFLAGS cargo run -q -p groschen-mobile --features bindgen --bin uniffi-bindgen-swift -- "$@" }
bindgen --swift-sources $lib $gen
bindgen --headers $lib $gen/headers/groschen_mobileFFI
bindgen --modulemap --module-name groschen_mobileFFI --modulemap-filename module.modulemap $lib $gen/headers/groschen_mobileFFI
args=()
for t in $targets; do
  args+=(-library $target/$t/$folder/libgroschen_mobile.a -headers $gen/headers)
done
xcodebuild -create-xcframework $args -output $gen/GroschenCoreFFI.xcframework
# Updated in place: if the package is gone for a moment, an open Xcode loses it ("Missing package product").
mkdir -p $out/GroschenCoreFFI.xcframework $out/Sources/GroschenCore
# By content and without times, so that Xcode builds nothing again when nothing has changed.
rsync -rc --delete $gen/GroschenCoreFFI.xcframework/ $out/GroschenCoreFFI.xcframework/
rsync -rc $gen/*.swift $out/Sources/GroschenCore/
echo "Ready: $out"
