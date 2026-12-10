#!/usr/bin/env bash
# Gera dist/SpyMesh.app (com a extensão de miniaturas do Finder) e o .dmg.
# Uso: scripts/package-macos.sh [target]   ex.: aarch64-apple-darwin
set -euo pipefail
cd "$(dirname "$0")/.."

TARGET="${1:-}"
TARGET_ARGS=()
BIN_DIR="target/release"
if [[ -n "$TARGET" ]]; then
  TARGET_ARGS=(--target "$TARGET")
  BIN_DIR="target/$TARGET/release"
fi
VERSION=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
SIGN_ID="${MACOS_SIGNING_IDENTITY:--}"   # "-" = assinatura local (ad-hoc)

cargo build --release ${TARGET_ARGS[@]+"${TARGET_ARGS[@]}"}
cargo packager --release ${TARGET_ARGS[@]+"${TARGET_ARGS[@]}"} --formats app

APP="dist/SpyMesh.app"

# Monta uma extensão (.appex) em Contents/PlugIns e assina com sandbox.
add_extension() {
  local name="$1" exe="$2"
  local appex="$APP/Contents/PlugIns/$name.appex"
  rm -rf "$appex"
  mkdir -p "$appex/Contents/MacOS"
  cp "$BIN_DIR/$exe" "$appex/Contents/MacOS/"
  sed "s/__VERSION__/$VERSION/g" "packaging/macos/$name-Info.plist" > "$appex/Contents/Info.plist"
  codesign --force --sign "$SIGN_ID" --options runtime \
    --entitlements packaging/macos/SpyMeshExtension.entitlements "$appex"
}

add_extension SpyMeshThumbnail spymesh-ql      # miniaturas no Finder
add_extension SpyMeshPreview spymesh-qlpreview # Quick Look / galeria interativos

# Assina de dentro para fora.
codesign --force --sign "$SIGN_ID" --options runtime "$APP"
codesign --verify --deep --strict "$APP"

ARCH=$(lipo -archs "$APP/Contents/MacOS/spymesh" | tr ' ' '_')
DMG="dist/SpyMesh_${VERSION}_${ARCH}.dmg"
rm -f "$DMG"
STAGE=$(mktemp -d)
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
# Ícone do disco montado (o .dmg aberto aparece com a logo no Finder).
cp assets/icon.icns "$STAGE/.VolumeIcon.icns"
hdiutil create -quiet -volname SpyMesh -srcfolder "$STAGE" -ov -format UDRW "$DMG.rw.dmg"
MNT=$(hdiutil attach -nobrowse -noautoopen "$DMG.rw.dmg" | awk -F'\t' '/Volumes/ {print $NF}')
xattr -wx com.apple.FinderInfo "0000000000000000040000000000000000000000000000000000000000000000" "$MNT"
hdiutil detach -quiet "$MNT"
hdiutil convert -quiet "$DMG.rw.dmg" -format UDZO -o "$DMG"
rm -f "$DMG.rw.dmg"
rm -rf "$STAGE"
echo "Pronto: $APP e $DMG"
