#!/bin/bash
# Installs the Linux packages in a clean container of a distribution and runs the smoke
# test (smoke.sh) on each: first the distribution's own format (.deb, .rpm, .apk or the Arch
# package) on a bare system, so its dependencies are proven to be enough; then the
# portable .tar.gz with its install.sh, and the AppImage without FUSE (both need glibc, so
# not on Alpine).
# Usage, on the host:  tools/packaging/install-test.sh --docker IMAGE DIST_DIR SAMPLES_DIR
#   inside the container (as root): install-test.sh DIST_DIR SAMPLES_DIR
#   DIST_DIR holds the packages of this machine's architecture; SAMPLES_DIR the documents
#   from tools/samples.py. EXPECT_VERSION is passed on to smoke.sh.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)

if [ "${1:-}" = --docker ]; then
  IMG=${2:?image}; DIST=$(realpath "${3:?dist dir}"); SAMPLES=$(realpath "${4:?samples dir}")
  REPO=$(cd "$HERE/../.." && pwd)
  exec docker run --rm --pull=missing -e EXPECT_VERSION="${EXPECT_VERSION:-}" \
    -v "$REPO:/src:ro" -v "$DIST:/dist:ro" -v "$SAMPLES:/samples:ro" \
    "$IMG" sh -c '[ ! -e /etc/alpine-release ] || apk add -q bash; exec bash /src/tools/packaging/install-test.sh /dist /samples'
fi

DIST=${1:?dist dir}; SAMPLES=${2:?samples dir}
SMOKE=$HERE/smoke.sh
step() { echo "::group::$*"; }
end() { echo "::endgroup::"; }
fail() { echo "INSTALL TEST FAIL: $*" >&2; exit 1; }
# The single file matching a pattern in DIST.
one() {
  # shellcheck disable=SC2206 # the pattern is meant to glob
  local m=("$DIST"/$1)
  [ ${#m[@]} -eq 1 ] && [ -e "${m[0]}" ] || fail "expected one $1 in $DIST, found: ${m[*]}"
  echo "${m[0]}"
}

. /etc/os-release
ARCH=$(uname -m)
case $ARCH in
  x86_64) DEB=amd64 ;;
  aarch64) DEB=arm64 ;;
  *) fail "unsupported architecture $ARCH" ;;
esac
FAMILY=
for id in $ID ${ID_LIKE:-}; do
  case $id in
    debian|ubuntu) FAMILY=deb; break ;;
    fedora|rhel) FAMILY=dnf; break ;;
    suse|opensuse*) FAMILY=zypper; break ;;
    arch) FAMILY=pacman; break ;;
    alpine) FAMILY=apk; break ;;
  esac
done
[ -n "$FAMILY" ] || fail "unknown distribution $ID"
echo "Distribution: $PRETTY_NAME ($ARCH, $FAMILY)"
command -v getconf >/dev/null && echo "C library: $(getconf GNU_LIBC_VERSION)"

