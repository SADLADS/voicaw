# LiveKit's Rust library needs clang 21 to build; Debian 13 has 19.
FROM debian:trixie-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl gnupg pkg-config \
      libc6-dev libstdc++-14-dev make cmake libssl-dev libglib2.0-dev libdrm-dev libgbm-dev libva-dev \
      libx11-dev libxext-dev libxfixes-dev libxrandr-dev libxdamage-dev libxcomposite-dev libxtst-dev libgl-dev libasound2-dev \
 && curl -fsSL https://apt.llvm.org/llvm-snapshot.gpg.key -o /etc/apt/trusted.gpg.d/llvm.asc \
 && echo 'deb http://apt.llvm.org/trixie/ llvm-toolchain-trixie-21 main' > /etc/apt/sources.list.d/llvm.list \
 && apt-get update && apt-get install -y --no-install-recommends clang-21 lld-21 libclang-21-dev
ENV CC=clang-21 CXX=clang++-21 CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=clang-21 PATH=/cargo/bin:/usr/lib/llvm-21/bin:/usr/bin:/bin
