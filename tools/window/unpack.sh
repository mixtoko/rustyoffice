#!/bin/bash
# Leaves the program in DIR as a person has it after unpacking its package: from dist/ if there
# are packages there, or else from the binary just compiled and icons/ (tools/packaging/icons.sh).
# Usage: tools/window/unpack.sh DIR, on Windows (Git Bash) or macOS.
set -euo pipefail
cd "$(dirname "$0")/../.."
D=${1:?dir}
mkdir -p "$D"
if [ "${RUNNER_OS:-$(uname -s)}" = Windows ]; then
  if ls dist/*-windows-*.zip >/dev/null 2>&1; then
    D=$(cygpath -m "$D")
    powershell -NoProfile -Command "Expand-Archive -LiteralPath '$(cygpath -w dist/*-windows-*.zip)' -DestinationPath '$D/zip'"
    mv "$D"/zip/*/* "$D/"
  else
    mkdir -p "$D/icons"
    cp target/release/rustyoffice.exe "$D/"
    cp icons/ico/*.ico "$D/icons/"
  fi
  exit
fi
ls dist/*.dmg >/dev/null 2>&1 || tools/packaging/macos.sh 0.0.0 target/release/rustyoffice icons/png dist
M=$(mktemp -d)
hdiutil attach -nobrowse -readonly -mountpoint "$M" dist/*.dmg >/dev/null
ditto "$M/RustyOffice.app" "$D/RustyOffice.app"
hdiutil detach "$M" >/dev/null || true
