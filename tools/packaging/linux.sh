#!/bin/bash
# Builds the Linux packages from a release binary: a portable .tar.gz with its own
# installer, a .deb, an .rpm and an AppImage. None of them changes the default programs:
# the components only appear in "Open with".
# Needs dpkg-dev, rpm and squashfs-tools; the AppImage runtime is downloaded and checked.
# Usage: tools/packaging/linux.sh VERSION ARCH BINARY OUT_DIR   (ARCH: x86_64 or aarch64)
set -euo pipefail
cd "$(dirname "$(realpath "$0")")/../.."
V=${1:?version}; ARCH=${2:?arch}; BIN=$(realpath "${3:?binary}"); OUT=$(realpath -m "${4:?out dir}")
mkdir -p "$OUT"
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
. tools/packaging/tree.sh

# Portable .tar.gz: the tree plus install.sh, which writes desktop files with the real path.
P=$NAME-$V-linux-$ARCH
layout_tree "$T/$P" "" ""
cat > "$T/$P/install.sh" <<'INSTALL'
#!/bin/sh
# Installs RustyOffice into ~/.local (or PREFIX), without root and without changing
# your default applications. Usage: ./install.sh [--prefix DIR] | --uninstall [--prefix DIR]
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
PREFIX=${HOME:?}/.local; QUITAR=
while [ $# -gt 0 ]; do
  case $1 in
    --prefix) PREFIX=${2:?missing directory}; shift 2 ;;
    --uninstall) QUITAR=1; shift ;;
    *) echo "usage: $0 [--prefix DIR] [--uninstall]" >&2; exit 2 ;;
  esac
done
IDS=$("$HERE/bin/rustyoffice" --components)
refrescar() {
  command -v update-desktop-database >/dev/null && update-desktop-database -q "$PREFIX/share/applications" || true
  command -v gtk-update-icon-cache >/dev/null && [ -f "$PREFIX/share/icons/hicolor/index.theme" ] && gtk-update-icon-cache -qtf "$PREFIX/share/icons/hicolor" || true
}
if [ -n "$QUITAR" ]; then
  for id in $IDS; do
    rm -f "$PREFIX/bin/$id" "$PREFIX/share/applications/$id.desktop" "$PREFIX/share/icons/hicolor/scalable/apps/$id.svg"
  done
  # The one there was before the last update.
  rm -f "$PREFIX/bin/rustyoffice.previous"
  rm -rf "$PREFIX/share/doc/rustyoffice" "$PREFIX/share/metainfo/io.github.mixtoko.rustyoffice.metainfo.xml"
  refrescar
  echo "RustyOffice uninstalled from $PREFIX"
  exit
fi
mkdir -p "$PREFIX/bin" "$PREFIX/share/applications" "$PREFIX/share/icons/hicolor/scalable/apps" "$PREFIX/share/metainfo" "$PREFIX/share/doc/rustyoffice"
# To the disk before it takes the place of the other, in case the power goes. Not every sync takes files.
to_disk() { sync "$1" 2>/dev/null || sync || true; }
# What it reads, whole or nothing.
put() { cat > "$1.new"; to_disk "$1.new"; mv -f "$1.new" "$1"; }
cp "$HERE/bin/rustyoffice" "$PREFIX/bin/rustyoffice.new"
to_disk "$PREFIX/bin/rustyoffice.new"
mv -f "$PREFIX/bin/rustyoffice.new" "$PREFIX/bin/rustyoffice"
for id in $IDS; do
  [ "$id" = rustyoffice ] || ln -sfn rustyoffice "$PREFIX/bin/$id"
  cp "$HERE/share/icons/hicolor/scalable/apps/$id.svg" "$PREFIX/share/icons/hicolor/scalable/apps/"
  # Full path: ~/.local/bin is not always in the desktop's PATH.
  "$PREFIX/bin/rustyoffice" --desktop-entry "$id" "$PREFIX/bin/$id" > "$PREFIX/share/applications/$id.desktop"
