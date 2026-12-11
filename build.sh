#!/bin/sh
# Compila o núcleo Rust, gera as bindings Swift e monta build/Lastro.app.
# LASTRO_DEV=1 monta build/LastroDev.app: outro identificador e sem registrar os links esr://,
# para testar sem tomar os links (nem as chaves) do app instalado.
set -eu
ROOT="$(cd "$(dirname "$0")" && pwd)"
cd "$ROOT/core"
cargo build --release
cargo run --quiet --features bindgen --bin uniffi-bindgen -- generate \
  --library target/release/liblastro_core.dylib --language swift --out-dir "$ROOT/app/generated"
cp target/release/liblastro_core.a "$ROOT/app/lib/"
cp "$ROOT/app/generated/lastro_coreFFI.h" "$ROOT/app/Sources/lastro_coreFFI/include/"
cp "$ROOT/app/generated/lastro_coreFFI.modulemap" "$ROOT/app/Sources/lastro_coreFFI/include/module.modulemap"
cp "$ROOT/app/generated/lastro_core.swift" "$ROOT/app/Sources/Lastro/Generated.swift"
cd "$ROOT/app"
swift build -c release
if [ "${LASTRO_DEV:-}" = "1" ]; then APP="$ROOT/build/LastroDev.app"; else APP="$ROOT/build/Lastro.app"; fi
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS"
cp .build/release/Lastro "$APP/Contents/MacOS/Lastro"
cp "$ROOT/app/Info.plist" "$APP/Contents/Info.plist"
if [ "${LASTRO_DEV:-}" = "1" ]; then
  /usr/libexec/PlistBuddy -c "Delete :CFBundleURLTypes" -c "Set :CFBundleIdentifier app.lastro.wallet.dev" \
    -c "Set :CFBundleName LastroDev" -c "Set :CFBundleDisplayName LastroDev" "$APP/Contents/Info.plist"
fi
mkdir -p "$APP/Contents/Resources"
cp "$ROOT/brand/Lastro.icns" "$APP/Contents/Resources/Lastro.icns"
# Textos da interface: SwiftUI e Bundle.main procuram os .lproj em Contents/Resources.
cp -R "$ROOT/app/Sources/Lastro/Resources/"*.lproj "$APP/Contents/Resources/"
codesign --force --sign - "$APP"
echo "Pronto: $APP"
