#!/bin/sh
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P)
if [ "$#" -ne 0 ]; then
    echo 'Usage: scripts/test-rust-paint-scene-launcher.sh' >&2
    exit 2
fi

# All fixtures are ours, under this checkout's ignored target directory. Leave them
# for inspection; never recursively delete or overwrite files supplied by the user.
mkdir -p "$root/native/lillyframe-ui/target"
sandbox=$(mktemp -d "$root/native/lillyframe-ui/target/paint-launcher-test.XXXXXXXX")
echo "Isolated launcher test artifacts: $sandbox"
mkdir "$sandbox/bin" "$sandbox/output"

cat > "$sandbox/bin/rustc" <<'EOF'
#!/bin/sh
set -eu
printf 'rustc\n' >> "$FAKE_LOG"
[ "$#" -eq 1 ] && [ "$1" = -vV ] || exit 10
printf 'rustc fake\nhost: unit-test-host\n'
EOF
cat > "$sandbox/bin/cargo" <<'EOF'
#!/bin/sh
set -eu
printf 'cargo\n' >> "$FAKE_LOG"
previous=
host_target=false
for arg do
    printf 'cargo-arg=%s\n' "$arg" >> "$FAKE_LOG"
    if [ "$previous" = --target ] && [ "$arg" = unit-test-host ]; then host_target=true; fi
    previous=$arg
done
[ "${FAKE_CARGO_FAIL:-0}" = 0 ] || exit 19
[ "$CARGO_TARGET_DIR" = "$FAKE_TARGET" ] && [ "$host_target" = true ] || exit 11
[ "${FAKE_NO_ARTIFACT:-0}" = 0 ] || exit 0
mkdir -p "$CARGO_TARGET_DIR/unit-test-host/debug"
printf 'fresh fake library\n' > "$CARGO_TARGET_DIR/unit-test-host/debug/liblillyframe_ui.$FAKE_EXT"
EOF
cat > "$sandbox/bin/dotnet" <<'EOF'
#!/bin/sh
set -eu
printf 'dotnet\n' >> "$FAKE_LOG"
for arg do printf 'dotnet-arg=%s\n' "$arg" >> "$FAKE_LOG"; done
EOF
chmod +x "$sandbox/bin/rustc" "$sandbox/bin/cargo" "$sandbox/bin/dotnet"
PATH="$sandbox/bin:$PATH"
export PATH
case "$(uname -s)" in
    Darwin) FAKE_EXT=dylib ;;
    Linux) FAKE_EXT=so ;;
    *) echo 'Launcher tests require macOS or Linux.' >&2; exit 2 ;;
esac
export FAKE_EXT

make_checkout() {
    mkdir -p "$1/scripts" "$1/native/lillyframe-ui"
    cp "$root/scripts/run-rust-paint-scene.sh" "$1/scripts/"
    cp "$root/scripts/rust-ui-host.sh" "$1/scripts/"
}
fail() {
    echo "Launcher regression: $*" >&2
    exit 1
}

# Test both modes: even rustc -vV must not run for an unsafe physical checkout path.
for bad in ';' ',' '%'; do
    checkout="$sandbox/checkout${bad}unsafe"
    make_checkout "$checkout"
    for mode in offline default; do
        FAKE_LOG="$sandbox/log-$mode-$(printf '%s' "$bad" | od -An -tu1 | tr -d ' ')"
        export FAKE_LOG
        status=0
        if [ "$mode" = offline ]; then
            "$checkout/scripts/run-rust-paint-scene.sh" --offline-nuget "$sandbox/output/scene.json" \
                >"$FAKE_LOG.stdout" 2>"$FAKE_LOG.stderr" || status=$?
        else
            "$checkout/scripts/run-rust-paint-scene.sh" "$sandbox/output/scene.json" \
                >"$FAKE_LOG.stdout" 2>"$FAKE_LOG.stderr" || status=$?
        fi
        [ "$status" -eq 2 ] || fail "unsafe '$bad' path returned $status"
        [ ! -s "$FAKE_LOG" ] || fail "tool executed for unsafe '$bad' path"
        grep -Fq 'unsafe in an MSBuild RestoreSources property' "$FAKE_LOG.stderr" || fail 'missing path diagnostic'
    done
