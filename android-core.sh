#!/bin/sh
# Compila o núcleo Rust para Android (arm64) e gera as bindings Kotlin.
set -eu
ROOT="$(cd "$(dirname "$0")" && pwd)"
NDK="${ANDROID_HOME:-$HOME/Library/Android/sdk}/ndk/27.1.12297006/toolchains/llvm/prebuilt/darwin-x86_64/bin"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$NDK/aarch64-linux-android30-clang"
export CC_aarch64_linux_android="$NDK/aarch64-linux-android30-clang"
export AR_aarch64_linux_android="$NDK/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
# O suporte a Android está na toolchain do rustup (o Rust do Homebrew não traz outros alvos).
RUSTUP_BIN="$HOME/.rustup/toolchains/stable-aarch64-apple-darwin/bin"
cd "$ROOT/core"
# Sem strip aqui: o gerador de bindings lê os metadados pelos símbolos. A cópia que vai no APK é limpa depois.
CARGO_PROFILE_RELEASE_STRIP=false PATH="$RUSTUP_BIN:$PATH" cargo build --release --target aarch64-linux-android
SO=target/aarch64-linux-android/release/liblastro_core.so
mkdir -p "$ROOT/android/app/src/main/jniLibs/arm64-v8a" "$ROOT/android/app/src/main/java"
"$NDK/llvm-strip" --strip-unneeded -o "$ROOT/android/app/src/main/jniLibs/arm64-v8a/liblastro_core.so" "$SO"
cargo run --quiet --features bindgen --bin uniffi-bindgen -- generate \
  --library "$SO" --language kotlin --no-format --out-dir "$ROOT/android/app/src/main/java"
echo "Núcleo Android pronto"
