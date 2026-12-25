# The Android build image, apart from the everyday one (ADR-0058): the SDK, the
# NDK and Rust with both architectures' standard libraries. It builds what
# `scripts/android/build.sh` asks for:
#
#   docker build -f docker/android.Dockerfile -t streamingapp-android:ci docker
#   IMAGE=streamingapp-android:ci .github/scripts/dev-run.sh scripts/android/build.sh
#
# Building it accepts the Android SDK's licence
# (https://developer.android.com/studio/terms) and downloads about 1 GB.
FROM ubuntu:24.04

ENV DEBIAN_FRONTEND=noninteractive \
    LANG=C.UTF-8 \
    RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    ANDROID_HOME=/opt/android \
    ANDROID_NDK_HOME=/opt/android/ndk/28.2.13676358 \
    PATH=/usr/local/cargo/bin:$PATH

# build-essential is for the build scripts that run on the building machine;
# the JDK is what the SDK's manager runs on.
RUN apt-get update && apt-get install -y --no-install-recommends \
      build-essential ca-certificates curl unzip openjdk-21-jdk-headless \
  && rm -rf /var/lib/apt/lists/*

RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
  | sh -s -- -y --profile minimal --default-toolchain stable \
      -t armv7-linux-androideabi -t aarch64-linux-android

# The command-line tools, checked against the checksum Google publishes (SHA-1
# is what it publishes). The packages are pinned by version, and `sdkmanager`
# checks each against Google's repository.
ARG CMDLINE_TOOLS=17093898
ARG CMDLINE_TOOLS_SHA1=004febf4fc1c08a429c3a8bb9811ce5b48c69652
RUN curl -fsSL -o /tmp/tools.zip "https://dl.google.com/android/repository/commandlinetools-linux-${CMDLINE_TOOLS}_latest.zip" \
 && echo "${CMDLINE_TOOLS_SHA1}  /tmp/tools.zip" | sha1sum -c - \
 && mkdir -p "$ANDROID_HOME/cmdline-tools" \
 && unzip -q /tmp/tools.zip -d "$ANDROID_HOME/cmdline-tools" \
 && mv "$ANDROID_HOME/cmdline-tools/cmdline-tools" "$ANDROID_HOME/cmdline-tools/latest" \
 && rm /tmp/tools.zip

RUN yes | "$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager" --licenses >/dev/null \
 && "$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager" \
      "platforms;android-36" "build-tools;36.0.0" "ndk;28.2.13676358" >/dev/null

WORKDIR /app
