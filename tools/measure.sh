#!/bin/bash
# Measures startup, memory (PSS) and idle CPU in an invisible Wayland compositor.
# Usage: measure.sh BINARY [--component C] FILE...   (RUNS=n runs, 3 by default)
# With `-` as the file it starts without one (the launcher, or the empty component).
# The binary gets the old flag and variable names too, which every version understands, so
# bench.sh --against can measure builds from before the English names.
B=$(realpath "$1"); shift
C=()
case "${1:-}" in --component | --componente) C=(--componente "$2"); shift 2 ;; esac
RT=$(mktemp -d); trap 'kill $P $(child) $W 2>/dev/null; rm -rf "$RT"' EXIT
export XDG_RUNTIME_DIR=$RT; chmod 700 "$RT"
# Recent files from the measurement do not go into the user's.
export XDG_STATE_HOME=$RT/state
weston --backend=headless --socket=measure --width=1600 --height=1000 --idle-time=0 >/dev/null 2>&1 & W=$!
for _ in $(seq 50); do [ -S "$RT/measure" ] && break; sleep .1; done
# The process of this binary started in this compositor by the launcher, if there is one.
child() {
  local q
  for q in $(pgrep -f -- "^$B --component"); do
    [ "$q" != "$P" ] && tr '\0' '\n' </proc/$q/environ 2>/dev/null | grep -qx "XDG_RUNTIME_DIR=$RT" && { echo $q; return 0; }
  done
  return 1
}
n=0
for f in "$@"; do
  n=$((n+1))
  A=("${C[@]}"); [ "$f" != - ] && A+=("$f")
  for v in $(seq "${RUNS:-${VECES:-3}}"); do
    env -u DISPLAY WAYLAND_DISPLAY=measure RUSTYOFFICE_MEASURE=1 OFICINA_MEDIR=1 "$B" "${A[@]}" 2>"$RT/t" & P=$!
    # Until it has finished reading (60 s at most), plus a second to settle. "completo" is
    # what the app prints on stderr when the document is fully read.
    followed=; w=0
    for _ in $(seq 600); do
      grep -q completo "$RT/t" 2>/dev/null && break
      if ! kill -0 $P 2>/dev/null; then
        # The launcher hands a file to its component's process and exits: follow that one.
        q=$(child) || break
        P=$q; followed=1
      fi
      # Older builds do not pass it their stderr: 5 s instead of its timings.
      if [ -n "$followed" ] && ! grep -q ms "$RT/t" 2>/dev/null; then w=$((w+1)); [ $w -ge 50 ] && break; fi
      sleep .1
    done
    sleep 1
    # A launcher that had already handed the file over by the time the reading finished.
    kill -0 $P 2>/dev/null || { q=$(child) && P=$q; }
    if ! kill -0 $P 2>/dev/null; then echo "#$n CLOSED: $(tail -2 "$RT/t")"; continue; fi
    pss=$(awk '/^Pss:/{print int($2/1024)}' /proc/$P/smaps_rollup); anon=$(awk '/^Pss_Anon:/{print int($2/1024)}' /proc/$P/smaps_rollup)
    a=$(awk '{print $14+$15}' /proc/$P/stat); sleep 2; b=$(awk '{print $14+$15}' /proc/$P/stat)
    echo "#$n $(grep ms "$RT/t" | paste -sd' ') | PSS $pss MB (anonymous $anon) | CPU over 2 s: $((b-a)) ticks"
    kill $P; wait $P 2>/dev/null
    while kill -0 $P 2>/dev/null; do sleep .05; done
  done
done
