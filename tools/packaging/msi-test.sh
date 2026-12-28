#!/bin/bash
# Install test of the MSI package, in Git Bash on a Windows runner of the same architecture (as
# administrator, like every runner): for the current user over an older version, without the
# optional "Open with" entries, and for the whole machine; each one run and uninstalled.
# Usage: tools/packaging/msi-test.sh VERSION ARCH DIST_DIR OLD_MSI_DIR SAMPLES_DIR
#   ARCH: x64 or arm64. OLD_MSI_DIR holds the 0.0.1 package that windows.sh makes. With
#   PREVIOUS_DIR, the package of an earlier version is installed too and this one over it.
#   EXPECT_VERSION is passed on to smoke.sh.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
V=${1:?version}; ARCH=${2:?arch}; D=${3:?dist dir}; O=${4:?old msi dir}; S=${5:?samples dir}
MSI=$D/rustyoffice-$V-windows-$ARCH.msi; OLD=$O/rustyoffice-0.0.1-windows-$ARCH.msi
T=$(cygpath -m "$(mktemp -d)")
fail() { echo "MSI TEST FAIL: $*" >&2; exit 1; }
native() { MSYS_NO_PATHCONV=1 "$@"; }
# msi /i|/x FILE [PROPERTY=VALUE...]: silent, and the log only if it fails.
msi() {
  local rc=0 op=$1 f; f=$(cygpath -w "$2"); shift 2
  native msiexec.exe "$op" "$f" /qn /norestart '/l*v' "$(cygpath -w "$T/msi.log")" "$@" || rc=$?
  [ "$rc" -eq 0 ] || { iconv -f UTF-16 -t UTF-8 "$T/msi.log" | tail -150; fail "msiexec $op $f $* exited with $rc"; }
}
# has ROOT KEY [reg options]
has() { native reg query "$1\\Software\\$2" "${@:3}" >/dev/null 2>&1; }
OPENWITH='Classes\.docx\OpenWithProgids'
# Entries in Settings > Apps, for the user and for the machine.
entries() {
  powershell -NoProfile -Command "@(Get-ItemProperty 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\*','HKLM:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\*' -ErrorAction SilentlyContinue | Where-Object DisplayName -eq 'RustyOffice' | ForEach-Object DisplayVersion) -join ' '" | tr -d '\r\n'
}
shortcuts() {  # MENU_DIR
  local n
  for n in RustyOffice RustyWriter RustyCalc RustyImpress RustyDraw; do [ -f "$1/$n.lnk" ] || fail "no Start menu shortcut $1/$n.lnk"; done
  echo "ok 5 Start menu shortcuts"
}
gone() {  # DIR ROOT MENU_DIR
  [ ! -e "$1" ] || { ls -R "$1"; fail "uninstalling left $1"; }
  [ ! -f "$3/RustyWriter.lnk" ] || fail "uninstalling left the shortcuts"
  ! has "$2" "$OPENWITH" /v RustyOffice.rustywriter || fail "uninstalling left the Open with entries"
  ! has "$2" 'Classes\RustyOffice.rustywriter' || fail "uninstalling left the RustyOffice.rustywriter key"
  ! has "$2" 'RustyOffice' || fail "uninstalling left Software\\RustyOffice"
  [ -z "$(entries)" ] || fail "uninstalling left an entry in Settings: $(entries)"
  echo "ok uninstalled"
}
USER_DIR=$(cygpath -m "$LOCALAPPDATA")/Programs/RustyOffice
USER_MENU=$(cygpath -u "$APPDATA")/Microsoft/Windows/Start\ Menu/Programs
ALL_DIR=$(cygpath -m "$PROGRAMFILES")/RustyOffice
ALL_MENU=$(cygpath -u "$ALLUSERSPROFILE")/Microsoft/Windows/Start\ Menu/Programs

