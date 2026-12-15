#!/bin/sh
# Runs the B02 spike on this Mac for 6 seconds with one renderer, resizing its
# window once, and records the report under benches/spikes/renderer/.
#
#   SPIKE_RENDERER=vello_gpu platform/macos-spike/run.sh
#
# SPIKE_RENDERER is rects, vello or vello_gpu (the default).
set -eu
renderer=${SPIKE_RENDERER:-vello_gpu}
case "$renderer" in rects|vello|vello_gpu|cpu) ;; *) echo "unknown renderer $renderer: rects, vello, vello_gpu or cpu" >&2; exit 1 ;; esac
# SPIKE_SUITE=stress plays the hard-core stress scenes (cpu or vello_gpu only).
suite=${SPIKE_SUITE:-plain}
case "$suite" in plain) stress= ;; stress) stress=1 ;; *) echo "unknown suite $suite: plain or stress" >&2; exit 1 ;; esac

root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"
tmp=$(mktemp)
if [ -n "$stress" ]; then
  # 12 scenes of 3 s, then the resize; SPIKE_SNAPSHOTS=dir also writes their pictures.
  cargo run --locked --release -q -p tessryn-spike -- --renderer "$renderer" --stress \
    --seconds 44 --resize-after 38 --report "$tmp" ${SPIKE_SNAPSHOTS:+--snapshots "$SPIKE_SNAPSHOTS"}
  steps='--step "launch: offscreen stress checks, then every scene 3 s" --step "resize the window to 3/4, run 6 s"'
else
  cargo run --locked --release -q -p tessryn-spike -- --renderer "$renderer" --seconds 6 --resize-after 2 --report "$tmp"
  steps='--step "launch: '"$renderer"' checks, then run 2 s" --step "resize the window to 3/4, run 4 s"'
fi
chip=$(sysctl -n machdep.cpu.brand_string)
os="macOS $(sw_vers -productVersion)"
slug=$(printf '%s' "$chip" | tr 'A-Z ' 'a-z-' | tr -cd 'a-z0-9-')
out="benches/spikes/renderer/$(date +%Y-%m-%d)-macos-$slug-$renderer${stress:+-stress}.json"
eval node tools/spike-record.mjs --kind desktop --device '"$chip Mac"' --os '"$os"' --report '"$tmp"' "$steps" > "$out"
rm -f "$tmp"
echo "$out"
