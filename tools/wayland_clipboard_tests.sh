#!/usr/bin/env bash
# Runs the Wayland clipboard tests on a weston of their own with the kiosk shell (which gives the
# keyboard to the newest window), never on the desktop's compositor. Weston 15 and later run
# headless with a fake seat. Older ones have no seat when headless and no --fake-seat (Ubuntu
# 26.04 ships weston 14): there weston's X11 backend runs in a private Xvfb, whose keyboard is the
# seat. Their output goes to a log capped at 64 KiB, shown if something fails; everything started
# here is killed on exit.
set -euo pipefail
cd "$(dirname "$0")/.."
command -v weston >/dev/null || { echo "weston is not installed" >&2; exit 1; }
run=$(mktemp -d "${TMPDIR:-/tmp}/rusty-wl.XXXXXX")
chmod 700 "$run"
sock=rusty-clipboard-test
log=$run/compositor.log
pid=
xpid=
stop() {
    if [ -n "$1" ]; then
        kill "$1" 2>/dev/null || true
        wait "$1" 2>/dev/null || true
    fi
}
cleanup() {
    stop "$pid"
    stop "$xpid"
    rm -rf "$run"
}
trap cleanup EXIT
trap 'exit 130' INT TERM
show_log() {
    echo "--- compositor messages ---" >&2
    cat "$log" >&2 2>/dev/null || true
}
# The capped log: what goes past 64 KiB is read and dropped, so nothing ever blocks or grows.
exec 3> >(stdbuf -o0 head -c 65536 >"$log"; exec cat >/dev/null)
clean=(env -u WAYLAND_DISPLAY -u WAYLAND_SOCKET -u DISPLAY XDG_RUNTIME_DIR="$run")
help=$(weston --help 2>&1 || true)
if [[ $help == *--fake-seat* ]]; then
    backend=(--backend=headless --fake-seat)
else
    command -v Xvfb >/dev/null || {
        echo "$(weston --version 2>&1 | head -1) has no --fake-seat (weston 15 and later); install Xvfb to run it on X11" >&2
        exit 1
    }
    # Xvfb takes a free display and writes its number when it is ready.
    "${clean[@]}" timeout 600 Xvfb -displayfd 4 -screen 0 1280x800x24 -nolisten tcp 4>"$run/display" >&3 2>&3 &
    xpid=$!
    for _ in $(seq 200); do
        [ -s "$run/display" ] && break
        kill -0 "$xpid" 2>/dev/null || break
        sleep .05
    done
    n=$(tr -dc 0-9 <"$run/display")
    [ -n "$n" ] || { echo "Xvfb did not start" >&2; show_log; exit 1; }
    clean+=(DISPLAY=":$n")
    backend=(--backend=x11 --renderer=pixman)
fi
"${clean[@]}" timeout 600 weston "${backend[@]}" --shell=kiosk --no-config --socket="$sock" --idle-time=0 >&3 2>&3 &
pid=$!
exec 3>&-
for _ in $(seq 200); do
    [ -S "$run/$sock" ] && break
    kill -0 "$pid" 2>/dev/null || break
    sleep .05
done
if ! [ -S "$run/$sock" ]; then
    echo "weston did not start" >&2
    stop "$pid"
    pid=
    sleep .2
    show_log
    exit 1
fi
# Each test opens windows that take the keyboard from the others: one at a time.
env -u WAYLAND_DISPLAY -u DISPLAY XDG_RUNTIME_DIR="$run" RUSTYOFFICE_WAYLAND_TEST_DISPLAY="$sock" \
    cargo test -j8 -p app clipboard::tests "$@" -- --test-threads=1 || { show_log; exit 1; }
