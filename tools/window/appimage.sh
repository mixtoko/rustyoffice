#!/usr/bin/env bash
# Closes the windows of an AppImage as a person would, on X11 and on Wayland, and looks at what is
# left. The program lives in a mount that goes away with its first process, so that one waits for
# the others: closed, nothing of it may stay, neither a window, nor a process, nor the mount; and
# what it opened has to go on, with its files, when the first window is gone.
# Mounted if this machine has FUSE, and always with --appimage-extract-and-run.
# Every step is tried even if another failed; the failures are listed at the end.
# It only starts on GitHub Actions, or with --this-machine-is-disposable, although what it opens
# is on a private Xvfb, with a home, a runtime folder and settings that are deleted at the end. For
# Wayland, weston runs inside that Xvfb: without a screen it has no keyboard before its version 15.
# Usage: tools/window/appimage.sh APPIMAGE [--this-machine-is-disposable]
# With WINDOW_PICTURES=FOLDER, what was on the screen at each failure is left there.
# Needs: xvfb openbox xdotool weston imagemagick python3, and fuse3 for the mount
set -euo pipefail
if [ "${GITHUB_ACTIONS:-}" != true ] && [ "${2:-}" != --this-machine-is-disposable ]; then
    echo "This opens windows and types in them (see the top of the script). Nothing was done." >&2
    exit 2
fi
given=$(realpath "${1:?the AppImage}")
for p in Xvfb openbox xdotool weston import python3; do
    command -v "$p" >/dev/null || { echo "$p is not installed" >&2; exit 1; }
done
run=$(mktemp -d "${TMPDIR:-/tmp}/rusty-appimage.XXXXXX")
run=$(realpath "${run:?}")
chmod 700 "$run"
docs=$run/docs
# Of its own, to know its processes by where they are.
app=$run/RustyOffice.AppImage
mkdir -p "$run/home" "$run/run" "$run/tmp" "$docs"
chmod 700 "$run/run"
log=$run/log
failures=()
pids=()
how=()
server='' wm='' weston=''

