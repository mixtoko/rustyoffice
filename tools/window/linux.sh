#!/usr/bin/env bash
# Opens the real windows of RustyOffice on an X server of its own and uses them as a person would:
# a file opened from the desktop with the program already open or dragged to its window, two
# windows at once, a document sent by mail (to a mail program that only says what it gets), and
# copying from and to other programs, LibreOffice too. Then it looks at what was left in the files.
# The last thing is what nobody has saved: the program is told to end, killed or left without its
# X server with changes in it, and two programs at once are offered the same recovery copy.
# Every step is tried even if another failed; the failures are listed at the end.
# It only starts on GitHub Actions, or with --this-machine-is-disposable, although what it opens
# is on a private Xvfb, with a home, a runtime folder and settings that are deleted at the end.
# Usage: tools/window/linux.sh RUSTYOFFICE [--this-machine-is-disposable]
# Needs: xvfb openbox xdotool xclip unzip libreoffice-writer python3-gi gir1.2-gtk-3.0
set -euo pipefail
if [ "${GITHUB_ACTIONS:-}" != true ] && [ "${2:-}" != --this-machine-is-disposable ]; then
    echo "This opens windows and types in them (see the top of the script). Nothing was done." >&2
    exit 2
fi
exe=$(realpath "${1:?the program}")
for p in Xvfb openbox xdotool xclip unzip soffice; do
    command -v "$p" >/dev/null || { echo "$p is not installed" >&2; exit 1; }
