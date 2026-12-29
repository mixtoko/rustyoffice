#!/bin/bash
# Install test of the Windows packages, in Git Bash on a Windows runner of the same
# architecture: the portable .zip unpacked and run, then the Inno Setup installer run
# silently for the current user, the installed program, its Start menu shortcuts and its
# "Open with" registry entries checked, and the silent uninstaller run. With PREVIOUS_DIR, the
# installer of an earlier version is run too and this one over it.
# Usage: tools/packaging/windows-test.sh VERSION ARCH DIST_DIR SAMPLES_DIR
#   ARCH: x64 or arm64. EXPECT_VERSION is passed on to smoke.sh.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
V=${1:?version}; ARCH=${2:?arch}; D=${3:?dist dir}; S=${4:?samples dir}
SMOKE=$HERE/smoke.sh
# C:/… paths work both here and in the Windows programs, which get the arguments as given.
T=$(cygpath -m "$(mktemp -d)")
fail() { echo "WINDOWS TEST FAIL: $*" >&2; exit 1; }
# Runs a Windows program with its /switches untouched (Git Bash would turn them into paths).
native() { MSYS_NO_PATHCONV=1 "$@"; }

DIR=$(cygpath -m "$LOCALAPPDATA")/Programs/RustyOffice
MENU=$(cygpath -u "$APPDATA")/Microsoft/Windows/Start\ Menu/Programs
setup() {  # FILE
  native "$1" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER "/LOG=$T/setup.log" \
    || { rc=$?; cat "$T/setup.log"; fail "$1 exited with $rc"; }
  [ -x "$DIR/rustyoffice.exe" ] || { cat "$T/setup.log"; fail "nothing installed in $DIR"; }
}
shortcuts() {
  local n
  for n in RustyOffice RustyWriter RustyCalc RustyImpress RustyDraw; do
    [ -f "$MENU/$n.lnk" ] || fail "no Start menu shortcut $n.lnk"
  done
  echo "ok 5 Start menu shortcuts"
}
# The versions in Settings > Apps.
entries() {
  powershell -NoProfile -Command "@(Get-ItemProperty 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\*' -ErrorAction SilentlyContinue | Where-Object DisplayName -eq 'RustyOffice' | ForEach-Object DisplayVersion) -join ' '" | tr -d '\r\n'
}
uninstall() {
  # The uninstaller restarts itself from a temporary copy, so wait for its folder to go.
  native "$DIR/unins000.exe" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART
  for _ in $(seq 60); do [ -e "$DIR" ] || break; sleep 1; done
  [ ! -e "$DIR" ] || { ls -R "$DIR"; fail "the uninstaller left $DIR"; }
  [ ! -f "$MENU/RustyWriter.lnk" ] || fail "the uninstaller left the shortcuts"
  ! native reg query 'HKCU\Software\Classes\.docx\OpenWithProgids' /v RustyOffice.rustywriter >/dev/null 2>&1 || fail "the uninstaller left the Open with entry"
  ! native reg query 'HKCU\Software\Classes\RustyOffice.rustywriter' >/dev/null 2>&1 || fail "the uninstaller left the RustyOffice.rustywriter key"
  # Nothing else on the machine opens master documents.
  ! native reg query 'HKCU\Software\Classes\.odm' >/dev/null 2>&1 || fail "the uninstaller left an empty .odm key"
  [ -z "$(entries)" ] || fail "the uninstaller left an entry in Settings: $(entries)"
  echo "ok uninstalled"
}

echo "::group::Portable rustyoffice-$V-windows-$ARCH.zip"
# PowerShell rather than 7-Zip: every Windows image has it.
powershell -NoProfile -Command "Expand-Archive -LiteralPath '$(cygpath -w "$D/rustyoffice-$V-windows-$ARCH.zip")' -DestinationPath '$T/zip'"
"$SMOKE" "$S" "$T/smoke-zip" "$T/zip/rustyoffice-$V-windows-$ARCH/rustyoffice.exe"
[ "$("$T/zip/rustyoffice-$V-windows-$ARCH/rustyoffice.exe" --package installed | tr -d '\r')" = unknown ] || fail "the portable one says that something installed it"
echo "::endgroup::"

