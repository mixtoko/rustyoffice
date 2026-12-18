#!/bin/bash
# Renders the SVG icons in instalacion/ to PNG (every size macOS and Windows want)
# and to one .ico per component. Needs rsvg-convert and ImageMagick.
# Usage: herramientas/paquetes/iconos.sh OUT_DIR
set -euo pipefail
cd "$(dirname "$(realpath "$0")")/../.."
OUT=$(realpath -m "${1:?usage: iconos.sh OUT_DIR}")
mkdir -p "$OUT/png" "$OUT/ico"
MAGICK=$(command -v magick || command -v convert)
for svg in instalacion/*.svg; do
  id=$(basename "$svg" .svg)
  for s in 16 24 32 48 64 128 256 512 1024; do
    rsvg-convert -w "$s" -h "$s" "$svg" -o "$OUT/png/$id-$s.png"
  done
  "$MAGICK" "$OUT/png/$id-"{16,24,32,48,64,128,256}.png "$OUT/ico/$id.ico"
done
ls "$OUT/ico"
