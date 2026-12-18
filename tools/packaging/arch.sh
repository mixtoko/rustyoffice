#!/bin/bash
# Builds the Arch Linux packages (rustyoffice-bin-*.pkg.tar.zst) from the portable
# .tar.gz files, with makepkg in the official archlinux container and the PKGBUILD that
# manifiestos.sh writes. The package only repackages the release binary, so both
# architectures are built here without running it.
# Usage: herramientas/paquetes/arch.sh VERSION DIST_DIR OUT_DIR   (needs Docker)
#   DIST_DIR holds rustyoffice-VERSION-linux-{x86_64,aarch64}.tar.gz (either or both).
set -euo pipefail
cd "$(dirname "$(realpath "$0")")/../.."
V=${1:?version}; D=$(realpath "${2:?dist dir}"); OUT=$(realpath -m "${3:?out dir}")
mkdir -p "$OUT"
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
herramientas/paquetes/manifiestos.sh "$V" "$D" "$T/m" --local >/dev/null
B=$T/m/aur
ARCHES=
for a in x86_64 aarch64; do
  f=rustyoffice-$V-linux-$a.tar.gz
  [ -e "$D/$f" ] && cp "$D/$f" "$B/" && ARCHES+=" $a"
done
[ -n "$ARCHES" ] || { echo "no Linux .tar.gz for $V in $D" >&2; exit 1; }
cat "$B/PKGBUILD"
chmod -R a+rwX "$T"
docker run --rm --pull=missing -v "$B:/build" -v "$OUT:/out" -e ARCHES="$ARCHES" -e OWNER="$(id -u):$(id -g)" \
  archlinux:latest bash -euo pipefail -c '
pacman -Sy --noconfirm --needed fakeroot >/dev/null
useradd -m builder
mkdir -p /tmp/pkgs && chown builder /tmp/pkgs
for a in $ARCHES; do
  # makepkg builds for the CARCH of its configuration.
  sed -e "s/^CARCH=.*/CARCH=\"$a\"/" -e "s/^CHOST=.*/CHOST=\"$a-pc-linux-gnu\"/" /etc/makepkg.conf > /tmp/makepkg-$a.conf
  su builder -c "cd /build && PKGDEST=/tmp/pkgs makepkg --config /tmp/makepkg-$a.conf --nodeps --clean --cleanbuild --noconfirm"
done
cp /tmp/pkgs/*.pkg.tar.zst /out/
chown "$OWNER" /out/*.pkg.tar.zst
for p in /out/*.pkg.tar.zst; do echo "== $p"; pacman -Qip "$p" | sed -n "/^Name/p;/^Version/p;/^Architecture/p;/^Depends On/p;/^Installed Size/p"; done
'
ls -l "$OUT"/*.pkg.tar.zst
