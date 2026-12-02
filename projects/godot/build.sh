#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DIST_DIR="$SCRIPT_DIR/dist"
ARTIFACT_DIR="$SCRIPT_DIR/.artifacts"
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

emit_bindings() {
    local key="$1"
    local src_dir="$2"
    local major

    mkdir -p "$ARTIFACT_DIR/$key"
    for major in 3 4; do
        if [[ "$key" == linux-* ]]; then
            cp "$src_dir/libeveryone_library_godot$major.so" "$ARTIFACT_DIR/$key/"
        else
            cp "$src_dir/everyone_library_godot$major.dll" "$ARTIFACT_DIR/$key/"
        fi
    done
}

build_linux_x86_64() {
    echo ">>> Building Godot bindings for Linux (x86_64)..."
    (cd "$SCRIPT_DIR" && run_cargo build --release --locked)
    emit_bindings linux-x86_64 "$TARGET_DIR/release"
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

    echo ">>> Building Godot bindings for Linux (i686)..."
    (cd "$SCRIPT_DIR" && run_cargo build --release --locked --target "$LINUX_TARGET_X86")
    emit_bindings linux-x86 "$TARGET_DIR/$LINUX_TARGET_X86/release"
)

build_windows_target() {
    local target="$1"
    local key="$2"
    local mingw_prefix="$3"
    local llvm_mingw="${LLVM_MINGW_ROOT:-$HOME/.local/llvm-mingw}"
    local linker="$llvm_mingw/bin/${mingw_prefix}-clang"
    local env_target="${target//-/_}"

    export CC_${env_target}="$linker"
    export CXX_${env_target}="$llvm_mingw/bin/${mingw_prefix}-clang++"
    export AR_${env_target}="$llvm_mingw/bin/llvm-ar"

    echo ">>> Building Godot bindings for Windows ($target)..."
    (cd "$SCRIPT_DIR" && run_cargo build --release --locked --target "$target" \
        --config "target.$target.linker=\"$linker\"")
    emit_bindings "$key" "$TARGET_DIR/$target/release"
}

build_win_x64() {
    build_windows_target "$WINDOWS_TARGET_X64" "win-x64" "x86_64-w64-mingw32"
}

build_win_x86() {
    build_windows_target "$WINDOWS_TARGET_X86" "win-x86" "i686-w64-mingw32"
}

stage_godot() {
    local major="$1"
    local dest="$DIST_DIR/everyone-godot-$major"

    rm -rf "$dest"
    mkdir -p "$dest/native/win-x64" "$dest/native/win-x86" \
        "$dest/native/linux-x86_64" "$dest/native/linux-x86"

    cp "$SCRIPT_DIR/godot-$major/everyone-$major.gd" "$dest/everyone-$major.gd"
    if [[ "$major" == 4 ]]; then
        cp "$SCRIPT_DIR/godot-4/everyone_library.gdextension" "$dest/"
    fi

    cp "$ARTIFACT_DIR/linux-x86_64/libeveryone_library_godot$major.so" \
        "$dest/native/linux-x86_64/"
    cp "$ARTIFACT_DIR/linux-x86/libeveryone_library_godot$major.so" \
        "$dest/native/linux-x86/"
    cp "$ARTIFACT_DIR/win-x64/everyone_library_godot$major.dll" \
        "$dest/native/win-x64/"
    cp "$ARTIFACT_DIR/win-x86/everyone_library_godot$major.dll" \
        "$dest/native/win-x86/"
}

stage() {
    rm -rf "$DIST_DIR"
    stage_godot 3
    stage_godot 4
}

case "${1:-all}" in
    linux-x86_64) build_linux_x86_64 ;;
    linux-x86) build_linux_x86 ;;
    win-x64) build_win_x64 ;;
    win-x86) build_win_x86 ;;
    stage) stage ;;
    all) build_linux_x86_64; build_linux_x86; build_win_x64; build_win_x86; stage ;;
    *)
        echo "Usage: $0 [all|stage|linux-x86_64|linux-x86|win-x64|win-x86]" >&2
        exit 1
        ;;
esac
