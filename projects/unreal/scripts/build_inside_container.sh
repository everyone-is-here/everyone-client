#!/bin/sh
set -eu

PROJECT_ROOT="/work"
UE4SS_DIR="${PROJECT_ROOT}/external/RE-UE4SS"
BUILD_DIR="${PROJECT_ROOT}/build"
PACKAGE_DIR="${PROJECT_ROOT}/build/package"
XWIN_DIR="${PROJECT_ROOT}/.xwin"
MOD_NAME="EveryoneClient"

mkdir -p "${PROJECT_ROOT}/external"

if [ ! -d "${UE4SS_DIR}/.git" ]; then
    echo "Cloning RE-UE4SS into ${UE4SS_DIR}"
    git clone --depth 1 https://github.com/UE4SS-RE/RE-UE4SS "${UE4SS_DIR}"
fi

if [ ! -f "${UE4SS_DIR}/deps/first/Unreal/CMakeLists.txt" ] || [ ! -f "${UE4SS_DIR}/deps/first/patternsleuth/CMakeLists.txt" ]; then
    echo "Updating submodules (required by UE4SS CMake project)..."
    git -c 'url.https://github.com/.insteadOf=git@github.com:' -C "${UE4SS_DIR}" submodule update --init --recursive
else
    echo "Submodules already present, skipping update"
fi

if [ ! -d "${XWIN_DIR}" ]; then
    echo "Bootstrapping xwin SDK in ${XWIN_DIR}"
    xwin --accept-license splat --output "${XWIN_DIR}"
fi

echo "Configuring CMake"
XWIN_DIR="${XWIN_DIR}" cmake \
    -B "${BUILD_DIR}" \
    -G Ninja \
    -DCMAKE_BUILD_TYPE=Game__Shipping__Win64 \
    -DCMAKE_TOOLCHAIN_FILE="${UE4SS_DIR}/cmake/toolchains/xwin-clang-cl-toolchain.cmake"

echo "Building ${MOD_NAME}"
cmake --build "${BUILD_DIR}" --target "${MOD_NAME}"

MOD_DLL="$(find "${BUILD_DIR}" -path "${PACKAGE_DIR}" -prune -o -type f -name "${MOD_NAME}.dll" -print | head -n 1)"
if [ -z "${MOD_DLL}" ]; then
    echo "Could not locate built ${MOD_NAME}.dll"
    exit 1
fi

mkdir -p "${PACKAGE_DIR}"
cp -f "${MOD_DLL}" "${PACKAGE_DIR}/${MOD_NAME}.dll"

echo "Packaged ${MOD_NAME} to ${PACKAGE_DIR}/${MOD_NAME}.dll"
