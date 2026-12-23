#!/bin/sh
# Builds the call test in Docker (clang 21), with this user's Rust and crate cache.
cd "$(dirname "$0")" && docker run --rm -u "$(id -u):$(id -g)" --cpus 3 --memory 5g -e HOME=/tmp \
  -e CARGO_HOME="$HOME/.cargo" -e RUSTUP_HOME="$HOME/.rustup" -v "$HOME/.cargo:$HOME/.cargo" \
  -v "$HOME/.rustup:$HOME/.rustup:ro" -v "$PWD:$PWD" -w "$PWD" \
  voicaw-native-call-build "$HOME/.cargo/bin/cargo" build --release -j 3
