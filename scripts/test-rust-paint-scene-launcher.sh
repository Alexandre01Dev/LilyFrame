set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P)
if [ "$#" -ne 0 ]; then
    echo 'Usage: scripts/test-rust-paint-scene-launcher.sh' >&2
    exit 2
fi

# The launcher refuses destinations inside the checkout or the Cargo output
# directory, so these fixtures live in an external temporary directory.
temp_base=${TMPDIR:-/tmp}
temp_base=${temp_base%/}
sandbox=$(mktemp -d "$temp_base/lilly-paint-launcher-test.XXXXXXXX")
# Compared against paths the launcher resolves with pwd -P (/var -> /private/var).
sandbox=$(CDPATH= cd -- "$sandbox" && pwd -P)
echo "Isolated launcher test artifacts: $sandbox"
mkdir "$sandbox/bin" "$sandbox/logs"

cat > "$sandbox/bin/rustc" <<'EOF'
set -eu
printf 'rustc\n' >> "$FAKE_LOG"
[ "$#" -eq 1 ] && [ "$1" = -vV ] || exit 10
printf 'rustc fake\nhost: unit-test-host\n'
EOF
cat > "$sandbox/bin/cargo" <<'EOF'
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
begin_case() {
    case_name=$1
    FAKE_LOG="$sandbox/logs/$case_name.log"
    export FAKE_LOG
    : > "$FAKE_LOG"
    status=0
}
expect_refusal() {
    [ "$status" -eq "$1" ] || fail "$case_name: exit $status instead of $1"
    [ ! -s "$FAKE_LOG" ] || fail "$case_name: cargo, rustc or dotnet ran before the refusal"
    grep -Fq "$2" "$FAKE_LOG.stderr" || fail "$case_name: missing diagnostic '$2'"
}
expect_identical() {
    cmp -s "$1" "$2" || fail "$case_name: '$1' is no longer byte-identical"
}
fresh_dir() {
    mkdir "$sandbox/$1"
    printf '%s\n' "$sandbox/$1"
}

# ---------------------------------------------------------------- unsafe paths
for bad in ';' ',' '%'; do
    checkout="$sandbox/checkout${bad}unsafe"
    make_checkout "$checkout"
    scene_dir=$(fresh_dir "scene-unsafe-$(printf '%s' "$bad" | od -An -tu1 | tr -d ' ')")
    for mode in offline default; do
        begin_case "unsafe-$mode-$(printf '%s' "$bad" | od -An -tu1 | tr -d ' ')"
        if [ "$mode" = offline ]; then
            "$checkout/scripts/run-rust-paint-scene.sh" --offline-nuget "$scene_dir/scene.json" \
                >"$FAKE_LOG.stdout" 2>"$FAKE_LOG.stderr" || status=$?
        else
            "$checkout/scripts/run-rust-paint-scene.sh" "$scene_dir/scene.json" \
                >"$FAKE_LOG.stdout" 2>"$FAKE_LOG.stderr" || status=$?
        fi
        expect_refusal 2 'unsafe in an MSBuild RestoreSources property'
    done
done

checkout="$sandbox/checkout space é"
make_checkout "$checkout"
ext_target="$sandbox/custom target é"
guard="$sandbox/guard"
mkdir "$guard"

# -------------------------------------------------- destination already exists
mkdir -p "$ext_target/unit-test-host/debug"
existing_library="$ext_target/unit-test-host/debug/liblillyframe_ui.$FAKE_EXT"
printf 'prebuilt library sentinel\n' > "$existing_library"
cp "$existing_library" "$guard/library-sentinel"
begin_case existing-library
LILLYFRAME_RUST_UI_TARGET_DIR="$ext_target" \
    "$checkout/scripts/run-rust-paint-scene.sh" --offline-nuget "$existing_library" \
    >"$FAKE_LOG.stdout" 2>"$FAKE_LOG.stderr" || status=$?
expect_refusal 2 'already exists and is never overwritten'
expect_identical "$existing_library" "$guard/library-sentinel"

