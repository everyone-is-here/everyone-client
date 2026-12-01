#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BASE_IMAGE="${EVERYONE_UNREAL_BASE_IMAGE:-localhost/ue4ss-mod-builder:latest}"
BUILDER_IMAGE="${EVERYONE_UNREAL_IMAGE:-ghcr.io/everyone-is-here/everyone-unreal-builder:latest}"
PUSH=0

for arg in "$@"; do
    case "$arg" in
        --push) PUSH=1 ;;
        *)
            echo "Usage: $0 [--push]" >&2
            exit 1
            ;;
    esac
done

if ! command -v podman >/dev/null 2>&1; then
    echo "podman is required but was not found in PATH" >&2
    exit 1
fi

"$SCRIPT_DIR/scripts/prepare-ue4ss.sh" "$SCRIPT_DIR/external/RE-UE4SS"
podman build -t "$BASE_IMAGE" -f "$SCRIPT_DIR/Containerfile" "$SCRIPT_DIR"
podman build \
    -t "$BUILDER_IMAGE" \
    -f "$SCRIPT_DIR/Containerfile.builder" \
    --ignorefile "$SCRIPT_DIR/.dockerignore.builder" \
    --build-arg "BASE_IMAGE=$BASE_IMAGE" \
    "$SCRIPT_DIR"

if [[ "$PUSH" == "1" ]]; then
    podman push "$BUILDER_IMAGE"
    echo "Pushed $BUILDER_IMAGE"
else
    echo "Built $BUILDER_IMAGE"
fi
