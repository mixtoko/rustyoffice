#!/bin/bash
# Installs the Linux packages in a clean container of a distribution and runs the smoke
# test (smoke.sh) on each: first the distribution's own format (.deb, .rpm, .apk or the Arch
# package) on a bare system, so its dependencies are proven to be enough; then the
# portable .tar.gz with its install.sh, and the AppImage without FUSE (both need glibc, so
# not on Alpine). With PREVIOUS_DIR, the package of an earlier version is installed too and
# this one over it, with the files of a user in between.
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
    ${PREVIOUS_DIR:+-e PREVIOUS_DIR=/previous -v "$(realpath "$PREVIOUS_DIR"):/previous:ro"} \
    -v "$REPO:/src:ro" -v "$DIST:/dist:ro" -v "$SAMPLES:/samples:ro" \
    "$IMG" sh -c '[ ! -e /etc/alpine-release ] || apk add -q bash; exec bash /src/tools/packaging/install-test.sh /dist /samples'
fi

DIST=${1:?dist dir}; SAMPLES=${2:?samples dir}
SMOKE=$HERE/smoke.sh
step() { echo "::group::$*"; }
end() { echo "::endgroup::"; }
fail() { echo "INSTALL TEST FAIL: $*" >&2; exit 1; }
# The single file matching a pattern in DIST, or in another folder.
one() {
  local dir=${2:-$DIST}
  # shellcheck disable=SC2206 # the pattern is meant to glob
  local m=("$dir"/$1)
  [ ${#m[@]} -eq 1 ] && [ -e "${m[0]}" ] || fail "expected one $1 in $dir, found: ${m[*]}"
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
getconf GNU_LIBC_VERSION 2>/dev/null || true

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
    exe=$(sed -n '/^Exec=/{s/^Exec="\{0,1\}\([^" ]*\)"\{0,1\}.*/\1/p;q;}' "$f")
    case $exe in /*) [ -x "$exe" ] || fail "$f runs $exe, which is not there" ;; esac
    n=$((n + 1))
  done
  [ "$n" -eq 5 ] || fail "expected 5 desktop files in $dir, found $n"
  echo "ok 5 desktop files"
}

# The version of a package file, the one installed, and whether A is older than B for the package manager.
file_version() {
  case $FAMILY in
    deb) dpkg-deb -f "$1" Version ;;
    dnf|zypper) rpm -qp --nosignature --qf '%{VERSION}-%{RELEASE}' "$1" ;;
    pacman) pacman -Qp "$1" | cut -d' ' -f2 ;;
    apk) { tar -xzOf "$1" .PKGINFO 2>/dev/null || true; } | sed -n 's/^pkgver = //p' ;;
  esac
}
installed_version() {
  case $FAMILY in
    deb) dpkg-query -W -f '${Version}' "$NAME" ;;
    dnf|zypper) rpm -q --qf '%{VERSION}-%{RELEASE}' "$NAME" ;;
    pacman) pacman -Q "$NAME" | cut -d' ' -f2 ;;
    apk) apk info -v 2>/dev/null | sed -n "s/^$NAME-\([0-9]\)/\1/p" ;;
  esac
}
older() {
  case $FAMILY in
    deb) dpkg --compare-versions "$1" lt "$2" ;;
    dnf|zypper) [ "$(rpm --eval "%{lua:print(rpm.vercmp('$1', '$2'))}")" = -1 ] ;;
    pacman) [ "$(vercmp "$1" "$2")" -lt 0 ] ;;
    apk) [ "$(apk version -t "$1" "$2")" = "<" ] ;;
  esac
}
# Nothing of the package is left in the system.
nothing_left() {
  local left
  # Not with find, that the images of openSUSE do not have.
  left=$(shopt -s globstar nullglob dotglob; for f in /usr/**/*rusty* /etc/**/*rusty* /opt/**/*rusty*; do
    case $f in /usr/src/*) ;; *) echo "$f" ;; esac; done)
  [ -z "$left" ] || fail "removing the package left: $left"
  echo "ok nothing left"
}
# The program knows how it was installed, which decides how it says that a new version is put.
installed() {  # KIND PROGRAM...
  local want=$1 is; shift
  is=$("$@" --package installed)
  [ "$is" = "$want" ] || fail "$* was installed by $want, and it says $is"
  echo "ok it knows that it comes from $want"
}
# The package of an earlier version, and this one over it.
upgrade() {  # OLD_FILE NEW_FILE
  local before now
  before=$(file_version "$1"); now=$(file_version "$2")
  if ! older "$before" "$now"; then
    # A build of a release branch goes before the pre-releases that it already had.
    case ${EXPECT_VERSION:-} in *-dev.*) echo "Not tried: $now is a development build older than $before"; return ;; esac
    fail "for the package manager $now is not newer than $before"
  fi
  cp "$1" "$2" /tmp/
  pm_install "/tmp/$(basename "$1")"
  [ "$(installed_version)" = "$before" ] || fail "expected version $before, found $(installed_version)"
  rustyoffice --version
  # What a user has, which no package may touch.
  local home=$HOME/.config/rustyoffice sums
  mkdir -p "$home"
  printf 'oscuro\naviso_donar=no\n' > "$home/tema"
  printf '# RustyOffice settings\nfuente=Liberation Serif\nnombre=Ana\n' > "$home/ajustes"
  printf 'mixtoko\n' > "$home/dictionary.txt"
  sums=$(sha256sum "$home"/*)
  pm_install "/tmp/$(basename "$2")"
  [ "$(installed_version)" = "$now" ] || fail "expected version $now after the upgrade, found $(installed_version)"
  "$SMOKE" "$SAMPLES" /tmp/smoke-upgrade rustyoffice
  desktop_files /usr/share/applications
  pm_remove "$NAME"
  nothing_left
  [ "$(sha256sum "$home"/*)" = "$sums" ] || fail "the files of the user are not as they were"
  echo "ok from $before to $now"
}

case $FAMILY in
  deb) apt-get update -q >/dev/null ;;
  pacman) pacman -Sy --noconfirm >/dev/null ;;
esac

case $FAMILY in
  deb) FILES="rustyoffice_*_$DEB.deb"; NAME=rustyoffice ;;
  dnf|zypper) FILES="rustyoffice-*.$ARCH.rpm"; NAME=rustyoffice ;;
  pacman) FILES="rustyoffice-bin-*-$ARCH.pkg.tar.zst"; NAME=rustyoffice-bin ;;
  apk) FILES="rustyoffice-*-alpine-$ARCH.apk"; NAME=rustyoffice ;;
esac
PKG=$(one "$FILES")

step "Order of the versions"
"$HERE/version-test.sh"
end

step "Install $(basename "$PKG")"
cp "$PKG" /tmp/ && pm_install "/tmp/$(basename "$PKG")"
libraries /usr/bin/rustyoffice
desktop_files /usr/share/applications
[ -s /usr/share/metainfo/io.github.mixtoko.rustyoffice.metainfo.xml ] || fail "no AppStream file"
"$SMOKE" "$SAMPLES" /tmp/smoke-native rustyoffice
installed "$FAMILY" rustyoffice
# The component links open their component.
"$SMOKE" "$SAMPLES" /tmp/smoke-link rustywriter >/dev/null
pm_remove "$NAME"
nothing_left
end

if [ -n "${PREVIOUS_DIR:-}" ]; then
  OLD=$(one "$FILES" "$PREVIOUS_DIR")
  step "Upgrade from $(basename "$OLD")"
  upgrade "$OLD" "$PKG"
  end
fi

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
installed unknown "$(dirname "$INSTALL")/bin/rustyoffice"
"$INSTALL" --prefix /opt/rustyoffice
installed tar.gz /opt/rustyoffice/bin/rustyoffice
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
installed appimage /tmp/app.AppImage --appimage-extract-and-run
# An update gives it a folder of its own to unpack in: nothing of it may go to /tmp, where others write.
rm -rf /tmp/appimage_extracted_* && mkdir -m 700 /tmp/own-folder
NO_CLEANUP=1 TMPDIR=/tmp/own-folder /tmp/app.AppImage --appimage-extract-and-run --version
[ -x "$(echo /tmp/own-folder/appimage_extracted_*)/AppRun" ] || fail "the AppImage did not unpack in TMPDIR"
[ -z "$(ls -d /tmp/appimage_extracted_* 2>/dev/null)" ] || fail "the AppImage unpacked in /tmp although TMPDIR is another"
TMPDIR=/tmp/own-folder /tmp/app.AppImage --appimage-extract-and-run --version
[ -z "$(ls -A /tmp/own-folder)" ] || fail "the AppImage left something in TMPDIR"
rm -rf /tmp/own-folder
end

echo
echo "INSTALL TEST OK: $PRETTY_NAME ($ARCH)"