# The processes of the AppImage: the program, wherever it is unpacked, and the one that serves the mount.
ours() { find /proc/[0-9]* -maxdepth 1 -name exe \( -lname "$run/*" -o -lname '*/.mount_Rusty*' \) -printf '%h\n' 2>/dev/null | sed 's|.*/||' || true; }
mounts() { awk -v run="$run/" 'index($2, run) == 1 || $2 ~ /\/\.mount_Rusty/ { print $2 }' /proc/self/mounts; }
# Only what was started here, by its number: first asking, then by force.
stop() {
    local p
    for p in "$@"; do kill "$p" 2>/dev/null || true; done
    for p in "$@"; do
        for _ in $(seq 80); do
            kill -0 "$p" 2>/dev/null || break
            sleep .1
        done
        kill -KILL "$p" 2>/dev/null || true
        wait "$p" 2>/dev/null || true
    done
}
# Whether everything started has ended, and not by a fault of its own. A shell says it without failing.
ends_well() {
    local p r
    for p in "${pids[@]}"; do
        r=0
        wait "$p" || r=$?
        case $r in 0 | 143) ;; *) echo "    process $p ended with $r"; return 1 ;; esac
    done
}
# Whatever a case left, so that the next one starts clean.
clean() {
    local p m
    [ ${#pids[@]} -eq 0 ] || stop "${pids[@]}"
    pids=()
    for p in $(ours); do kill -KILL "$p" 2>/dev/null || true; done
    for m in $(mounts); do fusermount3 -uz "$m" 2>/dev/null || fusermount -uz "$m" 2>/dev/null || true; done
    rm -rf "${run:?}/home" "${run:?}/tmp"
    mkdir -p "$run/home" "$run/tmp"
    # Not the socket of weston, that is there too.
    rm -f "${run:?}"/run/rusty{office,writer,calc,impress,draw}.sock
}
cleanup() {
    clean
    [ -z "$weston" ] || stop "$weston"
    [ -z "$wm" ] || stop "$wm"
    [ -z "$server" ] || stop "$server"
    rm -rf "${run:?}"
}
trap cleanup EXIT
trap 'exit 130' INT TERM
# What the programs say, up to 64 KiB: the rest is read and dropped, so nothing blocks or grows.
exec 3> >(stdbuf -o0 head -c 65536 >"$log"; exec cat >/dev/null)

unset WAYLAND_DISPLAY WAYLAND_SOCKET DISPLAY XAUTHORITY DESKTOP_STARTUP_ID XDG_ACTIVATION_TOKEN
unset APPIMAGE APPDIR APPIMAGE_EXTRACT_AND_RUN ARGV0
export HOME="$run/home" XDG_RUNTIME_DIR="$run/run" XDG_CONFIG_HOME="$run/home/config" XDG_STATE_HOME="$run/home/state"
export XDG_DATA_HOME="$run/home/data" XDG_CACHE_HOME="$run/home/cache" DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent/bus
export LANG=C.UTF-8 LC_ALL=C.UTF-8 TMPDIR="$run/tmp"
cp "$given" "$app"
chmod 755 "$app"

# until_so SECONDS COMMAND...: whether it was so before that time.
until_so() {
    local end=$((SECONDS + $1))
    shift
    while ! "$@"; do
        [ "$SECONDS" -lt "$end" ] || return 1
        sleep .2
    done
}
not() { ! "$@"; }
check() {
    local what=$1 p
    shift
    if "$@"; then
        echo "  ok: $what"
        return
    fi
    echo "  FAILED: $what"
    failures+=("$name: $what")
    # Why: what was on the screen, and what of it was running.
    [ -z "${WINDOW_PICTURES:-}" ] || timeout 20 import -window root "$WINDOW_PICTURES/appimage-${#failures[@]}.png" >&3 2>&3 || true
    for p in $(ours); do
        echo "    running: $p $({ tr '\0' ' ' <"/proc/$p/cmdline"; } 2>/dev/null || true)"
    done
    mounts | sed 's/^/    mounted: /'
}

# --- The windows. Each component has one, called by its id. ---

title() {
    case $1 in
    rustyoffice) echo '^RustyOffice$' ;;
    rustywriter) echo 'RustyWriter$' ;;
    rustycalc) echo 'RustyCalc$' ;;
    esac
}
# window COMPONENT [TITLE]: the one of X that has it, its own or that of the output of weston where it goes.
window() {
    if [ "$on" = x11 ]; then
        xdotool search --onlyvisible --name "${2:-$(title "$1")}" 2>/dev/null | head -1 || true
    elif [ "$1" = rustycalc ]; then
        echo "${outputs[1]}"
    else
        echo "${outputs[0]}"
    fi
}
# An output of weston with nothing on it is of one colour, or a few more with the pointer.
colours() { timeout 20 import -window "$1" -format %k info: 2>/dev/null || echo 0; }
is_there() {
    if [ "$on" = x11 ]; then
        [ -n "$(window "$1")" ]
    else
        [ "$(colours "$(window "$1")")" -gt 60 ]
    fi
}
picture() { timeout 20 import -window "$1" -depth 8 rgb:- 2>/dev/null | cksum; }
differs() { [ "$(picture "$1")" != "$2" ]; }
# front COMPONENT [TITLE]: with the keyboard. The click is what weston goes by if there are two; the
# launcher is alone, and has buttons there.
front() {
    local w
    w=$(window "$@")
    [ -n "$w" ] || return 1
    # Right after the desktop starts, the first order may be lost, and what waits for it never ends.
    timeout 5 xdotool windowactivate --sync "$w" 2>/dev/null || timeout 10 xdotool windowactivate --sync "$w" 2>/dev/null || return 1
    if [ "$on" = wayland ] && [ "$1" != rustyoffice ]; then
        timeout 10 xdotool mousemove --window "$w" 400 400 click 1 || return 1
    fi
    sleep .5
}
keys() {
    timeout 10 xdotool key --clearmodifiers --delay 60 "$@" || true
    sleep .4
}
write() {
    timeout 20 xdotool type --clearmodifiers --delay 40 "$1" || true
    sleep .4
}
# An order of the program by its name, for those without keys.
order() {
    keys shift+Escape
    write "$1"
    keys Return
}
# close COMPONENT [TITLE]: with the window manager on X11. The shell of weston has no way to do it.
close() {
    front "$@" || return 1
    if [ "$on" = x11 ]; then keys alt+F4; else order 'close window'; fi
}
# Whether it draws something new when it is asked to. The box of the orders leaves the document as it is.
paints() {
    local w before
    front "$@" || return 1
    w=$(window "$@")
    before=$(picture "$w")
    keys shift+Escape
    until_so 10 differs "$w" "$before" || return 1
    keys Escape
}

# --- The program. ---

