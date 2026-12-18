#!/bin/bash
# Instala RustyOffice (lanzador) con RustyWriter, RustyCalc y RustyImpress en ~/.local,
# sin root y sin cambiar los programas predeterminados.
# Uso: ./instalar.sh [--quitar]
set -euo pipefail
cd "$(dirname "$(realpath "$0")")"
D=${XDG_DATA_HOME:-$HOME/.local/share}
DIR_BIN=$HOME/.local/bin
BIN=$DIR_BIN/rustyoffice
APPS=$D/applications
ICONOS=$D/icons/hicolor/scalable/apps
# Lo instalado la última vez: al actualizar se quita lo que ya no toca.
LISTA=$D/rustyoffice/instalado
# La instalación con los nombres de antes (Oficina, Folio, Ábaco, Proyector).
VIEJOS="oficina folio abaco proyector"
refrescar() {
  if command -v update-desktop-database >/dev/null; then update-desktop-database -q "$APPS" || true; fi
  if command -v gtk-update-icon-cache >/dev/null && [ -f "$D/icons/hicolor/index.theme" ]; then gtk-update-icon-cache -qtf "$D/icons/hicolor" || true; fi
}
# Componentes que conoce el programa; sin programa, los de siempre.
componentes() {
  if [ -x "$1" ]; then "$1" --componentes; else printf '%s\n' rustyoffice rustywriter rustycalc rustyimpress rustydraw; fi
}
# Borra un archivo instalado; los enlaces solo si son nuestros.
borrar() {
  if [ ! -L "$1" ]; then
    rm -f "$1"
  else
    case "$(readlink "$1")" in rustyoffice | oficina) rm -f "$1" ;; esac
  fi
}
# Quita la instalación vieja: solo lo que es suyo (lo que apunta a ~/.local/bin).
quitar_vieja() {
  local v=$D/oficina
  if [ -f "$v/instalado" ]; then
    while IFS= read -r f; do if [ -n "$f" ]; then borrar "$f"; fi; done < "$v/instalado"
  fi
  for c in $VIEJOS; do
    if [ -f "$APPS/$c.desktop" ] && grep -qF "Exec=\"$DIR_BIN/" "$APPS/$c.desktop"; then
      rm -f "$APPS/$c.desktop" "$ICONOS/$c.svg"
    fi
    if [ "$c" != oficina ]; then borrar "$DIR_BIN/$c"; fi
  done
  # El binario viejo solo si venía con sus licencias: así se sabe que lo puso este instalador.
  if [ -d "$v/licencias" ]; then rm -f "$DIR_BIN/oficina"; fi
  rm -rf "$v"
}

if [ "${1:-}" = --quitar ]; then
  if [ -f "$LISTA" ]; then
    while IFS= read -r f; do if [ -n "$f" ]; then borrar "$f"; fi; done < "$LISTA"
  fi
  # Por si falta la lista.
  for c in $(componentes "$BIN"); do
    rm -f "$APPS/$c.desktop" "$ICONOS/$c.svg"
    if [ "$c" != rustyoffice ]; then borrar "$DIR_BIN/$c"; fi
  done
  quitar_vieja
  rm -f "$BIN"
  rm -rf "$D/rustyoffice"
  # Aquí quedan los PDF convertidos con LibreOffice y la lista de recientes, que dicen de documentos privados.
  for n in rustyoffice oficina; do
    rm -rf "${XDG_CACHE_HOME:-$HOME/.cache}/$n" "${XDG_STATE_HOME:-$HOME/.local/state}/$n"
  done
  refrescar
  echo "RustyOffice desinstalado."
  exit
fi

cargo build --release --locked -p app
NUEVO=target/release/rustyoffice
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

quitar_vieja
mkdir -p "$DIR_BIN" "$APPS" "$ICONOS"
install -Dm755 "$NUEVO" "$BIN"
puestos=("$BIN")
for c in $IDS; do
  exe=$BIN
  if [ "$c" != rustyoffice ]; then
    if [ -e "$DIR_BIN/$c" ] && [ ! -L "$DIR_BIN/$c" ]; then
      echo "Aviso: $DIR_BIN/$c no es de RustyOffice y no se toca; el menú usa rustyoffice --componente $c"
    else
      # Mismo programa: el componente sale del nombre con que se le llama.
      ln -sfn rustyoffice "$DIR_BIN/$c"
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
install -Dm644 -t "$D/rustyoffice/licencias" crates/dibujo/fuentes/LICENCIA-*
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
  if [[ " $VIEJOS " == *" ${a%.desktop} "* ]]; then
    # Era la instalación vieja: pasa al componente nuevo, que es el mismo programa.
    xdg-mime default "${DUENO[$t]}.desktop" "$t"
    echo "$t: de $a a ${DUENO[$t]}.desktop"
  elif [ "$a" = rustyoffice.desktop ]; then
    # El lanzador no abre archivos: lo hace su componente.
    xdg-mime default "${DUENO[$t]}.desktop" "$t"
  elif [ "$(xdg-mime query default "$t" 2>/dev/null || true)" != "$a" ]; then
    xdg-mime default "$a" "$t"
    echo "Se mantiene $a para $t"
  fi
done
echo "RustyOffice instalado en $BIN, con $(printf '%s ' $IDS | sed 's/rustyoffice //')en $DIR_BIN"
