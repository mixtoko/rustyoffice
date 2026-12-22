#!/bin/sh
# Builds the Alpine Linux package. The other Linux packages need glibc, so this one compiles the
# program against musl, in the official Rust image for the oldest supported Alpine, and packages it
# with abuild. The package is signed with a key made for the build and thrown away: it installs
# with `apk add --allow-untrusted`.
# Usage: tools/packaging/alpine.sh VERSION OUT_DIR   (needs Docker; builds for this machine)
#   CARGO_TARGET_DIR, if set, is kept between runs.
set -eu
# Alpine 3.22, by digest (multi-arch); the tag is only for the reader.
IMAGE=rust:1-alpine3.22@sha256:f7a4adc938a20534620b9dc4f109444e28f0f2e23e2ceb913411eeeb94f3e732

if [ "${1:-}" != --inside ]; then
  cd "$(dirname "$(realpath "$0")")/../.."
  V=${1:?version}; mkdir -p "${2:?out dir}"; OUT=$(realpath "$2")
  [ -z "${CARGO_TARGET_DIR:-}" ] || { mkdir -p "$CARGO_TARGET_DIR"; set -- -v "$(realpath "$CARGO_TARGET_DIR"):/target"; }
  [ -n "${CARGO_TARGET_DIR:-}" ] || set --
  exec docker run --rm --pull=missing "$@" -v "$PWD:/src:ro" -v "$OUT:/out" -e V="$V" -e OWNER="$(id -u):$(id -g)" \
    -e CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-}" "$IMAGE" /src/tools/packaging/alpine.sh --inside
fi

[ -n "$CARGO_BUILD_JOBS" ] || unset CARGO_BUILD_JOBS
apk add --no-cache -q build-base pkgconf fontconfig-dev wayland-dev libxkbcommon-dev abuild
cd /src
# Linked to the system's musl: a static program could not load the window libraries.
RUSTYOFFICE_VERSION=$V CARGO_TARGET_DIR=/target RUSTFLAGS="-C target-feature=-crt-static" cargo build --release --locked -p rustyoffice
BIN=/target/release/rustyoffice; T=$(mktemp -d)
. tools/packaging/tree.sh
layout_tree "$T/tree" /usr /usr/bin/

# apk versions: 0.2.0-alpha.1 is 0.2.0_alpha1, and a development build comes before all of them.
N=${V%%-*}; S=; [ "$V" = "$N" ] || S=${V#*-}
case $S in
  '') PV=$N ;;
  alpha*|beta*|rc*) PV=${N}_$(echo "$S" | cut -d- -f1 | tr -d .) ;;
  *) PV=${N}_alpha0 ;;
esac
case $PV in *_*dev*) PV=${N}_alpha0 ;; esac
mkdir -p "$T/build" "$T/packages"
cat > "$T/build/APKBUILD" <<APK
# Maintainer: RustyOffice contributors <mixtoko@users.noreply.github.com>
pkgname=$NAME
pkgver=$PV
pkgrel=0
pkgdesc="Fast, lightweight office suite (alpha)"
url="https://github.com/mixtoko/rustyoffice"
arch="x86_64 aarch64"
license="MPL-2.0 AND OFL-1.1"
# Loaded at run time for the window, so abuild does not see them.
depends="libxkbcommon libxkbcommon-x11 wayland-libs-client libx11 libxcursor libxi"
# Already a stripped release build, tested before packaging.
options="!check !strip"
package() { mkdir -p "\$pkgdir"; cp -a "$T/tree/." "\$pkgdir/"; }
APK
cd "$T/build"
abuild-keygen -a -n >/dev/null 2>&1
cp /root/.abuild/*.pub /etc/apk/keys/
REPODEST=$T/packages abuild -F -d
F=$(ls "$T"/packages/*/*/"$NAME"-*.apk)
tar -xzOf "$F" .PKGINFO 2>/dev/null
cp "$F" "/out/$NAME-$V-alpine-$(uname -m).apk"
chown "$OWNER" /out/*.apk
ls -l /out/*.apk
