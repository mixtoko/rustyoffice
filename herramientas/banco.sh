#!/bin/bash
# Performance bench: builds in release, creates the test files in target/banco and measures.
#   banco.sh                    measures and prints the figures
#   banco.sh --compare [BASE]   compares with herramientas/linea_base.txt; red = >10 % worse (exits with 1)
#   banco.sh --against BINARY   measures BINARY and the new build alternately, in the same conditions
#   banco.sh --save             rewrites the baseline
#   --runs N (5)  --quick (small files only, no window)  --bin PATH  JOBS=n to build
set -e
cd "$(dirname "$0")/.."
case " $* " in *" --help "*|*" -h "*) sed -n '2,7p' "$0" | cut -c3-; exit;; esac
case " $* " in *" --bin "*) ;; *) cargo build --release -q -p app -j"${JOBS:-4}";; esac
cargo run --release -q -j"${JOBS:-4}" --example banco_archivos -p ooxml -- target/banco
exec python3 -I herramientas/banco.py "$@"