user_file="$sandbox/user-scene"
mkdir "$user_file"
printf 'user sentinel\n' > "$user_file/scene.json"
cp "$user_file/scene.json" "$guard/user-sentinel"
begin_case existing-user-file
"$checkout/scripts/run-rust-paint-scene.sh" --offline-nuget "$user_file/scene.json" \
    >"$FAKE_LOG.stdout" 2>"$FAKE_LOG.stderr" || status=$?
expect_refusal 2 'already exists and is never overwritten'
expect_identical "$user_file/scene.json" "$guard/user-sentinel"

# --------------------------------------- destination inside a build/source tree
mkdir -p "$ext_target/scene-inside"
begin_case inside-external-target
LILLYFRAME_RUST_UI_TARGET_DIR="$ext_target" \
    "$checkout/scripts/run-rust-paint-scene.sh" --offline-nuget "$ext_target/scene-inside/scene.json" \
    >"$FAKE_LOG.stdout" 2>"$FAKE_LOG.stderr" || status=$?
expect_refusal 2 'overlaps the checkout or the Rust build output directory'
[ ! -e "$ext_target/scene-inside/scene.json" ] || fail "$case_name: an output file was created"

mkdir -p "$checkout/native/lillyframe-ui/target/unit-test-host/debug"
begin_case inside-default-target
"$checkout/scripts/run-rust-paint-scene.sh" --offline-nuget \
    "$checkout/native/lillyframe-ui/target/unit-test-host/debug/liblillyframe_ui.$FAKE_EXT" \
    >"$FAKE_LOG.stdout" 2>"$FAKE_LOG.stderr" || status=$?
expect_refusal 2 'overlaps the checkout or the Rust build output directory'

mkdir "$checkout/scene-out"
begin_case inside-checkout
LILLYFRAME_RUST_UI_TARGET_DIR="$ext_target" \
    "$checkout/scripts/run-rust-paint-scene.sh" --offline-nuget "$checkout/scene-out/scene.json" \
    >"$FAKE_LOG.stdout" 2>"$FAKE_LOG.stderr" || status=$?
expect_refusal 2 'overlaps the checkout or the Rust build output directory'

begin_case contains-checkout
LILLYFRAME_RUST_UI_TARGET_DIR="$ext_target" \
    "$checkout/scripts/run-rust-paint-scene.sh" --offline-nuget /scene.json \
    >"$FAKE_LOG.stdout" 2>"$FAKE_LOG.stderr" || status=$?
expect_refusal 2 'overlaps the checkout or the Rust build output directory'

# -------------------------------------------------------- symlinked parentage
ln -s "$checkout/scene-out" "$sandbox/symlinked-parent"
begin_case symlinked-parent
LILLYFRAME_RUST_UI_TARGET_DIR="$ext_target" \
    "$checkout/scripts/run-rust-paint-scene.sh" --offline-nuget "$sandbox/symlinked-parent/scene.json" \
    >"$FAKE_LOG.stdout" 2>"$FAKE_LOG.stderr" || status=$?
expect_refusal 2 'must not be a symlink'

ln -s "$checkout" "$sandbox/symlinked-checkout"
begin_case symlinked-ancestor
LILLYFRAME_RUST_UI_TARGET_DIR="$ext_target" \
    "$checkout/scripts/run-rust-paint-scene.sh" --offline-nuget "$sandbox/symlinked-checkout/scene-out/scene.json" \
    >"$FAKE_LOG.stdout" 2>"$FAKE_LOG.stderr" || status=$?
expect_refusal 2 'overlaps the checkout or the Rust build output directory'
[ ! -e "$checkout/scene-out/scene.json" ] || fail "$case_name: an output file was created"

# --------------------------------------------------- malformed or missing args
busy_dir=$(fresh_dir scene-busy)
printf 'neighbour sentinel\n' > "$busy_dir/other.txt"
cp "$busy_dir/other.txt" "$guard/neighbour-sentinel"
begin_case non-empty-parent
LILLYFRAME_RUST_UI_TARGET_DIR="$ext_target" \
    "$checkout/scripts/run-rust-paint-scene.sh" --offline-nuget "$busy_dir/scene.json" \
    >"$FAKE_LOG.stdout" 2>"$FAKE_LOG.stderr" || status=$?
expect_refusal 2 'must be empty and dedicated to this scene'
expect_identical "$busy_dir/other.txt" "$guard/neighbour-sentinel"

