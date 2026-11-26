#!/bin/sh
# Astrodai Companion installer for macOS (plan DIST-2).
# Run it yourself, or ask Claude Code or Codex to run it:
#   curl -fsSL https://astrodai.com/install.sh | sh
# It downloads the latest release from GitHub, checks Astrodai's signature with the
# openssl that ships with macOS, and installs into ~/Applications (no admin password).
# A download that fails the check is deleted and nothing is installed.
set -eu

REPO="${ASTRODAI_REPO:-astrodai/companion-releases}"
API="${ASTRODAI_API:-https://api.github.com/repos/$REPO/releases/latest}"
DEST="${ASTRODAI_DEST:-$HOME/Applications}"
HELP="https://astrodai.com/help/companion"

PUBKEY='-----BEGIN PUBLIC KEY-----
MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEMuohK+WBNjIoy41gfAmCiN/3ptjf
bwxm664m3X4PU5BM80UK955yfiZPYZfwos5k5OXEHhGXEdWcNZ0VZbeOeg==
-----END PUBLIC KEY-----'

fail() { printf '\n%s\nMore help: %s#%s\n' "$2" "$HELP" "$1" >&2; exit 1; }

[ "$(uname -s)" = "Darwin" ] || fail "install-not-verified" "This installer is for macOS. On Windows, install Astrodai Companion from the Microsoft Store."
case "$(uname -m)" in arm64) ARCH=arm64 ;; x86_64) ARCH=x64 ;; *) fail "install-not-verified" "This Mac's processor isn't supported." ;; esac

TMP=$(mktemp -d)
# Keep the real exit code: an AI running this must see a failure as a failure.
trap 'rc=$?; rm -rf "$TMP"; exit $rc' EXIT

echo "Finding the latest Astrodai Companion…"
curl -fsSL "$API" -o "$TMP/release.json" || fail "install-download-failed" "Couldn't reach the release page. Check your internet connection and run the install again."
ZIP_URL=$(grep -o "\"browser_download_url\": *\"[^\"]*macos-$ARCH\.zip\"" "$TMP/release.json" | head -1 | sed 's/.*"\(http[^"]*\)"$/\1/; s/.*"\(file[^"]*\)"$/\1/')
[ -n "$ZIP_URL" ] || fail "install-download-failed" "No Mac download was found in the latest release."

echo "Downloading…"
curl -fsSL "$ZIP_URL" -o "$TMP/app.zip" || fail "install-download-failed" "The download didn't finish. Check your connection and run the install again."
curl -fsSL "$ZIP_URL.sig" -o "$TMP/app.zip.sig" || fail "install-download-failed" "The signature file didn't download. Run the install again."

echo "Checking Astrodai's signature…"
printf '%s\n' "$PUBKEY" > "$TMP/astrodai.pub"
/usr/bin/openssl dgst -sha256 -verify "$TMP/astrodai.pub" -signature "$TMP/app.zip.sig" "$TMP/app.zip" >/dev/null 2>&1 \
  || fail "install-not-verified" "This download couldn't be verified, so nothing was installed."

echo "Installing into ${DEST}…"
mkdir -p "$DEST"
/usr/bin/ditto -x -k "$TMP/app.zip" "$TMP/unpacked" || fail "install-download-failed" "The download was damaged. Run the install again."
APP=$(find "$TMP/unpacked" -maxdepth 1 -name '*.app' | head -1)
[ -n "$APP" ] || fail "install-not-verified" "The download didn't contain the app, so nothing was installed."
# Copy beside the old app first, then swap: a failed copy (disk full, interrupted)
# leaves the working app untouched.
NEW="$DEST/.Astrodai Companion.app.new"
OLD="$DEST/.Astrodai Companion.app.old"
rm -rf "$NEW" "$OLD"
/usr/bin/ditto "$APP" "$NEW" || { rm -rf "$NEW"; fail "install-download-failed" "There wasn't room to install the update. Your current app still works."; }
[ -d "$DEST/Astrodai Companion.app" ] && mv "$DEST/Astrodai Companion.app" "$OLD"
mv "$NEW" "$DEST/Astrodai Companion.app" || { [ -d "$OLD" ] && mv "$OLD" "$DEST/Astrodai Companion.app"; fail "install-download-failed" "The update couldn't be put in place. Your current app still works."; }
rm -rf "$OLD"

echo "Done. Opening Astrodai Companion."
[ "${ASTRODAI_NO_OPEN:-}" = "1" ] || open "$DEST/Astrodai Companion.app"
