#!/bin/sh
set -eu

# Preserve trailing newlines in the path so preflight can reject them explicitly.
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P && printf '.')
root=${root%.}
newline=$(printf '\nx')
newline=${newline%x}
root=${root%"$newline"}
. "$root/scripts/rust-ui-host.sh"
rust_ui_require_tools rustc mktemp cmp || exit $?
rust_ui_init_host || exit $?

# mktemp creates an exclusive directory under this worktree's build tree. Cleanup only known files.
mkdir -p "$rust_ui_native/target"
sandbox=$(mktemp -d "$rust_ui_native/target/reuse-bench-failures.XXXXXXXX")
old="$sandbox/target/$rust_ui_host/release/liblillyframe_ui.$rust_ui_extension"
cleanup() {
    rm -f "$old" "$sandbox/sentinel" "$sandbox/bin/cargo" "$sandbox/bin/dotnet" \
        "$sandbox/cargo.log" "$sandbox/helper.log" "$sandbox/cargo-fail.log" \
        "$sandbox/dotnet-fail.log" "$sandbox/positive.log" "$sandbox/dotnet-cargo.log" \
        "$sandbox/dotnet-build.log" "$sandbox/dotnet-positive.log" \
        "$sandbox/retained-cargo-fail.log" "$sandbox/retained-dotnet-fail.log" "$sandbox/retained-positive.log" \
        "$sandbox/retained-dotnet-cargo.log" "$sandbox/retained-dotnet-build.log" \
        "$sandbox/retained-dotnet-positive.log"
    for directory in "$sandbox/target/$rust_ui_host/release" "$sandbox/target/$rust_ui_host" \
        "$sandbox/target" "$sandbox/bin" "$sandbox"; do
        if [ -d "$directory" ] && ! rmdir "$directory"; then
            echo "Could not remove test-owned directory (unexpected contents retained): $directory" >&2
        fi
    done
}
trap cleanup 0
trap 'exit 1' HUP INT TERM
mkdir -p "$sandbox/bin" "$sandbox/target/$rust_ui_host/release"
printf '%s\n' 'stale native library sentinel, never load' > "$sandbox/sentinel"
cp "$sandbox/sentinel" "$old"
cat > "$sandbox/bin/cargo" <<'EOF'
#!/bin/sh
printf '%s\n' "$*" >> "$FAKE_CARGO_LOG"
exit "$FAKE_CARGO_STATUS"
EOF
cat > "$sandbox/bin/dotnet" <<'EOF'
#!/bin/sh
if [ "${1-}" = build ]; then
    printf '%s\n' build >> "$FAKE_DOTNET_LOG"
    exit "$FAKE_DOTNET_BUILD_STATUS"
fi
printf '%s\n' run >> "$FAKE_DOTNET_LOG"
exit 0
EOF
chmod +x "$sandbox/bin/cargo" "$sandbox/bin/dotnet"

# Explicitly disable errexit: a sourced helper must return cargo's status, clear its old result and
# return control to the caller rather than inspect the stale file or exit the caller's shell.
if ! env PATH="$sandbox/bin:$PATH" TEST_ROOT="$root" LILLYFRAME_RUST_UI_TARGET_DIR="$sandbox/target" \
    FAKE_CARGO_LOG="$sandbox/cargo.log" FAKE_CARGO_STATUS=42 sh -c '
        set +e
        root=$TEST_ROOT
        . "$root/scripts/rust-ui-host.sh"
        rust_ui_init_host || exit $?
        rust_ui_library=previous-result
        rust_ui_build_library release
        status=$?
        [ "$status" -eq 42 ] && [ -z "$rust_ui_library" ] || exit 1
        printf "helper returned 42 and cleared its result\n"
        rust_ui_library=previous-result
        rust_ui_build_library invalid
        status=$?
        [ "$status" -eq 2 ] && [ -z "$rust_ui_library" ] || exit 1
        printf "invalid profile returned to caller\n"
    ' > "$sandbox/helper.log" 2>&1; then
    cat "$sandbox/helper.log" >&2
    echo 'Helper did not safely return its failure to a shell without errexit.' >&2
    exit 1
fi
if grep -Fq 'Using Rust host library:' "$sandbox/helper.log" \
    || ! grep -Fxq 'helper returned 42 and cleared its result' "$sandbox/helper.log" \
    || ! grep -Fxq 'invalid profile returned to caller' "$sandbox/helper.log"; then
    cat "$sandbox/helper.log" >&2
    echo 'Helper reported a stale library or did not return control.' >&2
    exit 1
fi

set +e
env PATH="$sandbox/bin:$PATH" LILLYFRAME_RUST_UI_TARGET_DIR="$sandbox/target" \
    FAKE_CARGO_LOG="$sandbox/cargo.log" FAKE_CARGO_STATUS=42 \
    FAKE_DOTNET_LOG="$sandbox/dotnet-cargo.log" FAKE_DOTNET_BUILD_STATUS=0 \
    "$root/scripts/run-rust-ui-reuse-bench.sh" --offline-nuget 1 2 > "$sandbox/cargo-fail.log" 2>&1
