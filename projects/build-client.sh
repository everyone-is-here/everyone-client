#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

CONTAINER_IMAGE="${EVERYONE_LIBRARY_IMAGE:-everyone-library-builder}"
CONTAINERFILE="projects/library/Containerfile"
RAI_PAL_LOCAL_MODS="${RAI_PAL_LOCAL_MODS:-$HOME/.local/share/rai-pal/local-mods}"

# Host target/ dirs can contain binaries linked against an environment the
# container doesn't have (e.g. NixOS), so shadow them with container-only ones.
# The registry volume keeps downloaded crates across runs.
CONTAINER_VOLUMES=(
    -v "everyone-library-target:/work/projects/library/target"
    -v "everyone-godot-target:/work/projects/godot/target"
    -v "everyone-cargo-registry:/root/.cargo/registry"
)

mode="zip"
clients=()

for arg in "$@"; do
    case "$arg" in
        --local) mode="local" ;;
        all) clients=(godot unity unreal) ;;
        godot|unity|unreal) clients+=("$arg") ;;
        *)
            echo "Usage: $0 [--local] [all|godot|unity|unreal]..." >&2
            exit 1
            ;;
    esac
done

if [[ ${#clients[@]} -eq 0 ]]; then
    clients=(godot unity unreal)
fi

client_dir() {
    case "$1" in
        godot) echo "projects/godot" ;;
        unity) echo "projects/unity" ;;
        unreal) echo "projects/unreal" ;;
    esac
}

has_client() {
    local needle="$1"
    local c
    for c in "${clients[@]}"; do
        if [[ "$c" == "$needle" ]]; then
            return 0
        fi
    done
    return 1
}

if ! command -v podman >/dev/null 2>&1; then
    echo "podman is required but was not found in PATH" >&2
    exit 1
fi

build_native_image() {
    if [[ -n "${EVERYONE_LIBRARY_IMAGE:-}" ]]; then
        podman pull "$CONTAINER_IMAGE"
    else
        podman build -t "$CONTAINER_IMAGE" -f "$CONTAINERFILE" projects/library
    fi
}

run_in_native_image() {
    podman run --rm \
        -v "$ROOT_DIR:/work" \
        "${CONTAINER_VOLUMES[@]}" \
        -w /work "$CONTAINER_IMAGE" "$@"
}

build_native_image

if has_client unity; then
    run_in_native_image ./projects/library/build.sh local
elif has_client unreal; then
    run_in_native_image ./projects/library/build.sh windows
fi

for c in "${clients[@]}"; do
    if [[ "$c" == "godot" ]]; then
        run_in_native_image ./projects/godot/build.sh
    elif [[ "$c" == "unreal" ]]; then
        run_in_native_image ./projects/unreal/build.sh --no-install
    else
        "./$(client_dir "$c")/build.sh"
    fi
done

BUILD_HASH="$(date +%s%N)-$RANDOM"

for c in "${clients[@]}"; do
    dir="$(client_dir "$c")"

    if [[ "$mode" != "local" ]]; then
        mkdir -p "$dir/Builds"
        rm -f "$dir/Builds"/*.zip
    fi

    shopt -s nullglob
    for pkg_dir in "$dir"/dist/*/; do
        pkg="$(basename "$pkg_dir")"

        if [[ "$mode" == "local" ]]; then
            dest="$RAI_PAL_LOCAL_MODS/$pkg-local"
            rm -rf "$dest"
            mkdir -p "$dest"
            cp -r "$pkg_dir"/. "$dest"/
            sed "s/{{HASH}}/$BUILD_HASH/g" \
                "$dir/ModManifests/$pkg.json" >"$dest/rai-pal-manifest.json"
            echo "Installed $pkg-local"
        else
            zip_path="$ROOT_DIR/$dir/Builds/$pkg.zip"
            (cd "$pkg_dir" && zip -qr "$zip_path" .)
            echo "Created $zip_path"
        fi
    done
done
