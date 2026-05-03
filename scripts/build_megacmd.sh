#!/usr/bin/env bash

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SUBMODULE_DIR="$ROOT_DIR/third_party/MEGAcmd"

emit_progress() {
  local step total message
  step="$1"
  total="$2"
  message="$3"
  printf '::keplr-progress::%s/%s %s\n' "$step" "$total" "$message"
}

require_command() {
  local program message
  program="$1"
  message="$2"

  if ! command -v "$program" >/dev/null 2>&1; then
    echo "$message" >&2
    exit 1
  fi
}

find_build_tool() {
  if command -v ninja >/dev/null 2>&1; then
    printf 'ninja\n'
    return 0
  fi

  if command -v make >/dev/null 2>&1; then
    printf 'make\n'
    return 0
  fi

  return 1
}

find_c_compiler() {
  if command -v cc >/dev/null 2>&1; then
    printf 'cc\n'
    return 0
  fi

  if command -v gcc >/dev/null 2>&1; then
    printf 'gcc\n'
    return 0
  fi

  if command -v clang >/dev/null 2>&1; then
    printf 'clang\n'
    return 0
  fi

  return 1
}

find_cxx_compiler() {
  if command -v c++ >/dev/null 2>&1; then
    printf 'c++\n'
    return 0
  fi

  if command -v g++ >/dev/null 2>&1; then
    printf 'g++\n'
    return 0
  fi

  if command -v clang++ >/dev/null 2>&1; then
    printf 'clang++\n'
    return 0
  fi

  return 1
}

runtime_library_dir() {
  local compiler library_path
  compiler="$1"

  if ! library_path="$("$compiler" -print-file-name=libstdc++.so.6 2>/dev/null)"; then
    return 1
  fi

  if [[ -z "$library_path" || "$library_path" == "libstdc++.so.6" ]]; then
    return 1
  fi

  dirname "$library_path"
}

normalize_platform() {
  local os arch
  os="$(uname -s | tr '[:upper:]' '[:lower:]')"
  arch="$(uname -m)"

  case "$os" in
    darwin) os="macos" ;;
  esac

  case "$arch" in
    arm64) arch="aarch64" ;;
  esac

  printf '%s-%s\n' "$os" "$arch"
}

TARGET_PLATFORM="${1:-$(normalize_platform)}"
BUILD_DIR="$SUBMODULE_DIR/build/build-cmake-Release"
INSTALL_DIR="$ROOT_DIR/vendor/megacmd/$TARGET_PLATFORM"

if [[ ! -d "$SUBMODULE_DIR" ]]; then
  echo "missing submodule at $SUBMODULE_DIR" >&2
  echo "run: git submodule update --init --recursive" >&2
  exit 1
fi

require_command git "git is required to initialize vendored MEGAcmd submodules"
require_command cmake "cmake is required to build vendored MEGAcmd"
require_command curl "curl is required to bootstrap vendored MEGAcmd dependencies"
require_command tar "tar is required to bootstrap vendored MEGAcmd dependencies"
require_command libtoolize "libtoolize is required to bootstrap vendored MEGAcmd dependencies"

if ! command -v zip >/dev/null 2>&1 || ! command -v unzip >/dev/null 2>&1; then
  echo "zip and unzip are required to bootstrap vendored MEGAcmd dependencies" >&2
  exit 1
fi

BUILD_TOOL="$(find_build_tool || true)"
if [[ -z "$BUILD_TOOL" ]]; then
  echo "ninja or make is required to build vendored MEGAcmd" >&2
  exit 1
fi

C_COMPILER="$(find_c_compiler || true)"
if [[ -z "$C_COMPILER" ]]; then
  echo "a C compiler (cc, gcc, or clang) is required to build vendored MEGAcmd" >&2
  exit 1
fi

CXX_COMPILER="$(find_cxx_compiler || true)"
if [[ -z "$CXX_COMPILER" ]]; then
  echo "a C++ compiler (c++, g++, or clang++) is required to build vendored MEGAcmd" >&2
  exit 1
fi

RUNTIME_LIB_DIR="$(runtime_library_dir "$CXX_COMPILER" || true)"
if [[ -n "$RUNTIME_LIB_DIR" ]]; then
  export LD_LIBRARY_PATH="$RUNTIME_LIB_DIR${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
fi

git -C "$SUBMODULE_DIR" submodule update --init --recursive

emit_progress 1 4 "Preparing sources"

rm -rf "$BUILD_DIR"
mkdir -p "$INSTALL_DIR"

if [[ "$BUILD_TOOL" == "ninja" ]]; then
  CMAKE_GENERATOR="Ninja"
else
  CMAKE_GENERATOR="Unix Makefiles"
fi

emit_progress 2 4 "Configuring CMake"

cmake -S "$SUBMODULE_DIR" -B "$BUILD_DIR" \
  -G "$CMAKE_GENERATOR" \
  -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_INSTALL_PREFIX="$INSTALL_DIR" \
  -DCMAKE_MAKE_PROGRAM="$(command -v "$BUILD_TOOL")" \
  -DCMAKE_C_COMPILER="$(command -v "$C_COMPILER")" \
  -DCMAKE_CXX_COMPILER="$(command -v "$CXX_COMPILER")"

emit_progress 3 4 "Building MEGAcmd"
cmake --build "$BUILD_DIR" -j

emit_progress 4 4 "Installing MEGAcmd"
cmake --install "$BUILD_DIR"

echo "MEGAcmd installed to $INSTALL_DIR"
