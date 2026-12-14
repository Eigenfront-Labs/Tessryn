#!/bin/sh
# Builds the B02 spike as a debug APK for arm64 Android (phones and the arm64
# emulator on Apple Silicon).
#
#   platform/android-spike/build.sh
#
# Needs the Android SDK (ANDROID_HOME, or a usual install folder) with build-tools
# and a platform, the NDK (ANDROID_NDK_HOME, or the newest under the SDK), Java's
# keytool, and `rustup target add aarch64-linux-android`. Prints the APK's path.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"

sdk=${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}
for guess in "$HOME/Library/Android/sdk" /Users/Shared/Android/sdk "$HOME/Android/Sdk"; do
  [ -n "$sdk" ] || { [ -d "$guess" ] && sdk=$guess; }
done
[ -n "$sdk" ] || { echo "no Android SDK: set ANDROID_HOME" >&2; exit 1; }
ndk=${ANDROID_NDK_HOME:-$(ls -d "$sdk"/ndk/* 2>/dev/null | sort -V | tail -1)}
[ -d "$ndk" ] || { echo "no Android NDK: set ANDROID_NDK_HOME" >&2; exit 1; }
build_tools=$(ls -d "$sdk"/build-tools/* | sort -V | tail -1)
platform=$(ls -d "$sdk"/platforms/android-* | sort -V | tail -1)

api=26
bin="$ndk/toolchains/llvm/prebuilt/darwin-x86_64/bin"
[ -d "$bin" ] || bin="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$bin/aarch64-linux-android$api-clang"
export CC_aarch64_linux_android="$bin/aarch64-linux-android$api-clang"
export AR_aarch64_linux_android="$bin/llvm-ar"
cargo build --locked --release -p tessryn-spike-android --target aarch64-linux-android

out=target/android-spike
rm -rf "$out/stage" "$out"/*.apk
mkdir -p "$out/stage/lib/arm64-v8a"
cp target/aarch64-linux-android/release/libtessryn_spike_android.so "$out/stage/lib/arm64-v8a/"
"$build_tools/aapt2" link -o "$out/unsigned.apk" \
  --manifest platform/android-spike/AndroidManifest.xml \
  -I "$platform/android.jar" --min-sdk-version $api --target-sdk-version 35 --debug-mode
(cd "$out/stage" && zip -q -0 -r ../unsigned.apk lib)
"$build_tools/zipalign" -f -p 4 "$out/unsigned.apk" "$out/aligned.apk"

# A throwaway key for this spike only, made on first use and kept in target/.
key="$out/spike-debug.keystore"
[ -f "$key" ] || keytool -genkeypair -keystore "$key" -storepass android -keypass android \
  -alias spike -keyalg RSA -keysize 2048 -validity 3650 -dname "CN=Tessryn spike" >/dev/null 2>&1
"$build_tools/apksigner" sign --ks "$key" --ks-pass pass:android --ks-key-alias spike \
  --out "$out/TessrynSpike.apk" "$out/aligned.apk"
echo "$root/$out/TessrynSpike.apk"