begin_case missing-parent
LILLYFRAME_RUST_UI_TARGET_DIR="$ext_target" \
    "$checkout/scripts/run-rust-paint-scene.sh" --offline-nuget "$sandbox/absent-dir/scene.json" \
    >"$FAKE_LOG.stdout" 2>"$FAKE_LOG.stderr" || status=$?
expect_refusal 2 'must already exist'

dotted_dir=$(fresh_dir scene-dotted)
begin_case dot-dot-component
LILLYFRAME_RUST_UI_TARGET_DIR="$ext_target" \
    "$checkout/scripts/run-rust-paint-scene.sh" --offline-nuget "$dotted_dir/../scene-dotted/scene.json" \
    >"$FAKE_LOG.stdout" 2>"$FAKE_LOG.stderr" || status=$?
expect_refusal 2 "without empty, '.' or '..' components"

begin_case trailing-slash
LILLYFRAME_RUST_UI_TARGET_DIR="$ext_target" \
    "$checkout/scripts/run-rust-paint-scene.sh" --offline-nuget "$dotted_dir/" \
    >"$FAKE_LOG.stdout" 2>"$FAKE_LOG.stderr" || status=$?
expect_refusal 2 'must be a file, not a directory path'

begin_case relative-path
"$checkout/scripts/run-rust-paint-scene.sh" --offline-nuget scene.json \
    >"$FAKE_LOG.stdout" 2>"$FAKE_LOG.stderr" || status=$?
expect_refusal 2 'Usage: scripts/run-rust-paint-scene.sh'

begin_case no-argument
"$checkout/scripts/run-rust-paint-scene.sh" --offline-nuget \
    >"$FAKE_LOG.stdout" 2>"$FAKE_LOG.stderr" || status=$?
expect_refusal 2 'Usage: scripts/run-rust-paint-scene.sh'

begin_case extra-argument
"$checkout/scripts/run-rust-paint-scene.sh" "$dotted_dir/scene.json" extra \
    >"$FAKE_LOG.stdout" 2>"$FAKE_LOG.stderr" || status=$?
expect_refusal 2 'Usage: scripts/run-rust-paint-scene.sh'

begin_case relative-target-dir
LILLYFRAME_RUST_UI_TARGET_DIR=relative/target \
    "$checkout/scripts/run-rust-paint-scene.sh" --offline-nuget "$dotted_dir/scene.json" \
    >"$FAKE_LOG.stdout" 2>"$FAKE_LOG.stderr" || status=$?
expect_refusal 2 'LILLYFRAME_RUST_UI_TARGET_DIR must be absolute.'

# ------------------------------------- accepted destination outside those trees
success_dir=$(fresh_dir scene-success)
begin_case success
FAKE_TARGET="$ext_target"
export FAKE_TARGET
rm -f "$existing_library"
CARGO_TARGET_DIR="$sandbox/inherited-target" CARGO_BUILD_TARGET=not-a-host \
    LILLYFRAME_RUST_UI_TARGET_DIR="$ext_target" LILLYFRAME_RUST_UI_LIBRARY="$sandbox/stale-lib" \
    "$checkout/scripts/run-rust-paint-scene.sh" --offline-nuget "$success_dir/scene.json" \
    >"$FAKE_LOG.stdout" 2>"$FAKE_LOG.stderr" || fail 'safe spaced/Unicode checkout failed'
expected="$ext_target/unit-test-host/debug/liblillyframe_ui.$FAKE_EXT"
[ -f "$expected" ] || fail 'custom host library not built'
grep -Fxq 'cargo-arg=unit-test-host' "$FAKE_LOG" || fail 'cargo did not receive the rustc host triple'
grep -Fxq "dotnet-arg=-p:RestoreSources=$checkout/native/lillyframe-ui" "$FAKE_LOG" || fail 'restore path changed'
grep -Fxq "dotnet-arg=$expected" "$FAKE_LOG" || fail 'dotnet did not receive the exact host library'
grep -Fxq "dotnet-arg=$success_dir/scene.json" "$FAKE_LOG" || fail 'output argument changed'

