#!/bin/sh
# Runs the B02 spike on a booted iOS simulator with one renderer, puts it through
# background and resume, and records the report under benches/spikes/renderer/.
#
#   SPIKE_RENDERER=vello_gpu platform/ios-spike/run.sh [--no-build] [SIMULATOR-UDID]
#
# SPIKE_RENDERER is rects, vello or vello_gpu (the default).
#
# simctl can't rotate a simulator, so rotation isn't part of this script; rotate by
# hand (Device > Rotate) while it runs if you want it in the report. A real iPhone
# needs a signed build; see README.md.
set -eu
renderer=${SPIKE_RENDERER:-vello_gpu}
case "$renderer" in rects|vello|vello_gpu|cpu) ;; *) echo "unknown renderer $renderer: rects, vello, vello_gpu or cpu" >&2; exit 1 ;; esac
# SPIKE_SUITE=stress plays the hard-core stress scenes (cpu or vello_gpu only).
suite=${SPIKE_SUITE:-plain}
case "$suite" in plain) stress= ;; stress) stress=1 ;; *) echo "unknown suite $suite: plain or stress" >&2; exit 1 ;; esac
# Waits until the report says every stress scene has played, up to 6 minutes.
wait_for_suite() {
  for _ in $(seq 1 180); do
    $1 2>/dev/null | grep -q '"completed": true' && return 0
    sleep 2
  done
  echo "the stress suite didn't finish in 6 minutes" >&2
}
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

report="$data/tmp/tessryn-spike-report.json"
xcrun simctl launch "$udid" $bundle --renderer "$renderer" ${stress:+--stress} >/dev/null
if [ -n "$stress" ]; then wait_for_suite "cat $report"; else sleep 20; fi
xcrun simctl launch "$udid" com.apple.Preferences >/dev/null; sleep 3
xcrun simctl launch "$udid" $bundle --renderer "$renderer" ${stress:+--stress} >/dev/null; sleep 5

tmp=$(mktemp)
cp "$data/tmp/tessryn-spike-report.json" "$tmp"
xcrun simctl terminate "$udid" $bundle 2>/dev/null || true
xcrun simctl terminate "$udid" com.apple.Preferences 2>/dev/null || true
slug=$(printf '%s' "$name" | tr 'A-Z ' 'a-z-' | tr -cd 'a-z0-9-')
out="benches/spikes/renderer/$(date +%Y-%m-%d)-ios-simulator-$slug-$renderer${stress:+-stress}.json"
if [ -n "$stress" ]; then first="launch: offscreen stress checks, then every scene 3 s"; else first="launch: $renderer checks, then run (20 s)"; fi
node tools/spike-record.mjs --kind simulator --device "$name" --os "$runtime" --report "$tmp" \
  --step "$first" --step "open Settings: background" --step "relaunch: resume, run 5 s" > "$out"
rm -f "$tmp"
echo "$out"
