#!/bin/bash
# Every check of the native app (../NATIVE.md, Checking). `check.sh quick` leaves out the licence
# and vulnerability check, which needs the network.
set -euo pipefail
cd "$(dirname "$0")"
source ./env.sh
./ffmpeg/build.sh linux
./call/clang/fetch.sh
cargo fmt --all --check
logs=$(mktemp -d)
trap 'rm -rf "$logs"' EXIT
# Runs these side by side (AT_ONCE of them), each `name command...` up to a `--`, says how long each took, and shows those that failed.
together() {
  local names=() ids=() part=() failed=0
  for word in "$@" --; do
    if [ "$word" != -- ]; then part+=("$word"); continue; fi
    local name=${part[0]}
    while [ "$(jobs -rp | wc -l)" -ge "${AT_ONCE:-9}" ]; do sleep .1; done
    ( SECONDS=0 code=0; "${part[@]:1}" > "$logs/$name" 2>&1 || code=$?; echo "$SECONDS s" > "$logs/$name.took"; exit $code ) &
    names+=("$name") ids+=($!) part=()
  done
  for at in "${!ids[@]}"; do
    if wait "${ids[$at]}"; then
      echo "ok   ${names[$at]}, $(cat "$logs/${names[$at]}.took")"
    else
      echo "FAIL ${names[$at]}, $(cat "$logs/${names[$at]}.took")"; cat "$logs/${names[$at]}"; failed=1
    fi
  done
  return $failed
}
vectors() {
  # What today's JavaScript says, for the tests to compare with. Each writes files of its own.
  printf '%s\n' vectors/*.mjs | grep -v '/read.mjs$\|/app.mjs$' | xargs -P 3 -n 1 node
}
licences() {
  command -v cargo-deny > /dev/null || cargo install cargo-deny --locked --root target/tools
  cargo deny --all-features --locked check
}
both_clippies() {
  nice cargo clippy --workspace --all-targets --locked -- -D warnings \
    && nice cargo clippy -p voicaw-app --all-targets --features drive --locked -- -D warnings
}
first=(vectors vectors -- clippy both_clippies)
[ "${1:-}" = quick ] || first+=(-- licences licences)
together "${first[@]}"
# Built once, then its programs three at a time, each in its own crate's folder, as Cargo runs them.
programs() {
  nice cargo test --workspace --locked --no-run --message-format json-render-diagnostics | python3 -c '
import json, sys
for line in sys.stdin:
    made = json.loads(line)
    if made.get("executable") and made["profile"]["test"]:
        print(made["manifest_path"].rpartition("/")[0], made["executable"], sep="\t")'
}
one_program() {
  cd "$1" && CARGO_MANIFEST_DIR=$1 nice "$2"
}
programs > "$logs/programs"
tests=()
while IFS=$'\t' read -r folder program; do
  name=$(basename "$folder")-$(basename "$program")
  tests+=("$name" one_program "$folder" "$program" --)
done < "$logs/programs"
[ ${#tests[@]} -gt 0 ]
AT_ONCE=3 together "${tests[@]}" docs nice cargo test --workspace --doc --locked
grep -h 'test result: .* [1-9][0-9]* passed' "$logs"/*-*
# And today's JavaScript has to open what the tests just made.
node vectors/read.mjs target/vectors/made.json
node vectors/read.mjs
if cargo tree -p voicaw-client --prefix none | grep -q '^gpui'; then
  echo 'voicaw-client must not depend on GPUI' >&2
  exit 1
fi
echo 'All checks passed.'