echo "::group::Installer rustyoffice-$V-windows-$ARCH-setup.exe"
setup "$D/rustyoffice-$V-windows-$ARCH-setup.exe"
ls "$DIR" "$DIR/icons"
[ "$("$DIR/rustyoffice.exe" --package installed | tr -d '\r')" = exe ] || fail "it does not know that the .exe installed it"
"$SMOKE" "$S" "$T/smoke-setup" "$DIR/rustyoffice.exe"
shortcuts
native reg query 'HKCU\Software\Classes\.docx\OpenWithProgids' /v RustyOffice.rustywriter >/dev/null || fail ".docx does not offer RustyWriter in Open with"
grep -q 'rustyoffice.exe" --component rustycalc "%1"' <<<"$(native reg query 'HKCU\Software\Classes\RustyOffice.rustycalc\shell\open\command' /ve)" \
  || fail "RustyCalc's open command is wrong"
# Never the default: the extension's own default value is left alone.
! grep -q RustyOffice <<<"$(native reg query 'HKCU\Software\Classes\.xlsx' /ve 2>/dev/null || true)" || fail "the installer made itself the default for .xlsx"
echo "ok Open with entries"
echo "::endgroup::"

echo "::group::Uninstaller"
uninstall
echo "::endgroup::"

if [ -n "${PREVIOUS_DIR:-}" ]; then
  OLD=("$PREVIOUS_DIR"/rustyoffice-*-windows-"$ARCH"-setup.exe)
  [ -f "${OLD[0]}" ] || fail "no installer for $ARCH in $PREVIOUS_DIR"
  echo "::group::Upgrade from $(basename "${OLD[0]}")"
  setup "${OLD[0]}"
  "$DIR/rustyoffice.exe" --version
  # What a user has, which no installer may touch.
  MINE=$(cygpath -u "$APPDATA")/rustyoffice
  mkdir -p "$MINE"
  printf 'oscuro\naviso_donar=no\n' > "$MINE/tema"
  printf '# RustyOffice settings\nfuente=Arial\nnombre=Ana\n' > "$MINE/ajustes"
  printf 'mixtoko\n' > "$MINE/dictionary.txt"
  sums=$(cd "$MINE" && sha256sum tema ajustes dictionary.txt)
  # As the program itself does it, with what it says: it shows how it goes and opens the new one.
  NEW=$D/rustyoffice-$V-windows-$ARCH-setup.exe
  mapfile -t how < <("$T/zip/rustyoffice-$V-windows-$ARCH/rustyoffice.exe" --package update "$(cygpath -w "$NEW")" | tr -d '\r')
  [ "${#how[@]}" -gt 2 ] || fail "the program does not say how it updates itself"
  echo "${how[*]}"
  # A question would wait for ever.
  native timeout 300 "$NEW" "${how[@]}" "/LOG=$T/setup.log" < "$NEW" || { rc=$?; cat "$T/setup.log"; fail "the update exited with $rc"; }
  running() { grep -qi rustyoffice.exe <<<"$(native tasklist /FI 'IMAGENAME eq rustyoffice.exe' /NH)"; }
  for _ in $(seq 30); do running && break; sleep 1; done
  running || fail "the update did not open the program again"
  native taskkill /F /IM rustyoffice.exe >/dev/null
  for _ in $(seq 30); do running || break; sleep 1; done
  [ ! -e "$(cygpath -m "$PROGRAMFILES")/RustyOffice" ] || fail "the update of one person installed another for everybody"
  echo "ok updated as the program does it"
  [ "$(entries)" = "$V" ] || fail "expected only version $V in Settings, found '$(entries)'"
  "$SMOKE" "$S" "$T/smoke-upgrade" "$DIR/rustyoffice.exe"
  shortcuts
  uninstall
  [ "$(cd "$MINE" && sha256sum tema ajustes dictionary.txt)" = "$sums" ] || fail "the files of the user are not as they were"
  rm -rf "$MINE"
  echo "::endgroup::"
fi
echo "WINDOWS TEST OK ($ARCH)"
