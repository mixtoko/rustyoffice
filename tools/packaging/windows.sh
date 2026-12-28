#!/bin/bash
# Builds the Windows packages from a release binary: a portable .zip, an Inno Setup installer
# and an MSI (msi.sh). Runs in Git Bash on Windows. ISCC is Inno Setup's compiler.
# Usage: tools/packaging/windows.sh VERSION ARCH BINARY ICONS_DIR OUT_DIR [HOST_BINARY]
#   ARCH: x64 or arm64. HOST_BINARY runs here to write the registry entries
#   (an arm64 build cannot run on an x64 machine); by default, BINARY.
#   OLD_MSI_DIR, if set, also gets an MSI of version 0.0.1 for the upgrade test.
set -euo pipefail
cd "$(dirname "$(realpath "$0")")/../.."
V=${1:?version}; ARCH=${2:?arch}; BIN=${3:?binary}; ICONOS=${4:?icons}; OUT=$(realpath -m "${5:?out dir}")
HOST=${6:-$BIN}
mkdir -p "$OUT"
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
P=rustyoffice-$V-windows-$ARCH
S=$T/$P
mkdir -p "$S/icons" "$S/licenses"
cp "$BIN" "$S/rustyoffice.exe"
cp "$ICONOS"/*.ico "$S/icons/"
# Windows users open .txt files: same texts, with CRLF so Notepad shows them right.
for f in LICENSE README.md; do sed 's/$/\r/' "$f" > "$S/${f%.md}.txt"; done
cp crates/render/fonts/LICENSE-* "$S/licenses/"
sed "s/\$/\\r/" THIRD-PARTY-LICENSES.txt > "$S/licenses/THIRD-PARTY-LICENSES.txt"
(cd "$T" && 7z a -tzip -mx=9 -bso0 "$OUT/$P.zip" "$P")
# What each installer leaves beside the program, not in the .zip: the program looks at it
# (updates/installed.rs) to know which one can put a new version over it.
echo exe > "$T/installed-from.txt"
"$HOST" --package inno > tools/packaging/registry.iss
ISCC=${ISCC:-"/c/Program Files (x86)/Inno Setup 6/ISCC.exe"}
"$ISCC" //Q "//DVersion=$V" "//DArch=$ARCH" "//DSrc=$(cygpath -w "$S")" "//DOut=$(cygpath -w "$OUT")" "//DMark=$(cygpath -w "$T/installed-from.txt")" tools/packaging/windows.iss
rm -f tools/packaging/registry.iss
tools/packaging/msi.sh "$V" "$ARCH" "$S" "$HOST" "$OUT"
if [ -n "${OLD_MSI_DIR:-}" ]; then
  # A file that the next version does not have: upgrading must remove it.
  echo old > "$S/removed-later.txt"
  tools/packaging/msi.sh 0.0.1 "$ARCH" "$S" "$HOST" "$OLD_MSI_DIR"
fi
ls -l "$OUT"
