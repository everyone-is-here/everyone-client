#!/usr/bin/env bash
set -euo pipefail

UE4SS_DIR="${1:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/external/RE-UE4SS}"

mkdir -p "$(dirname "$UE4SS_DIR")"

if [[ ! -d "$UE4SS_DIR/.git" ]]; then
    echo "Cloning RE-UE4SS into $UE4SS_DIR"
    git clone --depth 1 https://github.com/UE4SS-RE/RE-UE4SS "$UE4SS_DIR"
fi

if [[ ! -f "$UE4SS_DIR/deps/first/Unreal/CMakeLists.txt" || ! -f "$UE4SS_DIR/deps/first/patternsleuth/Cargo.toml" ]]; then
    echo "Updating RE-UE4SS submodules"
    git -C "$UE4SS_DIR" submodule update --init --recursive
else
    echo "RE-UE4SS submodules already present"
fi
