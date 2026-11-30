#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
rust_target="${1:?rust target required}"
build_dir="${2:?build dir required}"
lib_dir="${3:?archive output dir required}"

toolchain=""
case "$rust_target" in
    x86_64-pc-windows-gnullvm) toolchain="$SCRIPT_DIR/toolchains/llvm-mingw-x86_64.cmake" ;;
    i686-pc-windows-gnullvm)   toolchain="$SCRIPT_DIR/toolchains/llvm-mingw-i686.cmake" ;;
    i686-unknown-linux-gnu)    toolchain="$SCRIPT_DIR/toolchains/linux-i686.cmake" ;;
esac

mkdir -p "$lib_dir"

args=(
    -S "$SCRIPT_DIR"
    -B "$build_dir"
    -DCMAKE_BUILD_TYPE=Release
    -DCMAKE_ARCHIVE_OUTPUT_DIRECTORY="$lib_dir"
)

if [[ -n "$toolchain" ]]; then
    args+=("-DCMAKE_TOOLCHAIN_FILE=$toolchain")
fi

# Always passed explicitly: the CMake cache lives under cargo's OUT_DIR, so a
# stale value would otherwise survive a change of the debug flag.
if [[ -n "${EVERYONE_OVERLAY_DEBUG_LOG:-}" ]]; then
    args+=("-DEVERYONE_OVERLAY_DEBUG_LOG=ON")
else
    args+=("-DEVERYONE_OVERLAY_DEBUG_LOG=OFF")
fi

# Pass the compilers explicitly as well so CMake re-detects them when the
# environment (and the Nix compiler wrappers) change.
if [[ "$rust_target" == "i686-unknown-linux-gnu" ]]; then
    if [[ -n "${EVERYONE_I686_CC:-}" ]]; then
        args+=("-DCMAKE_C_COMPILER=$EVERYONE_I686_CC")
    fi
    if [[ -n "${EVERYONE_I686_CXX:-}" ]]; then
        args+=("-DCMAKE_CXX_COMPILER=$EVERYONE_I686_CXX")
    fi
fi

cmake "${args[@]}"
cmake --build "$build_dir" --parallel
