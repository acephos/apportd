#!/bin/bash
# Builds the apportd Android APK and puts it where apportd-server serves it:
# http://THE-COMPUTER:7668/apportd.apk. The app asks for the computer's address on first start.
#
# The Rust library compiles through `duo run` (on whichever computer has room) and comes back
# as out/libapportd_phone.so; packaging and signing stay here, where the key is. Without duo
# it compiles here. `./build.sh lib` only compiles the library into out/ (what duo runs);
# PREBUILT_SO=path skips the compile; APPORTD_SERVE=folder puts the APK there instead (tests).
set -euo pipefail
cd "$(dirname "$(realpath "$0")")"
for sdk in "${ANDROID_HOME:-}" "$HOME/Storage/agent/android-sdk" "$HOME/Android/Sdk"; do [[ -d $sdk/ndk ]] && break; done
rune=${RUNE:-$HOME/Projects/rune-doom}
export JAVA_HOME=${JAVA_HOME:-/usr/lib/jvm/java-17-openjdk}
newest() { ls -d "$1"/*/ | sort -V | tail -1; }

lib() {
  local ndk
  ndk=$(newest "$sdk/ndk")toolchains/llvm/prebuilt/linux-x86_64/bin
  export CC_aarch64_linux_android=$ndk/aarch64-linux-android26-clang
  export AR_aarch64_linux_android=$ndk/llvm-ar
  export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$CC_aarch64_linux_android
  # The APK is public: its panic messages name files without this computer's folders.
  local remap="--remap-path-prefix=$HOME=/build --remap-path-prefix=$(cd ../.. && pwd)=/src --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo"
  export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C force-unwind-tables=no -C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,--gc-sections $remap"
  export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$HOME/Projects/.doom-target/phone}
  nice cargo build --release --lib --target aarch64-linux-android
  mkdir -p out
  cp "$CARGO_TARGET_DIR/aarch64-linux-android/release/libapportd_phone.so" out/
}

if [[ ${1:-} == lib ]]; then
  lib
  exit
fi
if [[ -z ${PREBUILT_SO:-} ]]; then
  rm -f out/libapportd_phone.so
  if command -v duo >/dev/null; then
    duo run -m 5 --get out/libapportd_phone.so -- ./build.sh lib
  else
    lib
  fi
  PREBUILT_SO=out/libapportd_phone.so
fi
tools=$(newest "$sdk/build-tools")
jar=$(newest "$sdk/platforms")android.jar
out=${CARGO_TARGET_DIR:-$HOME/Projects/.doom-target/phone}/apportd-apk

rm -rf "$out"
mkdir -p "$out/apk/lib/arm64-v8a" "$out/dex"
cp "$PREBUILT_SO" "$out/apk/lib/arm64-v8a/libapportd_phone.so"
"$tools/aapt2" compile --dir res -o "$out/res.zip"
"$tools/aapt2" link -I "$jar" --manifest AndroidManifest.xml --proguard "$out/aapt.pro" -o "$out/raw.apk" "$out/res.zip"
kotlinc -cp "$jar" -jvm-target 11 -d "$out/classes.jar" "$rune"/crates/rune/android/src/main/java/dev/rune/*.kt android/*.kt 2>&1 | grep -v '^warning' || true
stdlib=/usr/share/kotlin/lib/kotlin-stdlib.jar
"$JAVA_HOME/bin/java" -cp "$tools/lib/d8.jar" com.android.tools.r8.R8 --release --lib "$jar" --min-api 26 \
  --output "$out/dex" --pg-conf "$out/aapt.pro" --pg-conf "$rune/crates/rune/android/proguard-rules.pro" "$out/classes.jar" "$stdlib"
cp "$out"/dex/*.dex "$out/apk/"
(cd "$out/apk" && zip -q ../raw.apk ./*.dex && zip -q -0 ../raw.apk lib/arm64-v8a/*.so)
"$tools/zipalign" -f -P 16 4 "$out/raw.apk" "$out/aligned.apk"
serve=${APPORTD_SERVE:-$HOME/.local/share/apportd}
mkdir -p "$serve" "$HOME/.local/share/apportd"
key=$HOME/.local/share/apportd/phone.keystore
[[ -f $key ]] || "$JAVA_HOME/bin/keytool" -genkeypair -noprompt -keystore "$key" -storepass android -keypass android \
  -alias apportd -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=apportd" 2>/dev/null
"$tools/apksigner" sign --v4-signing-enabled false --ks "$key" --ks-pass pass:android --out "$serve/apportd.apk.new" "$out/aligned.apk"
# In one step, so a phone never downloads half of an old and half of a new one.
mv -f "$serve/apportd.apk.new" "$serve/apportd.apk"
grep -o 'versionCode="[0-9]*"' AndroidManifest.xml | tr -dc 0-9 >"$serve/apportd.version"
[[ -n ${APPORTD_SERVE:-} ]] || cp "$serve/apportd.apk" ./apportd.apk
ls -lh "$serve/apportd.apk"
