#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DIST_DIR="$SCRIPT_DIR/dist"
IMAGE_TAG="${EVERYONE_UNREAL_IMAGE:-localhost/ue4ss-mod-builder:latest}"
MOD_NAME="EveryoneClient"
NATIVE_CLIENT_DLL="$SCRIPT_DIR/../library/builds/win-x64/everyone_library.dll"
UE4SS_DIR="$SCRIPT_DIR/external/RE-UE4SS"

if [[ ! -f "$NATIVE_CLIENT_DLL" ]]; then
    echo "Native everyone-library not found at $NATIVE_CLIENT_DLL. Run projects/library/build.sh first." >&2
    exit 1
fi

if ! command -v podman >/dev/null 2>&1; then
    echo "podman is required but was not found in PATH" >&2
    exit 1
fi

if [[ -n "${EVERYONE_UNREAL_IMAGE:-}" ]]; then
    podman pull "$IMAGE_TAG"
else
    "$SCRIPT_DIR/scripts/prepare-ue4ss.sh" "$UE4SS_DIR"

    if ! podman image exists "$IMAGE_TAG"; then
        podman build -t "$IMAGE_TAG" -f "$SCRIPT_DIR/Containerfile" "$SCRIPT_DIR"
    fi
fi

podman run --rm \
    -v "$SCRIPT_DIR:/work:Z" \
    -v "$SCRIPT_DIR/../VERSION:/VERSION:ro" \
    -v "everyone-cargo-registry:/root/.cargo/registry" \
    -w /work \
    "$IMAGE_TAG" \
    sh /work/scripts/build_inside_container.sh

MOD_DLL="$SCRIPT_DIR/build/package/$MOD_NAME.dll"
if [[ ! -f "$MOD_DLL" ]]; then
    echo "Could not locate built $MOD_NAME.dll at $MOD_DLL" >&2
    exit 1
fi

rm -rf "$DIST_DIR/everyone-unreal"
mkdir -p "$DIST_DIR/everyone-unreal/dlls"
cp "$MOD_DLL" "$DIST_DIR/everyone-unreal/dlls/main.dll"
cp "$NATIVE_CLIENT_DLL" "$DIST_DIR/everyone-unreal/dlls/everyone_library.dll"
