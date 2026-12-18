#!/bin/bash
# Banco de medidas: compila en release, crea los archivos de prueba en target/banco y mide.
#   banco.sh                    mide y enseña las cifras
#   banco.sh --comparar [BASE]  compara con herramientas/linea_base.txt; rojo = >10 % peor (sale con 1)
#   banco.sh --contra BINARIO   mide BINARIO y el nuevo por turnos, en las mismas condiciones
#   banco.sh --guardar          rehace la línea base
#   --veces N (5)  --rapido (solo archivos pequeños, sin ventana)  --bin RUTA  JOBS=n para compilar
set -e
cd "$(dirname "$0")/.."
case " $* " in *" --ayuda "*|*" -h "*) sed -n '2,7p' "$0" | cut -c3-; exit;; esac
case " $* " in *" --bin "*) ;; *) cargo build --release -q -p app -j"${JOBS:-4}";; esac
cargo run --release -q -j"${JOBS:-4}" --example banco_archivos -p ooxml -- target/banco
exec python3 -I herramientas/banco.py "$@"
