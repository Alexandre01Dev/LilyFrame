#!/bin/sh
set -eu

# Preserve trailing newlines in the path so preflight can reject them explicitly.
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P && printf '.')
root=${root%.}
newline=$(printf '\nx')
newline=${newline%x}
root=${root%"$newline"}
. "$root/scripts/rust-ui-host.sh"
rust_ui_preflight_paths || exit $?
rust_ui_require_tools mktemp cp chmod || exit $?

# All fixtures, fake commands, logs and fake build outputs belong to this fresh directory.
mkdir -p "$root/native/lillyframe-ui/target"
sandbox=$(mktemp -d "$root/native/lillyframe-ui/target/path-safety.XXXXXXXX")
trap 'rm -rf "$sandbox"' 0
trap 'exit 1' HUP INT TERM
mkdir "$sandbox/bin"
case "$(uname -s)" in
    Darwin) extension=dylib ;;
    Linux) extension=so ;;
    *) echo 'Path regression supports macOS and Linux only.' >&2; exit 2 ;;
esac

cat > "$sandbox/bin/cargo" <<'EOF'
#!/bin/sh
printf '%s\n' cargo >> "$FAKE_LOG"
if [ "${1-}" = build ]; then
    profile=debug
    for argument do
        if [ "$argument" = --release ]; then profile=release; fi
    done
    mkdir -p "$CARGO_TARGET_DIR/fake-host/$profile"
    : > "$CARGO_TARGET_DIR/fake-host/$profile/liblillyframe_ui.$FAKE_EXT"
fi
EOF
cat > "$sandbox/bin/rustc" <<'EOF'
#!/bin/sh
printf '%s\n' rustc >> "$FAKE_LOG"
if [ "${1-}" = -vV ]; then
    printf '%s\n' 'rustc fake' 'host: fake-host'
    exit 0
fi
while [ "$#" -gt 0 ]; do
    if [ "$1" = -o ]; then
        shift
        : > "$1"
        exit 0
    fi
    shift
done
exit 1
EOF
cat > "$sandbox/bin/dotnet" <<'EOF'
#!/bin/sh
printf '%s\n' dotnet >> "$FAKE_LOG"
for argument do
    printf 'arg=%s\n' "$argument" >> "$FAKE_LOG"
done
EOF
cat > "$sandbox/bin/cc" <<'EOF'
#!/bin/sh
printf '%s\n' cc >> "$FAKE_LOG"
while [ "$#" -gt 0 ]; do
    if [ "$1" = -o ]; then
        shift
        printf '#!/bin/sh\nexit 0\n' > "$1"
        chmod +x "$1"
        exit 0
    fi
    shift
done
exit 1
EOF
chmod +x "$sandbox/bin/cargo" "$sandbox/bin/rustc" "$sandbox/bin/dotnet" "$sandbox/bin/cc"

copy_scripts() {
    mkdir -p "$1/scripts"
    for script in rust-ui-host.sh test-rust-ui.sh run-rust-ui-probe.sh run-rust-ui-reuse-bench.sh \
        test-rust-ui-host-target.sh test-rust-ui-reuse-bench-failures.sh test-rust-ui-path-safety.sh; do
        cp "$root/scripts/$script" "$1/scripts/$script"
    done
}

# The exit status, diagnostic, absent fake-tool log, and absent target prove rejection happened
# before rustc/cargo/dotnet/cc and before any script-created build artifact.
expect_rejected() {
    expected_diagnostic=$1
    target=$2
    shift 2
    rm -f "$sandbox/events"
    set +e
    PATH="$sandbox/bin:$PATH" FAKE_LOG="$sandbox/events" FAKE_EXT="$extension" \
        LILLYFRAME_RUST_UI_TARGET_DIR="$target" "$@" > "$sandbox/output" 2>&1
    status=$?
    set -e
    if [ "$status" -ne 2 ] || [ -e "$sandbox/events" ] || [ -e "$target" ] \
        || ! grep -Fq "$expected_diagnostic" "$sandbox/output"; then
        cat "$sandbox/output" >&2
        echo "Path rejection failed: status=$status for $*" >&2
        exit 1
    fi
}

