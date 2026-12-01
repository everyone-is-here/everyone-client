#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CLIENT_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
DIST_DIR="$SCRIPT_DIR/dist"
NATIVE_LIBS_DIR="$SCRIPT_DIR/../library/builds"
CONFIG_IL2CPP="BIE_Unity_Cpp_CoreCLR"
CONFIG_MONO="BIE5_Mono"

run_dotnet() {
    if command -v dotnet >/dev/null 2>&1; then
        dotnet "$@"
    elif command -v nix >/dev/null 2>&1 && [[ -f "$CLIENT_ROOT/flake.nix" ]]; then
        nix develop "$CLIENT_ROOT" --command dotnet "$@"
    else
        echo "dotnet is required but was not found in PATH" >&2
        exit 1
    fi
}

if [[ ! -f "$NATIVE_LIBS_DIR/win-x64/everyone_library.dll" ]]; then
    echo "Native everyone-library libraries not found in $NATIVE_LIBS_DIR. Run projects/library/build.sh first." >&2
    exit 1
fi

declare -A PACKAGES
PACKAGES[$CONFIG_IL2CPP]="everyone-unity-il2cpp"
PACKAGES[$CONFIG_MONO]="everyone-unity-mono"

rm -rf "$DIST_DIR"

for config in "$CONFIG_IL2CPP" "$CONFIG_MONO"; do
    echo ">>> Building $config..."
    run_dotnet build "$SCRIPT_DIR/EveryoneClient.csproj" -c "$config" \
        -p:BaseOutputDir="$DIST_DIR/${PACKAGES[$config]}/plugins"
done
