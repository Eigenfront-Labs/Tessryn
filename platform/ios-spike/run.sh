#!/bin/sh
# Runs the B02 spike on a booted iOS simulator, puts it through background and
# resume, and records the report under benches/spikes/renderer/.
#
#   platform/ios-spike/run.sh [--no-build] [SIMULATOR-UDID]
#
# simctl can't rotate a simulator, so rotation isn't part of this script; rotate by
# hand (Device > Rotate) while it runs if you want it in the report. A real iPhone
# needs a signed build; see README.md.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"
if [ "${1:-}" = "--no-build" ]; then shift; else platform/ios-spike/build.sh sim >/dev/null; fi
udid=${1:-$(xcrun simctl list devices booted | grep -oE '[0-9A-F-]{36}' | head -1)}
[ -n "$udid" ] || { echo "no booted simulator: boot one in Simulator.app" >&2; exit 1; }
bundle=dev.tessryn.spike
app=target/aarch64-apple-ios-sim/release/TessrynSpike.app

line=$(xcrun simctl list devices | grep "$udid")
name=$(printf '%s' "$line" | sed -E 's/^ *(.*) \([0-9A-F-]{36}\).*/\1/')
runtime=$(xcrun simctl list devices -j | node -e '
  const d = JSON.parse(require("fs").readFileSync(0, "utf8")).devices;
  for (const [rt, list] of Object.entries(d))
    if (list.some((x) => x.udid === process.argv[1])) console.log(rt.split(".").pop().replace(/-/g, " ").replace(/ (\d+) (\d+)$/, " $1.$2"));
' "$udid")

xcrun simctl install "$udid" "$app"
xcrun simctl terminate "$udid" $bundle 2>/dev/null || true
data=$(xcrun simctl get_app_container "$udid" $bundle data)
rm -f "$data/tmp/tessryn-spike-report.json"

xcrun simctl launch "$udid" $bundle >/dev/null; sleep 8
xcrun simctl launch "$udid" com.apple.Preferences >/dev/null; sleep 3
xcrun simctl launch "$udid" $bundle >/dev/null; sleep 5

tmp=$(mktemp)
cp "$data/tmp/tessryn-spike-report.json" "$tmp"
xcrun simctl terminate "$udid" $bundle 2>/dev/null || true
xcrun simctl terminate "$udid" com.apple.Preferences 2>/dev/null || true
slug=$(printf '%s' "$name" | tr 'A-Z ' 'a-z-' | tr -cd 'a-z0-9-')
out="benches/spikes/renderer/$(date +%Y-%m-%d)-ios-simulator-$slug.json"
node tools/spike-record.mjs --kind simulator --device "$name" --os "$runtime" --report "$tmp" \
  --step "launch, run 8 s" --step "open Settings: background" --step "relaunch: resume, run 5 s" > "$out"
rm -f "$tmp"
echo "$out"
