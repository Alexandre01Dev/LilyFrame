# Sourced by the POSIX Rust UI scripts after they resolve $root.

# MSBuild treats some characters specially even inside a single shell-quoted argument. Reject
# ambiguous paths before invoking build tools or creating artifacts; spaces and Unicode are allowed.
# This conservative policy covers project arguments as well as -p:RestoreSources values.
rust_ui_check_path() {
    case "$2" in
        *[[:cntrl:]]*|*';'*|*','*|*'%'*|*'$'*|*'@'*|*'('*|*')'*|*"'"*|*'"'*|*'?'*|*'*'*|*'='*|*'\'*|*':'*|\
        *'#'*|*'&'*|*'|'*|*'<'*|*'>'*|*'`'*|*'^'*|*'['*|*']'*)
            echo "Unsafe $1: path contains MSBuild-special, ambiguous or control characters; " \
                "see docs/rust-ui-spike.md for the supported path policy." >&2
            return 2 ;;
    esac
}

rust_ui_preflight_paths() {
    rust_ui_check_path 'repository path' "$root" || return $?
    if [ -n "${LILLYFRAME_RUST_UI_TARGET_DIR-}" ]; then
        case "$LILLYFRAME_RUST_UI_TARGET_DIR" in
            /*) ;;
            *) echo 'LILLYFRAME_RUST_UI_TARGET_DIR must be absolute.' >&2; return 2 ;;
        esac
        rust_ui_check_path 'target directory' "$LILLYFRAME_RUST_UI_TARGET_DIR" || return $?
    fi
}

rust_ui_require_tools() {
    for rust_ui_tool do
        if ! command -v "$rust_ui_tool" >/dev/null 2>&1; then
            echo "Missing '$rust_ui_tool': use a matching 64-bit Rust toolchain, .NET 10 SDK and host C compiler." >&2
            return 1
        fi
    done
}

rust_ui_init_host() {
    rust_ui_library=
    rust_ui_preflight_paths || return $?
    case "$(uname -s)" in
        Darwin) rust_ui_extension=dylib ;;
        Linux) rust_ui_extension=so ;;
        *) echo 'The Rust UI scripts support macOS and Linux only (64-bit).' >&2; return 2 ;;
    esac

    rust_ui_compiler_info=$(rustc -vV) || { echo 'Cannot query the Rust compiler host via rustc -vV.' >&2; return 1; }
    rust_ui_host=$(printf '%s\n' "$rust_ui_compiler_info" | sed -n 's/^host: //p')
    case "$rust_ui_host" in
        ''|*[!A-Za-z0-9._-]*) echo 'Invalid or missing Rust host triple in rustc -vV.' >&2; return 1 ;;
    esac
    rust_ui_native="$root/native/lillyframe-ui"
    rust_ui_manifest="$rust_ui_native/Cargo.toml"

    # Deliberately ignore inherited Cargo target directories. The explicit override is useful for isolated tests.
    rust_ui_target_dir=${LILLYFRAME_RUST_UI_TARGET_DIR:-"$rust_ui_native/target"}
    case "$rust_ui_target_dir" in
        /*) export CARGO_TARGET_DIR="$rust_ui_target_dir" ;;
        *) echo 'LILLYFRAME_RUST_UI_TARGET_DIR must be absolute.' >&2; return 2 ;;
    esac
}

rust_ui_build_library() {
    # Clear any earlier result even if the build or profile check fails.
    rust_ui_library=
    rust_ui_preflight_paths || return $?
    rust_ui_check_path 'effective target directory' "${CARGO_TARGET_DIR-}" || return $?
    rust_ui_profile=${1-}
    case "$rust_ui_profile" in
        debug) set -- ;;
        release) set -- --release ;;
        *) echo 'Invalid Rust build profile.' >&2; return 2 ;;
    esac
    echo "== Rust host library ($rust_ui_host, $rust_ui_profile, locked, offline) =="
    # Do not inspect or report a stale artifact even when the caller has not enabled errexit.
    cargo build --manifest-path "$rust_ui_manifest" --target "$rust_ui_host" --lib --locked --offline "$@" || return $?
    rust_ui_candidate="$CARGO_TARGET_DIR/$rust_ui_host/$rust_ui_profile/liblillyframe_ui.$rust_ui_extension"
    if [ ! -f "$rust_ui_candidate" ] || [ ! -r "$rust_ui_candidate" ]; then
        echo "Missing or unreadable compiled Rust host library: $rust_ui_candidate" >&2
        return 1
    fi
    rust_ui_library=$rust_ui_candidate
    echo "Using Rust host library: $rust_ui_library"
}
