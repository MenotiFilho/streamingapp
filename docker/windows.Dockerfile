# The Windows build from Linux, for `scripts/linux/windows.sh`: the dev image with
# a linker, the installer maker, and cargo-xwin, which fetches Microsoft's CRT and
# SDK from Microsoft on first use. Building with it accepts their licence
# (https://go.microsoft.com/fwlink/?LinkId=2086102).
ARG BASE=streamingapp-dev:ci
FROM ${BASE}

RUN apt-get update && apt-get install -y --no-install-recommends \
      nsis lld llvm p7zip-full \
 && rm -rf /var/lib/apt/lists/*

RUN rustup target add x86_64-pc-windows-msvc

ARG XWIN_VERSION=0.25.0
ARG XWIN_SHA256=0f09f9df77889309550cf868f38172b3adc103f6509078c1130c145fc3016a85
RUN curl -fsSL -o /tmp/xwin.tgz "https://github.com/rust-cross/cargo-xwin/releases/download/v${XWIN_VERSION}/cargo-xwin-v${XWIN_VERSION}.x86_64-unknown-linux-musl.tar.gz" \
 && echo "${XWIN_SHA256}  /tmp/xwin.tgz" | sha256sum -c - \
 && tar -C /usr/local/cargo/bin -xzf /tmp/xwin.tgz cargo-xwin \
 && rm /tmp/xwin.tgz
