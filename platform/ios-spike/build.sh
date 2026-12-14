#!/bin/sh
# Builds the B02 spike as an iOS app bundle.
#
#   platform/ios-spike/build.sh [sim|device]
#
# sim (default) builds for the Apple Silicon simulator; device builds for iPhones.
# The bundle is ad-hoc signed, which the simulator accepts. A real iPhone needs it
# signed with your Apple ID's development certificate instead (see README.md).
set -eu
kind=${1:-sim}
case "$kind" in
  sim) target=aarch64-apple-ios-sim ;;
  device) target=aarch64-apple-ios ;;
  *) echo "usage: $0 [sim|device]" >&2; exit 2 ;;
esac
root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"
cargo build --locked --release -p tessryn-spike --bin tessryn-spike --target "$target"
app="target/$target/release/TessrynSpike.app"
rm -rf "$app"
mkdir -p "$app"
cp "target/$target/release/tessryn-spike" "$app/tessryn-spike"
cp platform/ios-spike/Info.plist "$app/Info.plist"
codesign --force --sign - "$app" >/dev/null
echo "$root/$app"
