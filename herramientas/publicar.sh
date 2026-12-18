#!/bin/bash
# Publishes to GitHub with a filtered history: every commit gets the project's public identity
# and files that must never leave this machine are dropped. Filtering is deterministic, so
# publishing again yields the same commits and pushes fast-forward, without forcing.
#
# Git flow: `main` (releases), `develop` (integration) and the `v*` tags are published together.
# `--rama` publishes a single feature/, release/ or hotfix/ branch (for example, so that
# GitHub Actions builds it on Windows and macOS).
#
# Usage: herramientas/publicar.sh [--crear | --rama LOCAL_BRANCH [NAME_ON_GITHUB]]
set -euo pipefail
cd "$(dirname "$(realpath "$0")")/.."
REMOTO=https://github.com/mixtoko/rustyoffice.git
NOMBRE=mixtoko
CORREO=11028203+mixtoko@users.noreply.github.com
RAMAS=(main develop)
DESTINO=
if [ "${1:-}" = --rama ]; then
  RAMAS=("${2:?missing branch}")
  DESTINO=${3:-$2}
  case "$DESTINO" in
    feature/* | release/* | hotfix/*) ;;
    *) echo "publicar.sh: only feature/, release/ or hotfix/ branches can be published on their own" >&2; exit 1 ;;
  esac
fi
T=$(mktemp -d "${XDG_CACHE_HOME:-$HOME/.cache}/publicar.XXXXXX"); trap 'rm -rf "$T"' EXIT
git clone -q --no-local --single-branch -b "${RAMAS[0]}" . "$T/r"
for r in "${RAMAS[@]:1}"; do
  git show-ref -q --verify "refs/heads/$r" && git -C "$T/r" fetch -q "$PWD" "refs/heads/$r:refs/heads/$r"
done
git tag -l 'v*' | while read -r t; do git -C "$T/r" fetch -q "$PWD" "refs/tags/$t:refs/tags/$t"; done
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
if [ -n "$DESTINO" ]; then
  git "${AYUDA[@]}" push -q -f origin "HEAD:refs/heads/$DESTINO"
  echo "Published $DESTINO: $(git log -1 --format='%h %s')"
else
  for r in "${RAMAS[@]}"; do
    if git show-ref -q --verify "refs/heads/$r"; then
      git "${AYUDA[@]}" push -q origin "$r"
      echo "Published $r: $(git log -1 --format='%h %s' "$r")"
    fi
  done
  git "${AYUDA[@]}" push -q origin --tags 2>/dev/null || true
fi
