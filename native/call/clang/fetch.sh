#!/bin/bash
# Puts the Clang that LiveKit's library needs in target/clang, without root; env.sh finds it there.
set -euo pipefail
cd "$(dirname "$0")"
to="$(cd ../.. && pwd)/target/clang"
[ -e "$to/bin/clang++" ] && exit 0
docker build -q -t voicaw-native-clang . > /dev/null
rm -rf "$to.new" && mkdir -p "$to.new"
docker run --rm --network none voicaw-native-clang bash -c '
  mkdir -p /to/bin /to/lib/clang /to/include/X11/extensions
  cp -L /usr/lib/llvm-21/bin/clang /to/bin/clang && ln -s clang /to/bin/clang++
  cp -r /usr/lib/llvm-21/lib/clang/21 /to/lib/clang/21
  # Not the C library and its own, which have to be the computer'"'"'s.
  ldd /to/bin/clang | awk "{print \$3}" | grep "^/" | grep -vE "/(libc|libm|libstdc\+\+|libgcc_s)\.so" | xargs -I{} cp -L {} /to/lib/
  cp /usr/include/X11/extensions/{Xdamage,Xcomposite,xcompositeproto,damagewire,damageproto,composite}.h /to/include/X11/extensions/ 2>/dev/null
  tar -C /to -c .' | tar -C "$to.new" -x
"$to.new/bin/clang++" --version > /dev/null
rm -rf "$to" && mv "$to.new" "$to"
