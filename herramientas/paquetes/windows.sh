#!/bin/bash
# Builds the Windows packages from a release binary: a portable .zip and an Inno Setup
# installer. Runs in Git Bash on Windows. ISCC is Inno Setup's compiler.
# Usage: herramientas/paquetes/windows.sh VERSION ARCH BINARY ICONS_DIR OUT_DIR [HOST_BINARY]
#   ARCH: x64 or arm64. HOST_BINARY runs here to write the registry entries
#   (an arm64 build cannot run on an x64 machine); by default, BINARY.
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
cp crates/dibujo/fuentes/LICENCIA-* "$S/licenses/"
(cd "$T" && 7z a -tzip -mx=9 -bso0 "$OUT/$P.zip" "$P")
"$HOST" --paquete inno > herramientas/paquetes/registro.iss
ISCC=${ISCC:-"/c/Program Files (x86)/Inno Setup 6/ISCC.exe"}
"$ISCC" //Q "//DVersion=$V" "//DArch=$ARCH" "//DSrc=$(cygpath -w "$S")" "//DOut=$(cygpath -w "$OUT")" herramientas/paquetes/windows.iss
rm -f herramientas/paquetes/registro.iss
ls -l "$OUT"
