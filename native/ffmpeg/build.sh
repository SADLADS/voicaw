#!/bin/bash
# FFmpeg for videos (LGPL, allowed by the user: ../../NATIVE.md, Answered), from its own source, with only
# what today's app plays and none of its GPL parts, as library files beside the program. Into
# target/ffmpeg/{linux,windows}, unless it's there already.
#   ffmpeg/build.sh [linux] [windows]
# Needs Docker, and the network for the two downloads below. A few minutes each.
set -euo pipefail
FFMPEG=8.1.4 FFMPEG_SHA256=8155bdaf6640bfcec206d543a152832d1737a225eb64edf7d9e4f912f0f04bac
DAV1D=1.5.5 DAV1D_SHA256=ca96b1d0ba3f01f55de7231d775892b64994ba061aaeeaaa4f662a390b3abf9e

here="$(cd "$(dirname "$0")" && pwd)"
if [ "${1:-}" != inside ]; then
  out="$here/../target/ffmpeg"
  # Made again when anything here changes.
  made="$(cat "$here/build.sh" "$here/Dockerfile" | sha256sum | cut -c1-16)"
  for system in "${@:-linux}"; do
    [ "$(cat "$out/$system/made" 2> /dev/null)" = "$made" ] && continue
    mkdir -p "$out/source"
    for wanted in "ffmpeg-$FFMPEG $FFMPEG_SHA256 https://ffmpeg.org/releases" \
      "dav1d-$DAV1D $DAV1D_SHA256 https://downloads.videolan.org/pub/videolan/dav1d/$DAV1D"; do
      read -r name sum from <<< "$wanted"
      [ -e "$out/source/$name.tar.xz" ] || curl -fsS --retry 3 -o "$out/source/$name.tar.xz" "$from/$name.tar.xz"
      echo "$sum  $out/source/$name.tar.xz" | sha256sum -c --quiet
    done
    docker build -q -t voicaw-ffmpeg "$here" > /dev/null
    rm -rf "${out:?}/$system" && mkdir -p "$out/$system"
    docker run --rm --network none -u "$(id -u):$(id -g)" --cpus 3 --memory 4g -e HOME=/tmp \
      -v "$here:/here:ro" -v "$out/source:/source:ro" -v "$out/$system:/out" \
      voicaw-ffmpeg nice /here/build.sh inside "$system"
    echo "$made" > "$out/$system/made"
  done
  exit
fi

system="$2"
mkdir /tmp/build && cd /tmp/build
tar xf "/source/dav1d-$DAV1D.tar.xz" && tar xf "/source/ffmpeg-$FFMPEG.tar.xz"

meson_for=() configure_for=()
if [ "$system" = windows ]; then
  meson_for=(--cross-file "dav1d-$DAV1D/package/crossfiles/x86_64-w64-mingw32.meson")
  configure_for=(--target-os=mingw32 --arch=x86_64 --cross-prefix=x86_64-w64-mingw32- --enable-cross-compile
    --pkg-config=pkg-config --enable-w32threads --disable-pthreads --extra-ldflags=-static-libgcc
    --enable-d3d11va --enable-hwaccel=h264_d3d11va,h264_d3d11va2,hevc_d3d11va,hevc_d3d11va2,vp9_d3d11va,vp9_d3d11va2,av1_d3d11va,av1_d3d11va2)
else
  # (Direct3D's own `scale_d3d11` also scales the rows below the picture that some videos have.)
  configure_for=(--enable-vaapi --enable-filter=scale_vaapi --enable-hwaccel=h264_vaapi,hevc_vaapi,vp8_vaapi,vp9_vaapi,av1_vaapi)
fi

# AV1 without a graphics card: FFmpeg's own decoder is only for with one.
meson setup dav1d "dav1d-$DAV1D" --prefix=/tmp/dav1d --libdir=lib --buildtype=release --default-library=static \
  -Denable_tools=false -Denable_tests=false "${meson_for[@]}" > /dev/null
ninja -C dav1d install > /dev/null

# What Chromium plays, so today's app: https://www.chromium.org/audio-video
# (MPEG-TS is what media servers convert videos to: the app fetches its pieces.)
sound=aac,mp3,opus,vorbis,flac
cd "ffmpeg-$FFMPEG"
PKG_CONFIG_PATH=/tmp/dav1d/lib/pkgconfig ./configure --prefix=/out --shlibdir=/out/lib --enable-shared --disable-static \
  --disable-everything --disable-autodetect --disable-programs --disable-doc --disable-network --disable-debug \
  --enable-libdav1d --pkg-config-flags=--static \
  --enable-demuxer=mov,matroska,ogg,mp3,flac,wav,aac,mpegts \
  --enable-decoder="h264,hevc,vp8,vp9,av1,libdav1d,$sound,pcm_u8,pcm_s16le,pcm_s16be,pcm_s24le,pcm_s24be,pcm_s32le,pcm_f32le,pcm_mulaw,pcm_alaw" \
  --enable-parser="h264,hevc,vp8,vp9,av1,aac,mpegaudio,opus,vorbis,flac" \
  "${configure_for[@]}" > /tmp/configure.txt || { tail -20 /tmp/configure.txt ffbuild/config.log; exit 1; }
grep -q '^License: LGPL version 2.1' /tmp/configure.txt
make -j3 > /tmp/make.txt 2>&1 || { tail -40 /tmp/make.txt; exit 1; }
make install > /dev/null
cp COPYING.LGPLv2.1 /out/FFmpeg-licence.txt && cp "../dav1d-$DAV1D/COPYING" /out/dav1d-licence.txt
if [ "$system" = linux ]; then
  # The libraries find each other wherever the program is put.
  find /out/lib -name '*.so.*' -type f -exec patchelf --set-rpath '$ORIGIN' {} +
fi
rm -rf /out/share
