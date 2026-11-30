#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

TARGET_REPO="${TARGET_REPO:-Raicuparta/everyone-client}"
OVERWRITE=0

while [[ $# -gt 0 ]]; do
    case "$1" in
        --overwrite)
            OVERWRITE=1
            shift
            ;;
        --repo)
            TARGET_REPO="$2"
            shift 2
            ;;
        *)
            echo "Usage: $0 [--overwrite] [--repo OWNER/NAME]" >&2
            exit 1
            ;;
    esac
done

if ! command -v gh >/dev/null 2>&1; then
    echo "gh is required but was not found in PATH" >&2
    exit 1
fi

VERSION=$(tr -d '[:space:]' < projects/VERSION)

if [[ -z "$VERSION" ]]; then
    echo "Failed to resolve version from projects/VERSION" >&2
    exit 1
fi

TAG="v$VERSION"

shopt -s nullglob
zips=(projects/*/Builds/*.zip)

if [[ ${#zips[@]} -eq 0 ]]; then
    echo "No built client zips found in projects/*/Builds. Run projects/build-client.sh first." >&2
    exit 1
fi

echo "Publishing $TAG to $TARGET_REPO with ${#zips[@]} asset(s):"
printf '  %s\n' "${zips[@]}"

if draft="$(gh api "repos/$TARGET_REPO/releases/tags/$TAG" --jq '.draft' 2>/dev/null)"; then
    if [[ "$draft" != "true" && "$OVERWRITE" != "1" ]]; then
        echo "Release $TAG already exists and is not a draft. Re-run with --overwrite to force it." >&2
        exit 1
    fi

    echo "Uploading assets to $TAG..."
    gh release upload "$TAG" "${zips[@]}" --repo "$TARGET_REPO" --clobber
else
    echo "Creating draft release $TAG..."
    gh release create "$TAG" "${zips[@]}" \
        --repo "$TARGET_REPO" \
        --title "$TAG" \
        --draft \
        --generate-notes
fi
