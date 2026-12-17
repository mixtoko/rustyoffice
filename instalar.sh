#!/bin/bash
# Instala Oficina en ~/.local, sin root y sin cambiar los programas predeterminados.
# Uso: ./instalar.sh [--quitar]
set -euo pipefail
cd "$(dirname "$(realpath "$0")")"
D=${XDG_DATA_HOME:-$HOME/.local/share}
BIN=$HOME/.local/bin/oficina
APP=$D/applications/oficina.desktop
ICONO=$D/icons/hicolor/scalable/apps/oficina.svg
refrescar() {
  if command -v update-desktop-database >/dev/null; then update-desktop-database -q "$D/applications" || true; fi
  if command -v gtk-update-icon-cache >/dev/null && [ -f "$D/icons/hicolor/index.theme" ]; then gtk-update-icon-cache -qtf "$D/icons/hicolor" || true; fi
}
if [ "${1:-}" = --quitar ]; then
  rm -f "$BIN" "$APP" "$ICONO"
  rm -rf "$D/oficina"
  # Aquí quedan los PDF convertidos con LibreOffice, que pueden ser de documentos privados.
  rm -rf "${XDG_CACHE_HOME:-$HOME/.cache}/oficina"
  refrescar
  echo "Oficina desinstalada."
  exit
fi
cargo build --release --locked -p app
mkdir -p "$(dirname "$APP")" "$(dirname "$ICONO")"
install -Dm755 target/release/oficina "$BIN"
install -Dm644 instalacion/oficina.svg "$ICONO"
# Las fuentes van dentro del programa; aquí quedan sus licencias.
install -Dm644 -t "$D/oficina/licencias" crates/dibujo/fuentes/LICENCIA-*
# Ruta completa: ~/.local/bin puede no estar en el PATH del escritorio.
TIPOS=$(sed -n 's/^MimeType=//p' instalacion/oficina.desktop | tr ';' ' ')
declare -A ANTES
# También al actualizar: puede haber tipos de archivo nuevos.
if command -v xdg-mime >/dev/null; then
  for t in $TIPOS; do ANTES[$t]=$(xdg-mime query default "$t"); done
fi
sed "s|^Exec=oficina|Exec=\"$BIN\"|" instalacion/oficina.desktop > "$APP"
refrescar
# Lo instalado en ~/.local tiene prioridad: se fija el programa que ya se usaba.
for t in "${!ANTES[@]}"; do
  if [ -n "${ANTES[$t]}" ] && [ "$(xdg-mime query default "$t")" != "${ANTES[$t]}" ]; then
    xdg-mime default "${ANTES[$t]}" "$t"
    echo "Se mantiene ${ANTES[$t]} para $t"
  fi
done
echo "Oficina instalada en $BIN"
