#!/bin/sh
# Builds the Mac release zip and its signature for the GitHub release (plan DIST-2).
# The private key lives in ~/.astrodai-release and never enters a repo.
# Usage: release/release-mac.sh <version> [arm64|x64]
set -eu
VERSION="$1"; ARCH="${2:-arm64}"
ROOT=$(cd "$(dirname "$0")/.." && pwd)
KEY="${ASTRODAI_RELEASE_KEY:-$HOME/.astrodai-release/companion-release.pem}"
[ -f "$KEY" ] || { echo "Release key not found at $KEY" >&2; exit 1; }
OUT="$ROOT/release/out"; mkdir -p "$OUT"
APP="$ROOT/target/${BUILD_PROFILE:-release}/bundle/macos/Astrodai Companion.app"
[ -d "$APP" ] || { echo "Build first: cd app && cargo tauri build --bundles app" >&2; exit 1; }
ZIP="$OUT/Astrodai-Companion-$VERSION-macos-$ARCH.zip"
rm -f "$ZIP" "$ZIP.sig"
/usr/bin/ditto -c -k --keepParent "$APP" "$ZIP"
/usr/bin/openssl dgst -sha256 -sign "$KEY" -out "$ZIP.sig" "$ZIP"
echo "$ZIP"
echo "$ZIP.sig"
