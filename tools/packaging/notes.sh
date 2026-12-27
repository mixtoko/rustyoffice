#!/bin/bash
# Writes the release notes' header: what to download for each system and how to install
# it. GitHub appends the list of changes. Usage: tools/packaging/notes.sh VERSION DIST_DIR
set -euo pipefail
V=${1:?version}; D=${2:?dist dir}
. "$(dirname "$(realpath "$0")")/version.sh"
tam() { [ -f "$D/$1" ] && du -h "$D/$1" | cut -f1 || echo "?"; }
DV=$(version_deb_published "$V"); PV=$(version_pacman "$V")
STAGE=$(version_stage "$V")
case $STAGE in
  '') WHAT="**RustyOffice $V** is a stable release." ;;
  a*) WHAT="**RustyOffice $V** is a pre-release: it is an $STAGE, so keep backups of anything important." ;;
  *) WHAT="**RustyOffice $V** is a pre-release: it is a $STAGE, so keep backups of anything important." ;;
esac
cat <<NOTES
$WHAT
Nothing here changes your default applications; RustyWriter, RustyCalc, RustyImpress and RustyDraw appear in "Open with".

### Downloads
| System | File | Size |
|---|---|---|
| Windows x64 (installer) | \`rustyoffice-$V-windows-x64-setup.exe\` | $(tam rustyoffice-$V-windows-x64-setup.exe) |
| Windows x64 (portable) | \`rustyoffice-$V-windows-x64.zip\` | $(tam rustyoffice-$V-windows-x64.zip) |
| Windows Arm64 (installer) | \`rustyoffice-$V-windows-arm64-setup.exe\` | $(tam rustyoffice-$V-windows-arm64-setup.exe) |
| Windows Arm64 (portable) | \`rustyoffice-$V-windows-arm64.zip\` | $(tam rustyoffice-$V-windows-arm64.zip) |
| Windows x64 / Arm64 (MSI, for administrators) | \`rustyoffice-$V-windows-x64.msi\` / \`rustyoffice-$V-windows-arm64.msi\` | $(tam rustyoffice-$V-windows-x64.msi) |
| macOS 11+ (Apple silicon and Intel) | \`rustyoffice-$V-macos-universal.dmg\` | $(tam rustyoffice-$V-macos-universal.dmg) |
| Debian, Ubuntu (x86_64 / arm64) | \`rustyoffice_${DV}_amd64.deb\` / \`rustyoffice_${DV}_arm64.deb\` | $(tam rustyoffice_${DV}_amd64.deb) |
| Fedora, openSUSE (x86_64 / aarch64) | \`rustyoffice-*.x86_64.rpm\` / \`rustyoffice-*.aarch64.rpm\` | |
| Arch Linux (x86_64 / aarch64) | \`rustyoffice-bin-$PV-1-x86_64.pkg.tar.zst\` / \`rustyoffice-bin-$PV-1-aarch64.pkg.tar.zst\` | $(tam rustyoffice-bin-$PV-1-x86_64.pkg.tar.zst) |
| Alpine 3.22+ (x86_64 / aarch64) | \`rustyoffice-$V-alpine-x86_64.apk\` / \`rustyoffice-$V-alpine-aarch64.apk\` | $(tam rustyoffice-$V-alpine-x86_64.apk) |
| Any Linux with snapd (x86_64 / aarch64) | \`rustyoffice-$V-linux-x86_64.snap\` / \`rustyoffice-$V-linux-aarch64.snap\` | $(tam rustyoffice-$V-linux-x86_64.snap) |
| Any Linux, Flatpak (x86_64 / aarch64) | \`rustyoffice-$V-linux-x86_64.flatpak\` / \`rustyoffice-$V-linux-aarch64.flatpak\` | $(tam rustyoffice-$V-linux-x86_64.flatpak) |
| Any Linux (x86_64 / aarch64) | \`RustyOffice-$V-x86_64.AppImage\` / \`RustyOffice-$V-aarch64.AppImage\` | $(tam RustyOffice-$V-x86_64.AppImage) |
| Any Linux, no root (x86_64 / aarch64) | \`rustyoffice-$V-linux-x86_64.tar.gz\` / \`rustyoffice-$V-linux-aarch64.tar.gz\` | $(tam rustyoffice-$V-linux-x86_64.tar.gz) |

Before publishing, every package was installed and run automatically on Debian 12 and 13, Ubuntu 22.04, 24.04 and 26.04, Fedora, AlmaLinux 10, openSUSE Leap and Tumbleweed, Alpine and Arch Linux (x86_64 and aarch64, Arch x86_64 only), Windows x64 and Arm64, and macOS on Apple silicon and Intel. Linux builds need glibc 2.35 or later, except the Alpine package, which uses musl.

\`SHA256SUMS\` has the checksums of every file. \`manifests.tar.gz\` holds draft Flatpak, Snap, winget, Scoop, Homebrew and AUR manifests; they are not published anywhere yet.

### Installing
- **Windows:** run the installer (no administrator rights needed). Windows SmartScreen may warn that the publisher is unknown, because the installer is not code-signed yet: click *More info* and *Run anyway*. The \`.msi\` is for unattended installations: \`msiexec /i rustyoffice-$V-windows-x64.msi /qn\` installs for the current user, and with \`ALLUSERS=1\` for everyone. The \`.zip\` runs without installing: unzip it and open \`rustyoffice.exe\`.
- **macOS:** open the \`.dmg\` and drag RustyOffice to Applications. It is not notarised by Apple yet, so the first time Control-click it, choose *Open* and confirm; on macOS 15 or later, try once and then click *Open Anyway* in System Settings > Privacy & Security.
- **Linux:** \`sudo apt install ./rustyoffice_${DV}_amd64.deb\`, \`sudo dnf install ./rustyoffice-*.rpm\`, \`sudo zypper install ./rustyoffice-*.rpm\`, \`sudo pacman -U ./rustyoffice-bin-*.pkg.tar.zst\`, \`sudo apk add --allow-untrusted ./rustyoffice-*.apk\`, \`sudo snap install --dangerous ./rustyoffice-*.snap\` (the package is not in the store, so snapd cannot check who made it), \`flatpak install --user ./rustyoffice-*.flatpak\` (it fetches the runtime from Flathub), or make the AppImage executable and run it. The \`.tar.gz\` installs into \`~/.local\` without root: unpack it and run \`./install.sh\` (\`./install.sh --uninstall\` removes it).
NOTES
