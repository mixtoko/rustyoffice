#!/bin/bash
# Builds a Flatpak bundle (.flatpak) from the portable .tar.gz with flatpak-builder,
# inside the official Fedora container, using the manifest that manifiestos.sh writes
# (runtime org.freedesktop.Platform from Flathub). With SAMPLES_DIR, it then installs the
# bundle in the same container and runs the smoke test through `flatpak run`.
# Usage: herramientas/paquetes/flatpak.sh VERSION ARCH DIST_DIR OUT_DIR [SAMPLES_DIR]
#   (needs Docker; the container runs privileged because flatpak-builder sandboxes the
#   build with bubblewrap). ARCH must be this machine's: x86_64 or aarch64.
set -euo pipefail
cd "$(dirname "$(realpath "$0")")/../.."
V=${1:?version}; ARCH=${2:?arch}; D=$(realpath "${3:?dist dir}"); OUT=$(realpath -m "${4:?out dir}")
SAMPLES=${5:+$(realpath "$5")}
[ "$(uname -m)" = "$ARCH" ] || { echo "flatpak.sh builds for this machine only ($(uname -m)), not $ARCH" >&2; exit 1; }
mkdir -p "$OUT"
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
herramientas/paquetes/manifiestos.sh "$V" "$D" "$T/m" --local >/dev/null
M=$T/m/flatpak
cp "$D/rustyoffice-$V-linux-$ARCH.tar.gz" "$M/"
cat "$M/io.github.mixtoko.rustyoffice.yml"
chmod -R a+rwX "$T"
docker run --rm --pull=missing --privileged -v "$M:/manifest" -v "$OUT:/out" -v "$PWD:/src:ro" \
  ${SAMPLES:+-v "$SAMPLES:/samples:ro"} -e V="$V" -e ARCH="$ARCH" -e OWNER="$(id -u):$(id -g)" \
  -e EXPECT_VERSION="${EXPECT_VERSION:-}" fedora:latest bash -euo pipefail -c '
APP=io.github.mixtoko.rustyoffice
REMOTE=https://dl.flathub.org/repo/flathub.flatpakrepo
B=/out/rustyoffice-$V-linux-$ARCH.flatpak
dnf install -y -q --setopt=install_weak_deps=False flatpak flatpak-builder >/dev/null
flatpak remote-add --if-not-exists flathub "$REMOTE"
# The runtime and SDK the manifest names, without the GL drivers: nothing here draws on a GPU.
RV=$(sed -n "s/^runtime-version: *.\([0-9.]*\).*/\1/p" /manifest/$APP.yml)
flatpak install -y --noninteractive --no-related flathub "org.freedesktop.Platform//$RV" "org.freedesktop.Sdk//$RV"
# No FUSE in a container: build without rofiles-fuse.
flatpak-builder --disable-rofiles-fuse --repo=/tmp/repo --force-clean /tmp/build /manifest/$APP.yml
flatpak build-bundle --runtime-repo="$REMOTE" /tmp/repo "$B" "$APP"
chown "$OWNER" "$B"
ls -l "$B"
[ -d /samples ] || exit 0
echo "::group::Install $(basename "$B") and run it"
flatpak install -y --noninteractive --no-related "$B"
flatpak info "$APP"
n=$(ls /var/lib/flatpak/exports/share/applications/ | grep -c "^$APP.*\.desktop$")
[ "$n" -eq 5 ] || { echo "expected 5 exported desktop files, found $n" >&2; ls -l /var/lib/flatpak/exports/share/applications/; exit 1; }
ls /var/lib/flatpak/exports/share/icons/hicolor/scalable/apps/
# The sandbox sees the home directory (--filesystem=home), so the documents go there.
cp -r /samples "$HOME/samples"
/src/herramientas/paquetes/smoke.sh "$HOME/samples" "$HOME/smoke" flatpak run --command=rustyoffice "$APP"
flatpak uninstall -y --noninteractive "$APP"
echo "::endgroup::"
echo "FLATPAK TEST OK"
'
