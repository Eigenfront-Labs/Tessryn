#!/bin/sh
# Runs one comparison app's stress suite on one target and records the report in
# benches/comparison/results/.
#
#   benches/comparison/run.sh flutter|react-native|expo mac|ios-sim|android [--no-build]
#
# mac: the app runs in an 800 x 600 point window (Flutter only).
# ios-sim: the booted iOS simulator. Flutter can only build debug for the simulator.
# android: the one device or emulator adb sees (set ANDROID_SERIAL to pick one).
#
# Each app plays the 12 scenes for 3 seconds of drawing each, then prints its report
# as TSTRESS lines to the platform log, which this script reads back.
set -eu
# CocoaPods crashes under a non-UTF-8 locale.
export LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8
framework=$1
target=$2
build_too=1
[ "${3:-}" = "--no-build" ] && build_too=

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
log=$(mktemp)
build=release
case "$framework" in
  flutter) app="$here/flutter"; android_pkg=dev.tessryn.tessryn_compare; ios_bundle=dev.tessryn.tessrynCompare; ios_app=build/ios/iphonesimulator/Runner.app ;;
  react-native) app="$here/react-native"; android_pkg=com.tessryncomparern; ios_bundle=org.reactjs.native.example.TessrynCompareRN; ios_scheme=TessrynCompareRN ;;
  expo) app="$here/expo"; android_pkg=dev.tessryn.compare.expo; ios_bundle=dev.tessryn.compare.expo; ios_scheme=TessrynCompareExpo ;;
  *) echo "unknown framework $framework: flutter, react-native or expo" >&2; exit 1 ;;
esac
flutter_version=$(flutter --version --machine 2>/dev/null | node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>{try{console.log(JSON.parse(s).frameworkVersion)}catch{console.log("unknown")}})')

# Waits up to 4 minutes for a complete TSTRESS report in $log.
wait_for_report() {
  for _ in $(seq 1 120); do
    if node "$root/tools/compare-record.mjs" --has-report "$log"; then return 0; fi
    sleep 2
  done
  echo "no complete report after 4 minutes; log in $log" >&2
  exit 1
}