# A not-yet-created external build output directory still resolves and is accepted.
fresh_target="$sandbox/fresh target/nested"
fresh_scene=$(fresh_dir scene-fresh-target)
begin_case fresh-external-target
FAKE_TARGET="$fresh_target"
export FAKE_TARGET
LILLYFRAME_RUST_UI_TARGET_DIR="$fresh_target" \
    "$checkout/scripts/run-rust-paint-scene.sh" --offline-nuget "$fresh_scene/scene.json" \
    >"$FAKE_LOG.stdout" 2>"$FAKE_LOG.stderr" || fail 'missing external target directory rejected'
grep -Fxq "dotnet-arg=$fresh_target/unit-test-host/debug/liblillyframe_ui.$FAKE_EXT" "$FAKE_LOG" ||
    fail 'library path under the fresh external target changed'

begin_case fresh-external-target-overlap
LILLYFRAME_RUST_UI_TARGET_DIR="$fresh_target" \
    "$checkout/scripts/run-rust-paint-scene.sh" --offline-nuget "$fresh_target/unit-test-host/debug/liblillyframe_ui.$FAKE_EXT" \
    >"$FAKE_LOG.stdout" 2>"$FAKE_LOG.stderr" || status=$?
expect_refusal 2 'already exists and is never overwritten'

# ------------------------------------------------- build failures stay fail-fast
FAKE_TARGET="$ext_target"
export FAKE_TARGET
printf 'stale sentinel\n' > "$expected"
cp "$expected" "$guard/stale-sentinel"
failure_dir=$(fresh_dir scene-failure)
begin_case cargo-failure
FAKE_CARGO_FAIL=1 LILLYFRAME_RUST_UI_TARGET_DIR="$ext_target" \
    "$checkout/scripts/run-rust-paint-scene.sh" --offline-nuget "$failure_dir/scene.json" \
    >"$FAKE_LOG.stdout" 2>"$FAKE_LOG.stderr" || status=$?
[ "$status" -eq 19 ] || fail "failed build returned $status instead of 19"
! grep -Fxq 'dotnet' "$FAKE_LOG" || fail 'dotnet ran after cargo failed'
expect_identical "$expected" "$guard/stale-sentinel"
[ ! -e "$failure_dir/scene.json" ] || fail 'an output file was created by a failed build'

missing_target="$sandbox/missing-host-artifact"
mkdir -p "$missing_target/debug"
printf 'stale other artifact\n' > "$missing_target/debug/liblillyframe_ui.$FAKE_EXT"
cp "$missing_target/debug/liblillyframe_ui.$FAKE_EXT" "$guard/other-sentinel"
missing_dir=$(fresh_dir scene-missing)
begin_case missing-artifact
FAKE_TARGET="$missing_target"
export FAKE_TARGET
FAKE_NO_ARTIFACT=1 LILLYFRAME_RUST_UI_TARGET_DIR="$missing_target" \
    "$checkout/scripts/run-rust-paint-scene.sh" --offline-nuget "$missing_dir/scene.json" \
    >"$FAKE_LOG.stdout" 2>"$FAKE_LOG.stderr" || status=$?
[ "$status" -eq 1 ] || fail "missing host artifact returned $status instead of 1"
! grep -Fxq 'dotnet' "$FAKE_LOG" || fail 'dotnet ran without the host artifact'
expect_identical "$missing_target/debug/liblillyframe_ui.$FAKE_EXT" "$guard/other-sentinel"
[ ! -e "$missing_dir/scene.json" ] || fail 'an output file was created without the host artifact'

# ------------------------------------------------- nothing of the user's is gone
for kept in "$user_file" "$busy_dir" "$dotted_dir" "$success_dir" "$failure_dir" "$missing_dir" \
    "$fresh_scene" "$checkout/scene-out" "$ext_target/scene-inside"; do
    [ -d "$kept" ] || fail "the launcher removed a directory: $kept"
done
expect_identical "$user_file/scene.json" "$guard/user-sentinel"

echo 'Launcher regressions passed: unsafe paths, existing destinations, checkout/build-tree'
echo 'overlap, symlinked parentage, malformed arguments, Unicode/spaces, custom host target,'
echo 'fail-fast builds, byte-identical sentinels and no removed directory.'
