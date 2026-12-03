#!/usr/bin/env bash
# Builds a universal macOS binary, a .dmg, and signs/notarizes when the Apple
# credentials are present in the environment.
#
#   APPLE_SIGNING_IDENTITY  "Developer ID Application: Name (TEAMID)"
#   APPLE_ID / APPLE_TEAM_ID / APPLE_APP_PASSWORD   (notarization)
set -euo pipefail

VERSION="${1:?usage: package-macos.sh <version>}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$ROOT/dist"
ARM="$ROOT/target/aarch64-apple-darwin/release/myshared"
X86="$ROOT/target/x86_64-apple-darwin/release/myshared"

[[ -x "$ARM" ]] || { echo "error: missing $ARM" >&2; exit 1; }
[[ -x "$X86" ]] || { echo "error: missing $X86" >&2; exit 1; }

mkdir -p "$OUT"
BIN="$OUT/myshared"
lipo -create "$ARM" "$X86" -output "$BIN"
chmod +x "$BIN"
file "$BIN"

if [[ -n "${APPLE_SIGNING_IDENTITY:-}" ]]; then
  echo "== codesign =="
  codesign --force --options runtime --timestamp \
    --sign "$APPLE_SIGNING_IDENTITY" "$BIN"
  codesign --verify --verbose=2 "$BIN"
else
  echo "== codesign skipped (APPLE_SIGNING_IDENTITY not set) =="
fi

STAGE="$(mktemp -d)"
cp "$BIN" "$STAGE/myshared"
cp "$ROOT/README.md" "$STAGE/README.md"
ln -s /Applications "$STAGE/Applications"

tar -C "$OUT" -czf "$OUT/myshared-${VERSION}-macos-universal.tar.gz" myshared

DMG="$OUT/myshared-${VERSION}-macos-universal.dmg"
echo "== dmg =="
hdiutil create -volname "myshared" -srcfolder "$STAGE" -ov -format UDZO "$DMG"

if [[ -n "${APPLE_SIGNING_IDENTITY:-}" ]]; then
  codesign --force --timestamp --sign "$APPLE_SIGNING_IDENTITY" "$DMG"
fi

if [[ -n "${APPLE_ID:-}" && -n "${APPLE_TEAM_ID:-}" && -n "${APPLE_APP_PASSWORD:-}" ]]; then
  echo "== notarize =="
  xcrun notarytool submit "$DMG" \
    --apple-id "$APPLE_ID" \
    --team-id "$APPLE_TEAM_ID" \
    --password "$APPLE_APP_PASSWORD" \
    --wait
  xcrun stapler staple "$DMG"
  xcrun stapler validate "$DMG"
else
  echo "== notarization skipped (Apple credentials not set) =="
fi

rm -rf "$STAGE"
ls -l "$OUT"/myshared-"${VERSION}"-macos-universal.*

( cd "$OUT" && shasum -a 256 myshared-"${VERSION}"-macos-universal.tar.gz \
    myshared-"${VERSION}"-macos-universal.dmg > SHA256SUMS.macos )
cat "$OUT/SHA256SUMS.macos"
