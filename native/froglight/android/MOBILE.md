# LilyFrame on Android: what is built, where it lands, how to build it

FrogLight on Android is one APK: a NativeActivity (`shell.cpp`, no Java) that loads `libfroglight.so` (FrogLight's
Rust, crate `froglight_android` in this folder), which draws a bundled LilyFrame site in a FrogEngine window
(`libEngine.so`, FrogEngine-CPP built for Android, branch `claude/engine-mobile-46d634`) and runs its scripts through
`liblilyframe_jsbridge.so`. Other hosts (the C# host on Android) load `liblilyframe_host.so` and the same jsbridge
through their C ABI. Pages adapt to the phone with the hooks of [docs/mobile.md](../../../docs/mobile.md).

## The libraries

ABIs `x86_64` (the emulator) and `arm64-v8a` (phones), API 26 and up (Rust links against API 30's stubs; `minSdk` 26).

| Library | Built from | Lands in (this machine) |
|---|---|---|
| `liblilyframe_host.so` (~10 MB) | `native/lilyframe-host`, `cargo build --release --lib --target <triple>` | `D:\lf-build\lily-android\target\<triple>\release\` |
| `liblilyframe_jsbridge.so` (~4.9 MB) | `native/lilyframe-jsbridge`, `cargo build --release --target <triple> --no-default-features` | same |
| `libfroglight.so` | `native/froglight/android`, `cargo build --release --target <triple>` | same |
| `libEngine.so` | FrogEngine-CPP, CMake + Ninja with the NDK's toolchain file | `D:\lf-build\em-android\<abi>\` |

`<triple>` is `x86_64-linux-android` or `aarch64-linux-android`; `<abi>` is `x86_64` or `arm64-v8a`.

### Building them

NDK 29.0.14206865 (Android SDK), Rust targets `x86_64-linux-android` and `aarch64-linux-android` (`rustup target add`).
From Git Bash, the environment (`D:\lf-build\lily-android\env.sh`):

```bash
NDK=$(cygpath -m "$LOCALAPPDATA/Android/Sdk/ndk/29.0.14206865")
TC="$NDK/toolchains/llvm/prebuilt/windows-x86_64/bin"
export CARGO_TARGET_DIR=D:/lf-build/lily-android/target CARGO_BUILD_JOBS=4 ANDROID_NDK_HOME="$NDK"
export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$TC/x86_64-linux-android30-clang.cmd"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$TC/aarch64-linux-android30-clang.cmd"
export CC_x86_64_linux_android="$TC/x86_64-linux-android30-clang.cmd" CC_aarch64_linux_android="$TC/aarch64-linux-android30-clang.cmd"
export AR_x86_64_linux_android="$TC/llvm-ar.exe" AR_aarch64_linux_android="$TC/llvm-ar.exe"
```

then, for each triple:

```bash
(cd native/lilyframe-host && cargo build --release --lib --target x86_64-linux-android)
(cd native/lilyframe-jsbridge && cargo build --release --target x86_64-linux-android --no-default-features)
(cd native/froglight/android && cargo build --release --target x86_64-linux-android)
```

The engine (FrogEngine-CPP's checkout of `claude/engine-mobile-46d634`), for each ABI:

```bash
cmake -S <FrogEngine-CPP> -B D:/lf-build/em-android/x86_64 -G Ninja -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_TOOLCHAIN_FILE="$NDK/build/cmake/android.toolchain.cmake" -DANDROID_ABI=x86_64 -DANDROID_PLATFORM=android-26
cmake --build D:/lf-build/em-android/x86_64 --target Engine
```

### The APK

```bash
FROG_ENGINE_SRC=<FrogEngine-CPP checkout> CARGO_TARGET_DIR=D:/lf-build/lily-android/target [PAGE=desktop.html] \
  bash native/froglight/android/build_apk.sh out.apk <site folder> x86_64=D:/lf-build/em-android/x86_64 \
  [arm64-v8a=D:/lf-build/em-android/arm64-v8a]
adb -s emulator-5554 install -r out.apk
adb -s emulator-5554 shell am start -n dev.lilyframe.froglight/android.app.NativeActivity
```

`build_apk.sh` needs no Gradle: aapt2, zipalign and apksigner from the SDK's build-tools, the debug keystore. The site
goes to `assets/site` with its file list (`assets/site.list`, `page <name>` first); fonts come from `/system/fonts`
(Roboto, Noto, the CJK and emoji fallbacks, as Chrome on Android).

### Hiding the navigation bar (gesture bar or three buttons)

Three modes, as in FrogEngine C#'s `SystemBarsMode`: `shown`, `navigation` (the gesture bar or the three buttons are
hidden, the status bar stays) and `all` (both hidden). Hidden bars come back for a moment when the user swipes from
the edge (`BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE`) and hide again on their own; FrogLight hides them again when its
window gets the focus back. While any bar is hidden the window lays out into the cutout (`SHORT_EDGES`); shown again,
it gets back the cutout mode it had. The safe area follows by itself: a hidden bar's inset is 0, the cutout's stays,
so `env(safe-area-inset-*)` keeps the page off the camera hole.

Who chooses, first match wins:

1. the intent: `adb shell am start -n dev.lilyframe.froglight/android.app.NativeActivity --es frog_system_bars all`;
2. the APK: `SYSTEM_BARS=navigation bash build_apk.sh ...` writes `system-bars navigation` into `site.list`;
   (both reach FrogLight as `--system-bars <mode>`, kept across navigation);
3. the page: `<meta name="system-bars" content="navigation">` (media allowed, as for `theme-color`; read when the
   page opens, not again on rotation);
4. the manifest: `display: fullscreen` (or `fullscreen` first among the known `display_override` values) hides both;
5. otherwise the bars are shown, so a page without the meta brings them back after one that hid them.

## The C ABI on Android

The same as on Windows: `liblilyframe_host.so` exports the same 82 functions (all 43 of `lilyframe_host.h` among them,
ABI 3), `liblilyframe_jsbridge.so` the same 120 as `lilyframe_jsbridge.dll`. What differs:

- **No network in scripts.** The jsbridge's network backends are WinHTTP (Windows), Cronet and Apple's; with
  `--no-default-features` it is built with none (`net/none.rs`): `fetch` and `XMLHttpRequest` to the network fail as
  offline; the site's own files load. A Cronet build for Android is a follow-up.
- **The device.** Added to ABI 3: `lfh_set_device(platform, form_factor, touch, marks_root)` and
  `lfh_set_safe_area(top, right, bottom, left)` tell the pages compiled afterwards which device they are on
  (docs/mobile.md). The library's default on Android is already `android`, `mobile`, touch; `marks_root` is off until
  a host turns it on.
- **Fonts and files.** The host's `font_file` callback gets families to find; on Android they are in `/system/fonts`
  (FrogEngine's `engine_font.cpp` falls back there). Files under the APK's assets are not on disk: a host copies the
  site out (FrogLight copies `assets/site` to its files folder at start) or opens it from a folder it owns.
- **Threads.** Everything a view does is on the thread that made it, as on Windows; the NativeActivity's main thread is
  not FrogLight's, which runs its own loop over the engine's native window (engine `native_window_*`).

## Measured on the emulator (Medium_Phone_API_36.1, x86_64, 1080 × 2400, density 2.63)

See the commits on `lily/android` for the screenshots and logcat lines: the test site draws, scrolls, takes taps,
runs its scripts, rotates and comes back from pause; `adapt-site` shows both modes of docs/mobile.md.

`adapt-site` (each line is the page's own `console.log`, logcat tag `FrogLight`):

| Page, orientation | What the page reports | Seen |
|---|---|---|
| `index.html` (adapted), portrait | `platform=android form=mobile width=411 dpr=2.63 coarse=true dark=false` | one column, the header under the status bar (`viewport-fit=cover`), padded by `env(safe-area-inset-top)` |
| `index.html`, landscape | `width=914 dpr=2.63`, `(orientation: landscape)` | three columns, scrolls, the scroll kept over a pause and resume |
| `desktop.html` (desktop scaled), portrait | `width=1280 dpr=0.84` (zoom 0.32) | the desktop's four columns, between the system's bars |
| `desktop.html`, landscape | one `resize` to `width=1280`, then `dpr=1.88` (zoom 0.71) | four columns, taps on the button counted (`tap 1`, `tap 2`, …) |

The links between the two pages navigate both ways, each page shown in its own mode (fitted to 1280 px going to
`desktop.html`, back at the screen's width going to `index.html`): a navigation runs FrogLight again on the same window
and reads the new page's viewport meta. The fit is kept when the page is compiled again and made again at each
rotation.

### Against FrogLight on Windows

The same two pages captured by FrogLight on Windows as a phone (`--device mobile --platform android --size 411x914
--color-scheme light`), against the emulator's screenshots shrunk from 2.63× to 1× (area average) and cut under the
status bar, 411 × 865 each (image-diff's `diffreport.mjs` and `overlay.mjs`; shots and overlays in
`D:\lf-build\lily-android\shots`, `overlay-adapted.html`, `overlay-scaled.html`):

- **Desktop scaled** (`desktop.html`): the layout is the same: the header, the four cards and the button sit at the
  same pixels (every border lines up). What differs is text only, in one region (the header and the cards, rows
  6-110): Roboto on Android against Segoe UI on Windows, and the numbers the page prints (`dpr=0.84` against
  `dpr=0.32`, since the emulator's screen is 2.63×; the page's height in CSS px, since the windows are not as tall).
  97.8 % of the pixels identical.
- **Adapted** (`index.html`): one column on both, the cards at the same places to within a pixel or two down the page
  (Roboto's and Segoe UI's line heights differ); the text differs in shape, and the device line wraps elsewhere
  (`dpr=2.63` against `dpr=1`). The header lines up because the cut removes the status bar and the page's
  `env(safe-area-inset-top)` (24 px) together. 89.8 % identical.

Nothing is drawn on one side only: no missing card, border, button or image.