# In the background, with its number kept.
start() {
    if [ "$on" = x11 ]; then
        timeout -k 5 300 "$app" "${how[@]}" "$@" >&3 2>&3 </dev/null 3>&- &
    else
        timeout -k 5 300 env -u DISPLAY WAYLAND_DISPLAY="$socket" "$app" "${how[@]}" "$@" >&3 2>&3 </dev/null 3>&- &
    fi
    pids+=($!)
}
# The process of a component: not the one that unpacked it, which says the same and waits for it.
program() {
    local p
    for p in $(ours); do
        [ "$(readlink "/proc/$p/exe" 2>/dev/null || true)" != "$app" ] || continue
        if [[ "$({ tr '\0' ' ' <"/proc/$p/cmdline"; } 2>/dev/null || true)" == *"--component $1 "* ]]; then
            echo "$p"
            return
        fi
    done
    return 1
}
runs() { program "$1" >/dev/null; }
opens() { until_so 60 runs "$1" && until_so 60 is_there "$1"; }
nothing_left() { [ -z "$(ours)" ] && [ -z "$(mounts)" ]; }
# The files that a running program came with are where it thinks.
has_files() {
    local p d
    p=$(program "$1") || return 1
    d=$(tr '\0' '\n' <"/proc/$p/environ" | sed -n 's/^APPDIR=//p')
    [ -n "$d" ] && [ -x "$d/AppRun" ] && cmp -s "$d/usr/bin/rustyoffice" "/proc/$p/exe"
}
convert_to() { timeout 60 "$app" "${how[@]}" --convert "$1" "$2" >&3 2>&3 </dev/null; }
make_file() {
    printf '%s\n' "$2" >"$run/made.${3:-txt}"
    convert_to "$run/made.${3:-txt}" "$docs/$1" && return
    echo "$mode: $1 could not be made" >&2
    cat "$log" >&2
    exit 1
}
# has FILE TEXT: what the program itself reads in it.
has() {
    rm -f "${run:?}/read.txt"
    convert_to "$1" "$run/read.txt" || return 1
    grep -qiF -- "$2" "$run/read.txt"
}
# copied TEXT: there is a recovery copy, with its data, that has it.
copied() {
    local f
    for f in "$XDG_STATE_HOME"/rustyoffice/recuperacion/*.docx; do
        if [ -f "$f" ] && [ -f "${f%.docx}.info" ] && has "$f" "$1"; then return 0; fi
    done
    return 1
}
# hand COMPONENT FILE: gives a file to the one that is open, as another run of the program does. If it
# is of another component, that one opens it in a process of its own.
hand() {
    timeout 10 python3 - "$XDG_RUNTIME_DIR/$1.sock" "$2" <<'P'
import os, socket, sys
s = socket.socket(socket.AF_UNIX)
s.settimeout(5)
s.connect(sys.argv[1])
s.sendall(b"oficina1\0" + os.fsencode(sys.argv[2]))
s.shutdown(socket.SHUT_WR)
sys.exit(s.recv(2) != b"ok")
P
}

# --- What is tried. ---

begin() {
    name="$mode, $on: $1"
    echo "$name"
}
# The last window is closed: its component.
the_end() {
    check "it closes" close "$1"
    check "its window goes away" until_so 10 not is_there "$1"
    check "nothing is left running or mounted" until_so 10 nothing_left
    check "and it ends well" ends_well
    clean
}
only_one() {
    begin "the only window"
    # As the desktop opens a file: whoever starts it has no window, and waits for the one that has.
    start "$docs/first.docx"
    check "it opens" opens rustywriter
    if [ "$mode" = mounted ]; then
        check "from a mount" test -n "$(mounts)"
    fi
    the_end rustywriter
}
another_program() {
    begin "another program opened from the first"
    start --component rustywriter "$docs/first.docx"
    check "the first one opens" opens rustywriter
    check "it is given a workbook" hand rustywriter "$docs/prices.xlsx"
    check "and opens the other one" opens rustycalc
    check "the first one closes" close rustywriter
    check "its window goes away" until_so 10 not is_there rustywriter
    # What was going to go wrong has had time to.
    sleep 3
    check "the other one goes on" runs rustycalc
    check "with its window" is_there rustycalc
    check "and its files" has_files rustycalc
    check "and it paints" paints rustycalc
    the_end rustycalc
}
from_the_launcher() {
    begin "opened from the launcher"
    start
    check "the launcher opens" until_so 60 is_there rustyoffice
    if front rustyoffice; then
        # The first of its buttons makes a new text. The launcher is no longer needed then, and goes.
        keys Tab Return
        check "a new text opens" opens rustywriter
        sleep 3
        check "it goes on without the launcher" is_there rustywriter
        check "with its files" has_files rustywriter
        check "and it paints" paints rustywriter
        the_end rustywriter
    else
        check "it can be used" false
        clean
    fi
}
writers() { [ "$(xdotool search --onlyvisible --name 'RustyWriter$' 2>/dev/null | wc -l)" -eq "$1" ]; }
two_windows() {
    begin "two windows of the same program"
    start --component rustywriter "$docs/first.docx"
    check "the first one opens" opens rustywriter
    if front rustywriter; then
        order 'new window'
    fi
    check "there are two" until_so 20 writers 2
    check "the first one closes" close rustywriter '^first.docx .*RustyWriter$'
    check "the other one stays" until_so 10 writers 1
    sleep 3
    check "and goes on" writers 1
    check "with its files" has_files rustywriter
    check "and it paints" paints rustywriter
    the_end rustywriter
}
not_saved() {
    begin "the session ends with something not saved"
    cp "$docs/first.docx" "$run/before.docx"
    start --component rustywriter "$docs/first.docx"
    check "it opens" opens rustywriter
    if front rustywriter; then
        keys ctrl+End
        write ' never saved'
        check "it is told to end" kill -TERM "$(program rustywriter || echo none)"
        check "its window goes away" until_so 10 not is_there rustywriter
        check "nothing is left running or mounted" until_so 20 nothing_left
        check "and it ends well" ends_well
        check "the document is as it was" cmp "$run/before.docx" "$docs/first.docx"
        check "there is a copy with what was typed" copied 'never saved'
    else
        check "it can be used" false
    fi
    clean
}

# Xvfb takes a free display and writes its number when it is ready.
timeout -k 5 1700 Xvfb -displayfd 4 -screen 0 1700x900x24 -nolisten tcp 4>"$run/display" >&3 2>&3 3>&- &
server=$!
until_so 20 test -s "$run/display" || { echo "Xvfb did not start" >&2; cat "$log" >&2; exit 1; }
DISPLAY=":$(tr -dc 0-9 <"$run/display")"
export DISPLAY
timeout -k 5 1700 openbox --sm-disable >&3 2>&3 3>&- &
wm=$!
sleep 1

# Two outputs, each in a window of X, and the workbooks in the second one: the shell shows only one
# window in each.
socket=rusty-appimage-test
outputs=()
both_outputs() {
    # In the order of its settings, as it says them itself.
    mapfile -t outputs < <(sed -n 's/.* x11 output .*, window id \([0-9]*\)$/\1/p' "$log")
    [ ${#outputs[@]} -eq 2 ]
}
start_weston() {
    cat >"$run/weston.ini" <<'I'
[output]
name=X1
mode=800x700
app-ids=rustyoffice,rustywriter

[output]
name=X2
mode=800x700
app-ids=rustycalc
I
    timeout -k 5 1700 weston --backend=x11 --renderer=pixman --shell=kiosk --config="$run/weston.ini" --socket="$socket" --output-count=2 --idle-time=0 >&3 2>&3 3>&- &
    weston=$!
    if ! until_so 20 test -S "$XDG_RUNTIME_DIR/$socket" || ! until_so 20 both_outputs; then
        echo "weston did not start, or not with its two outputs: ${outputs[*]:-none}" >&2
        ls -la "$XDG_RUNTIME_DIR" >&2
        cat "$log" >&2
        exit 1
    fi
    xdotool windowmove "${outputs[0]}" 10 30 windowmove "${outputs[1]}" 850 30
    sleep 1
}

modes=(unpacked)
if timeout 60 "$app" --version >&3 2>&3 </dev/null; then
    modes=(mounted unpacked)
else
    echo "${GITHUB_ACTIONS:+::warning::}This machine cannot mount an AppImage: it is only tried unpacked."
fi
for on in x11 wayland; do
    [ "$on" = x11 ] || start_weston
    for mode in "${modes[@]}"; do
        how=()
        [ "$mode" = mounted ] || how=(--appimage-extract-and-run)
        make_file first.docx 'Alpha document.'
        make_file prices.xlsx 'Item,Price' csv
        only_one
        another_program
        from_the_launcher
        # In weston both would be on the same output.
        [ "$on" != x11 ] || two_windows
        not_saved
    done
done

if [ ${#failures[@]} -gt 0 ]; then
    echo
    echo "${#failures[@]} failed:"
    printf '  %s\n' "${failures[@]}"
    echo "--- what the programs said ---"
    cat "$log"
    exit 1
fi
echo "All of it works."