case "$target" in
  android)
    sdk=${ANDROID_HOME:-/Users/Shared/Android/sdk}
    adb="$sdk/platform-tools/adb"
    prop() { "$adb" shell getprop "$1" | tr -d '\r'; }
    if [ -n "$build_too" ]; then
      case "$framework" in
        flutter) (cd "$app" && flutter build apk --suppress-analytics --release --target-platform android-arm64 >/dev/null) ;;
        react-native) (cd "$app/android" && ./gradlew -q assembleRelease -PreactNativeArchitectures=arm64-v8a) ;;
        expo) (cd "$app" && [ -d android ] || bunx expo prebuild --platform android --no-install >/dev/null; cd "$app/android" && ./gradlew -q assembleRelease -PreactNativeArchitectures=arm64-v8a) ;;
      esac
    fi
    case "$framework" in
      flutter) apk="$app/build/app/outputs/flutter-apk/app-release.apk" ;;
      *) apk="$app/android/app/build/outputs/apk/release/app-release.apk" ;;
    esac
    if [ "$(prop ro.kernel.qemu)" = 1 ]; then kind=emulator; else kind=device; fi
    device="$(prop ro.product.manufacturer) $(prop ro.product.model)"
    os="Android $(prop ro.build.version.release) (API $(prop ro.build.version.sdk), $(prop ro.product.cpu.abi))"
    "$adb" install -r "$apk" >/dev/null
    "$adb" shell am force-stop $android_pkg
    "$adb" logcat -c
    "$adb" shell monkey -p $android_pkg -c android.intent.category.LAUNCHER 1 >/dev/null 2>&1
    for _ in $(seq 1 120); do
      "$adb" logcat -d -v raw > "$log" 2>/dev/null || true
      node "$root/tools/compare-record.mjs" --has-report "$log" && break
      sleep 2
    done
    wait_for_report
    "$adb" shell am force-stop $android_pkg
    refresh=60
    ;;
  ios-sim)
    udid=$(xcrun simctl list devices booted -j | node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>{const d=Object.values(JSON.parse(s).devices).flat().find(x=>x.state==="Booted");if(!d)process.exit(1);console.log(d.udid)})') \
      || { echo "no booted iOS simulator" >&2; exit 1; }
    if [ -n "$build_too" ]; then
      case "$framework" in
        flutter) (cd "$app" && flutter build ios --suppress-analytics --simulator --debug >/dev/null) ;;
        react-native|expo)
          if [ "$framework" = expo ] && [ ! -d "$app/ios" ]; then (cd "$app" && bunx expo prebuild --platform ios --no-install >/dev/null); fi
          (cd "$app/ios" && pod install >/dev/null)
          (cd "$app/ios" && xcodebuild -quiet -workspace "$ios_scheme.xcworkspace" -scheme "$ios_scheme" -configuration Release \
            -sdk iphonesimulator -destination "id=$udid" -derivedDataPath build CODE_SIGNING_ALLOWED=NO >/dev/null) ;;
      esac
    fi
    case "$framework" in
      flutter) bundle="$app/$ios_app"; build=debug ;;
      *) bundle="$app/ios/build/Build/Products/Release-iphonesimulator/$ios_scheme.app" ;;
    esac
    kind=simulator
    device=$(xcrun simctl list devices booted | sed -n 's/^ *\(.*\) (\([0-9A-F-]*\)) (Booted).*/\1/p' | head -1)
    # The booted device's own runtime, such as com.apple.CoreSimulator.SimRuntime.iOS-18-6.
    os=$(xcrun simctl list devices booted -j | node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>{const [rt]=Object.entries(JSON.parse(s).devices).find(([,v])=>v.some(x=>x.state==="Booted"));const m=rt.match(/SimRuntime\.iOS-(\d+)-(\d+)/);console.log(m?`iOS ${m[1]}.${m[2]}`:rt)})')
    xcrun simctl terminate "$udid" "$ios_bundle" >/dev/null 2>&1 || true
    xcrun simctl install "$udid" "$bundle"
    xcrun simctl spawn "$udid" log stream --style compact --level debug --predicate 'eventMessage CONTAINS "TSTRESS"' > "$log" 2>/dev/null &
    stream=$!
    sleep 2
    xcrun simctl launch "$udid" "$ios_bundle" >/dev/null
    wait_for_report
    kill $stream 2>/dev/null || true
    xcrun simctl terminate "$udid" "$ios_bundle" >/dev/null 2>&1 || true
    refresh=60
    ;;
  mac)
    [ "$framework" = flutter ] || { echo "only Flutter runs on the Mac" >&2; exit 1; }
    [ -z "$build_too" ] || (cd "$app" && flutter build macos --suppress-analytics --release >/dev/null)
    kind=desktop
    device="Apple $(sysctl -n machdep.cpu.brand_string | sed 's/^Apple //') Mac"
    os="macOS $(sw_vers -productVersion)"
    "$app/build/macos/Build/Products/Release/tessryn_compare.app/Contents/MacOS/tessryn_compare" > "$log" 2>&1 &
    pid=$!
    wait_for_report
    kill $pid 2>/dev/null || true
    refresh=120
    ;;
  *) echo "unknown target $target: mac, ios-sim or android" >&2; exit 1 ;;
esac

slug=$(printf '%s' "$device" | tr 'A-Z ' 'a-z-' | tr -cd 'a-z0-9-')
mkdir -p "$here/results"
out="$here/results/$(date +%Y-%m-%d)-$target-$kind-$slug-$framework.json"
node "$root/tools/compare-record.mjs" --log "$log" --kind "$kind" --device "$device" --os "$os" \
  --target "$target" --build "$build" --refresh "$refresh" > "$out"
rm -f "$log"
echo "$out"
