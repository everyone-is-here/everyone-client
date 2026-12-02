#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BUILDS_DIR="$SCRIPT_DIR/builds"
TARGET_DIR="${CARGO_TARGET_DIR:-$SCRIPT_DIR/target}"
LINUX_TARGET_X86="i686-unknown-linux-gnu"
WINDOWS_TARGET_X64="x86_64-pc-windows-gnullvm"
WINDOWS_TARGET_X86="i686-pc-windows-gnullvm"

run_cargo() {
    if command -v rustup >/dev/null 2>&1 && rustup toolchain list 2>/dev/null | grep -q '^stable'; then
        local toolchain_bin
        toolchain_bin="$(dirname "$(rustup which --toolchain stable cargo)")"
        PATH="$toolchain_bin:$PATH" "$toolchain_bin/cargo" "$@"
    else
        cargo "$@"
    fi
}

build_linux_x86_64() {
    echo ">>> Building everyone-library for Linux (x86_64)..."
    (cd "$SCRIPT_DIR" && run_cargo build --release --locked)
    mkdir -p "$BUILDS_DIR/linux-x86_64"
    cp "$TARGET_DIR/release/libeveryone_library.so" "$BUILDS_DIR/linux-x86_64/"
}

build_linux_x86() (
    local cc="${EVERYONE_I686_CC:-i686-linux-gnu-gcc}"
    local cxx="${EVERYONE_I686_CXX:-i686-linux-gnu-g++}"

    export CC_i686_unknown_linux_gnu="$cc"
    export CXX_i686_unknown_linux_gnu="$cxx"
    export CARGO_TARGET_I686_UNKNOWN_LINUX_GNU_LINKER="$cc"
    export PKG_CONFIG_ALLOW_CROSS=1
    if [[ -n "${EVERYONE_I686_PKG_CONFIG_LIBDIR:-}" ]]; then
        export PKG_CONFIG_PATH="$EVERYONE_I686_PKG_CONFIG_LIBDIR"
        export PKG_CONFIG_LIBDIR="$EVERYONE_I686_PKG_CONFIG_LIBDIR"
    fi

    echo ">>> Building everyone-library for Linux (i686)..."
    (cd "$SCRIPT_DIR" && run_cargo build --release --locked --target "$LINUX_TARGET_X86")
    mkdir -p "$BUILDS_DIR/linux-x86"
    cp "$TARGET_DIR/$LINUX_TARGET_X86/release/libeveryone_library.so" "$BUILDS_DIR/linux-x86/"
)

build_windows_target() {
    local target="$1"
    local out="$2"
    local mingw_prefix="$3"
    local llvm_mingw="${LLVM_MINGW_ROOT:-$HOME/.local/llvm-mingw}"
    local linker="$llvm_mingw/bin/${mingw_prefix}-clang"
    local env_target="${target//-/_}"

    export CC_${env_target}="$linker"
    export CXX_${env_target}="$llvm_mingw/bin/${mingw_prefix}-clang++"
    export AR_${env_target}="$llvm_mingw/bin/llvm-ar"

    echo ">>> Building everyone-library for Windows ($target)..."
    (cd "$SCRIPT_DIR" && run_cargo build --release --locked --target "$target" \
        --config "target.$target.linker=\"$linker\"")
    mkdir -p "$BUILDS_DIR/$out"
    cp "$TARGET_DIR/$target/release/everyone_library.dll" "$BUILDS_DIR/$out/"
}

build_win_x64() {
    build_windows_target "$WINDOWS_TARGET_X64" "win-x64" "x86_64-w64-mingw32"
}

build_win_x86() {
    build_windows_target "$WINDOWS_TARGET_X86" "win-x86" "i686-w64-mingw32"
}

case "${1:-all}" in
    linux-x86_64) build_linux_x86_64 ;;
    linux-x86) build_linux_x86 ;;
    win-x64) build_win_x64 ;;
    win-x86) build_win_x86 ;;
    all) build_linux_x86_64; build_linux_x86; build_win_x64; build_win_x86 ;;
    *)
        echo "Usage: $0 [all|linux-x86_64|linux-x86|win-x64|win-x86]" >&2
        exit 1
        ;;
esac
