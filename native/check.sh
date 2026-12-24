#!/bin/bash
# Every check of the native app (../NATIVE.md, Checking). `check.sh quick` leaves out the licence
# and vulnerability check, which needs the network.
set -euo pipefail
cd "$(dirname "$0")"
source ./env.sh
./ffmpeg/build.sh linux
./call/clang/fetch.sh
cargo fmt --all --check
# What today's JavaScript says, for the tests to compare with.
for script in vectors/*.mjs; do node "$script"; done
nice cargo clippy --workspace --all-targets --locked -- -D warnings
nice cargo clippy -p voicaw-app --all-targets --features drive --locked -- -D warnings
nice cargo test --workspace --locked
# And today's JavaScript has to open what the tests just made.
node vectors/read.mjs target/vectors/made.json
if [ "${1:-}" != quick ]; then
  command -v cargo-deny > /dev/null || cargo install cargo-deny --locked --root target/tools
  cargo deny --all-features --locked check
fi
if cargo tree -p voicaw-client --prefix none | grep -q '^gpui'; then
  echo 'voicaw-client must not depend on GPUI' >&2
  exit 1
fi
echo 'All checks passed.'
