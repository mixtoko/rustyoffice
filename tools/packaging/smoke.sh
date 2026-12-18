#!/bin/bash
# Smoke test of an installed or unpacked RustyOffice, the same on every system: help,
# version, the component list, and for each sample document a window drawn into a PNG
# (--screenshot) and a PDF export (--pdf). Nothing opens a window: the display variables
# are cleared, so a build without these options fails instead of showing one.
# Usage: tools/packaging/smoke.sh SAMPLES_DIR OUT_DIR COMMAND [ARGS...]
#   SAMPLES_DIR holds report.docx, budget.xlsx and pitch.pptx (tools/samples.py);
#   COMMAND [ARGS...] runs the program, e.g. `rustyoffice` or
#   `./RustyOffice.AppImage --appimage-extract-and-run`.
#   EXPECT_VERSION, if set, must be the version that --version prints.
set -euo pipefail
S=${1:?samples dir}; O=${2:?out dir}; shift 2
[ $# -gt 0 ] || { echo "usage: $0 SAMPLES_DIR OUT_DIR COMMAND [ARGS...]" >&2; exit 2; }
mkdir -p "$O"
run() { env -u WAYLAND_DISPLAY -u DISPLAY "$@"; }
fail() { echo "SMOKE FAIL: $*" >&2; exit 1; }
# First bytes of a file as hex, with tools every system has.
magic() { od -An -tx1 -N"$2" "$1" | tr -d ' \n'; }

out=$(run "$@" --help) || fail "--help exited with $?"
case $out in *rustywriter*) ;; *) fail "--help does not list the components: $out" ;; esac
echo "ok --help"

ver=$(run "$@" --version) || fail "--version exited with $?"
case $ver in "RustyOffice "*) ;; *) fail "--version printed '$ver'" ;; esac
if [ -n "${EXPECT_VERSION:-}" ] && [ "$ver" != "RustyOffice $EXPECT_VERSION" ]; then
  fail "--version printed '$ver', expected 'RustyOffice $EXPECT_VERSION'"
fi
echo "ok --version: $ver"

comps=$(run "$@" --components | tr -d '\r' | sort | tr '\n' ' ')
[ "$comps" = "rustycalc rustydraw rustyimpress rustyoffice rustywriter " ] || fail "--components printed '$comps'"
echo "ok --components"
# The old Spanish spelling still works: installed .desktop files and scripts use it.
old=$(run "$@" --componentes | tr -d '\r' | sort | tr '\n' ' ')
[ "$old" = "$comps" ] || fail "--componentes printed '$old'"
echo "ok --componentes"

for doc in report.docx:rustywriter budget.xlsx:rustycalc pitch.pptx:rustyimpress; do
  f=${doc%%:*}; c=${doc#*:}; n=${f%%.*}
  [ -s "$S/$f" ] || fail "missing sample $S/$f"
  rm -f "$O/$n.png" "$O/$n.pdf"
  run "$@" --screenshot "$S/$f" "$O/$n.png" --component "$c" >/dev/null || fail "--screenshot $f exited with $?"
  [ "$(magic "$O/$n.png" 8)" = 89504e470d0a1a0a ] || fail "--screenshot $f did not write a PNG"
  [ "$(wc -c < "$O/$n.png")" -gt 10000 ] || fail "--screenshot $f wrote an almost empty PNG"
  run "$@" --pdf "$S/$f" "$O/$n.pdf" || fail "--pdf $f exited with $?"
  [ "$(magic "$O/$n.pdf" 5)" = 255044462d ] || fail "--pdf $f did not write a PDF"
  grep -q '%%EOF' <<<"$(tail -c 1024 "$O/$n.pdf" | tr -d '\0')" || fail "--pdf $f wrote a truncated PDF"
  echo "ok $f: $(wc -c < "$O/$n.png") byte PNG, $(wc -c < "$O/$n.pdf") byte PDF"
done
# The launcher, with nothing open.
run "$@" --screenshot - "$O/launcher.png" --component rustyoffice >/dev/null || fail "launcher --screenshot exited with $?"
[ "$(magic "$O/launcher.png" 8)" = 89504e470d0a1a0a ] || fail "launcher --screenshot did not write a PNG"
echo "ok launcher"
echo "SMOKE OK: $*"
