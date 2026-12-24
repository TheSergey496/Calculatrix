#!/usr/bin/env sh
# Installs and verifies the Android toolchain Calculatrix targets (Linux/macOS).
# Windows: run scripts/android-setup.ps1 from PowerShell instead of this script.
# Baseline: minSdk 24, targetSdk/compileSdk 35, NDK 27.2.12479018, JDK 17.
set -eu

NDK_VERSION="27.2.12479018"
PLATFORM="android-35"
BUILD_TOOLS="35.0.0"

echo "==> Rust targets"
rustup target add aarch64-linux-android x86_64-linux-android armv7-linux-androideabi

if [ -z "${ANDROID_HOME:-}" ]; then
  echo "ANDROID_HOME is not set. Install Android Studio or the command-line SDK, then export it." >&2
  exit 1
fi

SDKMANAGER="$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager"
if [ ! -x "$SDKMANAGER" ]; then
  SDKMANAGER="$(command -v sdkmanager || true)"
fi
if [ -z "$SDKMANAGER" ]; then
  echo "sdkmanager not found. Install Android SDK command-line tools." >&2
  exit 1
fi

echo "==> SDK components"
"$SDKMANAGER" "platform-tools" "platforms;$PLATFORM" "build-tools;$BUILD_TOOLS" "ndk;$NDK_VERSION"

echo "==> Environment"
echo "export ANDROID_HOME=\"$ANDROID_HOME\""
echo "export NDK_HOME=\"$ANDROID_HOME/ndk/$NDK_VERSION\""

echo "==> Dioxus CLI (must match the dioxus crate)"
cargo install dioxus-cli --locked --version 0.7.10

echo "==> Java"
java -version 2>&1 | head -n 1
echo "Done. Build with: cd apps/calculator-ui && dx build --platform android --target aarch64-linux-android"