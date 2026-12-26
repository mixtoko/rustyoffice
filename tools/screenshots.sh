#!/bin/bash
# Takes the README screenshots into docs/images, without opening any window: every one is
# drawn by `rustyoffice --screenshot` from the sample documents (tools/samples.py).
# Usage: tools/screenshots.sh [BINARY]   (target/release/rustyoffice by default)
# Needs python3 with Pillow for the montages (tools/montage.py) and rsvg-convert
# for the logo. English spelling: set DICCIONARIO_EN to a folder with en_US.aff and
# en_US.dic, or /usr/share/hunspell is used; without one there are no red underlines.
# COMPARACION=results.md (the output of compare_libreoffice.py) also redraws performance.png.
set -euo pipefail
cd "$(dirname "$(realpath "$0")")/.."
B=$(realpath "${1:-target/release/rustyoffice}")
OUT=docs/images
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
mkdir -p "$OUT" "$T/home/Documents" "$T/config/rustyoffice" "$T/state/rustyoffice" "$T/dic"

# Sample documents, with the pivot table added by RustyCalc's engine.
python3 -I tools/samples.py "$T/home/Documents" >/dev/null
cargo run --release -q -j"${JOBS:-4}" --example pivot_sample -p spreadsheet -- "$T/home/Documents/budget.xlsx"

# A throwaway profile: English, a made-up author, the samples as recent files.
printf 'idioma=en-US\nnombre=Maya Chen\nunidades=cm\n' > "$T/config/rustyoffice/ajustes"
# Fixed times of day, so the launcher reads "today" whenever the screenshots are taken.
ahora=$(date -d 'today 11:40' +%s)
for f in "report.docx 600" "budget.xlsx 3600" "pitch.pptx 7200" "flowchart.odg 90000"; do
  set -- $f; printf '%s\t%s\n' $((ahora - $2)) "$T/home/Documents/$1"
done > "$T/state/rustyoffice/recent"
D=${DICCIONARIO_EN:-/usr/share/hunspell}
for x in aff dic; do [ -f "$D/en_US.$x" ] && cp "$D/en_US.$x" "$T/dic/"; done

cap() {
  env -u WAYLAND_DISPLAY -u DISPLAY HOME="$T/home" RUSTYOFFICE_LANG=en LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 \
    RUSTYOFFICE_DICTIONARIES="$T/dic" XDG_CONFIG_HOME="${CONFIG:-$T/config}" XDG_STATE_HOME="$T/state" XDG_CACHE_HOME="$T/cache" \
    XDG_DATA_HOME="$T/data" timeout 60 "$B" --screenshot "$@" >"$T/said" 2>&1 || { cat "$T/said"; return 1; }
}
DOC=$T/home/Documents
SIZE=(--size 1600x1000)
for theme in "" --dark; do
  s=${theme:+-dark}
  cap - "$OUT/launcher$s.png" --component rustyoffice --size 1520x960 --scale 2 $theme
  # A click in the text, so the toolbar shows the paragraph's style and font.
  cap "$DOC/report.docx" "$OUT/writer$s.png" --component rustywriter "${SIZE[@]}" --script 'c:610,379' $theme
  cap "$DOC/budget.xlsx" "$OUT/calc$s.png" --component rustycalc "${SIZE[@]}" --script 'c:160,330' $theme
  cap "$DOC/pitch.pptx" "$OUT/impress$s.png" --component rustyimpress "${SIZE[@]}" --script 'c:1000,380' $theme
  cap "$DOC/flowchart.odg" "$OUT/draw$s.png" --component rustydraw "${SIZE[@]}" --script 'c:780,340' $theme
done
# The same with the ribbon in place of the menus.
mkdir -p "$T/ribbon/rustyoffice"
{ cat "$T/config/rustyoffice/ajustes"; echo 'interfaz=cinta'; } > "$T/ribbon/rustyoffice/ajustes"
CONFIG="$T/ribbon" cap "$DOC/report.docx" "$OUT/writer-ribbon.png" --component rustywriter "${SIZE[@]}" --script 'c:610,419'
# Double-click on the first equation opens the equation editor.
cap "$DOC/report.docx" "$OUT/writer-equation.png" --component rustywriter "${SIZE[@]}" --scroll 1000 --script 'd:690,650'
# Format > Conditional Formatting.
cap "$DOC/budget.xlsx" "$OUT/calc-conditional.png" --component rustycalc "${SIZE[@]}" --script 'c:430,330|n:Format|n:Conditional Formatting…'
# Insert > Pivot Table on the Orders sheet: Channel as filter, Region in columns, Product in rows, Revenue summed.
cap "$DOC/budget.xlsx" "$OUT/calc-pivot.png" --component rustycalc "${SIZE[@]}" --sheet 2 \
  --script 'c:60,180|n:Insert|n:Pivot Table…|c:510,291|k:3|c:510,269|k:2|c:510,357|k:4|c:510,313|k:1'
# Presenter console: start the show, go to slide 3, switch to the console (C).
cap "$DOC/pitch.pptx" "$OUT/impress-presenter.png" --component rustyimpress "${SIZE[@]}" --script 'k:F5|k:Right|k:Right|k:c'

python3 -I tools/montage.py "$OUT" ${COMPARACION:+--chart "$COMPARACION"}
du -ch "$OUT"/*.png | tail -1
