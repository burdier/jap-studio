#!/usr/bin/env bash
set -euo pipefail

APP_ID="dev.sevenpitch.jap"
VERSION="${VERSION:-0.9.0}"
RUNTIME="org.freedesktop.Platform"
SDK="org.freedesktop.Platform"
RUNTIME_VER="25.08"
ARCH="$(uname -m)"

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
DIST_DIR="$ROOT_DIR/dist"
BUILD_DIR="/tmp/jap-flatpak-build"
REPO_DIR="/tmp/jap-flatpak-repo"
BUNDLE_PATH="$DIST_DIR/jap-studio-${VERSION}-${ARCH}.flatpak"
FULL_SOUNDFONTS=0
BIN_SRC="$ROOT_DIR/target/release/daw-gpui"
for arg in "$@"; do
  if [[ "$arg" == "--full" ]]; then
    FULL_SOUNDFONTS=1
  else
    BIN_SRC="$arg"
  fi
done

if [[ ! -x "$BIN_SRC" ]]; then
  echo "Error: release binary not found at $BIN_SRC" >&2
  echo "Build it first with: cargo build --release --features ui,p2p" >&2
  exit 1
fi

mkdir -p "$DIST_DIR"
rm -rf "$BUILD_DIR" "$REPO_DIR" "$BUNDLE_PATH"

echo "==> Initializing Flatpak sandbox ($APP_ID · $RUNTIME//$RUNTIME_VER)..."
flatpak build-init "$BUILD_DIR" "$APP_ID" "$SDK" "$RUNTIME" "$RUNTIME_VER"

FILES="$BUILD_DIR/files"
APP_SHARE="$FILES/share/jap-studio"
mkdir -p \
  "$FILES/bin" \
  "$FILES/lib" \
  "$APP_SHARE/assets/soundfonts" \
  "$FILES/share/applications" \
  "$FILES/share/metainfo" \
  "$FILES/share/icons/hicolor/128x128/apps"

echo "==> Copying binary (stripped), libsfizz, and assets..."
cp "$BIN_SRC" "$APP_SHARE/hay-daw"
chmod 755 "$APP_SHARE/hay-daw"
if command -v strip >/dev/null 2>&1; then
  strip --strip-unneeded "$APP_SHARE/hay-daw" || true
fi

if [[ -d "$ROOT_DIR/.local/sfizz/lib" ]]; then
  cp -a "$ROOT_DIR/.local/sfizz/lib/"libsfizz.so* "$FILES/lib/"
elif [[ -d "$ROOT_DIR/.local/sfizz/lib64" ]]; then
  cp -a "$ROOT_DIR/.local/sfizz/lib64/"libsfizz.so* "$FILES/lib/"
fi

cp "$ROOT_DIR/vendor/guitar-phys-core/LICENSE" "$APP_SHARE/assets/GuitarPhys-LICENSE.txt"
cp -a "$ROOT_DIR/assets/icons" "$APP_SHARE/assets/"
cp -a "$ROOT_DIR/assets/scripts" "$APP_SHARE/assets/"
cp -a "$ROOT_DIR/assets/textures" "$APP_SHARE/assets/"
cp -a "$ROOT_DIR/assets/themes" "$ROOT_DIR/assets/fonts" "$APP_SHARE/assets/"
# Include the main CC0 upright piano and the essential FreePats pack (pianos, basses,
# organs, acoustic guitar, GM percussion, harp, kalimba, winds, pads), omitting only
# the massive banks (>150 MB each: EGuitarFSBS-* and MuldjordKit) unless --full is passed.
cp -a "$ROOT_DIR/assets/soundfonts/UprightPianoKW-20220221.sf2" "$APP_SHARE/assets/soundfonts/"
cp -a "$ROOT_DIR/assets/soundfonts/cc0.txt" "$APP_SHARE/assets/soundfonts/"
cp -a "$ROOT_DIR/assets/soundfonts/readme.txt" "$APP_SHARE/assets/soundfonts/"
mkdir -p "$APP_SHARE/assets/soundfonts/freepats"
if [[ -d "$ROOT_DIR/assets/soundfonts/freepats" ]]; then
  shopt -s nullglob
  if [[ "$FULL_SOUNDFONTS" == "1" ]]; then
    cp -a "$ROOT_DIR/assets/soundfonts/freepats/." "$APP_SHARE/assets/soundfonts/freepats/"
  else
    for f in "$ROOT_DIR/assets/soundfonts/freepats/"*; do
      base="$(basename "$f")"
      case "$base" in
        EGuitarFSBS-*|MuldjordKit*) continue ;;
      esac
      cp -a "$f" "$APP_SHARE/assets/soundfonts/freepats/"
    done
  fi
  shopt -u nullglob
fi

install -m 755 "$ROOT_DIR/packaging/flatpak/jap-studio-launcher.sh" "$FILES/bin/jap-studio"
install -Dm644 "$ROOT_DIR/packaging/flatpak/${APP_ID}.xml" "$FILES/share/mime/packages/${APP_ID}.xml"
install -m 644 "$ROOT_DIR/packaging/flatpak/${APP_ID}.desktop" "$FILES/share/applications/${APP_ID}.desktop"
install -m 644 "$ROOT_DIR/packaging/flatpak/${APP_ID}.metainfo.xml" "$FILES/share/metainfo/${APP_ID}.metainfo.xml"
# The PNG exports the icon on runners with the minimal Flatpak installation.
install -m 644 "$ROOT_DIR/packaging/flatpak/${APP_ID}.png" "$FILES/share/icons/hicolor/128x128/apps/${APP_ID}.png"

echo "==> Finalizing sandbox permissions..."
flatpak build-finish "$BUILD_DIR" \
  --command=jap-studio \
  --share=ipc \
  --share=network \
  --socket=wayland \
  --socket=fallback-x11 \
  --socket=pulseaudio \
  --device=dri \
  --filesystem=xdg-run/pipewire-0 \
  --filesystem=xdg-music \
  --filesystem=xdg-documents \
  --filesystem=~/.vst3:ro \
  --filesystem=~/.clap:ro

echo "==> Exporting OSTree repository and generating single-file bundle..."
flatpak build-export "$REPO_DIR" "$BUILD_DIR"
flatpak build-bundle "$REPO_DIR" "$BUNDLE_PATH" "$APP_ID" \
  --runtime-repo=https://flathub.org/repo/flathub.flatpakrepo

rm -rf "$BUILD_DIR" "$REPO_DIR"
ls -lh "$BUNDLE_PATH"
echo "✅ Flatpak bundle ready: $BUNDLE_PATH"
