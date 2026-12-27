# Sourced by the scripts here: how each package format writes a version, so that its own tools sort
# 0.13.0-alpha < 0.14.0-beta < 1.0.0-rc.1 < 1.0.0. version-test.sh checks it. Any POSIX shell.

# 1.0.0-rc.1 -> 1.0.0, all that the MSI and macOS take: their pre-releases have the number of the
# release, so what they install over an equal number is an upgrade too.
version_number() { echo "${1%%-*}"; }

# Debian and AppStream: `~` sorts before the end of the text.
version_tilde() { case $1 in *-*) echo "${1%%-*}~${1#*-}" ;; *) echo "$1" ;; esac; }
# GitHub turns the `~` of a file name into `.`.
version_deb_published() { version_tilde "$1" | tr '~' .; }
# RPM's Release: 0.rc.1 in a pre-release, 1 in the release of the same Version.
version_rpm_release() { case $1 in *-*) echo "0.${1#*-}" | tr - . ;; *) echo 1 ;; esac; }
# pacman takes no `-`; letters straight after a number sort before nothing: 1.0.0rc.1 < 1.0.0.
version_pacman() { case $1 in *-*) echo "${1%%-*}$(echo "${1#*-}" | tr - _)" ;; *) echo "$1" ;; esac; }
# apk only knows some suffixes, each with a number: 1.0.0_rc1. A development build of a version comes
# before all its others.
version_apk() {
  case $1 in
    *-alpha*|*-beta*|*-rc*) echo "${1%%-*}_$(echo "${1#*-}" | cut -d- -f1 | tr -d .)" ;;
    *-*) echo "${1%%-*}_alpha0" ;;
    *) echo "$1" ;;
  esac
}

# What a version is, for the descriptions; nothing if it is a release.
version_stage() {
  case $1 in
    *-alpha*) echo "alpha" ;;
    *-beta*) echo "beta" ;;
    *-rc*) echo "release candidate" ;;
    *-*) echo "development build" ;;
  esac
}
# " (beta)" after a summary, and " It is a beta: keep backups." after a description.
version_mark() { s=$(version_stage "$1"); [ -z "$s" ] || echo " ($s)"; }
version_warning() {
  s=$(version_stage "$1")
  case $s in '') ;; a*) echo " It is an $s: keep backups." ;; *) echo " It is a $s: keep backups." ;; esac
}