done
cp "$HERE"/share/metainfo/*.xml "$PREFIX/share/metainfo/"
cp "$HERE"/share/doc/rustyoffice/* "$PREFIX/share/doc/rustyoffice/"
# So that the program knows how it was installed, to look for new versions.
echo tar.gz | put "$PREFIX/share/doc/rustyoffice/installed-from.txt"
refrescar
echo "RustyOffice installed in $PREFIX/bin ($(echo $IDS | tr ' ' ','))"
INSTALL
chmod 755 "$T/$P/install.sh"
tar -C "$T" --owner=0 --group=0 --numeric-owner -czf "$OUT/$P.tar.gz" "$P"

# .deb
case $ARCH in x86_64) DA=amd64; RA=x86_64 ;; aarch64) DA=arm64; RA=aarch64 ;; *) echo "unknown arch $ARCH" >&2; exit 1 ;; esac
D=$T/deb
layout_tree "$D" /usr /usr/bin/
# Debian wants the copyright file under this name.
cp LICENSE "$D/usr/share/doc/$NAME/copyright"
mkdir -p "$T/shlibs/debian" "$D/DEBIAN"
printf 'Source: %s\n\nPackage: %s\nArchitecture: any\n' "$NAME" "$NAME" > "$T/shlibs/debian/control"
DEPENDE=$(cd "$T/shlibs" && dpkg-shlibdeps -O -e "$D/usr/bin/$NAME" 2>/dev/null | sed -n 's/^shlibs:Depends=//p')
# The libraries in Recommends are loaded at run time, for the window only. GStreamer, if it is
# there, plays the videos of a slide show inside their slide.
DV=$(version_tilde "$V")
cat > "$D/DEBIAN/control" <<CONTROL
Package: $NAME
Version: $DV
Architecture: $DA
Maintainer: RustyOffice contributors <https://github.com/mixtoko/rustyoffice>
Installed-Size: $(du -sk "$D/usr" | cut -f1)
Depends: ${DEPENDE:-libc6, libfontconfig1}
Recommends: xdg-utils, xdg-desktop-portal, libwayland-client0, libxkbcommon0, libxkbcommon-x11-0, libx11-xcb1, libxcursor1, libxi6
Suggests: libreoffice-core, gstreamer1.0-plugins-base, gstreamer1.0-plugins-good, gstreamer1.0-libav, speech-dispatcher
Section: editors
Priority: optional
Homepage: https://github.com/mixtoko/rustyoffice
Description: fast, lightweight office suite$(version_mark "$V")
 RustyOffice opens and edits Word, Excel, PowerPoint and OpenDocument files,
 starts in a few dozen milliseconds and uses no CPU while idle. It comes as
 RustyWriter, RustyCalc, RustyImpress, RustyDraw and a launcher.$(version_warning "$V")
CONTROL
dpkg-deb --root-owner-group -Zxz --build "$D" "$OUT/${NAME}_${DV}_$DA.deb" >/dev/null

# .rpm: rpmbuild works out the library requirements from the binary.
R=$T/rpm; mkdir -p "$R"/{BUILD,RPMS,SOURCES,SPECS,SRPMS}
layout_tree "$T/rpmtree" /usr /usr/bin/
cat > "$R/SPECS/$NAME.spec" <<SPEC
Name: $NAME
Version: $(version_number "$V")
Release: $(version_rpm_release "$V")
Summary: Fast, lightweight office suite$(version_mark "$V")
License: MPL-2.0 AND OFL-1.1
URL: https://github.com/mixtoko/rustyoffice
Recommends: xdg-utils
# Loaded at run time for the window, so rpmbuild does not see them.
Recommends: libwayland-client.so.0()(64bit) libxkbcommon.so.0()(64bit) libxkbcommon-x11.so.0()(64bit)
Recommends: libX11-xcb.so.1()(64bit) libXcursor.so.1()(64bit) libXi.so.6()(64bit)
# Videos inside the slides of a show, if it is there.
Suggests: gstreamer1-plugins-base gstreamer1-plugins-good gstreamer1-plugin-libav speech-dispatcher
%description
RustyOffice opens and edits Word, Excel, PowerPoint and OpenDocument files, starts in a
few dozen milliseconds and uses no CPU while idle. It comes as RustyWriter, RustyCalc,
RustyImpress, RustyDraw and a launcher.$(version_warning "$V")
%install
cp -a $T/rpmtree/. %{buildroot}/
%files
/usr/bin/*
/usr/share/applications/*.desktop
/usr/share/icons/hicolor/scalable/apps/*.svg
/usr/share/metainfo/*.xml
%doc /usr/share/doc/$NAME
SPEC
rpmbuild -bb --quiet --target "$RA" --define "_topdir $R" --define "_build_id_links none" "$R/SPECS/$NAME.spec" >/dev/null
cp "$R"/RPMS/*/*.rpm "$OUT/"

# AppImage: the static type 2 runtime (no FUSE 2 needed) followed by a SquashFS image.
A=$T/AppDir
layout_tree "$A" /usr /usr/bin/
cat > "$A/AppRun" <<'APPRUN'
#!/bin/sh
# Called through a link named after a component (rustywriter…), open that component.
HERE=$(dirname "$(readlink -f "$0")")
n=$(basename "${ARGV0:-rustyoffice}"); n=${n%%.AppImage}; n=${n%%-*}
# A server for agents (--mcp) says so in the first place, and has no component.
[ "${1-}" = --mcp ] || case $n in rustywriter|rustycalc|rustyimpress|rustydraw) set -- --component "$n" "$@" ;; esac
# Not every way of running it says so, and the program looks at it to know that it is an AppImage.
export APPDIR="$HERE"
exec "$HERE/usr/bin/rustyoffice" "$@"
APPRUN
chmod 755 "$A/AppRun"
sed 's|^Exec=[^ ]*|Exec=rustyoffice|' "$A/usr/share/applications/$NAME.desktop" > "$A/$NAME.desktop"
cp "install/$NAME.svg" "$A/$NAME.svg"; ln -s "$NAME.svg" "$A/.DirIcon"
case $ARCH in
  x86_64) SUMA=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d ;;
  aarch64) SUMA=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444 ;;
esac
curl -fsSL --retry 3 -o "$T/runtime" "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-$ARCH"
echo "$SUMA  $T/runtime" | sha256sum -c --quiet
mksquashfs "$A" "$T/app.squashfs" -root-owned -noappend -comp zstd -quiet >/dev/null
cat "$T/runtime" "$T/app.squashfs" > "$OUT/RustyOffice-$V-$ARCH.AppImage"
chmod 755 "$OUT/RustyOffice-$V-$ARCH.AppImage"
ls -l "$OUT"