check_all_modes() {
    fixture=$1
    target=$2
    diagnostic=$3
    expect_rejected "$diagnostic" "$target" "$fixture/scripts/test-rust-ui.sh"
    expect_rejected "$diagnostic" "$target" "$fixture/scripts/test-rust-ui.sh" --offline-nuget
    expect_rejected "$diagnostic" "$target" "$fixture/scripts/run-rust-ui-probe.sh"
    expect_rejected "$diagnostic" "$target" "$fixture/scripts/run-rust-ui-probe.sh" --offline-nuget
    expect_rejected "$diagnostic" "$target" "$fixture/scripts/run-rust-ui-reuse-bench.sh" 1 2
    expect_rejected "$diagnostic" "$target" "$fixture/scripts/run-rust-ui-reuse-bench.sh" --offline-nuget 1 2
    expect_rejected "$diagnostic" "$target" "$fixture/scripts/test-rust-ui-host-target.sh" --offline-nuget
    expect_rejected "$diagnostic" "$target" "$fixture/scripts/test-rust-ui-reuse-bench-failures.sh"
    expect_rejected "$diagnostic" "$target" "$fixture/scripts/test-rust-ui-path-safety.sh"
}

newline=$(printf '\nx')
newline=${newline%x}
for name in 'bad;repo' 'bad,repo' 'bad%repo' 'bad%3Brepo' 'bad$repo' 'bad=repo' 'bad&repo' 'bad#repo' \
    "bad${newline}repo" "badrepo${newline}"; do
    fixture="$sandbox/$name"
    copy_scripts "$fixture"
    check_all_modes "$fixture" "$fixture/uncreated-target" 'Unsafe repository path:'
    if [ -e "$fixture/native" ]; then
        echo 'A rejected repository path created a build artifact.' >&2
        exit 1
    fi
done

fixture="$sandbox/valid space-é"
copy_scripts "$fixture"
for name in 'bad;target' 'bad,target' 'bad%target' "bad${newline}target" "badtarget${newline}"; do
    check_all_modes "$fixture" "$sandbox/$name" 'Unsafe target directory:'
done
if [ -e "$fixture/native" ]; then
    echo 'A rejected target path created a repository build artifact.' >&2
    exit 1
fi

# Positive controls use fake tools, so they cannot touch the network or leave the owned sandbox.
# Log each argument independently to check that spaces/Unicode stay inside a single project/property arg.
expect_valid() {
    project=$1
    mode=$2
    shift 2
    rm -f "$sandbox/events"
    PATH="$sandbox/bin:$PATH" FAKE_LOG="$sandbox/events" FAKE_EXT="$extension" \
        LILLYFRAME_RUST_UI_TARGET_DIR="$fixture/build target-é" "$@" > "$sandbox/output" 2>&1 || {
            cat "$sandbox/output" >&2
            echo 'Valid space/Unicode path was rejected.' >&2
            exit 1
        }
    if ! grep -Fxq 'cargo' "$sandbox/events" || ! grep -Fxq 'rustc' "$sandbox/events" \
        || ! grep -Fxq 'dotnet' "$sandbox/events" || ! grep -Fxq "arg=$project" "$sandbox/events"; then
        cat "$sandbox/events" >&2
        echo 'Expected fake tools or intact project argument missing.' >&2
        exit 1
    fi
    if [ "$mode" = offline ]; then
        if ! grep -Fxq "arg=-p:RestoreSources=$fixture/native/lillyframe-ui" "$sandbox/events"; then
            cat "$sandbox/events" >&2
            echo 'Offline property argument was not preserved intact.' >&2
            exit 1
        fi
    elif grep -Fq 'arg=-p:RestoreSources=' "$sandbox/events"; then
        echo 'Normal mode unexpectedly supplied offline RestoreSources.' >&2
        exit 1
    fi
}

expect_valid "$fixture/tests/LillyFrame.UI.Interop.Tests/LillyFrame.UI.Interop.Tests.csproj" normal \
    "$fixture/scripts/test-rust-ui.sh"
expect_valid "$fixture/tests/LillyFrame.UI.Interop.Tests/LillyFrame.UI.Interop.Tests.csproj" offline \
    "$fixture/scripts/test-rust-ui.sh" --offline-nuget
expect_valid "$fixture/examples/RustUiProbe/RustUiProbe.csproj" normal "$fixture/scripts/run-rust-ui-probe.sh"
expect_valid "$fixture/examples/RustUiProbe/RustUiProbe.csproj" offline \
    "$fixture/scripts/run-rust-ui-probe.sh" --offline-nuget
expect_valid "$fixture/examples/RustUiReuseBench/RustUiReuseBench.csproj" normal \
    "$fixture/scripts/run-rust-ui-reuse-bench.sh" 1 2
expect_valid "$fixture/examples/RustUiReuseBench/RustUiReuseBench.csproj" offline \
    "$fixture/scripts/run-rust-ui-reuse-bench.sh" --offline-nuget 1 2

echo 'Rust UI path safety regression passed: rejected unsafe paths before tools/artifacts; space/Unicode args preserved.'
