#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

CONTAINER_IMAGE="${EVERYONE_LIBRARY_IMAGE:-everyone-library-builder}"
CONTAINERFILE="projects/library/Containerfile"
RAI_PAL_LOCAL_MODS="${RAI_PAL_LOCAL_MODS:-$HOME/.local/share/rai-pal/local-mods}"
CARGO_TARGET_MOUNT="/work/.cargo-target"
KEYS=(linux-x86_64 linux-x86 win-x64 win-x86)
CLIENTS=(godot unity unreal)

CONTAINER_ARGS=(
    -v "everyone-cargo-target:$CARGO_TARGET_MOUNT"
    -v "everyone-cargo-registry:/root/.cargo/registry"
    -e "CARGO_TARGET_DIR=$CARGO_TARGET_MOUNT"
)

usage() {
    {
        echo "Usage: $0 [--local] [all|godot|unity|unreal|library]..."
        echo "       $0 --native <key> [library|godot|unreal]..."
        echo "       $0 --package [client...]"
        echo
        echo "Keys: ${KEYS[*]}"
    } >&2
    exit 1
}

mode="build"
key=""
clients=()

while [[ $# -gt 0 ]]; do
    case "$1" in
        --local) mode="local"; shift ;;
        --package) mode="package"; shift ;;
        --native)
            mode="native"
            key="${2:-}"
            [[ -n "$key" ]] || usage
            shift 2
            ;;
        all) clients=("${CLIENTS[@]}"); shift ;;
        godot|unity|unreal|library) clients+=("$1"); shift ;;
        *) usage ;;
    esac
done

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

generate_bindings() {
    cargo run --quiet --manifest-path projects/ffi-gen/Cargo.toml
}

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
        "${CONTAINER_ARGS[@]}" \
        -w /work "$CONTAINER_IMAGE" "$@"
}

require_podman() {
    if ! command -v podman >/dev/null 2>&1; then
        echo "podman is required but was not found in PATH" >&2
        exit 1
    fi
}

stage_godot() {
    local k
    for k in "${KEYS[@]}"; do
        if [[ ! -d "projects/godot/.artifacts/$k" ]]; then
            return 0
        fi
    done
    ./projects/godot/build.sh stage
}

package_clients() {
    local build_hash
    local c
    local dir
    local pkg_dir
    local pkg
    local zip_path
    local dest
    local existing_zip

    build_hash="$(date +%s%N)-$RANDOM"
    shopt -s nullglob

    for c in "${clients[@]}"; do
        if [[ "$c" == "library" ]]; then
            continue
        fi
        dir="$(client_dir "$c")"
        if [[ "$mode" != "local" ]]; then
            mkdir -p "$dir/Builds"
            for existing_zip in "$dir/Builds"/*.zip; do
                rm -f "$existing_zip"
            done
        fi
        for pkg_dir in "$dir"/dist/*/; do
            pkg="$(basename "$pkg_dir")"
            if [[ "$mode" == "local" ]]; then
                dest="$RAI_PAL_LOCAL_MODS/$pkg-local"
                rm -rf "$dest"
                mkdir -p "$dest"
                cp -r "$pkg_dir"/. "$dest"/
                sed "s/{{HASH}}/$build_hash/g" \
                    "$dir/ModManifests/$pkg.json" >"$dest/rai-pal-manifest.json"
                echo "Installed $pkg-local"
            else
                zip_path="$ROOT_DIR/$dir/Builds/$pkg.zip"
                (cd "$pkg_dir" && zip -qr "$zip_path" .)
                echo "Created $zip_path"
            fi
        done
    done
}

case "$mode" in
    native)
        require_podman
        build_native_image
        if has_client unity; then
            echo "unity is built on the host; drop --native to build it" >&2
            exit 1
        fi
        if has_client library; then
            run_in_native_image ./projects/library/build.sh "$key"
        fi
        if has_client godot; then
            run_in_native_image ./projects/godot/build.sh "$key"
        fi
        if has_client unreal; then
            run_in_native_image ./projects/unreal/build.sh --no-install
        fi
        ;;
    package)
        [[ ${#clients[@]} -gt 0 ]] || clients=("${CLIENTS[@]}")
        stage_godot
        package_clients
        ;;
    build|local)
        [[ ${#clients[@]} -gt 0 ]] || clients=("${CLIENTS[@]}")
        require_podman
        generate_bindings
        build_native_image

        library_keys=()
        if has_client unity || has_client library; then
            library_keys=("${KEYS[@]}")
        elif has_client unreal; then
            library_keys=(win-x64)
        fi
        for k in "${library_keys[@]}"; do
            run_in_native_image ./projects/library/build.sh "$k"
        done

        if has_client godot; then
            for k in "${KEYS[@]}"; do
                run_in_native_image ./projects/godot/build.sh "$k"
            done
        fi

        if has_client unreal; then
            run_in_native_image ./projects/unreal/build.sh --no-install
        fi

        if has_client unity; then
            ./projects/unity/build.sh
        fi

        stage_godot
        package_clients
        ;;
esac
