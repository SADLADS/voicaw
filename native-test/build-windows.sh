#!/bin/sh
# Builds the Windows .exe on Linux, in the image electron/game-capture/build-helper.sh makes.
# GPUI_SHADERS_DIR: the .cso files, made with shaders/compile.c under Wine.
cd "$(dirname "$0")" && docker run --rm -u "$(id -u):$(id -g)" --cpus 3 --memory 5g -e HOME=/tmp \
  -e CARGO_HOME="$HOME/.cargo" -e RUSTUP_HOME="$HOME/.rustup" -v "$HOME/.cargo:$HOME/.cargo" \
  -v "$HOME/.rustup:$HOME/.rustup:ro" -v "$PWD:$PWD" -w "$PWD" -v "$GPUI_SHADERS_DIR:/shaders:ro" -e GPUI_SHADERS_DIR=/shaders \
  -e CARGO_TARGET_DIR="$PWD/target/windows" \
  voicaw-native-windows-build "$HOME/.cargo/bin/cargo" build --release -j 3 --target x86_64-pc-windows-gnu
