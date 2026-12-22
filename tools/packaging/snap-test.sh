#!/bin/bash
# Installs the Snap package on this machine, runs the smoke test under its confinement and
# removes it. For a throw-away machine with snapd (the Ubuntu runners), as a user with sudo.
# Usage: tools/packaging/snap-test.sh SNAP SAMPLES_DIR
#   EXPECT_VERSION is passed on to smoke.sh.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
SNAP=$(realpath "${1:?snap}"); S=$(realpath "${2:?samples dir}")
fail() { echo "SNAP TEST FAIL: $*" >&2; exit 1; }
sudo snap install --dangerous "$SNAP"
snap list rustyoffice
snap connections rustyoffice
grep -q ' :home ' <<<"$(snap connections rustyoffice)" || fail "the home interface is not connected"
n=$(ls /var/lib/snapd/desktop/applications/ | grep -c '^rustyoffice_.*\.desktop$')
[ "$n" -eq 5 ] || fail "expected 5 desktop files, found $n"
grep -q '^MimeType=.*text/markdown' /var/lib/snapd/desktop/applications/rustyoffice_rustywriter.desktop || fail "RustyWriter does not declare its types"
# Confined, it only sees the visible files of the home directory.
W=$(mktemp -d "$HOME/rustyoffice-snap-XXXXXX"); trap 'rm -rf "$W"' EXIT
cp -r "$S" "$W/samples"
"$HERE/smoke.sh" "$W/samples" "$W/smoke" snap run rustyoffice
"$HERE/smoke.sh" "$W/samples" "$W/smoke-calc" snap run rustyoffice.rustycalc >/dev/null
sudo snap remove --purge rustyoffice
[ ! -e /snap/bin/rustyoffice ] || fail "removing the package left the program behind"
echo "SNAP TEST OK"
