#!/bin/bash
# Publishes to GitHub with a filtered history: every commit gets the project's public identity
# and files that must never leave this machine are dropped. Filtering is deterministic, so
# publishing again yields the same commits and pushes fast-forward, without forcing.
#
# Git flow: `main` (releases), `develop` (integration) and the `v*` tags are published together.
# `--branch` publishes a single feature/, release/ or hotfix/ branch (for example, so that
# GitHub Actions builds it on Windows and macOS).
#
# Older commits were written in Spanish: tools/publish/messages.json holds the English
# message of each one (by original hash) and is applied while filtering. main and develop are not
# published while a commit in them still has a Spanish message without a translation.
#
# Usage: tools/publish.sh [--create | --branch LOCAL_BRANCH [NAME_ON_GITHUB]]
# (--crear and --rama, the old spellings, still work.)
set -euo pipefail
cd "$(dirname "$(realpath "$0")")/.."
export MESSAGES="$PWD/tools/publish/messages.json"
REMOTO=${PUBLISH_REMOTE:-${PUBLICAR_REMOTO:-https://github.com/mixtoko/rustyoffice.git}}
case "${1:-}" in --rama) set -- --branch "${@:2}" ;; --crear) set -- --create "${@:2}" ;; esac
NOMBRE=mixtoko
CORREO=11028203+mixtoko@users.noreply.github.com
RAMAS=(main develop)
DESTINO=
if [ "${1:-}" = --branch ]; then
  RAMAS=("${2:?missing branch}")
  DESTINO=${3:-$2}
  case "$DESTINO" in
    feature/* | release/* | hotfix/*) ;;
    *) echo "publish.sh: only feature/, release/ or hotfix/ branches can be published on their own" >&2; exit 1 ;;
  esac
fi
if [ -z "$DESTINO" ]; then
  # Commits with Spanish text and no translation stop the publication.
  sin=$(python3 -I - "${RAMAS[@]}" <<'PY'
import json, os, re, subprocess, sys
tabla = json.load(open(os.environ["MESSAGES"])) if os.path.exists(os.environ["MESSAGES"]) else {}
tilde = re.compile(r"[áéíóúñÁÉÍÓÚÑ¿¡]")
palabra = re.compile(r"(?<![-\w])(de|la|el|los|las|y|con|para|que|una|sin|por|al|del|se|ya|como|pero|cuando)(?![-\w])")
codigo = re.compile(r"`[^`]*`")
def es_espanol(m):
    m = codigo.sub("", m)
    return bool(tilde.search(m)) or len(palabra.findall(m)) >= 3
ramas = [r for r in sys.argv[1:] if subprocess.run(["git", "show-ref", "-q", "--verify", "refs/heads/" + r]).returncode == 0]
log = subprocess.run(["git", "log", "--format=%H%x00%B%x1e", *ramas], capture_output=True, text=True).stdout
for b in log.split("\x1e"):
    b = b.strip("\n")
    if b:
        h, m = b.split("\x00", 1)
        if h not in tabla and es_espanol(m):
            print(h[:9], m.splitlines()[0][:70])
PY
)
  if [ -n "$sin" ]; then
    echo "publish.sh: these commits need an English message in $MESSAGES:" >&2
    echo "$sin" >&2
    exit 1
  fi
fi
T=$(mktemp -d "${XDG_CACHE_HOME:-$HOME/.cache}/publish.XXXXXX"); trap 'rm -rf "$T"' EXIT
git clone -q --no-local --single-branch -b "${RAMAS[0]}" . "$T/r"
for r in "${RAMAS[@]:1}"; do
  git show-ref -q --verify "refs/heads/$r" && git -C "$T/r" fetch -q "$PWD" "refs/heads/$r:refs/heads/$r"
done
git tag -l 'v*' | while read -r t; do git -C "$T/r" fetch -q "$PWD" "refs/tags/$t:refs/tags/$t"; done
cd "$T/r"
uvx -q git-filter-repo --force --replace-refs delete-no-add \
  --name-callback "return b'$NOMBRE'" --email-callback "return b'$CORREO'" \
  --commit-callback '
import builtins, json, os
t = getattr(builtins, "_mensajes", None)
if t is None:
    r = os.environ["MESSAGES"]
    t = builtins._mensajes = json.load(open(r)) if os.path.exists(r) else {}
m = t.get(commit.original_id.decode())
if m is not None:
    commit.message = m.encode() + b"\n"
# Links to private work sessions are of no use to anyone else.
commit.message = re.sub(rb"(?m)^Claude-Session:.*\n?", b"", commit.message).rstrip() + b"\n"
' \
  --blob-callback '
blob.data = blob.data.replace(b"/.cache/rustyoffice-tests/", b"/.cache/rustyoffice-tests/")
# Links in the README to the working notes, which are not published.
if b"](docs/superpowers/" in blob.data and not blob.data.startswith(b"#!"):
    link = rb"(?:See the|The|El) \[(?:design document|documento de dise[^\]]*)\]\(docs/superpowers/[^)]*\)[^\n]*"
    blob.data = re.sub(rb"(?m)^" + link + rb"\n\n?", b"", blob.data)
    blob.data = re.sub(rb" ?" + link, b"", blob.data)
' \
  --invert-paths --path docs/superpowers --path notas --path o.png --path tools/publish/messages.json --path herramientas/publicar/mensajes.json
# Working notes, session files and data of this machine never go out: look at every published tip.
for r in "${RAMAS[@]}"; do
  git show-ref -q --verify "refs/heads/$r" || continue
  malo=$(git ls-tree -r --name-only "$r" | grep -E '(^|/)(superpowers|\.claude|notas|CLAUDE\.md|AGENTS\.md|\.env)(/|$)' || true)
  malo+=$(git grep -nIE "/home/$USER|[A-Za-z0-9._%+-]+@gmail\.com|claude-tmp|superpowers:|192\.168\.[0-9]+\.[0-9]+" "$r" -- ':!tools/publish.sh' | cut -c1-160 || true)
  if [ -n "$malo" ]; then
    printf 'publish.sh: %s has files or text that must not be public:\n%s\n' "$r" "$malo" >&2
    exit 1
  fi
done
git remote add origin "$REMOTO" 2>/dev/null || git remote set-url origin "$REMOTO"
AYUDA=(-c credential.helper= -c 'credential.helper=!gh auth git-credential')
if [ "${1:-}" = --create ]; then
  gh repo create mixtoko/rustyoffice --public --disable-wiki \
    --description "Fast, lightweight office suite in Rust: RustyWriter, RustyCalc, RustyImpress and RustyDraw for Word, Excel, PowerPoint and OpenDocument files. Beta."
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
