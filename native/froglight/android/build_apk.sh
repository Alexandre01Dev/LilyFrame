#!/bin/bash
# native/froglight/android/build_apk.sh: FrogLight's Android APK without Gradle (aapt2, aapt, zipalign, apksigner),
# with a LilyFrame site in its assets.
#
# usage: build_apk.sh <out.apk> <site folder> <abi>=<engine build dir> [<abi>=<engine build dir> ...]
#   <site folder>: the site FrogLight opens (copied to assets/site; its files listed in assets/site.list). PAGE names
#   the page to open (default index.html).
#   SYSTEM_BARS (shown, navigation or all) hides the navigation bar or both system bars for every page, over the
#   pages' own <meta name="system-bars"> (an intent's frog_system_bars extra overrides it in turn).
#   <engine build dir>: an NDK CMake build of FrogEngine-CPP holding libEngine.so (cmake --build <dir> --target Engine).
#   The Rust libraries are taken from $CARGO_TARGET_DIR/<triple>/release: libfroglight.so (cargo build --release
#   --target <triple> in this folder) and liblilyframe_jsbridge.so (in native/lilyframe-jsbridge, with
#   --no-default-features: QuickJS, and no network backend on Android, see MOBILE.md).
#
# Environment: FROG_ENGINE_SRC (FrogEngine-CPP's checkout, for engine.h; required), CARGO_TARGET_DIR (required),
# ANDROID_HOME (default %LOCALAPPDATA%/Android/Sdk), BUILD_TOOLS, ANDROID_PLATFORM_JAR, NDK (default the newest of each),
# KEYSTORE (default ~/.android/debug.keystore, made with keytool when missing). Java (keytool, apksigner) on PATH.
set -euo pipefail

OUT=${1:?usage: build_apk.sh <out.apk> <site folder> <abi>=<engine build dir> ...}
SITE=${2:?usage: build_apk.sh <out.apk> <site folder> <abi>=<engine build dir> ...}
shift 2
[ $# -ge 1 ] || { echo "no <abi>=<engine build dir> given" >&2; exit 2; }
[ -d "$SITE" ] || { echo "no site folder $SITE" >&2; exit 2; }
ENGINE_SRC=${FROG_ENGINE_SRC:?set FROG_ENGINE_SRC to the FrogEngine-CPP checkout (engine.h)}
TARGET_DIR=${CARGO_TARGET_DIR:?set CARGO_TARGET_DIR to the folder of the Rust builds}

HERE=$(cd "$(dirname "$0")" && pwd)
SDK=${ANDROID_HOME:-${LOCALAPPDATA:-$HOME}/Android/Sdk}
if command -v cygpath > /dev/null; then SDK=$(cygpath -m "$SDK"); fi
newest() { ls -d "$@" 2>/dev/null | sort -V | tail -1; }
BT=${BUILD_TOOLS:-$(newest "$SDK"/build-tools/*)}
JAR=${ANDROID_PLATFORM_JAR:-$(newest "$SDK"/platforms/android-*)/android.jar}
NDK=${NDK:-$(newest "$SDK"/ndk/*)}
TC=$(newest "$NDK"/toolchains/llvm/prebuilt/*/bin)
STRIP=$(newest "$TC"/llvm-strip*)
EXE=""; CMD=""; case "$(uname -s)" in MINGW*|MSYS*|CYGWIN*) EXE=".exe"; CMD=".cmd";; esac
APKSIGNER="$BT/apksigner"; [ -f "$APKSIGNER.bat" ] && APKSIGNER="$APKSIGNER.bat"
KEYSTORE=${KEYSTORE:-$HOME/.android/debug.keystore}

echo "build-tools $BT"
echo "platform    $JAR"
[ -f "$JAR" ] || { echo "no android.jar at $JAR" >&2; exit 1; }

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$WORK/stage/assets/site"
cp -r "$SITE"/. "$WORK/stage/assets/site/"
# The site's files, one a line (an AAssetManager lists no folders), the page first.
( cd "$WORK/stage/assets/site" && { echo "page ${PAGE:-index.html}"; [ -z "${SYSTEM_BARS:-}" ] || echo "system-bars $SYSTEM_BARS"; find . -type f | sed 's|^\./||' | sort; } ) > "$WORK/stage/assets/site.list"
LIBS=(assets/site.list)
while IFS= read -r f; do LIBS+=("assets/site/$f"); done < <(cd "$WORK/stage/assets/site" && find . -type f | sed 's|^\./||' | sort)
echo "site: $((${#LIBS[@]} - 1)) files from $SITE"

for pair in "$@"; do
    abi=${pair%%=*}
    dir=${pair#*=}
    case "$abi" in
        x86_64) triple=x86_64-linux-android; clang=x86_64-linux-android30-clang++ ;;
        arm64-v8a) triple=aarch64-linux-android; clang=aarch64-linux-android30-clang++ ;;
        *) echo "unknown abi $abi" >&2; exit 2 ;;
    esac
    mkdir -p "$WORK/stage/lib/$abi"
    # The shell, against the engine's headers and libEngine.so (engine.h takes in GLFW's header for its types, as the
    # engine's own mobile build does: the glfw submodule's, with no GL header).
    "$TC/$clang$CMD" -shared -fPIC -std=c++17 -Oz -ffunction-sections -fdata-sections -Wl,--gc-sections -static-libstdc++ -DGLFW_INCLUDE_NONE -I"$ENGINE_SRC" \
        -I"$ENGINE_SRC/include" -I"$ENGINE_SRC/glfw/include" \
        "$HERE/shell.cpp" -L"$dir" -lEngine -landroid -llog -o "$WORK/libfroglightshell.so"
    for src in "$WORK/libfroglightshell.so" "$dir/libEngine.so" "$TARGET_DIR/$triple/release/libfroglight.so" \
               "$TARGET_DIR/$triple/release/liblilyframe_jsbridge.so"; do
        [ -f "$src" ] || { echo "missing $src" >&2; exit 1; }
        lib=$(basename "$src")
        "$STRIP" --strip-unneeded -o "$WORK/stage/lib/$abi/$lib" "$src"
        LIBS+=("lib/$abi/$lib")
        echo "$abi: $(du -h "$WORK/stage/lib/$abi/$lib" | cut -f1) $lib (stripped)"
    done
done

"$BT/aapt2$EXE" link -o "$WORK/base.apk" --manifest "$HERE/AndroidManifest.xml" -I "$JAR" \
    --min-sdk-version 30 --target-sdk-version 36 --debug-mode
# (aapt's add from the staging folder: entries with forward slashes, which AAssetManager finds; aapt2 -A on Windows
# names them with backslashes.)
( cd "$WORK/stage" && "$BT/aapt$EXE" add "$WORK/base.apk" "${LIBS[@]}" > /dev/null )
"$BT/zipalign$EXE" -P 16 -f 4 "$WORK/base.apk" "$WORK/aligned.apk"

if [ ! -f "$KEYSTORE" ]; then
    mkdir -p "$(dirname "$KEYSTORE")"
    keytool -genkeypair -keystore "$KEYSTORE" -storepass android -keypass android -alias androiddebugkey \
        -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Android Debug,O=Android,C=US"
fi
"$APKSIGNER" sign --ks "$KEYSTORE" --ks-pass pass:android --key-pass pass:android --ks-key-alias androiddebugkey \
    --out "$OUT" "$WORK/aligned.apk"
"$APKSIGNER" verify "$OUT"
echo "$OUT: $(du -h "$OUT" | cut -f1)"
