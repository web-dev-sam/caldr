#!/usr/bin/env bash
# One-time Android toolchain setup without Android Studio.
# Idempotent; re-run freely.
set -euo pipefail
cd "$(dirname "$0")/.."

set -a; source .env; set +a

if [ ! -x "$JAVA_HOME/bin/java" ]; then
  sudo pacman -S --needed jdk17-openjdk
fi

CT="$ANDROID_HOME/cmdline-tools/latest"
if [ ! -x "$CT/bin/sdkmanager" ]; then
  mkdir -p "$ANDROID_HOME/cmdline-tools"
  curl -L -o /tmp/ct.zip https://dl.google.com/android/repository/commandlinetools-linux-13114758_latest.zip
  bsdtar -xf /tmp/ct.zip -C "$ANDROID_HOME/cmdline-tools"
  mv "$ANDROID_HOME/cmdline-tools/cmdline-tools" "$CT"
  rm /tmp/ct.zip
fi

yes | "$CT/bin/sdkmanager" --licenses >/dev/null
"$CT/bin/sdkmanager" --install \
  "platform-tools" \
  "platforms;android-35" \
  "build-tools;35.0.0" \
  "ndk;$(basename "$NDK_HOME")"

rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android i686-linux-android

[ -d src-tauri/gen/android ] || pnpm tauri android init

cat <<EOF
ok: android toolchain ready. Add to ~/.zshrc:
  set -a; source ~/Projects/caldr/.env; set +a
  path+=(\$ANDROID_HOME/platform-tools)
EOF