status=$?
set -e
if [ "$status" -ne 42 ] || [ -e "$sandbox/dotnet-cargo.log" ] \
    || grep -Fq 'Using Rust host library:' "$sandbox/cargo-fail.log"; then
    cat "$sandbox/cargo-fail.log" >&2
    echo 'Failed cargo build did not stop the benchmark before dotnet.' >&2
    exit 1
fi

# Pretend cargo succeeded, then make the fake .NET build fail; the fake dotnet records any run.
set +e
env PATH="$sandbox/bin:$PATH" LILLYFRAME_RUST_UI_TARGET_DIR="$sandbox/target" \
    FAKE_CARGO_LOG="$sandbox/cargo.log" FAKE_CARGO_STATUS=0 \
    FAKE_DOTNET_LOG="$sandbox/dotnet-build.log" FAKE_DOTNET_BUILD_STATUS=43 \
    "$root/scripts/run-rust-ui-reuse-bench.sh" --offline-nuget 1 2 > "$sandbox/dotnet-fail.log" 2>&1
status=$?
set -e
if [ "$status" -ne 43 ] || [ "$(cat "$sandbox/dotnet-build.log")" != build ]; then
    cat "$sandbox/dotnet-fail.log" >&2
    echo 'Failed .NET build did not stop before launching the benchmark.' >&2
    exit 1
fi

# Positive control: this fake detector must see both build and run when neither fake build fails.
env PATH="$sandbox/bin:$PATH" LILLYFRAME_RUST_UI_TARGET_DIR="$sandbox/target" \
    FAKE_CARGO_LOG="$sandbox/cargo.log" FAKE_CARGO_STATUS=0 \
    FAKE_DOTNET_LOG="$sandbox/dotnet-positive.log" FAKE_DOTNET_BUILD_STATUS=0 \
    "$root/scripts/run-rust-ui-reuse-bench.sh" --offline-nuget 1 2 > "$sandbox/positive.log" 2>&1
if [ "$(cat "$sandbox/dotnet-positive.log")" != "$(printf 'build\nrun')" ] \
    || ! grep -Fq -- "--target $rust_ui_host" "$sandbox/cargo.log" \
    || ! cmp -s "$sandbox/sentinel" "$old"; then
    echo 'Positive control failed, host target was not passed, or the sentinel changed.' >&2
    exit 1
fi

# The retained-document benchmark uses the same helper and must fail closed in the same three ways.
set +e
env PATH="$sandbox/bin:$PATH" LILLYFRAME_RUST_UI_TARGET_DIR="$sandbox/target" \
    FAKE_CARGO_LOG="$sandbox/cargo.log" FAKE_CARGO_STATUS=42 \
    FAKE_DOTNET_LOG="$sandbox/retained-dotnet-cargo.log" FAKE_DOTNET_BUILD_STATUS=0 \
    "$root/scripts/run-rust-ui-retained-bench.sh" --offline-nuget 1 2 > "$sandbox/retained-cargo-fail.log" 2>&1
status=$?
set -e
if [ "$status" -ne 42 ] || [ -e "$sandbox/retained-dotnet-cargo.log" ] \
    || grep -Fq 'Using Rust host library:' "$sandbox/retained-cargo-fail.log"; then
    cat "$sandbox/retained-cargo-fail.log" >&2
    echo 'Failed cargo build did not stop the retained benchmark before dotnet.' >&2
    exit 1
fi
set +e
env PATH="$sandbox/bin:$PATH" LILLYFRAME_RUST_UI_TARGET_DIR="$sandbox/target" \
    FAKE_CARGO_LOG="$sandbox/cargo.log" FAKE_CARGO_STATUS=0 \
    FAKE_DOTNET_LOG="$sandbox/retained-dotnet-build.log" FAKE_DOTNET_BUILD_STATUS=43 \
    "$root/scripts/run-rust-ui-retained-bench.sh" --offline-nuget 1 2 > "$sandbox/retained-dotnet-fail.log" 2>&1
status=$?
set -e
if [ "$status" -ne 43 ] || [ "$(cat "$sandbox/retained-dotnet-build.log")" != build ]; then
    cat "$sandbox/retained-dotnet-fail.log" >&2
    echo 'Failed .NET build did not stop before launching the retained benchmark.' >&2
    exit 1
fi
env PATH="$sandbox/bin:$PATH" LILLYFRAME_RUST_UI_TARGET_DIR="$sandbox/target" \
    FAKE_CARGO_LOG="$sandbox/cargo.log" FAKE_CARGO_STATUS=0 \
    FAKE_DOTNET_LOG="$sandbox/retained-dotnet-positive.log" FAKE_DOTNET_BUILD_STATUS=0 \
    "$root/scripts/run-rust-ui-retained-bench.sh" --offline-nuget 1 2 > "$sandbox/retained-positive.log" 2>&1
if [ "$(cat "$sandbox/retained-dotnet-positive.log")" != "$(printf 'build\nrun')" ] \
    || ! cmp -s "$sandbox/sentinel" "$old"; then
    echo 'Retained benchmark positive control failed or the sentinel changed.' >&2
    exit 1
fi
echo 'Reuse benchmark failure regression passed: stale native artifact ignored on failure; failed .NET build did not run.'
echo 'Retained benchmark failure regression passed with the same checks.'
