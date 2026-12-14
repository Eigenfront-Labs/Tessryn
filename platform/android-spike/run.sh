#!/bin/sh
# Runs the B02 spike on the one Android device or emulator adb can see, puts it
# through background, resume and rotation, and records the report under
# benches/spikes/renderer/.
#
#   platform/android-spike/run.sh [--no-build]
set -eu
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
start() { "$adb" shell am start -n $pkg/android.app.NativeActivity >/dev/null 2>&1; }

start; sleep 8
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
out="benches/spikes/renderer/$(date +%Y-%m-%d)-android-$kind-$slug.json"
node tools/spike-record.mjs --kind "$kind" --device "$model" --os "$os" --report "$tmp" \
  --step "launch, run 8 s" --step "home button: background" --step "relaunch: resume, run 4 s" \
  --step "rotate to landscape, run 4 s" --step "rotate to portrait, run 4 s" > "$out"
rm -f "$tmp"
echo "$out"
