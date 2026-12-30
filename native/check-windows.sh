#!/bin/bash
# Does the Windows code compile, and is clippy happy with it? Quick, in Docker, nothing that can be
# run: the real .exe is built, tested and started by GitHub (.github/workflows/native-windows.yml).
# LiveKit's library (voicaw-call) is only made for Microsoft's compiler, as GitHub has. Clippy doesn't need it: with
# DOCS_RS its build script leaves it out. FFmpeg's would then take other headers than ours, so only what's built on
# voicaw-call is checked with it.
#   check-windows.sh [other cargo command, such as: build --release -p voicaw-sound --example room]
set -euo pipefail
if [ $# -eq 0 ]; then
  "$0" clippy --workspace --exclude voicaw-call --exclude voicaw-app --all-targets --locked -- -D warnings
  export DOCS_RS=1
  set -- clippy -p voicaw-call -p voicaw-app --all-targets --locked -- -D warnings
fi
# The target goes before what's for clippy itself.
command=$1
shift
cd "$(dirname "$0")/.."
native/ffmpeg/build.sh windows
# Here, as there are no certificates in there.
(cd native && cargo fetch -q --locked)
docker build -q -t voicaw-native-windows-check native/windows > /dev/null
exec docker run --rm -u "$(id -u):$(id -g)" --cpus 3 --memory 6g -e HOME=/tmp \
  -e CARGO_HOME="$HOME/.cargo" -e RUSTUP_HOME="$HOME/.rustup" -e CARGO_BUILD_JOBS=3 ${DOCS_RS:+-e DOCS_RS} \
  -v "$HOME/.cargo:$HOME/.cargo" -v "$HOME/.rustup:$HOME/.rustup:ro" -v "$PWD:$PWD" -w "$PWD/native" \
  -e FFMPEG_INCLUDE_DIR="$PWD/native/target/ffmpeg/windows/include" -e FFMPEG_DLL_PATH="$PWD/native/target/ffmpeg/windows/lib" \
  -e CARGO_TARGET_DIR="$PWD/native/target/windows" voicaw-native-windows-check \
  "$HOME/.cargo/bin/cargo" "$command" --target x86_64-pc-windows-gnu "$@"
