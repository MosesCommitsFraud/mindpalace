#!/bin/zsh
# Builds crates/mobile for iPhone and simulator and writes the Swift side of it into ios/PalaceCore.
#   ios/build-core.sh          both, optimized (needed for a real iPhone and for releases)
#   ios/build-core.sh sim      simulator only, quick to build
# The Xcode scheme runs the first one by itself before every build.
set -euo pipefail
cd "${0:A:h}/.."
export IPHONEOS_DEPLOYMENT_TARGET=26.0
# error messages in the app name source files; without this they would contain the user name
export RUSTFLAGS="--remap-path-prefix=$HOME=/home"
out=ios/PalaceCore
if [[ "${1:-}" == sim ]]; then
  targets=(aarch64-apple-ios-sim) profile=dev folder=debug
else
  targets=(aarch64-apple-ios aarch64-apple-ios-sim) profile=ios folder=ios
fi
for t in $targets; do
  cargo rustc -p mindpalace-mobile --lib --crate-type staticlib --profile $profile --target $t
done
gen=target/palace-core
rm -rf $gen && mkdir -p $gen/headers/mindpalace_mobileFFI
lib=target/$targets[1]/$folder/libmindpalace_mobile.a
cargo run -q -p mindpalace-mobile --features bindgen --bin uniffi-bindgen-swift -- --swift-sources $lib $gen
cargo run -q -p mindpalace-mobile --features bindgen --bin uniffi-bindgen-swift -- --headers $lib $gen/headers/mindpalace_mobileFFI
cargo run -q -p mindpalace-mobile --features bindgen --bin uniffi-bindgen-swift -- --modulemap \
  --module-name mindpalace_mobileFFI --modulemap-filename module.modulemap $lib $gen/headers/mindpalace_mobileFFI
args=()
for t in $targets; do
  args+=(-library target/$t/$folder/libmindpalace_mobile.a -headers $gen/headers)
done
xcodebuild -create-xcframework $args -output $gen/PalaceCoreFFI.xcframework
# Updated in place: if the package is gone for a moment, an open Xcode loses it ("Missing package product").
mkdir -p $out/PalaceCoreFFI.xcframework $out/Sources/PalaceCore
# By content and without times, so that Xcode builds nothing again when nothing has changed.
rsync -rc --delete $gen/PalaceCoreFFI.xcframework/ $out/PalaceCoreFFI.xcframework/
rsync -rc $gen/*.swift $out/Sources/PalaceCore/
echo "Ready: $out"
