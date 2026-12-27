#!/bin/bash
# Checks that every package format sorts our versions as they come out, with the tools of the format
# (dpkg, rpm, vercmp, apk, appstreamcli) where they are installed and, for Debian and Alpine, with their
# rule written here if there is Python. Installs nothing.
# Usage: tools/packaging/version-test.sh
set -euo pipefail
. "$(dirname "$(realpath "$0")")/version.sh"
IN_ORDER=(0.12.1-alpha 0.13.0-alpha 0.14.0-beta 0.14.0-beta.2 0.14.0-beta.10 0.14.0 0.14.1 0.15.0-beta 1.0.0-alpha 1.0.0-beta 1.0.0-rc.1 1.0.0-rc.2 1.0.0-rc.10 1.0.0 1.0.1-beta 1.0.1 1.10.0)
# Not published: built on a release branch, before the version that it becomes.
DEV=(1.0.0-dev.1a2b3c4d 1.0.0)
has() { command -v "$1" >/dev/null 2>&1; }

# Debian Policy 5.6.12 and apk's version.c, for the versions made here.
rule() {  # deb|apk A B
  python3 -I - "$@" <<'PY'
import re, sys
kind, *pair = sys.argv[1:]
def deb(v):
    up, _, rev = v.rpartition("-") if "-" in v else (v, "", "0")
    # The end sorts after `~` and before the rest; letters before what is not a letter.
    order = lambda c: -1 if c == "~" else ord(c) if c.isalpha() else ord(c) + 256
    def key(s):
        out = []
        while s:
            text, number, s = re.match(r"(\D*)(\d*)(.*)", s).groups()
            out.append([order(c) for c in text] + [0])
            out.append([int(number or 0)])
        return out + [[0]]
    return [key(up), key(rev)]
def apk(v):
    m = re.fullmatch(r"(\d+(?:\.\d+)*)(?:_(alpha|beta|pre|rc)(\d*))?", v)
    if not m:
        sys.exit(f"apk does not take {v}")
    return [[int(n) for n in m[1].split(".")], ["alpha", "beta", "pre", "rc", None].index(m[2]), int(m[3] or 0)]
a, b = map({"deb": deb, "apk": apk}[kind], pair)
print("<" if a < b else ">" if a > b else "=")
PY
}
sign() { case $1 in -*) echo "<" ;; 0) echo "=" ;; *) echo ">" ;; esac; }
deb_tool() { if dpkg --compare-versions "$1" lt "$2"; then echo "<"; else echo ">="; fi; }
deb_rule() { rule deb "$1" "$2"; }
apk_tool() { apk version -t "$1" "$2"; }
apk_rule() { rule apk "$1" "$2"; }
pacman_tool() { sign "$(vercmp "$1" "$2")"; }
rpm_tool() { sign "$(rpm --eval "%{lua:print(rpm.vercmp('$1', '$2'))}")"; }
appstream_tool() { appstreamcli vercmp "$1" lt "$2" >/dev/null && echo "<" || echo ">="; }
# Only the numbers: two versions with the same one install over each other.
number_tool() { [ "$(printf '%s\n%s\n' "$1" "$2" | sort -t. -k1,1n -k2,2n -k3,3n | head -1)" = "$1" ] && echo "<" || echo ">"; }
version_rpm() { echo "$(version_number "$1")-$(version_rpm_release "$1")"; }

bad=0
check() {  # NAME FUNCTION_THAT_WRITES FUNCTION_THAT_COMPARES
  local i a b s n=0
  pair() {
    a=$("$2" "$3"); b=$("$2" "$4"); s=$("$1" "$a" "$b") || s="an error"
    n=$((n + 1))
    [ "$s" = "<" ] || { echo "WRONG ORDER in $name: $a $s $b" >&2; bad=1; }
  }
  local name=$1
  for ((i = 1; i < ${#IN_ORDER[@]}; i++)); do pair "$3" "$2" "${IN_ORDER[i - 1]}" "${IN_ORDER[i]}"; done
  pair "$3" "$2" "${DEV[@]}"
  echo "$name: $n pairs, such as $("$2" 0.14.0-beta) < $("$2" 1.0.0-rc.1) < $("$2" 1.0.0)"
}
skip() { echo "$1: not checked, $2 is not here"; }
if has dpkg; then check "Debian (dpkg)" version_tilde deb_tool; elif has python3; then check "Debian (its rule)" version_tilde deb_rule; else skip Debian dpkg; fi
# rpm.vercmp is not in very old ones.
if has rpm && [ "$(rpm --eval "%{lua:print(rpm.vercmp('1', '2'))}" 2>/dev/null)" = -1 ]; then check "RPM (rpm)" version_rpm rpm_tool; else skip RPM rpm; fi
if has vercmp; then check "Arch (vercmp)" version_pacman pacman_tool; else skip Arch vercmp; fi
if has apk; then check "Alpine (apk)" version_apk apk_tool; elif has python3; then check "Alpine (its rule)" version_apk apk_rule; else skip Alpine apk; fi
# Old ones do not take the operator.
if has appstreamcli && appstreamcli vercmp 1 lt 2 >/dev/null 2>&1; then check "AppStream (appstreamcli)" version_tilde appstream_tool; else skip AppStream appstreamcli; fi
check "MSI and macOS (numbers)" version_number number_tool
[ "$bad" -eq 0 ] || exit 1
echo "VERSION TEST OK"
