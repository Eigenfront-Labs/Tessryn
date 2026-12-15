#!/bin/sh
# Runs the B02 spike on the one Android device or emulator adb can see with one
# renderer, puts it through background, resume and rotation, and records the report
# under benches/spikes/renderer/.
#
#   SPIKE_RENDERER=vello_gpu platform/android-spike/run.sh [--no-build]
#
# SPIKE_RENDERER is rects, vello or vello_gpu (the default). Android apps get no
# command line, so this writes the name to the app's files/renderer.
#
# SPIKE_TAG=gpu-host adds "-gpu-host" to the report's file name, for a second run on
# the same device with different settings (here, an emulator started with -gpu host).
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
[ "${1:-}" = "--no-build" ] || platform/android-spike/build.sh >/dev/null

sdk=${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}
for guess in "$HOME/Library/Android/sdk" /Users/Shared/Android/sdk "$HOME/Android/Sdk"; do
  [ -n "$sdk" ] || { [ -d "$guess" ] && sdk=$guess; }
done
adb="$sdk/platform-tools/adb"
pkg=dev.tessryn.spike
prop() { "$adb" shell getprop "$1" | tr -d '\r'; }
[ "$("$adb" get-state 2>/dev/null)" = device ] || { echo "no Android device or emulator connected" >&2; exit 1; }

if [ "$(prop ro.kernel.qemu)" = 1 ]; then kind=emulator; else kind=device; fi
model="$(prop ro.product.manufacturer) $(prop ro.product.model)"
os="Android $(prop ro.build.version.release) (API $(prop ro.build.version.sdk), $(prop ro.product.cpu.abi))"

"$adb" install -r target/android-spike/TessrynSpike.apk >/dev/null
"$adb" shell am force-stop $pkg
"$adb" shell run-as $pkg rm -f files/tessryn-spike-report.json
"$adb" shell run-as $pkg mkdir -p files
"$adb" shell "echo $renderer | run-as $pkg sh -c 'cat > files/renderer'"
"$adb" shell "echo $suite | run-as $pkg sh -c 'cat > files/suite'"
start() { "$adb" shell am start -n $pkg/android.app.NativeActivity >/dev/null 2>&1; }

start
if [ -n "$stress" ]; then wait_for_suite "$adb exec-out run-as $pkg cat files/tessryn-spike-report.json"; else sleep 25; fi
"$adb" shell input keyevent KEYCODE_HOME; sleep 3
start; sleep 4
accel=$("$adb" shell settings get system accelerometer_rotation | tr -d '\r')
rotation=$("$adb" shell settings get system user_rotation | tr -d '\r')
"$adb" shell settings put system accelerometer_rotation 0
"$adb" shell settings put system user_rotation 1; sleep 4
"$adb" shell settings put system user_rotation 0; sleep 4
"$adb" shell settings put system accelerometer_rotation "$accel"
[ "$rotation" = null ] || "$adb" shell settings put system user_rotation "$rotation"

tmp=$(mktemp)
"$adb" exec-out run-as $pkg cat files/tessryn-spike-report.json > "$tmp"
"$adb" shell am force-stop $pkg
slug=$(printf '%s' "$model" | tr 'A-Z ' 'a-z-' | tr -cd 'a-z0-9-')
out="benches/spikes/renderer/$(date +%Y-%m-%d)-android-$kind-$slug${SPIKE_TAG:+-$SPIKE_TAG}-$renderer${stress:+-stress}.json"
if [ -n "$stress" ]; then first="launch: offscreen stress checks, then every scene 3 s"; else first="launch: $renderer checks, then run (25 s)"; fi
node tools/spike-record.mjs --kind "$kind" --device "$model" --os "$os" --report "$tmp" \
  --step "$first" --step "home button: background" --step "relaunch: resume, run 4 s" \
  --step "rotate to landscape, run 4 s" --step "rotate to portrait, run 4 s" > "$out"
rm -f "$tmp"
echo "$out"
