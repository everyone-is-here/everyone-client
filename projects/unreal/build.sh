#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECTS_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
DIST_DIR="$SCRIPT_DIR/dist/everyone-unreal"
NATIVE_DIR="$DIST_DIR/scripts/native/win-x64"
BUILD_DIR="$SCRIPT_DIR/build"
CACHE_DIR="$SCRIPT_DIR/.cache"
MOD_NAME="everyone-unreal"

LUA_VERSION="5.4.7"
LUA_SHA256="9fbf5e28ef86c69858f6d3d34eccc32e911c1a28b4120ff3e84aaa70cfbf1e30"
LUA_URL="https://www.lua.org/ftp/lua-$LUA_VERSION.tar.gz"

LIBRARY_DLL="${EVERYONE_LIBRARY_DLL:-$PROJECTS_DIR/library/builds/win-x64/everyone_library.dll}"
LLVM_MINGW="${LLVM_MINGW_ROOT:-$HOME/.local/llvm-mingw}"
CC="$LLVM_MINGW/bin/x86_64-w64-mingw32-clang"
OBJDUMP="$LLVM_MINGW/bin/llvm-objdump"
RAI_PAL_LOCAL_MODS="${RAI_PAL_LOCAL_MODS:-$HOME/.local/share/rai-pal/local-mods}"

install_local=1
if [[ "${1:-}" == "--no-install" ]]; then
    install_local=0
fi

if [[ ! -x "$CC" ]]; then
    echo "llvm-mingw clang not found at $CC (set LLVM_MINGW_ROOT)" >&2
    exit 1
fi

if [[ ! -f "$LIBRARY_DLL" ]]; then
    echo "Native library not found at $LIBRARY_DLL (set EVERYONE_LIBRARY_DLL)" >&2
    exit 1
fi

if [[ -n "${EVERYONE_LUA_SRC:-}" ]]; then
    LUA_SRC="$EVERYONE_LUA_SRC"
else
    LUA_SRC="$CACHE_DIR/lua-$LUA_VERSION"
    if [[ ! -f "$LUA_SRC/src/lua.h" ]]; then
        mkdir -p "$CACHE_DIR"
        archive="$CACHE_DIR/lua-$LUA_VERSION.tar.gz"
        if [[ ! -f "$archive" ]]; then
            echo "Downloading Lua $LUA_VERSION"
            curl -fsSL -o "$archive" "$LUA_URL"
        fi
        echo "$LUA_SHA256  $archive" | sha256sum -c -
        tar -xzf "$archive" -C "$CACHE_DIR"
    fi
fi

if [[ ! -f "$LUA_SRC/src/lua.h" ]]; then
    echo "Lua source not found at $LUA_SRC (set EVERYONE_LUA_SRC)" >&2
    exit 1
fi

rm -rf "$SCRIPT_DIR/dist"
mkdir -p "$DIST_DIR/scripts" "$NATIVE_DIR"
cp "$SCRIPT_DIR/scripts/main.lua" "$DIST_DIR/scripts/main.lua"
cp "$LIBRARY_DLL" "$NATIVE_DIR/everyone_library.dll"

LUA_OBJECTS=()
for source in "$LUA_SRC"/src/*.c; do
    name="$(basename "$source" .c)"
    case "$name" in
        lua|luac) continue ;;
    esac
    object="$BUILD_DIR/lua/$name.o"
    mkdir -p "$(dirname "$object")"
    "$CC" -O2 -DNDEBUG -D_WIN32_WINNT=0x0A00 -I"$LUA_SRC/src" \
        -c "$source" -o "$object"
    LUA_OBJECTS+=("$object")
done

"$CC" -O2 -DNDEBUG -D_WIN32_WINNT=0x0A00 -I"$LUA_SRC/src" -I"$PROJECTS_DIR/library/generated" \
    -shared -o "$NATIVE_DIR/everyone_lua.dll" \
    "$SCRIPT_DIR/native/everyone_lua.c" "${LUA_OBJECTS[@]}"

if ! "$OBJDUMP" -p "$NATIVE_DIR/everyone_lua.dll" | grep -q 'luaopen_everyone_lua'; then
    echo "everyone_lua.dll does not export luaopen_everyone_lua" >&2
    exit 1
fi

echo "Packaged $DIST_DIR"

if [[ $install_local -eq 0 ]]; then
    exit 0
fi

BUILD_HASH="$(date +%s%N)-$RANDOM"
DEST="$RAI_PAL_LOCAL_MODS/$MOD_NAME-local"
rm -rf "$DEST"
mkdir -p "$DEST"
cp -r "$DIST_DIR"/. "$DEST"/
sed "s/{{HASH}}/$BUILD_HASH/g" \
    "$SCRIPT_DIR/ModManifests/$MOD_NAME.json" >"$DEST/rai-pal-manifest.json"

echo "Installed $MOD_NAME-local to $DEST"
