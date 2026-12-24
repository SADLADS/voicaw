# For check-windows.sh: the MinGW tools some crates' build scripts need for a Windows target, and
# an ordinary C compiler for the build scripts themselves; Clang to read FFmpeg's headers.
FROM debian:trixie-slim
RUN apt-get update \
  && apt-get install -y --no-install-recommends gcc g++ libc6-dev make cmake mingw-w64 libclang-dev \
  && rm -rf /var/lib/apt/lists/*
# Reading for Windows, it has to be told where its own headers are.
ENV BINDGEN_EXTRA_CLANG_ARGS="-isystem /usr/lib/llvm-19/lib/clang/19/include"
