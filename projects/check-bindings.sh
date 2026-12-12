#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

cargo run --quiet --manifest-path projects/ffi-gen/Cargo.toml

paths=(
    projects/library/generated/everyone_library.h
    projects/library/generated/everyone_library_functions.h
    projects/library/src/overlay/generated/bridge_bindings.rs
    projects/library/src/overlay/generated/imgui_bindings.rs
    projects/unity/src/Native/GeneratedDelegates.cs
    projects/unity/src/Native/GeneratedNative.cs
)

if [[ -n "$(git status --porcelain -- "${paths[@]}")" ]]; then
    echo "Generated bindings are out of date. Run projects/ffi-gen." >&2
    git status --short -- "${paths[@]}" >&2
    exit 1
fi
