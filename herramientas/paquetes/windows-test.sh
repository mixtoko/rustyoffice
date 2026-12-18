#!/bin/bash
# Install test of the Windows packages, in Git Bash on a Windows runner of the same
# architecture: the portable .zip unpacked and run, then the Inno Setup installer run
# silently for the current user, the installed program, its Start menu shortcuts and its
# "Open with" registry entries checked, and the silent uninstaller run.
# Usage: herramientas/paquetes/windows-test.sh VERSION ARCH DIST_DIR SAMPLES_DIR
#   ARCH: x64 or arm64. EXPECT_VERSION is passed on to smoke.sh.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
V=${1:?version}; ARCH=${2:?arch}; D=${3:?dist dir}; S=${4:?samples dir}
SMOKE=$HERE/smoke.sh
T=$(mktemp -d)
fail() { echo "WINDOWS TEST FAIL: $*" >&2; exit 1; }
# Native programs get /switches untouched.
export MSYS_NO_PATHCONV=1

echo "::group::Portable rustyoffice-$V-windows-$ARCH.zip"
7z x -bso0 -o"$(cygpath -w "$T/zip")" "$(cygpath -w "$D/rustyoffice-$V-windows-$ARCH.zip")"
"$SMOKE" "$S" "$T/smoke-zip" "$T/zip/rustyoffice-$V-windows-$ARCH/rustyoffice.exe"
echo "::endgroup::"

echo "::group::Installer rustyoffice-$V-windows-$ARCH-setup.exe"
"$D/rustyoffice-$V-windows-$ARCH-setup.exe" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER "/LOG=$(cygpath -w "$T/setup.log")" \
  || { cat "$T/setup.log"; fail "the installer exited with $?"; }
DIR=$(cygpath -u "$LOCALAPPDATA")/Programs/RustyOffice
[ -x "$DIR/rustyoffice.exe" ] || { cat "$T/setup.log"; fail "nothing installed in $DIR"; }
ls -R "$DIR" | head -30
"$SMOKE" "$S" "$T/smoke-setup" "$DIR/rustyoffice.exe"
MENU=$(cygpath -u "$APPDATA")/Microsoft/Windows/Start\ Menu/Programs
for n in RustyOffice RustyWriter RustyCalc RustyImpress RustyDraw; do
  [ -f "$MENU/$n.lnk" ] || fail "no Start menu shortcut $n.lnk"
done
echo "ok 5 Start menu shortcuts"
reg query 'HKCU\Software\Classes\.docx\OpenWithProgids' /v RustyOffice.rustywriter >/dev/null || fail ".docx does not offer RustyWriter in Open with"
grep -q 'rustyoffice.exe" --componente rustycalc "%1"' <<<"$(reg query 'HKCU\Software\Classes\RustyOffice.rustycalc\shell\open\command' /ve)" \
  || fail "RustyCalc's open command is wrong"
# Never the default: the extension's own default value is left alone.
! grep -q RustyOffice <<<"$(reg query 'HKCU\Software\Classes\.xlsx' /ve 2>/dev/null || true)" || fail "the installer made itself the default for .xlsx"
echo "ok Open with entries"
echo "::endgroup::"

echo "::group::Uninstaller"
# The uninstaller restarts itself from a temporary copy, so wait for the files to go.
"$DIR/unins000.exe" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART
for _ in $(seq 60); do [ -e "$DIR/rustyoffice.exe" ] || break; sleep 1; done
[ ! -e "$DIR/rustyoffice.exe" ] || fail "the uninstaller left $DIR/rustyoffice.exe"
[ ! -f "$MENU/RustyWriter.lnk" ] || fail "the uninstaller left the shortcuts"
! reg query 'HKCU\Software\Classes\.docx\OpenWithProgids' /v RustyOffice.rustywriter >/dev/null 2>&1 || fail "the uninstaller left the Open with entry"
echo "ok uninstalled"
echo "::endgroup::"
echo "WINDOWS TEST OK ($ARCH)"
