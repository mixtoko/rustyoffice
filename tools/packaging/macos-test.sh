#!/bin/bash
# Install test of the macOS disk image on a runner: mount it, check the signature and that
# the binary has this machine's architecture, copy RustyOffice.app to ~/Applications as a
# user dragging it would, run the smoke test there, and remove it.
# Usage: tools/packaging/macos-test.sh VERSION DIST_DIR SAMPLES_DIR
#   EXPECT_VERSION is passed on to smoke.sh.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
V=${1:?version}; D=${2:?dist dir}; S=${3:?samples dir}
fail() { echo "MACOS TEST FAIL: $*" >&2; exit 1; }
T=$(mktemp -d)
M=$T/mnt
mkdir -p "$M" "$HOME/Applications"
hdiutil attach -nobrowse -readonly -mountpoint "$M" "$D/rustyoffice-$V-macos-universal.dmg" >/dev/null
trap 'hdiutil detach "$M" >/dev/null 2>&1 || true' EXIT
[ -L "$M/Applications" ] || fail "the disk image has no Applications link to drag onto"
codesign --verify --strict --verbose=2 "$M/RustyOffice.app"
here=$(uname -m)
grep -qx "$here" <<<"$(lipo -archs "$M/RustyOffice.app/Contents/MacOS/rustyoffice" | tr ' ' '\n')" \
  || fail "the binary has no $here code: $(lipo -archs "$M/RustyOffice.app/Contents/MacOS/rustyoffice")"
echo "ok signed, has $here code ($(sw_vers -productName) $(sw_vers -productVersion))"
A=$HOME/Applications/RustyOffice.app
rm -rf "$A"
ditto "$M/RustyOffice.app" "$A"
[ "$("$A/Contents/MacOS/rustyoffice" --package installed)" = app ] || fail "it does not know that it is an application"
[ "$("$M/RustyOffice.app/Contents/MacOS/rustyoffice" --package installed)" = unknown ] || fail "in the disk image it says that it is installed"
codesign --verify --strict "$A" || fail "the copied app's signature is broken"
"$HERE/smoke.sh" "$S" "$T/smoke" "$A/Contents/MacOS/rustyoffice"
rm -rf "$A"
echo "MACOS TEST OK ($here)"
