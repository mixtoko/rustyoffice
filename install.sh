#!/bin/bash
# Installs RustyOffice (launcher) with RustyWriter, RustyCalc and RustyImpress in ~/.local,
# without root and without changing the default programs.
# Usage: ./install.sh [--uninstall]   (--quitar, the old spelling, also works)
set -euo pipefail
cd "$(dirname "$(realpath "$0")")"
D=${XDG_DATA_HOME:-$HOME/.local/share}
DIR_BIN=$HOME/.local/bin
BIN=$DIR_BIN/rustyoffice
APPS=$D/applications
ICONS=$D/icons/hicolor/scalable/apps
# What was installed last time: on update, whatever no longer belongs is removed.
LIST=$D/rustyoffice/instalado
# The installation with the old names (Oficina, Folio, Ábaco, Proyector).
LEGACY="oficina folio abaco proyector"
refresh() {
  if command -v update-desktop-database >/dev/null; then update-desktop-database -q "$APPS" || true; fi
  if command -v gtk-update-icon-cache >/dev/null && [ -f "$D/icons/hicolor/index.theme" ]; then gtk-update-icon-cache -qtf "$D/icons/hicolor" || true; fi
}
# Components the program knows; without a program, the usual ones.
components() {
  # The old flag spelling: an installed binary may predate the English names.
  if [ -x "$1" ]; then "$1" --componentes; else printf '%s\n' rustyoffice rustywriter rustycalc rustyimpress rustydraw; fi
}
# Deletes an installed file; links only if they are ours.
remove_ours() {
  if [ ! -L "$1" ]; then
    rm -f "$1"
  else
    case "$(readlink "$1")" in rustyoffice | oficina) rm -f "$1" ;; esac
  fi
}
# Removes the old installation: only what belongs to it (what points to ~/.local/bin).
remove_legacy() {
  local v=$D/oficina
  if [ -f "$v/instalado" ]; then
    while IFS= read -r f; do if [ -n "$f" ]; then remove_ours "$f"; fi; done < "$v/instalado"
  fi
  for c in $LEGACY; do
    if [ -f "$APPS/$c.desktop" ] && grep -qF "Exec=\"$DIR_BIN/" "$APPS/$c.desktop"; then
      rm -f "$APPS/$c.desktop" "$ICONS/$c.svg"
    fi
    if [ "$c" != oficina ]; then remove_ours "$DIR_BIN/$c"; fi
  done
  # The old binary only if it came with its licences: that shows this installer put it there.
  if [ -d "$v/licencias" ]; then rm -f "$DIR_BIN/oficina"; fi
  rm -rf "$v"
}

if [ "${1:-}" = --uninstall ] || [ "${1:-}" = --quitar ]; then
  if [ -f "$LIST" ]; then
    while IFS= read -r f; do if [ -n "$f" ]; then remove_ours "$f"; fi; done < "$LIST"
  fi
  # In case the list is missing.
  for c in $(components "$BIN"); do
    rm -f "$APPS/$c.desktop" "$ICONS/$c.svg"
    if [ "$c" != rustyoffice ]; then remove_ours "$DIR_BIN/$c"; fi
  done
  remove_legacy
  rm -f "$BIN"
  rm -rf "$D/rustyoffice/licencias" "$LIST"
  # PDFs converted with LibreOffice and the recent files list live here, and they reveal private documents.
  # What the user made stays: the dictionaries they installed and the recovery copies of what was not saved.
  for n in rustyoffice oficina; do
    rm -rf "${XDG_CACHE_HOME:-$HOME/.cache}/$n"
    s=${XDG_STATE_HOME:-$HOME/.local/state}/$n
    [ ! -d "$s" ] || find "$s" -mindepth 1 -maxdepth 1 ! -name recuperacion -exec rm -rf {} +
    rmdir "$s/recuperacion" "$s" "$D/$n" 2>/dev/null || true
  done
  refresh
  echo "RustyOffice uninstalled."
  for d in "${XDG_CONFIG_HOME:-$HOME/.config}/rustyoffice" "$D/rustyoffice" "${XDG_STATE_HOME:-$HOME/.local/state}/rustyoffice"; do
    if [ -d "$d" ]; then echo "Your own files are still in $d"; fi
  done
  exit
fi

cargo build --release --locked -p rustyoffice
NEW=target/release/rustyoffice
IDS=$(components "$NEW")
# File types and which component owns each one.
declare -A OWNER
for c in $IDS; do
  for t in $("$NEW" --desktop-entry "$c" "$BIN" | sed -n 's/^MimeType=//p' | tr ';' ' '); do OWNER[$t]=$c; done
done
declare -A BEFORE
# On update too: there may be new file types.
if command -v xdg-mime >/dev/null; then
  for t in "${!OWNER[@]}"; do BEFORE[$t]=$(xdg-mime query default "$t" 2>/dev/null || true); done
fi

remove_legacy
mkdir -p "$DIR_BIN" "$APPS" "$ICONS"
install -Dm755 "$NEW" "$BIN"
placed=("$BIN")
for c in $IDS; do
  exe=$BIN
  if [ "$c" != rustyoffice ]; then
    if [ -e "$DIR_BIN/$c" ] && [ ! -L "$DIR_BIN/$c" ]; then
      echo "Warning: $DIR_BIN/$c does not belong to RustyOffice and is left alone; the menu uses rustyoffice --component $c"
    else
      # Same program: the component comes from the name it is called by.
      ln -sfn rustyoffice "$DIR_BIN/$c"
      exe=$DIR_BIN/$c
      placed+=("$DIR_BIN/$c")
    fi
  fi
  # Full path: ~/.local/bin may not be on the desktop's PATH.
  "$BIN" --desktop-entry "$c" "$exe" > "$APPS/$c.desktop"
  install -Dm644 "install/$c.svg" "$ICONS/$c.svg"
  placed+=("$APPS/$c.desktop" "$ICONS/$c.svg")
done
# The fonts are built into the program; their licences go here.
install -Dm644 -t "$D/rustyoffice/licencias" crates/render/fonts/LICENSE-*
if [ -f "$LIST" ]; then
  while IFS= read -r f; do
    if [ -n "$f" ] && ! printf '%s\n' "${placed[@]}" | grep -qxF -- "$f"; then remove_ours "$f"; fi
  done < "$LIST"
fi
printf '%s\n' "${placed[@]}" > "$LIST"
refresh
# What is installed in ~/.local takes priority: pin the program that was already in use.
for t in "${!BEFORE[@]}"; do
  a=${BEFORE[$t]}
  [ -n "$a" ] || continue
  if [[ " $LEGACY " == *" ${a%.desktop} "* ]]; then
    # It was the old installation: move to the new component, which is the same program.
    xdg-mime default "${OWNER[$t]}.desktop" "$t"
    echo "$t: from $a to ${OWNER[$t]}.desktop"
  elif [ "$a" = rustyoffice.desktop ]; then
    # The launcher does not open files: its component does.
    xdg-mime default "${OWNER[$t]}.desktop" "$t"
  elif [ "$(xdg-mime query default "$t" 2>/dev/null || true)" != "$a" ]; then
    xdg-mime default "$a" "$t"
    echo "Keeping $a for $t"
  fi
done
echo "RustyOffice installed in $BIN, with $(printf '%s ' $IDS | sed 's/rustyoffice //')in $DIR_BIN"
