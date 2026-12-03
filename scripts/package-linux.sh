#!/usr/bin/env bash
# Builds the Linux release artifacts: static tarball, .deb and (optionally) .AppImage.
#
#   scripts/package-linux.sh <version> [binary] [triple]
#
# APPIMAGETOOL=/path/to/appimagetool enables the AppImage step.
set -euo pipefail

VERSION="${1:?usage: package-linux.sh <version> [binary] [triple]}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TRIPLE="${3:-x86_64-unknown-linux-musl}"
BIN="${2:-$ROOT/target/$TRIPLE/release/myshared}"
OUT="$ROOT/dist"

[[ -x "$BIN" ]] || { echo "error: binary not found: $BIN" >&2; exit 1; }

case "$TRIPLE" in
  x86_64-*)  DEB_ARCH=amd64 ;;
  aarch64-*) DEB_ARCH=arm64 ;;
  *)         DEB_ARCH=$(dpkg --print-architecture) ;;
esac

mkdir -p "$OUT"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

BASE="myshared-${VERSION}-${TRIPLE}"

echo "== tarball =="
tar -C "$(dirname "$BIN")" -czf "$OUT/$BASE.tar.gz" myshared
ls -l "$OUT/$BASE.tar.gz"

echo "== .deb =="
DEB="$WORK/deb"
mkdir -p "$DEB/usr/bin" "$DEB/DEBIAN"
install -m 755 "$BIN" "$DEB/usr/bin/myshared"

GUI="$(dirname "$BIN")/myshared-gui"
if [[ -x "$GUI" ]]; then
  install -m 755 "$GUI" "$DEB/usr/bin/myshared-gui"
  mkdir -p "$DEB/usr/share/applications" \
           "$DEB/usr/share/icons/hicolor/256x256/apps"
  install -m 644 "$ROOT/assets/myshared.desktop" \
    "$DEB/usr/share/applications/myshared.desktop"
  install -m 644 "$ROOT/assets/myshared.png" \
    "$DEB/usr/share/icons/hicolor/256x256/apps/myshared.png"
else
  echo "   warning: myshared-gui not built, package will be CLI-only"
fi

SIZE="$(du -sk "$DEB/usr" | cut -f1)"
cat > "$DEB/DEBIAN/control" <<EOF
Package: myshared
Version: $VERSION
Section: net
Priority: optional
Architecture: $DEB_ARCH
Installed-Size: $SIZE
Maintainer: Jorge <jorge@localhost>
Homepage: https://github.com/jorge/myshared
Description: Encrypted peer-to-peer file transfer
 Resumable, chunk-verified transfers over QUIC with no central server.
EOF
dpkg-deb --root-owner-group --build "$DEB" "$OUT/myshared_${VERSION}_${DEB_ARCH}.deb"
ls -l "$OUT/myshared_${VERSION}_${DEB_ARCH}.deb"

echo "== AppImage =="
APPDIR="$WORK/AppDir"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/icons/hicolor/256x256/apps"
install -m 755 "$BIN" "$APPDIR/usr/bin/myshared"
if [[ -x "$GUI" ]]; then
  install -m 755 "$GUI" "$APPDIR/usr/bin/myshared-gui"
fi
cp "$ROOT/assets/myshared.png" "$APPDIR/myshared.png"
cp "$ROOT/assets/myshared.png" "$APPDIR/usr/share/icons/hicolor/256x256/apps/myshared.png"
cp "$ROOT/assets/myshared.desktop" "$APPDIR/myshared.desktop"
cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
if [ -x "$HERE/usr/bin/myshared-gui" ]; then
  exec "$HERE/usr/bin/myshared-gui" "$@"
fi
exec "$HERE/usr/bin/myshared" "$@"
EOF
chmod +x "$APPDIR/AppRun"

if [[ -n "${APPIMAGETOOL:-}" && -x "${APPIMAGETOOL}" ]]; then
  APPIMAGE_EXTRACT_AND_RUN=1 "$APPIMAGETOOL" \
    "$APPDIR" "$OUT/myshared-${VERSION}-x86_64.AppImage"
  ls -l "$OUT/myshared-${VERSION}-x86_64.AppImage"
else
  echo "   APPIMAGETOOL not set: skipping AppImage (AppDir assembled at $APPDIR)"
fi

echo "== checksums =="
( cd "$OUT" && sha256sum ./*.tar.gz ./*.deb ./*.AppImage 2>/dev/null > SHA256SUMS.linux || true )
cat "$OUT/SHA256SUMS.linux"
