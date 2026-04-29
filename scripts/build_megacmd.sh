#!/usr/bin/env bash

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SUBMODULE_DIR="$ROOT_DIR/third_party/MEGAcmd"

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

mkdir -p "$INSTALL_DIR"

cmake -S "$SUBMODULE_DIR" -B "$BUILD_DIR" -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX="$INSTALL_DIR"
cmake --build "$BUILD_DIR" -j
cmake --install "$BUILD_DIR"

echo "MEGAcmd installed to $INSTALL_DIR"