pm_install() {  # files or package names, without weak dependencies
  case $FAMILY in
    deb) DEBIAN_FRONTEND=noninteractive apt-get install -y -q --no-install-recommends "$@" ;;
    dnf) dnf install -y -q --setopt=install_weak_deps=False --nogpgcheck "$@" ;;
    zypper) zypper -n -q install --no-recommends --allow-unsigned-rpm "$@" ;;
    pacman) pacman -U --noconfirm --needed "$@" ;;
    apk) apk add -q --allow-untrusted "$@" ;;
  esac
}
pm_remove() {
  case $FAMILY in
    deb) DEBIAN_FRONTEND=noninteractive apt-get remove -y -q "$@" ;;
    dnf) dnf remove -y -q "$@" ;;
    zypper) zypper -n -q remove "$@" ;;
    pacman) pacman -R --noconfirm "$@" ;;
    apk) apk del -q "$@" ;;
  esac
}
# What desktops already have and the portable formats rely on.
pm_desktop_base() {
  case $FAMILY in
    deb) pm_install libfontconfig1 ;;
    dnf) pm_install fontconfig ;;
    zypper) pm_install fontconfig ;;
    pacman) pacman -S --noconfirm --needed fontconfig ;;
  esac
}
# Every library the binary needs must resolve: the dynamic loader lists them without
# running the program (what ldd does, also where ldd is not installed).
libraries() {
  local out
  # musl's loader does it when called as ldd.
  if [ "$FAMILY" = apk ]; then out=$(ldd "$1" 2>&1); else out=$(LD_TRACE_LOADED_OBJECTS=1 "$1"); fi || fail "the loader could not list the libraries of $1"
  echo "$out"
  ! grep -qE 'not found|Error loading' <<<"$out" || fail "$1 needs libraries this system does not have"
}
# The desktop files point at programs that exist.
desktop_files() {
  local dir=$1 n=0 f exe
  for f in "$dir"/rusty*.desktop; do
    exe=$(sed -n 's/^Exec="\{0,1\}\([^" ]*\)"\{0,1\}.*/\1/p' "$f" | head -1)
    case $exe in /*) [ -x "$exe" ] || fail "$f runs $exe, which is not there" ;; esac
    n=$((n + 1))
  done
  [ "$n" -eq 5 ] || fail "expected 5 desktop files in $dir, found $n"
  echo "ok 5 desktop files"
}

case $FAMILY in
  deb) apt-get update -q >/dev/null ;;
  pacman) pacman -Sy --noconfirm >/dev/null ;;
esac

case $FAMILY in
  deb) PKG=$(one "rustyoffice_*_$DEB.deb"); NAME=rustyoffice ;;
  dnf|zypper) PKG=$(one "rustyoffice-*.$ARCH.rpm"); NAME=rustyoffice ;;
  pacman) PKG=$(one "rustyoffice-bin-*-$ARCH.pkg.tar.zst"); NAME=rustyoffice-bin ;;
  apk) PKG=$(one "rustyoffice-*-alpine-$ARCH.apk"); NAME=rustyoffice ;;
esac
step "Install $(basename "$PKG")"
cp "$PKG" /tmp/ && pm_install "/tmp/$(basename "$PKG")"
libraries /usr/bin/rustyoffice
desktop_files /usr/share/applications
[ -s /usr/share/metainfo/io.github.mixtoko.rustyoffice.metainfo.xml ] || fail "no AppStream file"
"$SMOKE" "$SAMPLES" /tmp/smoke-native rustyoffice
# The component links open their component.
"$SMOKE" "$SAMPLES" /tmp/smoke-link rustywriter >/dev/null
pm_remove "$NAME"
[ ! -e /usr/bin/rustyoffice ] && [ ! -e /usr/bin/rustywriter ] || fail "removing the package left the programs behind"
end

if [ "$FAMILY" = apk ]; then
  echo "INSTALL TEST OK: $PRETTY_NAME ($ARCH)"
  exit
fi

TAR=$(one "rustyoffice-*-linux-$ARCH.tar.gz")
step "Portable $(basename "$TAR")"
pm_desktop_base >/dev/null
T=$(mktemp -d)
tar -C "$T" -xzf "$TAR"
INSTALL=$(echo "$T"/rustyoffice-*/install.sh)
"$INSTALL" --prefix /opt/rustyoffice
libraries /opt/rustyoffice/bin/rustyoffice
desktop_files /opt/rustyoffice/share/applications
"$SMOKE" "$SAMPLES" /tmp/smoke-tar /opt/rustyoffice/bin/rustyoffice
"$INSTALL" --prefix /opt/rustyoffice --uninstall
[ ! -e /opt/rustyoffice/bin/rustyoffice ] || fail "install.sh --uninstall left the program behind"
end

APP=$(one "RustyOffice-*-$ARCH.AppImage")
step "$(basename "$APP") (no FUSE)"
cp "$APP" /tmp/app.AppImage && chmod +x /tmp/app.AppImage
(cd /tmp && "$SMOKE" "$SAMPLES" /tmp/smoke-appimage /tmp/app.AppImage --appimage-extract-and-run)
end

echo
echo "INSTALL TEST OK: $PRETTY_NAME ($ARCH)"
