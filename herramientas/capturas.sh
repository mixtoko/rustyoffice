#!/bin/bash
# Takes the README screenshots into docs/images, without opening any window: every one is
# drawn by `rustyoffice --captura` from the sample documents (herramientas/muestras.py).
# Usage: herramientas/capturas.sh [BINARY]   (target/release/rustyoffice by default)
# Needs python3 with Pillow for the montages (herramientas/montaje.py) and rsvg-convert
# for the logo. English spelling: set DICCIONARIO_EN to a folder with en_US.aff and
# en_US.dic, or /usr/share/hunspell is used; without one there are no red underlines.
# COMPARACION=results.md (the output of comparar_libreoffice.py) also redraws performance.png.
set -euo pipefail
cd "$(dirname "$(realpath "$0")")/.."
B=$(realpath "${1:-target/release/rustyoffice}")
OUT=docs/images
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
mkdir -p "$OUT" "$T/home/Documents" "$T/config/rustyoffice" "$T/state/rustyoffice" "$T/dic"

# Sample documents, with the pivot table added by RustyCalc's engine.
python3 -I herramientas/muestras.py "$T/home/Documents" >/dev/null
cargo run --release -q -j"${JOBS:-4}" --example muestra_dinamica -p hoja -- "$T/home/Documents/budget.xlsx"

# A throwaway profile: English, a made-up author, the samples as recent files.
printf 'idioma=en-US\nnombre=Maya Chen\nunidades=cm\n' > "$T/config/rustyoffice/ajustes"
ahora=$(date +%s)
for f in "report.docx 600" "budget.xlsx 3600" "pitch.pptx 7200" "flowchart.odg 90000"; do
  set -- $f; printf '%s\t%s\n' $((ahora - $2)) "$T/home/Documents/$1"
done > "$T/state/rustyoffice/recientes"
D=${DICCIONARIO_EN:-/usr/share/hunspell}
for x in aff dic; do [ -f "$D/en_US.$x" ] && cp "$D/en_US.$x" "$T/dic/"; done

cap() {
  env -u WAYLAND_DISPLAY -u DISPLAY HOME="$T/home" RUSTYOFFICE_LANG=en LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 \
    OFICINA_DICCIONARIOS="$T/dic" XDG_CONFIG_HOME="$T/config" XDG_STATE_HOME="$T/state" XDG_CACHE_HOME="$T/cache" \
    XDG_DATA_HOME="$T/data" timeout 60 "$B" --captura "$@" >/dev/null
}
DOC=$T/home/Documents
TAM=(--tam 1600x1000)
for tema in "" --oscuro; do
  s=${tema:+-dark}
  cap - "$OUT/launcher$s.png" --componente rustyoffice --tam 1520x960 --escala 2 $tema
  # A click in the text, so the toolbar shows the paragraph's style and font.
  cap "$DOC/report.docx" "$OUT/writer$s.png" --componente rustywriter "${TAM[@]}" --guion 'c:600,359' $tema
  cap "$DOC/budget.xlsx" "$OUT/calc$s.png" --componente rustycalc "${TAM[@]}" --guion 'c:160,330' $tema
  cap "$DOC/pitch.pptx" "$OUT/impress$s.png" --componente rustyimpress "${TAM[@]}" $tema
  cap "$DOC/flowchart.odg" "$OUT/draw$s.png" --componente rustydraw "${TAM[@]}" $tema
done
# Double-click on the first equation opens the equation editor.
cap "$DOC/report.docx" "$OUT/writer-equation.png" --componente rustywriter "${TAM[@]}" --baja 1000 --guion 'd:680,630'
# Data > Conditional Formatting.
cap "$DOC/budget.xlsx" "$OUT/calc-conditional.png" --componente rustycalc "${TAM[@]}" --guion 'c:430,330|c:295,51|c:350,109'
# Data > Pivot Table on the Orders sheet: Channel as filter, Region in columns, Product in rows, Revenue summed.
cap "$DOC/budget.xlsx" "$OUT/calc-pivot.png" --componente rustycalc "${TAM[@]}" --hoja 2 \
  --guion 'c:60,180|c:295,51|c:316,344|c:510,291|k:3|c:510,269|k:2|c:510,357|k:4|c:510,313|k:1'
# Presenter console: start the show, go to slide 3, switch to the console (C).
cap "$DOC/pitch.pptx" "$OUT/impress-presenter.png" --componente rustyimpress "${TAM[@]}" --guion 'k:F5|k:Der|k:Der|k:c'

python3 -I herramientas/montaje.py "$OUT" ${COMPARACION:+--chart "$COMPARACION"}
du -ch "$OUT"/*.png | tail -1
