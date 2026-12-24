# For build.sh. Old enough that what it makes runs on every Linux from 2022 on.
FROM debian:bookworm-slim
RUN apt-get update \
  && apt-get install -y --no-install-recommends ca-certificates gcc libc6-dev libva-dev make meson \
    mingw-w64 nasm patchelf pkg-config xz-utils \
  && rm -rf /var/lib/apt/lists/*
