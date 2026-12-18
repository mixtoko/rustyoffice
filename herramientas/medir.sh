#!/bin/bash
# Mide arranque, memoria (PSS) y CPU en reposo en un compositor Wayland invisible.
# Uso: medir.sh BINARIO [--componente C] archivo...   (VECES=n runs, 3 by default)
# Con `-` como archivo arranca sin ninguno (el lanzador, o el componente vacío).
B=$(realpath "$1"); shift
C=()
if [ "${1:-}" = --componente ]; then C=(--componente "$2"); shift 2; fi
RT=$(mktemp -d); trap 'kill $P $W 2>/dev/null; rm -rf "$RT"' EXIT
export XDG_RUNTIME_DIR=$RT; chmod 700 "$RT"
# Los recientes de la medida no van a los del usuario.
export XDG_STATE_HOME=$RT/estado
weston --backend=headless --socket=medir --width=1600 --height=1000 --idle-time=0 >/dev/null 2>&1 & W=$!
for _ in $(seq 50); do [ -S "$RT/medir" ] && break; sleep .1; done
n=0
for f in "$@"; do
  n=$((n+1))
  A=("${C[@]}"); [ "$f" != - ] && A+=("$f")
  for v in $(seq "${VECES:-3}"); do
    env -u DISPLAY WAYLAND_DISPLAY=medir OFICINA_MEDIR=1 "$B" "${A[@]}" 2>"$RT/t" & P=$!
    # Until it has finished reading (60 s at most), plus a second to settle.
    for _ in $(seq 600); do grep -q completo "$RT/t" 2>/dev/null && break; kill -0 $P 2>/dev/null || break; sleep .1; done
    sleep 1
    if ! kill -0 $P 2>/dev/null; then echo "#$n CERRADO: $(tail -2 "$RT/t")"; continue; fi
    pss=$(awk '/^Pss:/{print int($2/1024)}' /proc/$P/smaps_rollup); anon=$(awk '/^Pss_Anon:/{print int($2/1024)}' /proc/$P/smaps_rollup)
    a=$(awk '{print $14+$15}' /proc/$P/stat); sleep 2; b=$(awk '{print $14+$15}' /proc/$P/stat)
    echo "#$n $(grep ms "$RT/t" | paste -sd' ') | PSS $pss MB (anónima $anon) | CPU en 2 s: $((b-a)) tics"
    kill $P; wait $P 2>/dev/null
  done
done
