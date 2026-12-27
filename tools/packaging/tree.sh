# Sourced by linux.sh and alpine.sh, which set BIN (the program), V (the version) and T (a
# temporary directory), from the root of the repository. Runs in any POSIX shell.
. tools/packaging/version.sh
NAME=rustyoffice
IDS=$("$BIN" --components)

# layout_tree ROOT PREFIX EXEC_DIR: the program under PREFIX inside ROOT, with its desktop files
# (which run EXEC_DIR<component>), icons, AppStream file and licences.
layout_tree() {
  install -Dm755 "$BIN" "$1$2/bin/$NAME"
  for id in $IDS; do
    [ "$id" = "$NAME" ] || ln -sfn "$NAME" "$1$2/bin/$id"
    install -Dm644 "install/$id.svg" "$1$2/share/icons/hicolor/scalable/apps/$id.svg"
    mkdir -p "$1$2/share/applications"
    "$BIN" --desktop-entry "$id" "$3$id" > "$1$2/share/applications/$id.desktop"
  done
  mkdir -p "$1$2/share/metainfo" "$1$2/share/doc/$NAME"
  "$BIN" --package metainfo "$V" "$(date -u +%Y-%m-%d)" > "$1$2/share/metainfo/io.github.mixtoko.rustyoffice.metainfo.xml"
  cp LICENSE THIRD-PARTY-LICENSES.txt README.md crates/render/fonts/LICENSE-* "$1$2/share/doc/$NAME/"
}
