#!/usr/bin/env bash
# Runs the Wayland clipboard tests on a headless weston of their own (fake seat, kiosk shell),
# never on the desktop's compositor. The compositor's output goes nowhere and it is killed on exit.
set -euo pipefail
cd "$(dirname "$0")/.."
command -v weston >/dev/null || { echo "weston is not installed" >&2; exit 1; }
run=$(mktemp -d "${TMPDIR:-/tmp}/rusty-wl.XXXXXX")
chmod 700 "$run"
sock=rusty-clipboard-test
pid=
cleanup() {
    [ -n "$pid" ] && kill "$pid" 2>/dev/null && wait "$pid" 2>/dev/null
    rm -rf "$run"
}
trap cleanup EXIT INT TERM
XDG_RUNTIME_DIR="$run" timeout 600 weston --backend=headless --fake-seat --shell=kiosk --no-config \
    --socket="$sock" --idle-time=0 >/dev/null 2>&1 &
pid=$!
for _ in $(seq 100); do [ -S "$run/$sock" ] && break; sleep .05; done
[ -S "$run/$sock" ] || { echo "weston did not start" >&2; exit 1; }
# Each test opens windows that take the keyboard from the others: one at a time.
env -u WAYLAND_DISPLAY -u DISPLAY XDG_RUNTIME_DIR="$run" RUSTYOFFICE_WAYLAND_TEST_DISPLAY="$sock" \
    cargo test -j8 -p app clipboard::tests "$@" -- --test-threads=1
