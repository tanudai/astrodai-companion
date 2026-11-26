#!/bin/sh
# Local end-to-end test of install.sh against a fake release on disk (file:// URLs).
# Covers: good install, tampered zip, missing signature, no release reachable.
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
case "$(uname -m)" in arm64) ARCH=arm64 ;; *) ARCH=x64 ;; esac
BUILD_PROFILE=${BUILD_PROFILE:-debug} "$HERE/release-mac.sh" 0.0.0-test "$ARCH" >/dev/null || { echo "FAIL build zip"; exit 1; }
ZIP="$HERE/out/Astrodai-Companion-0.0.0-test-macos-$ARCH.zip"
mkdir -p "$T/rel"; cp "$ZIP" "$ZIP.sig" "$T/rel/"
NAME=$(basename "$ZIP")
printf '{"assets":[{"browser_download_url": "file://%s/rel/%s"}]}' "$T" "$NAME" > "$T/release.json"
pass=0; failn=0
check() { if [ "$1" = "$2" ]; then pass=$((pass+1)); echo "ok   $3"; else failn=$((failn+1)); echo "FAIL $3 (exit $1, wanted $2)"; fi; }
run() { ASTRODAI_API="$1" ASTRODAI_DEST="$T/dest" ASTRODAI_NO_OPEN=1 sh "$HERE/install.sh" >"$T/out.txt" 2>&1; echo $?; }

check "$(run "file://$T/release.json")" 0 "good release installs"
[ -d "$T/dest/Astrodai Companion.app/Contents/MacOS" ] && check 0 0 "app is in place" || check 1 0 "app is in place"
xattr -p com.apple.quarantine "$T/dest/Astrodai Companion.app" >/dev/null 2>&1 && check 1 0 "no quarantine flag" || check 0 0 "no quarantine flag"

rm -rf "$T/dest"; printf 'x' >> "$T/rel/$NAME"
check "$(run "file://$T/release.json")" 1 "tampered zip refused"
grep -q "install-not-verified" "$T/out.txt" && check 0 0 "tamper message names the help anchor" || check 1 0 "tamper message names the help anchor"
[ ! -e "$T/dest/Astrodai Companion.app" ] && check 0 0 "nothing installed after tamper" || check 1 0 "nothing installed after tamper"

cp "$ZIP" "$T/rel/$NAME"; rm "$T/rel/$NAME.sig"
check "$(run "file://$T/release.json")" 1 "missing signature refused"

check "$(run "file://$T/nowhere.json")" 1 "no release reachable"
grep -q "install-download-failed" "$T/out.txt" && check 0 0 "offline message names the help anchor" || check 1 0 "offline message names the help anchor"
# Upgrade over an existing app: replaced, nothing left behind.
cp "$ZIP" "$T/rel/$NAME"; cp "$ZIP.sig" "$T/rel/$NAME.sig"
rm -rf "$T/dest"; mkdir -p "$T/dest/Astrodai Companion.app"; touch "$T/dest/Astrodai Companion.app/OLD-MARKER"
check "$(run "file://$T/release.json")" 0 "upgrade installs"
[ ! -e "$T/dest/Astrodai Companion.app/OLD-MARKER" ] && [ -d "$T/dest/Astrodai Companion.app/Contents" ] && check 0 0 "upgrade replaced the app" || check 1 0 "upgrade replaced the app"
ls -A "$T/dest" | grep -q '^\.' && check 1 0 "no leftovers after upgrade" || check 0 0 "no leftovers after upgrade"

# A copy that fails (read-only folder) keeps the old app working.
rm -rf "$T/dest"; mkdir -p "$T/dest/Astrodai Companion.app"; touch "$T/dest/Astrodai Companion.app/OLD-MARKER"; chmod a-w "$T/dest"
check "$(run "file://$T/release.json")" 1 "failed copy reports failure"
[ -e "$T/dest/Astrodai Companion.app/OLD-MARKER" ] && check 0 0 "old app kept after failed copy" || check 1 0 "old app kept after failed copy"
chmod u+w "$T/dest"

echo "$pass passed, $failn failed"; [ "$failn" = 0 ]
