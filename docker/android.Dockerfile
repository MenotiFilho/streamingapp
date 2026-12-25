# The Android build image, apart from the everyday one (ADR-0058): the SDK, the
# NDK and Rust with both architectures' standard libraries, Gradle, Media3's
# FFmpeg audio decoders, and Go for the Torrent engine. It builds what
# `scripts/android/build.sh` and then `gradle -p android` ask for:
#
#   docker build -f docker/android.Dockerfile -t streamingapp-android:ci docker
#   IMAGE=streamingapp-android:ci .github/scripts/dev-run.sh scripts/android/build.sh
#
# Building it accepts the Android SDK's licence
# (https://developer.android.com/studio/terms) and downloads about 1 GB.
#
# The layers are ordered so that a change further down downloads none of what is
# above it.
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

# Gradle, checked against the checksum published beside the download.
ARG GRADLE_VERSION=9.9.4
ARG GRADLE_SHA256=b2e9488498a2495d12f499d55c9a16fc48b1961ef051d384e13276e333de9f9b
RUN curl -fsSL -o /tmp/gradle.zip "https://services.gradle.org/distributions/gradle-${GRADLE_VERSION}-bin.zip" \
 && echo "${GRADLE_SHA256}  /tmp/gradle.zip" | sha256sum -c - \
 && unzip -q /tmp/gradle.zip -d /opt \
 && ln -s "/opt/gradle-${GRADLE_VERSION}/bin/gradle" /usr/local/bin/gradle \
 && rm /tmp/gradle.zip

# Media3's FFmpeg audio extension (ADR-0057 §1), which the app takes from here.
# git is only for fetching it, and leaves with the layer.
ENV MEDIA3_FFMPEG=/opt/media3-ffmpeg
COPY media3-ffmpeg.sh /tmp/media3-ffmpeg.sh
RUN apt-get update && apt-get install -y --no-install-recommends git \
 && bash /tmp/media3-ffmpeg.sh \
 && apt-get purge -y --auto-remove git \
 && rm -rf /var/lib/apt/lists/* /tmp/media3-ffmpeg.sh

# Gradle asks for it and would download it on every run. Google serves only its
# latest, so there is no version to pin.
RUN "$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager" "platform-tools" >/dev/null

# Go, for the Torrent engine (ADR-0058 §5): the version of dev.Dockerfile, moved
# together with it. The NDK is x86_64 only, and so is this. Its caches are under
# /go, the volume `.github/scripts/dev-run.sh` keeps between runs.
ARG GO_VERSION=1.27.4
ARG GO_SHA256=7226736c2339719cda28fbf3a54d71aa63bcefe376e98cef00034268dab24840
RUN curl -fsSL -o /tmp/go.tgz "https://go.dev/dl/go${GO_VERSION}.linux-amd64.tar.gz" \
 && echo "${GO_SHA256}  /tmp/go.tgz" | sha256sum -c - \
 && tar -C /usr/local -xzf /tmp/go.tgz \
 && rm /tmp/go.tgz \
 && mkdir -p /go \
 && chmod 1777 /go
ENV GOPATH=/go \
    GOCACHE=/go/cache \
    GOFLAGS=-buildvcs=false \
    GOTOOLCHAIN=local \
    PATH=/usr/local/go/bin:$PATH

WORKDIR /app
