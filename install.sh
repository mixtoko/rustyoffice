#!/bin/bash
# Installs RustyOffice (launcher) with RustyWriter, RustyCalc and RustyImpress in ~/.local,
# without root and without changing the default programs.
# Usage: ./instalar.sh [--quitar]   (--quitar uninstalls)
set -euo pipefail
cd "$(dirname "$(realpath "$0")")"
D=${XDG_DATA_HOME:-$HOME/.local/share}
DIR_BIN=$HOME/.local/bin
BIN=$DIR_BIN/rustyoffice
APPS=$D/applications
ICONOS=$D/icons/hicolor/scalable/apps
# What was installed last time: on update, whatever no longer belongs is removed.
LISTA=$D/rustyoffice/instalado
# The installation with the old names (Oficina, Folio, Ábaco, Proyector).
VIEJOS="oficina folio abaco proyector"
refrescar() {
  if command -v update-desktop-database >/dev/null; then update-desktop-database -q "$APPS" || true; fi
  if command -v gtk-update-icon-cache >/dev/null && [ -f "$D/icons/hicolor/index.theme" ]; then gtk-update-icon-cache -qtf "$D/icons/hicolor" || true; fi
}
# Components the program knows; without a program, the usual ones.
componentes() {
  if [ -x "$1" ]; then "$1" --componentes; else printf '%s\n' rustyoffice rustywriter rustycalc rustyimpress rustydraw; fi
}
# Deletes an installed file; links only if they are ours.
borrar() {
  if [ ! -L "$1" ]; then
    rm -f "$1"
  else
    case "$(readlink "$1")" in rustyoffice | oficina) rm -f "$1" ;; esac
  fi
}
# Removes the old installation: only what belongs to it (what points to ~/.local/bin).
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
  # The old binary only if it came with its licences: that shows this installer put it there.
  if [ -d "$v/licencias" ]; then rm -f "$DIR_BIN/oficina"; fi
  rm -rf "$v"
}

if [ "${1:-}" = --quitar ]; then
  if [ -f "$LISTA" ]; then
    while IFS= read -r f; do if [ -n "$f" ]; then borrar "$f"; fi; done < "$LISTA"
  fi
  # In case the list is missing.
  for c in $(componentes "$BIN"); do
    rm -f "$APPS/$c.desktop" "$ICONOS/$c.svg"
    if [ "$c" != rustyoffice ]; then borrar "$DIR_BIN/$c"; fi
  done
  quitar_vieja
  rm -f "$BIN"
  rm -rf "$D/rustyoffice"
  # PDFs converted with LibreOffice and the recent files list live here, and they reveal private documents.
  for n in rustyoffice oficina; do
    rm -rf "${XDG_CACHE_HOME:-$HOME/.cache}/$n" "${XDG_STATE_HOME:-$HOME/.local/state}/$n"
  done
  refrescar
  echo "RustyOffice uninstalled."
  exit
fi

cargo build --release --locked -p app
NUEVO=target/release/rustyoffice
IDS=$(componentes "$NUEVO")
# File types and which component owns each one.
declare -A DUENO
for c in $IDS; do
  for t in $("$NUEVO" --escritorio "$c" "$BIN" | sed -n 's/^MimeType=//p' | tr ';' ' '); do DUENO[$t]=$c; done
done
declare -A ANTES
# On update too: there may be new file types.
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
      echo "Warning: $DIR_BIN/$c does not belong to RustyOffice and is left alone; the menu uses rustyoffice --componente $c"
    else
      # Same program: the component comes from the name it is called by.
      ln -sfn rustyoffice "$DIR_BIN/$c"
      exe=$DIR_BIN/$c
      puestos+=("$DIR_BIN/$c")
    fi
  fi
  # Full path: ~/.local/bin may not be on the desktop's PATH.
  "$BIN" --escritorio "$c" "$exe" > "$APPS/$c.desktop"
  install -Dm644 "instalacion/$c.svg" "$ICONOS/$c.svg"
  puestos+=("$APPS/$c.desktop" "$ICONOS/$c.svg")
done
# The fonts are built into the program; their licences go here.
install -Dm644 -t "$D/rustyoffice/licencias" crates/dibujo/fuentes/LICENCIA-*
if [ -f "$LISTA" ]; then
  while IFS= read -r f; do
    if [ -n "$f" ] && ! printf '%s\n' "${puestos[@]}" | grep -qxF -- "$f"; then borrar "$f"; fi
  done < "$LISTA"
fi
printf '%s\n' "${puestos[@]}" > "$LISTA"
refrescar
# What is installed in ~/.local takes priority: pin the program that was already in use.
for t in "${!ANTES[@]}"; do
  a=${ANTES[$t]}
  [ -n "$a" ] || continue
  if [[ " $VIEJOS " == *" ${a%.desktop} "* ]]; then
    # It was the old installation: move to the new component, which is the same program.
    xdg-mime default "${DUENO[$t]}.desktop" "$t"
    echo "$t: from $a to ${DUENO[$t]}.desktop"
  elif [ "$a" = rustyoffice.desktop ]; then
    # The launcher does not open files: its component does.
    xdg-mime default "${DUENO[$t]}.desktop" "$t"
  elif [ "$(xdg-mime query default "$t" 2>/dev/null || true)" != "$a" ]; then
    xdg-mime default "$a" "$t"
    echo "Keeping $a for $t"
  fi
done
echo "RustyOffice installed in $BIN, with $(printf '%s ' $IDS | sed 's/rustyoffice //')in $DIR_BIN"
