# Sourced by the scripts here. Debian's libxkbcommon-x11 without its -dev package has no name to
# link against: make one under target/ instead of needing root.
native="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
if ! [ -e /usr/lib/x86_64-linux-gnu/libxkbcommon-x11.so ] && [ -e /usr/lib/x86_64-linux-gnu/libxkbcommon-x11.so.0 ]; then
  mkdir -p "$native/target/lib"
  ln -sf /usr/lib/x86_64-linux-gnu/libxkbcommon-x11.so.0 "$native/target/lib/libxkbcommon-x11.so"
  export LIBRARY_PATH="$native/target/lib${LIBRARY_PATH:+:$LIBRARY_PATH}"
fi
export PATH="$native/target/tools/bin:$PATH" CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-3}"
# FFmpeg for the videos (ffmpeg/build.sh), and where programs that are only being tried find it.
export FFMPEG_INCLUDE_DIR="$native/target/ffmpeg/linux/include" FFMPEG_DLL_PATH="$native/target/ffmpeg/linux/lib"
export LD_LIBRARY_PATH="$FFMPEG_DLL_PATH${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
