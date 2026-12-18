#!/bin/bash
# Checks what the Linux binary asks of the system it runs on: no glibc symbol newer than
# the documented baseline (README: glibc 2.35, Ubuntu 22.04), and no shared library
# beyond the C library, libgcc and fontconfig, which every desktop distribution has.
# A new library here must also be added to the package dependencies (linux.sh, the
# PKGBUILD in manifiestos.sh) and to this list.
# Usage: herramientas/paquetes/elf-check.sh BINARY [MAX_GLIBC]   (needs binutils)
set -euo pipefail
BIN=${1:?binary}; MAX=${2:-2.35}
ALLOWED=" libc.so.6 libm.so.6 libgcc_s.so.1 libfontconfig.so.1 libdl.so.2 libpthread.so.0 librt.so.1 "
ALLOWED+="ld-linux-x86-64.so.2 ld-linux-aarch64.so.1 "
fail() { echo "ELF CHECK FAIL: $*" >&2; exit 1; }

need=$(LC_ALL=C readelf -d "$BIN" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p')
[ -n "$need" ] || fail "$BIN has no dynamic section (or readelf failed)"
for l in $need; do
  case $ALLOWED in *" $l "*) ;; *) fail "$BIN needs $l, which is not in the allowed list" ;; esac
done
echo "Libraries: $(echo $need)"

newest=$(LC_ALL=C objdump -T "$BIN" | grep -o 'GLIBC_[0-9][0-9.]*' | sed 's/GLIBC_//' | sort -uV | tail -1)
[ -n "$newest" ] || fail "no versioned glibc symbols found in $BIN"
[ "$(printf '%s\n%s\n' "$newest" "$MAX" | sort -V | tail -1)" = "$MAX" ] || {
  LC_ALL=C objdump -T "$BIN" | grep "GLIBC_$newest" >&2
  fail "$BIN needs glibc $newest, newer than the $MAX baseline"
}
echo "Newest glibc symbol: $newest (baseline $MAX)"
