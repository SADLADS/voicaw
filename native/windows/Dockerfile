# For check-windows.sh: the MinGW tools some crates' build scripts need for a Windows target, and
# an ordinary C compiler for the build scripts themselves.
FROM debian:trixie-slim
RUN apt-get update \
  && apt-get install -y --no-install-recommends gcc g++ libc6-dev make cmake mingw-w64 \
  && rm -rf /var/lib/apt/lists/*
