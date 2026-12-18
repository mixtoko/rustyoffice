#!/bin/bash
# Publica `main` (y las etiquetas v*) en GitHub con el historial filtrado:
# todos los commits con la identidad pública del proyecto y sin archivos que no deben salir.
# El filtrado es determinista: publicar otra vez da los mismos commits y el push avanza sin forzar.
# Uso: herramientas/publicar.sh [--crear]
set -euo pipefail
cd "$(dirname "$(realpath "$0")")/.."
REMOTO=https://github.com/mixtoko/rustyoffice.git
NOMBRE=mixtoko
CORREO=11028203+mixtoko@users.noreply.github.com
T=$(mktemp -d "${XDG_CACHE_HOME:-$HOME/.cache}/publicar.XXXXXX"); trap 'rm -rf "$T"' EXIT
git clone -q --no-local --single-branch -b main . "$T/r"
git -C . tag -l 'v*' | while read -r t; do git -C "$T/r" fetch -q "$PWD" "refs/tags/$t:refs/tags/$t"; done
cd "$T/r"
uvx -q git-filter-repo --force --replace-refs delete-no-add \
  --name-callback "return b'$NOMBRE'" --email-callback "return b'$CORREO'" \
  --invert-paths --path o.png
git remote add origin "$REMOTO" 2>/dev/null || git remote set-url origin "$REMOTO"
AYUDA=(-c credential.helper= -c 'credential.helper=!gh auth git-credential')
if [ "${1:-}" = --crear ]; then
  gh repo create mixtoko/rustyoffice --public --disable-wiki \
    --description "Fast, lightweight office suite in Rust: RustyWriter, RustyCalc and RustyImpress for Word, Excel, PowerPoint and OpenDocument files. Pre-alpha."
fi
git "${AYUDA[@]}" push -q origin main
git "${AYUDA[@]}" push -q origin --tags 2>/dev/null || true
echo "Publicado: $(git log -1 --format='%h %s')"
