#!/bin/bash
# Builds RustyOffice.app (universal: x86_64 and arm64) inside a .dmg, signed ad hoc.
# One bundle holds the four components; it declares every document type so it shows
# up in Finder's "Open With" without becoming the default.
# Usage: tools/packaging/macos.sh VERSION UNIVERSAL_BINARY PNG_ICONS_DIR OUT_DIR
set -euo pipefail
cd "$(dirname "$(realpath "$0")")/../.."
V=${1:?version}; BIN=${2:?binary}; PNG=${3:?png icons}; OUT=$(python3 -c 'import os,sys;print(os.path.abspath(sys.argv[1]))' "${4:?out dir}")
mkdir -p "$OUT"
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
APP=$T/dmg/RustyOffice.app
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources/licenses"
cp "$BIN" "$APP/Contents/MacOS/rustyoffice"
chmod 755 "$APP/Contents/MacOS/rustyoffice"
"$BIN" --package plist "$V" > "$APP/Contents/Info.plist"
plutil -lint "$APP/Contents/Info.plist"
printf 'APPL????' > "$APP/Contents/PkgInfo"
for id in $("$BIN" --components); do
  S=$T/$id.iconset; mkdir -p "$S"
  for s in 16 32 128 256 512; do
    cp "$PNG/$id-$s.png" "$S/icon_${s}x${s}.png"
    cp "$PNG/$id-$((s * 2)).png" "$S/icon_${s}x${s}@2x.png"
  done
  iconutil -c icns "$S" -o "$APP/Contents/Resources/$id.icns"
done
cp LICENSE THIRD-PARTY-LICENSES.txt crates/render/fonts/LICENSE-* "$APP/Contents/Resources/licenses/"
# Ad hoc signature: Apple Silicon refuses to run unsigned code. It is not a Developer ID,
# so Gatekeeper still asks the first time (see README).
codesign --force --sign - --timestamp=none "$APP"
codesign --verify --strict --verbose=2 "$APP"
ln -s /Applications "$T/dmg/Applications"
cat > "$T/dmg/Read me.txt" <<'TXT'
Drag RustyOffice to Applications.

RustyOffice is not signed by Apple yet, so the first time macOS refuses to open it.
To open it anyway: Control-click RustyOffice in Applications and choose Open, then Open
again. On macOS 15 or later, try to open it once, then go to System Settings > Privacy &
Security and click "Open Anyway". Or, in Terminal:

    xattr -dr com.apple.quarantine /Applications/RustyOffice.app
TXT
D=$OUT/rustyoffice-$V-macos-universal.dmg
# hdiutil sometimes fails with "Resource busy" on build machines: try again.
for i in 1 2 3 4 5; do
  hdiutil create -volname "RustyOffice $V" -srcfolder "$T/dmg" -ov -format UDZO -fs HFS+ "$D" && break
  sleep 5
done
test -s "$D"
ls -l "$OUT"
