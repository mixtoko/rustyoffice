#!/bin/bash
# Builds the Snap package from the portable .tar.gz with snapcraft, in Canonical's snapcraft
# image, using the snapcraft.yaml that manifests.sh writes. It is not sent to the store: it
# installs with `snap install --dangerous`.
# Usage: tools/packaging/snap.sh VERSION ARCH DIST_DIR OUT_DIR
#   (needs Docker). ARCH must be this machine's: x86_64 or aarch64.
set -euo pipefail
cd "$(dirname "$(realpath "$0")")/../.."
V=${1:?version}; ARCH=${2:?arch}; D=$(realpath "${3:?dist dir}"); OUT=$(realpath -m "${4:?out dir}")
# snapcraft 8 on core24, by digest (multi-arch); the tag is only for the reader.
IMAGE=ghcr.io/canonical/snapcraft:8_core24@sha256:f51fc5081f844bece0bb69d7b19a9c543f4666685da630dd9f9f7d0fb74e08f5
[ "$(uname -m)" = "$ARCH" ] || { echo "snap.sh builds for this machine only ($(uname -m)), not $ARCH" >&2; exit 1; }
mkdir -p "$OUT"
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
tools/packaging/manifests.sh "$V" "$D" "$T/m" --local >/dev/null
M=$T/m/snap
cp "$D/rustyoffice-$V-linux-$ARCH.tar.gz" "$M/"
cat "$M/snapcraft.yaml"
# The build runs as root on a copy, so nothing owned by root is left in the temporary directory.
docker run --rm --pull=missing --entrypoint /bin/bash -v "$M:/manifest:ro" -v "$OUT:/out" \
  -e NAME="rustyoffice-$V-linux-$ARCH.snap" -e OWNER="$(id -u):$(id -g)" "$IMAGE" -euo pipefail -c '
# The image keeps craftctl, which the build steps call, out of the PATH.
export PATH="$PATH:/usr/libexec/snapcraft"
cp -r /manifest /build && cd /build
apt-get update -q >/dev/null
snapcraft pack --destructive-mode --output "/out/$NAME"
chown "$OWNER" "/out/$NAME"
'
ls -l "$OUT"/*.snap
