#!/bin/bash
# Builds the Windows MSI package with the WiX Toolset. Runs in Git Bash on Windows, with the
# .NET SDK or runtime that every GitHub runner has. WiX is not installed: its NuGet packages are
# downloaded, checked and run from a temporary folder.
# Usage: tools/packaging/msi.sh VERSION ARCH FILES_DIR HOST_BINARY OUT_DIR
#   ARCH: x64 or arm64. FILES_DIR: what windows.sh puts in the .zip. HOST_BINARY runs here to
#   write the shortcuts and registry entries.
set -euo pipefail
cd "$(dirname "$(realpath "$0")")/../.."
V=${1:?version}; ARCH=${2:?arch}; S=${3:?files dir}; HOST=${4:?host binary}; OUT=$(realpath -m "${5:?out dir}")
. tools/packaging/version.sh
# The last major version without a maintenance fee for its binaries.
WIX=5.0.2
mkdir -p "$OUT"
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
nupkg() {  # NAME SHA256: the package, unpacked in $T/NAME
  curl -fsSL --retry 3 -o "$T/$1.zip" "https://api.nuget.org/v3-flatcontainer/$1/$WIX/$1.$WIX.nupkg"
  echo "$2  $T/$1.zip" | sha256sum -c --quiet
  7z x -bso0 -o"$T/$1" "$T/$1.zip"
}
nupkg wix f30ef0c74e2a986126539c5780be93ac24e8136eaf723b1937b26272703ae173
nupkg wixtoolset.ui.wixext 5ef2c707614b9f70b6bbadd2d4abcb4124efee215e9b16bfbc80113079a604c7
"$HOST" --package wix > "$T/registry.wxs"
# The licence page only shows RTF.
{ printf '{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0 Segoe UI;}}\\fs18\n'; sed 's/\r$//; s/[\\{}]/\\&/g; s/$/\\par/' LICENSE; printf '}\n'; } > "$T/license.rtf"
# As in windows.sh.
echo msi > "$T/installed-from.txt"
win() { cygpath -w "$1"; }
export DOTNET_ROLL_FORWARD=Major DOTNET_CLI_TELEMETRY_OPTOUT=1 DOTNET_NOLOGO=1
dotnet "$(win "$T/wix/tools/net6.0/any/wix.dll")" build -nologo -arch "$ARCH" -pdbtype none \
  -ext "$(win "$T/wixtoolset.ui.wixext/wixext5/WixToolset.UI.wixext.dll")" -intermediatefolder "$(win "$T/obj")" \
  -d "Version=$V" -d "MsiVersion=$(version_number "$V")" -d "Src=$(win "$S")" -d "License=$(win "$T/license.rtf")" -d "Mark=$(win "$T/installed-from.txt")" \
  -o "$(win "$OUT")\\rustyoffice-$V-windows-$ARCH.msi" "$(win tools/packaging/windows.wxs)" "$(win "$T/registry.wxs")"
ls -l "$OUT"/*.msi
