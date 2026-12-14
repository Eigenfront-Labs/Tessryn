#!/bin/sh
# Runs the B02 spike on this Mac for 6 seconds, resizing its window once, and
# records the report under benches/spikes/renderer/.
#
#   platform/macos-spike/run.sh
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"
tmp=$(mktemp)
cargo run --locked --release -q -p tessryn-spike -- --seconds 6 --resize-after 2 --report "$tmp"
chip=$(sysctl -n machdep.cpu.brand_string)
os="macOS $(sw_vers -productVersion)"
slug=$(printf '%s' "$chip" | tr 'A-Z ' 'a-z-' | tr -cd 'a-z0-9-')
out="benches/spikes/renderer/$(date +%Y-%m-%d)-macos-$slug.json"
node tools/spike-record.mjs --kind desktop --device "$chip Mac" --os "$os" --report "$tmp" \
  --step "launch, run 2 s" --step "resize the window to 3/4, run 4 s" > "$out"
rm -f "$tmp"
echo "$out"
