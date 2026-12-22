#!/bin/bash
# Performance bench: builds in release, creates the test files in target/bench and measures.
#   bench.sh                    measures and prints the figures
#   bench.sh --compare [BASE]   compares with tools/baseline.txt; red = >10 % worse (exits with 1)
#   bench.sh --against BINARY   measures BINARY and the new build alternately, in the same conditions
#   bench.sh --save             rewrites the baseline
#   --runs N (5)  --quick (small files only, no window)  --bin PATH  JOBS=n to build
set -e
cd "$(dirname "$0")/.."
case " $* " in *" --help "*|*" -h "*) sed -n '2,7p' "$0" | cut -c3-; exit;; esac
case " $* " in *" --bin "*) ;; *) cargo build --release -q -p rustyoffice -j"${JOBS:-4}";; esac
cargo run --release -q -j"${JOBS:-4}" --example file_bench -p ooxml -- target/bench
exec python3 -I tools/bench.py "$@"