echo "::group::For the current user, over version 0.0.1"
msi /i "$OLD"
[ -f "$USER_DIR/removed-later.txt" ] || fail "the old version is not in $USER_DIR"
[ "$(entries)" = 0.0.1 ] || fail "expected version 0.0.1 in Settings, found '$(entries)'"
msi /i "$MSI"
[ "$(entries)" = "${V%%-*}" ] || fail "expected only version ${V%%-*} in Settings, found '$(entries)'"
[ ! -e "$USER_DIR/removed-later.txt" ] || fail "the upgrade left a file of the old version"
[ ! -e "$ALL_DIR" ] || fail "a per-user installation wrote in $ALL_DIR"
ls "$USER_DIR" "$USER_DIR/icons"
[ "$("$USER_DIR/rustyoffice.exe" --package installed | tr -d '\r')" = msi ] || fail "it does not know that the .msi installed it"
# What the program tells it when it updates itself.
mapfile -t how < <("$USER_DIR/rustyoffice.exe" --package update "$(cygpath -w "$MSI")" | tr -d '\r')
[ "${#how[@]}" -gt 2 ] || fail "the program does not say how it updates itself"
"$HERE/smoke.sh" "$S" "$T/smoke-user" "$USER_DIR/rustyoffice.exe"
shortcuts "$USER_MENU"
for x in docx rtf txt md html; do has HKCU "Classes\\.$x\\OpenWithProgids" /v RustyOffice.rustywriter || fail ".$x does not offer RustyWriter in Open with"; done
for x in xlsx tsv xlsb; do has HKCU "Classes\\.$x\\OpenWithProgids" /v RustyOffice.rustycalc || fail ".$x does not offer RustyCalc in Open with"; done
grep -q 'rustyoffice.exe" --component rustycalc "%1"' <<<"$(native reg query 'HKCU\Software\Classes\RustyOffice.rustycalc\shell\open\command' /ve)" || fail "RustyCalc's open command is wrong"
! grep -q RustyOffice <<<"$(native reg query 'HKCU\Software\Classes\.xlsx' /ve 2>/dev/null || true)" || fail "the package made itself the default for .xlsx"
echo "ok Open with entries"
if [ -f "$D/rustyoffice-$V-windows-$ARCH-setup.exe" ]; then
  ! native "$D/rustyoffice-$V-windows-$ARCH-setup.exe" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER || fail "the .exe installer did not notice the MSI"
  echo "ok the .exe installer refuses to install over it"
fi
msi /x "$MSI"
gone "$USER_DIR" HKCU "$USER_MENU"
echo "::endgroup::"

if [ -n "${PREVIOUS_DIR:-}" ]; then
  PREV=("$PREVIOUS_DIR"/rustyoffice-*-windows-"$ARCH".msi)
  [ -f "${PREV[0]}" ] || fail "no .msi for $ARCH in $PREVIOUS_DIR"
  echo "::group::Upgrade from $(basename "${PREV[0]}")"
  msi /i "${PREV[0]}"
  "$USER_DIR/rustyoffice.exe" --version
  # As the program itself does it. A question would wait for ever.
  echo "${how[*]}"
  native timeout 300 msiexec.exe "${how[@]}" '/l*v' "$(cygpath -w "$T/msi.log")" < "$MSI" \
    || { rc=$?; iconv -f UTF-16 -t UTF-8 "$T/msi.log" | tail -150; fail "the update exited with $rc"; }
  [ ! -e "$ALL_DIR" ] || fail "the update of one person wrote in $ALL_DIR"
  [ "$(entries)" = "${V%%-*}" ] || fail "expected only version ${V%%-*} in Settings, found '$(entries)'"
  "$HERE/smoke.sh" "$S" "$T/smoke-upgrade" "$USER_DIR/rustyoffice.exe"
  shortcuts "$USER_MENU"
  msi /x "$MSI"
  gone "$USER_DIR" HKCU "$USER_MENU"
  echo "::endgroup::"
fi

echo "::group::Without the Open with entries"
msi /i "$MSI" ADDLOCAL=Main
[ -x "$USER_DIR/rustyoffice.exe" ] || fail "nothing installed in $USER_DIR"
shortcuts "$USER_MENU"
! has HKCU "$OPENWITH" /v RustyOffice.rustywriter || fail "Open with entries that were not asked for"
msi /x "$MSI"
gone "$USER_DIR" HKCU "$USER_MENU"
echo "::endgroup::"

echo "::group::For the whole machine"
msi /i "$MSI" ALLUSERS=1
[ ! -e "$USER_DIR" ] || fail "a per-machine installation wrote in $USER_DIR"
"$HERE/smoke.sh" "$S" "$T/smoke-machine" "$ALL_DIR/rustyoffice.exe"
shortcuts "$ALL_MENU"
has HKLM "$OPENWITH" /v RustyOffice.rustywriter || fail "no Open with entries for the machine"
msi /x "$MSI"
gone "$ALL_DIR" HKLM "$ALL_MENU"
echo "::endgroup::"
echo "MSI TEST OK ($ARCH)"
