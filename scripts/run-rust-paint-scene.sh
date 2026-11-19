set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd -P)
. "$root/scripts/rust-ui-host.sh"

usage() {
    echo 'Usage: scripts/run-rust-paint-scene.sh [--offline-nuget] <new absolute output file>' >&2
    exit 2
}
refuse() {
    echo "Refusing to run: $*" >&2
    exit 2
}
offline=false
if [ "${1-}" = --offline-nuget ]; then
    offline=true
    shift
fi
[ "$#" -eq 1 ] || usage
case "$1" in
    /*) output=$1 ;;
    *) usage ;;
esac

case "$root" in
    *';'*|*','*|*'%'*)
        echo 'Checkout path contains ; , or %, which are unsafe in an MSBuild RestoreSources property.' >&2
        exit 2 ;;
esac

# Everything below runs before any build tool is invoked: a rejected destination
# must never cause Cargo or .NET to produce, overwrite or refresh a single file.
# Trust model: the checkout, the environment variables and the ancestors of the
# destination are trusted. The checks are not atomic, so they are no defence
# against an adversary able to swap a symlink concurrently.

# Deepest existing ancestor of $1, resolved physically, plus the missing tail.
scene_resolve() {
    scene_resolve_head=$1
    scene_resolve_tail=
    while [ ! -d "$scene_resolve_head" ]; do
        case "$scene_resolve_head" in
            */?*) ;;
            *) scene_resolve_head=/; break ;;
        esac
        scene_resolve_tail="/${scene_resolve_head##*/}$scene_resolve_tail"
        scene_resolve_head=${scene_resolve_head%/*}
        [ -n "$scene_resolve_head" ] || scene_resolve_head=/
    done
    scene_resolve_head=$(CDPATH= cd -- "$scene_resolve_head" && pwd -P) || return 1
    [ "$scene_resolve_head" != / ] || scene_resolve_head=
    printf '%s%s\n' "$scene_resolve_head" "$scene_resolve_tail"
}

# True when $1 is $2 or lies under it. Quoted so no path character acts as a glob.
scene_within() {
    scene_within_base=${2%/}
    [ -n "$scene_within_base" ] || scene_within_base=/
    if [ "$1" = "$scene_within_base" ]; then
        return 0
    fi
    [ "${1#"${scene_within_base%/}/"}" != "$1" ]
}

case "$output" in
    */) refuse "the destination must be a file, not a directory path: $output" ;;
esac
scene_rest=${output#/}
while [ -n "$scene_rest" ]; do
    case "${scene_rest%%/*}" in
        ''|.|..) refuse "the destination must be normalized, without empty, '.' or '..' components: $output" ;;
    esac
    case "$scene_rest" in
        */*) scene_rest=${scene_rest#*/} ;;
        *) scene_rest= ;;
    esac
done

output_dir=${output%/*}
[ -n "$output_dir" ] || output_dir=/
output_name=${output##*/}
[ -n "$output_name" ] || refuse "the destination has no file name: $output"

if [ -e "$output" ] || [ -L "$output" ]; then
    refuse "the destination already exists and is never overwritten: $output"
fi
if [ -L "$output_dir" ]; then
    refuse "the destination directory must not be a symlink: $output_dir"
fi
if [ ! -d "$output_dir" ]; then
    refuse "the destination directory must already exist: $output_dir"
fi

output_dir_real=$(CDPATH= cd -- "$output_dir" && pwd -P) ||
    refuse "the destination directory cannot be resolved: $output_dir"

# Resolved before rust_ui_init_host, which reads the same variable.
scene_target_dir=${LILLYFRAME_RUST_UI_TARGET_DIR:-"$root/native/lillyframe-ui/target"}
case "$scene_target_dir" in
    /*) ;;
    *) echo 'LILLYFRAME_RUST_UI_TARGET_DIR must be absolute.' >&2; exit 2 ;;
esac
scene_target_real=$(scene_resolve "$scene_target_dir") ||
    refuse "the Rust build output directory cannot be resolved: $scene_target_dir"

for scene_reserved in "$root" "$scene_target_real"; do
    if scene_within "$output_dir_real" "$scene_reserved" || scene_within "$scene_reserved" "$output_dir_real"; then
        refuse "the destination directory overlaps the checkout or the Rust build output directory ($scene_reserved): $output_dir_real"
    fi
done

scene_entries=$(ls -A "$output_dir") ||
    refuse "the destination directory cannot be listed: $output_dir"
if [ -n "$scene_entries" ]; then
    refuse "the destination directory must be empty and dedicated to this scene: $output_dir"
fi

rust_ui_require_tools cargo rustc dotnet
cd "$root"
rust_ui_init_host
rust_ui_build_library debug

set -- -p:UseAppHost=false
if [ "$offline" = true ]; then
    set -- "$@" -p:NuGetAudit=false "-p:RestoreSources=$rust_ui_native"
fi
dotnet run --project "$root/examples/RustPaintScene/RustPaintScene.csproj" -c Debug "$@" -- "$rust_ui_library" "$output"
