# LiveKit's library needs a newer Clang than Debian 13 has, and two of X11's headers (fetch.sh takes them out).
FROM debian:trixie-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl libxdamage-dev libxcomposite-dev \
 && curl -fsSL https://apt.llvm.org/llvm-snapshot.gpg.key -o /etc/apt/trusted.gpg.d/llvm.asc \
 && echo 'deb http://apt.llvm.org/trixie/ llvm-toolchain-trixie-21 main' > /etc/apt/sources.list.d/llvm.list \
 && apt-get update && apt-get install -y --no-install-recommends clang-21 \
 && rm -rf /var/lib/apt/lists/*