done
run=$(mktemp -d "${TMPDIR:-/tmp}/rusty-window.XXXXXX")
chmod 700 "$run"
# With a space and an accent, as the folders of people have.
docs="$run/my dócs"
mkdir -p "$run/home" "$run/run" "$docs"
chmod 700 "$run/run"
log=$run/log
failures=()
pids=()
# Only what was started here, by its number: first asking, then by force. Each one is a `timeout`,
# which passes it on and after 5 seconds ends by force what it runs: it is given time for that.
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
cleanup() {
    [ ${#pids[@]} -eq 0 ] || stop "${pids[@]}"
    [ -z "${office:-}" ] || stop "$office"
    [ -z "${wm:-}" ] || stop "$wm"
    [ -z "${server:-}" ] || stop "$server"
    rm -rf "$run"
}
trap cleanup EXIT
trap 'exit 130' INT TERM
# What the programs say, up to 64 KiB: the rest is read and dropped, so nothing blocks or grows.
exec 3> >(stdbuf -o0 head -c 65536 >"$log"; exec cat >/dev/null)

unset WAYLAND_DISPLAY WAYLAND_SOCKET DISPLAY XAUTHORITY DESKTOP_STARTUP_ID XDG_ACTIVATION_TOKEN
export HOME="$run/home" XDG_RUNTIME_DIR="$run/run" XDG_CONFIG_HOME="$run/home/config" XDG_STATE_HOME="$run/home/state"
export XDG_DATA_HOME="$run/home/data" XDG_CACHE_HOME="$run/home/cache" DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent/bus
export LANG=C.UTF-8 LC_ALL=C.UTF-8

# until_so SECONDS COMMAND...: whether it was so before that time.
until_so() {
    local end=$((SECONDS + $1))
    shift
    while ! "$@"; do
        [ "$SECONDS" -lt "$end" ] || return 1
        sleep .2
    done
}
check() {
    local what=$1
    shift
    if "$@"; then
        echo "  ok: $what"
    else
        echo "  FAILED: $what"
        failures+=("$what")
        # What there is instead, also what was never shown.
        timeout 10 xdotool search --name . getwindowname %@ 2>/dev/null | sort | uniq -c | head -20 || true
    fi
}
# The windows on screen whose title is like that.
windows() { xdotool search --onlyvisible --name "$1" 2>/dev/null || true; }
some() { [ -n "$(windows "$1")" ]; }
count() { [ "$(windows "$1" | wc -l)" -eq "$2" ]; }
# In front, and with the keyboard.
front() {
    local w
    w=$(windows "$1" | head -1)
    [ -n "$w" ] || return 1
    timeout 10 xdotool windowactivate --sync "$w" 2>/dev/null || return 1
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
# Saved: the title of the window no longer has the mark of what is not.
save() {
    keys ctrl+s
    until_so 20 some "^$1 "
}
# has FILE TEXT: what the program itself reads in it. In any case: it puts capitals as one types.
has() {
    local to=$run/read.txt
    [[ $1 != *.xlsx ]] || to=$run/read.csv
    rm -f "$to"
    timeout 60 "$exe" --convert "$1" "$to" >&3 2>&3 </dev/null || return 1
    grep -qiF -- "$2" "$to"
}
lacks() { ! has "$@"; }
# The text of the clipboard in a format, as another program asks for it.
offered() { timeout 10 xclip -selection clipboard -o -t "$1" 2>/dev/null || true; }
offers() { offered "$1" | grep -qF -- "$2"; }
# give FORMAT TEXT: puts it on the clipboard. xclip stays behind until somebody else copies.
give() {
    printf '%s' "$2" | timeout 20 xclip -selection clipboard -i -t "$1" >&3 2>&3 || true
    sleep .3
}
# start COMPONENT FILE: in the background, with its number kept.
start() {
    timeout -k 5 600 "$exe" --component "$1" "$2" >&3 2>&3 </dev/null 3>&- &
    pids+=($!)
}
# As the desktop opens a file: the program with it. If there is a window, it ends at once.
double_click() { timeout -k 5 20 "$exe" "$1" >&3 2>&3 </dev/null; }
# Closes what is open, without asking about what was not saved, and starts clean.
clean() {
    [ ${#pids[@]} -eq 0 ] || stop "${pids[@]}"
    pids=()
    rm -rf "$HOME" "$XDG_RUNTIME_DIR"
    mkdir -p "$HOME" "$XDG_RUNTIME_DIR"
    chmod 700 "$XDG_RUNTIME_DIR"
}
make_file() {
    printf '%s\n' "$2" >"$run/made.${3:-txt}"
    timeout 60 "$exe" --convert "$run/made.${3:-txt}" "$docs/$1" >&3 2>&3 </dev/null
}

desktops() { timeout 5 xdotool get_num_desktops >/dev/null 2>&1; }
# Xvfb takes a free display and writes its number when it is ready.
start_display() {
    rm -f "$run/display"
    timeout -k 5 1700 Xvfb -displayfd 4 -screen 0 1280x800x24 -nolisten tcp 4>"$run/display" >&3 2>&3 3>&- &
    server=$!
    until_so 20 test -s "$run/display" || { echo "Xvfb did not start" >&2; cat "$log" >&2; exit 1; }
    DISPLAY=":$(tr -dc 0-9 <"$run/display")"
    export DISPLAY
    timeout -k 5 1700 openbox --sm-disable >&3 2>&3 3>&- &
    wm=$!
    # It says how many desktops there are once it is ready to take windows.
    until_so 20 desktops || { echo "openbox did not start" >&2; cat "$log" >&2; exit 1; }
    sleep .5
}
start_display
make_file first.docx 'Alpha document.'
make_file second.docx 'Beta document.'
make_file prices.xlsx 'Item,Price' csv
make_file target.docx 'Target.'

echo "A file opened with the program already open"
start rustywriter "$docs/first.docx"
check "the first one opens" until_so 40 some '^first.docx .*RustyWriter$'
check "the second run hands it over and ends" double_click "$docs/second.docx"
check "it is seen" until_so 20 some '^second.docx .*RustyWriter$'
check "in the same window" count ' .*RustyWriter$' 1
check "opening the first one again goes to it" double_click "$docs/first.docx"
check "and it is the one that is seen" until_so 20 some '^first.docx .*RustyWriter$'
clean

echo "A file dragged to the window"
# What a file manager does: a window with something in it that is a file when it is dragged.
cat >"$run/source.py" <<'X'
import pathlib, sys
import gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gdk, Gtk
w = Gtk.Window(title="drag-source")
b = Gtk.EventBox()
b.add(Gtk.Label(label="file"))
b.drag_source_set(Gdk.ModifierType.BUTTON1_MASK, [], Gdk.DragAction.COPY)
b.drag_source_add_uri_targets()
b.connect("drag-data-get", lambda _w, _c, data, _i, _t: data.set_uris([pathlib.Path(sys.argv[1]).as_uri()]))
w.add(b)
w.set_default_size(160, 120)
w.show_all()
Gtk.main()
X
start rustywriter "$docs/first.docx"
check "the program opens" until_so 40 some '^first.docx .*RustyWriter$'
GDK_BACKEND=x11 timeout -k 5 120 python3 "$run/source.py" "$docs/second.docx" >&3 2>&3 </dev/null 3>&- &
pids+=($!)
check "and the other one" until_so 30 some '^drag-source$'
to=$(windows '^first.docx .*RustyWriter$' | head -1)
from=$(windows '^drag-source$' | head -1)
if [ -n "$to" ] && [ -n "$from" ]; then
    xdotool windowsize "$to" 800 600 windowmove "$to" 400 60 windowmove "$from" 20 60 || true
    sleep 1
    # A person moves it bit by bit, and the programs talk to each other as it goes.
    xdotool mousemove --window "$from" 80 60 mousedown 1 || true
    sleep .3
    for x in 100 130 160 220 300 400 500 600 700 760 800; do
        xdotool mousemove "$x" 400 || true
        sleep .1
    done
    sleep .5
    xdotool mouseup 1 || true
    check "it is opened there" until_so 20 some '^second.docx .*RustyWriter$'
    check "and in no other window" count ' .*RustyWriter$' 1
fi
clean

echo "Sent by mail"
# Before the one of the system: it opens nothing, and keeps what it was given.
mkdir -p "$run/bin"
printf '#!/bin/sh\nprintf "%%s\\n" "$@" >"%s/mail.part"\ncp "$2" "%s/mail.docx"\nmv "%s/mail.part" "%s/mail.txt"\n' "$run" "$run" "$run" "$run" >"$run/bin/xdg-email"
chmod +x "$run/bin/xdg-email"
PATH=$run/bin:$PATH start rustywriter "$docs/first.docx"
check "the program opens" until_so 40 some '^first.docx .*RustyWriter$'
if front ' .*RustyWriter$'; then
    keys shift+Escape
    write 'send by email'
    keys Return
    check "the mail program is called" until_so 20 test -s "$run/mail.txt"
    check "with a file attached" grep -qx -- --attach "$run/mail.txt"
    check "of the same name" grep -q '/first.docx$' "$run/mail.txt"
    check "that is the document" has "$run/mail.docx" 'Alpha document.'
fi
clean

echo "Two windows at once"
start rustywriter "$docs/first.docx"
check "the text one opens" until_so 40 some '^first.docx .*RustyWriter$'
start rustycalc "$docs/prices.xlsx"
check "the sheet one opens" until_so 40 some '^prices.xlsx .*RustyCalc$'
check "the text one is still there" some '^first.docx .*RustyWriter$'
if front ' .*RustyWriter$'; then
    keys ctrl+End
    write ' typed-in-text'
fi
if front ' .*RustyCalc$'; then
    keys ctrl+Home Down
    write 'typed-in-sheet'
    keys Return
    check "the sheet is saved" save prices.xlsx
fi
if front ' .*RustyWriter$'; then
    check "the text is saved" save first.docx
fi
check "the text has what was typed in it" has "$docs/first.docx" typed-in-text
check "and not the other" lacks "$docs/first.docx" typed-in-sheet
check "the sheet has its own" has "$docs/prices.xlsx" typed-in-sheet
if front ' .*RustyWriter$'; then
    # Window > New Window, by its name: it has no keys.
    keys shift+Escape
    write 'new window'
    keys Return
    check "a second window of the same program" until_so 20 count 'RustyWriter$' 2
fi
clean

echo "Copying to and from other programs"
start rustywriter "$docs/second.docx"
start rustycalc "$docs/prices.xlsx"
check "both open" until_so 40 some '^prices.xlsx .*RustyCalc$'
check "the text one too" until_so 40 some '^second.docx .*RustyWriter$'
if front ' .*RustyWriter$'; then
    keys ctrl+a ctrl+c
    check "another program gets the text" until_so 10 offers UTF8_STRING 'Beta document.'
    check "and with its formats" offers text/html 'Beta document.'
    give UTF8_STRING 'plain from outside é€'
    keys ctrl+End
    keys ctrl+v
    give text/html '<p>and <b>bold-from-outside</b></p>'
    keys ctrl+v
    check "the text is saved" save second.docx
fi
check "plain text comes in" has "$docs/second.docx" 'plain from outside é€'
check "and a page" has "$docs/second.docx" bold-from-outside
unzip -p "$docs/second.docx" word/document.xml >"$run/second.xml" || true
check "in bold" grep -qE '<w:b( [^>]*)?/>' "$run/second.xml"
if front ' .*RustyCalc$'; then
    give text/html '<table><tr><td>cell-one</td><td>42</td></tr><tr><td>cell-two</td><td>43</td></tr></table>'
    keys ctrl+Home Down Down Down
    keys ctrl+v
    keys ctrl+Home ctrl+a ctrl+c
    check "another program gets the cells" until_so 10 offers UTF8_STRING 'cell-two'
    check "as a table" offers text/html '<td'
    check "the sheet is saved" save prices.xlsx
fi
timeout 60 "$exe" --convert "$docs/prices.xlsx" "$run/prices.csv" >&3 2>&3 </dev/null || true
check "each thing in its cell" grep -qE '^cell-two[;,]43' "$run/prices.csv"
clean

echo "Copying to and from LibreOffice"
make_file libre.odt 'Gamma from LibreOffice.'
mkdir -p "$run/lo/user"
# Without the tip of the day, that takes the keyboard.
cat >"$run/lo/user/registrymodifications.xcu" <<'X'
<?xml version="1.0" encoding="UTF-8"?>
<oor:items xmlns:oor="http://openoffice.org/2001/registry" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
<item oor:path="/org.openoffice.Office.Common/Misc"><prop oor:name="ShowTipOfTheDay" oor:op="fuse"><value>false</value></prop></item>
<item oor:path="/org.openoffice.Office.Common/Misc"><prop oor:name="FirstRun" oor:op="fuse"><value>false</value></prop></item>
</oor:items>
X
# In a group of its own: `soffice` is a script, and what it opens has to end with it.
SAL_USE_VCLPLUGIN=gen setsid timeout -k 5 300 soffice "-env:UserInstallation=file://$run/lo" --norestore --nologo --nolockcheck "$docs/libre.odt" >&3 2>&3 </dev/null 3>&- &
office=$!
start rustywriter "$docs/target.docx"
check "LibreOffice opens" until_so 90 some '^libre.odt.*LibreOffice'
check "and the program" until_so 40 some '^target.docx .*RustyWriter$'
if front '^libre.odt.*LibreOffice'; then
    keys ctrl+a ctrl+c
    if front ' .*RustyWriter$'; then
        keys ctrl+End
        keys ctrl+v
        write ' Delta from here.'
        check "what is pasted is saved" save target.docx
        check "what LibreOffice copies comes in" has "$docs/target.docx" 'Gamma from LibreOffice.'
        keys ctrl+a ctrl+c
    fi
    if front '^libre.odt.*LibreOffice'; then
        keys ctrl+End
        keys ctrl+v
        keys ctrl+s
        check "what is copied here goes into LibreOffice" until_so 20 has "$docs/libre.odt" 'Delta from here.'
    fi
fi
kill -TERM -- "-$office" 2>/dev/null || true
sleep 2
kill -KILL -- "-$office" 2>/dev/null || true
wait "$office" 2>/dev/null || true
office=
clean

# --- What nobody has saved. ---

copies=$XDG_STATE_HOME/rustyoffice/recuperacion
# The program itself, and not the `timeout` it was started with.
program() { pgrep -P "${pids[${1:--1}]}" 2>/dev/null | head -1; }
gone() { [ -n "$1" ] && ! kill -0 "$1" 2>/dev/null; }
# copied N TEXT [EXT]: there are so many copies, each with its data, and in one of them is that text.
copied() {
    local ext=${3:-docx} f n=0 found=
    [ -d "$copies" ] || { [ "$1" -eq 0 ]; return; }
    for f in "$copies"/*."$ext"; do
        [ -f "$f" ] && [ -f "${f%."$ext"}.info" ] || continue
        n=$((n + 1))
        ! has "$f" "$2" || found=yes
    done
    [ "$n" -eq "$1" ] && { [ "$1" -eq 0 ] || [ -n "$found" ]; }
}
# What is on the screen is kept when something fails, to know why.
seen() { timeout 20 import -window root "${WINDOW_PICTURES:-$run}/$1.png" >&3 2>&3 || true; }
# recovered FILE TEXT: started again, the program offers it, Enter takes it, and saved it is in the file.
recovered() {
    start "${3:-rustywriter}" "$docs/second.${1##*.}"
    until_so 40 some "^second.${1##*.} " || return 1
    sleep 1
    seen "offered-$name"
    front "^second.${1##*.} " || return 1
    keys Return
    until_so 20 some "$1 " || { seen "not-recovered-$name"; return 1; }
    front "$1 " || return 1
    save "$1" || { seen "not-saved-$name"; return 1; }
    until_so 20 copied 0 '' "${1##*.}" || { ls -lA "$copies" >&3; return 1; }
    has "$docs/$1" "$2"
}
make_file second.xlsx 'Other,Book' csv

for how in TERM HUP TERM+HUP X; do
    name=$how
    echo "Not saved when it ends: $how"
    make_file first.docx 'Alpha document.'
    cp "$docs/first.docx" "$run/before.docx"
    start rustywriter "$docs/first.docx"
    check "the program opens" until_so 40 some '^first.docx .*RustyWriter$'
    if front ' .*RustyWriter$'; then
        keys ctrl+End
        write " never saved by $how."
        app=$(program || true)
        case $how in
        X)
            # What is left when the server of the desktop falls.
            kill -KILL "$(pgrep -P "$server")" 2>/dev/null || true
            ;;
        TERM+HUP)
            kill -TERM "$app" || true
            kill -HUP "$app" || true
            ;;
        *) kill -"$how" "$app" || true ;;
        esac
        check "it ends by itself" until_so 25 gone "$app"
        check "the document is as it was" cmp "$run/before.docx" "$docs/first.docx"
        check "there is a copy with what was typed" copied 1 "never saved by $how."
        if [ "$how" = X ]; then
            stop "$server" "$wm"
            start_display
        fi
        pids=()
        check "the next time it comes back, and is saved" recovered first.docx "never saved by $how."
    fi
    clean
done

echo "Not saved when it ends: a cell half typed, and another workbook"
name=cells
make_file prices.xlsx 'Item,Price' csv
start rustycalc "$docs/prices.xlsx"
check "the program opens" until_so 40 some '^prices.xlsx .*RustyCalc$'
if front ' .*RustyCalc$'; then
    keys ctrl+Home Down Down Down
    write 'half-a-cell'
    app=$(program || true)
    kill -TERM "$app" || true
    check "it ends by itself" until_so 25 gone "$app"
    check "there is a copy with the cell" copied 1 half-a-cell xlsx
    pids=()
    check "the next time it comes back, and is saved" recovered prices.xlsx half-a-cell rustycalc
fi
clean

echo "Told to end just after saving"
name=saving
for wait in 0 .01 .03 .06 .1 .2; do
    make_file first.docx 'Alpha document.'
    start rustywriter "$docs/first.docx"
    until_so 40 some '^first.docx .*RustyWriter$' || true
    if front ' .*RustyWriter$'; then
        keys ctrl+End
        write ' saved-or-copied'
        app=$(program || true)
        timeout 10 xdotool key --clearmodifiers ctrl+s || true
        sleep "$wait"
        kill -TERM "$app" || true
        until_so 25 gone "$app" || check "it ends by itself" false
        whole() { has "$docs/first.docx" 'Alpha document.' && { has "$docs/first.docx" saved-or-copied || copied 1 saved-or-copied; }; }
        check "after $wait s: in the file or in a copy" whole
        pids=()
    else
        check "after $wait s: the window is there" false
    fi
    clean
done

echo "Killed, with the copy that is made every minute"
name=killed
mkdir -p "$XDG_CONFIG_HOME/rustyoffice"
printf 'recuperacion_minutos=1\n' >"$XDG_CONFIG_HOME/rustyoffice/ajustes"
make_file first.docx 'Alpha document.'
start rustywriter "$docs/first.docx"
check "the program opens" until_so 40 some '^first.docx .*RustyWriter$'
if front ' .*RustyWriter$'; then
    keys ctrl+End
    write ' copied-in-time'
    check "there is a copy" until_so 100 copied 1 copied-in-time
    app=$(program || true)
    kill -KILL "$app" || true
    until_so 10 gone "$app" || true
    pids=()
    # Two that do not know of each other, as in two sandboxes: same copies, different runtime folder.
    echo "Two programs before the same copy"
    XDG_RUNTIME_DIR=$run/run-b
    mkdir -p "$XDG_RUNTIME_DIR"
    chmod 700 "$XDG_RUNTIME_DIR"
    make_file third.docx 'Gamma document.'
    start rustywriter "$docs/third.docx"
    b=${pids[-1]}
    XDG_RUNTIME_DIR=$run/run
    start rustywriter "$docs/second.docx"
    check "both open" until_so 40 some '^second.docx .*RustyWriter$'
    check "each in its window" until_so 40 some '^third.docx .*RustyWriter$'
    sleep 1
    seen both-offered
    one=$(windows '^second.docx ' | head -1)
    two=$(windows '^third.docx ' | head -1)
    if [ -n "$one" ] && [ -n "$two" ]; then
        # One after another without waiting for what the first one does.
        xdotool windowactivate --sync "$one" key Return windowactivate --sync "$two" key Return || true
        check "one of them has it" until_so 20 some 'first.docx '
        sleep 2
        seen both-answered
        check "and only one" count 'first.docx ' 1
        check "there is still a copy, and only one" copied 1 copied-in-time
        if front 'first.docx '; then
            check "it is saved" save first.docx
            check "with everything" has "$docs/first.docx" copied-in-time
            check "and the copy goes away" until_so 20 copied 0 ''
        fi
    else
        check "both windows are there" false
    fi
    kill -0 "$b" 2>/dev/null || check "the second one goes on" false
fi
clean
rm -rf "$run/run-b"

if [ ${#failures[@]} -gt 0 ]; then
    echo
    echo "${#failures[@]} failed:"
    printf '  %s\n' "${failures[@]}"
    echo "--- what the programs said ---"
    cat "$log"
    exit 1
fi
echo "All of it works."
