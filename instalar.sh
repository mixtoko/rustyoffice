#!/bin/bash
# Instala Oficina (lanzador) con Folio, Ábaco y Proyector en ~/.local, sin root
# y sin cambiar los programas predeterminados.
# Uso: ./instalar.sh [--quitar]
set -euo pipefail
cd "$(dirname "$(realpath "$0")")"
D=${XDG_DATA_HOME:-$HOME/.local/share}
DIR_BIN=$HOME/.local/bin
BIN=$DIR_BIN/oficina
APPS=$D/applications
ICONOS=$D/icons/hicolor/scalable/apps
# Lo instalado la última vez: al actualizar se quita lo que ya no toca.
LISTA=$D/oficina/instalado
refrescar() {
  if command -v update-desktop-database >/dev/null; then update-desktop-database -q "$APPS" || true; fi
  if command -v gtk-update-icon-cache >/dev/null && [ -f "$D/icons/hicolor/index.theme" ]; then gtk-update-icon-cache -qtf "$D/icons/hicolor" || true; fi
}
# Componentes que conoce el programa; sin programa, los de siempre.
componentes() {
  if [ -x "$1" ]; then "$1" --componentes; else printf '%s\n' oficina folio abaco proyector; fi
}
# Borra un archivo instalado; los enlaces solo si son de Oficina.
borrar() {
  if [ ! -L "$1" ] || [ "$(readlink "$1")" = oficina ]; then rm -f "$1"; fi
}

if [ "${1:-}" = --quitar ]; then
  if [ -f "$LISTA" ]; then
    while IFS= read -r f; do if [ -n "$f" ]; then borrar "$f"; fi; done < "$LISTA"
  fi
  # Por si falta la lista (instalaciones anteriores).
  for c in $(componentes "$BIN"); do
    rm -f "$APPS/$c.desktop" "$ICONOS/$c.svg"
    if [ "$c" != oficina ]; then borrar "$DIR_BIN/$c"; fi
  done
  rm -f "$BIN"
  rm -rf "$D/oficina"
  # Aquí quedan los PDF convertidos con LibreOffice y la lista de recientes, que dicen de documentos privados.
  rm -rf "${XDG_CACHE_HOME:-$HOME/.cache}/oficina" "${XDG_STATE_HOME:-$HOME/.local/state}/oficina"
  refrescar
  echo "Oficina desinstalada."
  exit
fi

cargo build --release --locked -p app
NUEVO=target/release/oficina
IDS=$(componentes "$NUEVO")
# Tipos de archivo y de qué componente son.
declare -A DUENO
for c in $IDS; do
  for t in $("$NUEVO" --escritorio "$c" "$BIN" | sed -n 's/^MimeType=//p' | tr ';' ' '); do DUENO[$t]=$c; done
done
declare -A ANTES
# También al actualizar: puede haber tipos de archivo nuevos.
if command -v xdg-mime >/dev/null; then
  for t in "${!DUENO[@]}"; do ANTES[$t]=$(xdg-mime query default "$t" 2>/dev/null || true); done
fi

mkdir -p "$DIR_BIN" "$APPS" "$ICONOS"
install -Dm755 "$NUEVO" "$BIN"
puestos=("$BIN")
for c in $IDS; do
  exe=$BIN
  if [ "$c" != oficina ]; then
    if [ -e "$DIR_BIN/$c" ] && [ ! -L "$DIR_BIN/$c" ]; then
      echo "Aviso: $DIR_BIN/$c no es de Oficina y no se toca; el menú usa oficina --componente $c"
    else
      # Mismo programa: el componente sale del nombre con que se le llama.
      ln -sfn oficina "$DIR_BIN/$c"
      exe=$DIR_BIN/$c
      puestos+=("$DIR_BIN/$c")
    fi
  fi
  # Ruta completa: ~/.local/bin puede no estar en el PATH del escritorio.
  "$BIN" --escritorio "$c" "$exe" > "$APPS/$c.desktop"
  install -Dm644 "instalacion/$c.svg" "$ICONOS/$c.svg"
  puestos+=("$APPS/$c.desktop" "$ICONOS/$c.svg")
done
# Las fuentes van dentro del programa; aquí quedan sus licencias.
install -Dm644 -t "$D/oficina/licencias" crates/dibujo/fuentes/LICENCIA-*
if [ -f "$LISTA" ]; then
  while IFS= read -r f; do
    if [ -n "$f" ] && ! printf '%s\n' "${puestos[@]}" | grep -qxF -- "$f"; then borrar "$f"; fi
  done < "$LISTA"
fi
printf '%s\n' "${puestos[@]}" > "$LISTA"
refrescar
# Lo instalado en ~/.local tiene prioridad: se fija el programa que ya se usaba.
for t in "${!ANTES[@]}"; do
  a=${ANTES[$t]}
  [ -n "$a" ] || continue
  if [ "$a" = oficina.desktop ]; then
    # Oficina ya no abre archivos: lo hace su componente, que es el mismo programa.
    xdg-mime default "${DUENO[$t]}.desktop" "$t"
    echo "$t: de Oficina a ${DUENO[$t]}"
  elif [ "$(xdg-mime query default "$t" 2>/dev/null || true)" != "$a" ]; then
    xdg-mime default "$a" "$t"
    echo "Se mantiene $a para $t"
  fi
done
echo "Oficina instalada en $BIN, con $(printf '%s ' $IDS | sed 's/oficina //')en $DIR_BIN"