done

# Spaces and Unicode survive shell quoting, including the MSBuild property and the
# custom library path. A bogus inherited Cargo target must not change the host triple.
checkout="$sandbox/checkout space é"
make_checkout "$checkout"
FAKE_LOG="$sandbox/success.log"
FAKE_TARGET="$sandbox/custom target é"
export FAKE_LOG FAKE_TARGET
CARGO_TARGET_DIR="$sandbox/inherited-target" CARGO_BUILD_TARGET=not-a-host \
    LILLYFRAME_RUST_UI_TARGET_DIR="$FAKE_TARGET" LILLYFRAME_RUST_UI_LIBRARY="$sandbox/stale-lib" \
    "$checkout/scripts/run-rust-paint-scene.sh" --offline-nuget "$sandbox/output/scene.json" \
    >"$sandbox/success.stdout" 2>"$sandbox/success.stderr" || fail 'safe spaced/Unicode checkout failed'
expected="$FAKE_TARGET/unit-test-host/debug/liblillyframe_ui.$FAKE_EXT"
[ -f "$expected" ] || fail 'custom host library not built'
grep -Fxq 'cargo-arg=unit-test-host' "$FAKE_LOG" || fail 'cargo did not receive the rustc host triple'
grep -Fxq "dotnet-arg=-p:RestoreSources=$checkout/native/lillyframe-ui" "$FAKE_LOG" || fail 'restore path changed'
grep -Fxq "dotnet-arg=$expected" "$FAKE_LOG" || fail 'dotnet did not receive the exact host library'
grep -Fxq "dotnet-arg=$sandbox/output/scene.json" "$FAKE_LOG" || fail 'output argument changed'

# Keep an actual stale artifact and an existing output sentinel. On a failed build,
# neither dotnet nor any fallback may touch them.
FAKE_LOG="$sandbox/failure.log"
export FAKE_LOG
printf 'stale sentinel\n' > "$expected"
printf 'user sentinel\n' > "$sandbox/output/scene.json"
status=0
FAKE_CARGO_FAIL=1 LILLYFRAME_RUST_UI_TARGET_DIR="$FAKE_TARGET" \
    "$checkout/scripts/run-rust-paint-scene.sh" --offline-nuget "$sandbox/output/scene.json" \
    >"$sandbox/failure.stdout" 2>"$sandbox/failure.stderr" || status=$?
[ "$status" -eq 19 ] || fail "failed build returned $status instead of 19"
! grep -Fxq 'dotnet' "$FAKE_LOG" || fail 'dotnet ran after cargo failed'
[ "$(cat "$expected")" = 'stale sentinel' ] || fail 'stale artifact changed'
[ "$(cat "$sandbox/output/scene.json")" = 'user sentinel' ] || fail 'existing output changed'

# A successful Cargo exit with no host artifact must not fall back to a stale
# library in the unqualified debug directory either.
FAKE_LOG="$sandbox/missing.log"
FAKE_TARGET="$sandbox/missing-host-artifact"
export FAKE_LOG FAKE_TARGET
mkdir -p "$FAKE_TARGET/debug"
printf 'stale other artifact\n' > "$FAKE_TARGET/debug/liblillyframe_ui.$FAKE_EXT"
status=0
FAKE_NO_ARTIFACT=1 LILLYFRAME_RUST_UI_TARGET_DIR="$FAKE_TARGET" \
    "$checkout/scripts/run-rust-paint-scene.sh" --offline-nuget "$sandbox/output/scene.json" \
    >"$sandbox/missing.stdout" 2>"$sandbox/missing.stderr" || status=$?
[ "$status" -eq 1 ] || fail "missing host artifact returned $status instead of 1"
! grep -Fxq 'dotnet' "$FAKE_LOG" || fail 'dotnet ran without the host artifact'
[ "$(cat "$FAKE_TARGET/debug/liblillyframe_ui.$FAKE_EXT")" = 'stale other artifact' ] || fail 'stale artifact changed'
[ "$(cat "$sandbox/output/scene.json")" = 'user sentinel' ] || fail 'existing output changed'
echo 'Launcher regressions passed: unsafe paths, Unicode/spaces, custom host target, fail-fast and sentinels.'
