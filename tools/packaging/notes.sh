#!/bin/bash
# Writes the release notes' header: what to download for each system and how to install
# it. GitHub appends the list of changes. Usage: tools/packaging/notes.sh VERSION DIST_DIR
set -euo pipefail
V=${1:?version}; D=${2:?dist dir}
tam() { [ -f "$D/$1" ] && du -h "$D/$1" | cut -f1 || echo "?"; }
# File names as published: GitHub turns the Debian `~` into `.`.
DV=${V/-/.}
PV=${V/-/}; PV=${PV//-/_}
cat <<NOTES
**RustyOffice $V** is a pre-release: RustyOffice is pre-alpha, so keep backups of anything important.
Nothing here changes your default applications; RustyWriter, RustyCalc, RustyImpress and RustyDraw appear in "Open with".

### Downloads
| System | File | Size |
|---|---|---|
| Windows x64 (installer) | \`rustyoffice-$V-windows-x64-setup.exe\` | $(tam rustyoffice-$V-windows-x64-setup.exe) |
| Windows x64 (portable) | \`rustyoffice-$V-windows-x64.zip\` | $(tam rustyoffice-$V-windows-x64.zip) |
| Windows Arm64 (installer) | \`rustyoffice-$V-windows-arm64-setup.exe\` | $(tam rustyoffice-$V-windows-arm64-setup.exe) |
| Windows Arm64 (portable) | \`rustyoffice-$V-windows-arm64.zip\` | $(tam rustyoffice-$V-windows-arm64.zip) |
| macOS 11+ (Apple silicon and Intel) | \`rustyoffice-$V-macos-universal.dmg\` | $(tam rustyoffice-$V-macos-universal.dmg) |
| Debian, Ubuntu (x86_64 / arm64) | \`rustyoffice_${DV}_amd64.deb\` / \`rustyoffice_${DV}_arm64.deb\` | $(tam rustyoffice_${DV}_amd64.deb) |
| Fedora, openSUSE (x86_64 / aarch64) | \`rustyoffice-*.x86_64.rpm\` / \`rustyoffice-*.aarch64.rpm\` | |
| Arch Linux (x86_64 / aarch64) | \`rustyoffice-bin-$PV-1-x86_64.pkg.tar.zst\` / \`rustyoffice-bin-$PV-1-aarch64.pkg.tar.zst\` | $(tam rustyoffice-bin-$PV-1-x86_64.pkg.tar.zst) |
| Any Linux, Flatpak (x86_64 / aarch64) | \`rustyoffice-$V-linux-x86_64.flatpak\` / \`rustyoffice-$V-linux-aarch64.flatpak\` | $(tam rustyoffice-$V-linux-x86_64.flatpak) |
| Any Linux (x86_64 / aarch64) | \`RustyOffice-$V-x86_64.AppImage\` / \`RustyOffice-$V-aarch64.AppImage\` | $(tam RustyOffice-$V-x86_64.AppImage) |
| Any Linux, no root (x86_64 / aarch64) | \`rustyoffice-$V-linux-x86_64.tar.gz\` / \`rustyoffice-$V-linux-aarch64.tar.gz\` | $(tam rustyoffice-$V-linux-x86_64.tar.gz) |

Before publishing, every package was installed and run automatically on Debian 12 and 13, Ubuntu 22.04 and 24.04, Fedora, openSUSE Leap and Tumbleweed and Arch Linux (x86_64 and aarch64, Arch x86_64 only), Windows x64 and Arm64, and macOS on Apple silicon and Intel. Linux builds need glibc 2.35 or later.

\`SHA256SUMS\` has the checksums of every file. \`manifests.tar.gz\` holds draft Flatpak, winget, Homebrew and AUR manifests; they are not published anywhere yet.

### Installing
- **Windows:** run the installer (no administrator rights needed). Windows SmartScreen may warn that the publisher is unknown, because the installer is not code-signed yet: click *More info* and *Run anyway*. The \`.zip\` runs without installing: unzip it and open \`rustyoffice.exe\`.
- **macOS:** open the \`.dmg\` and drag RustyOffice to Applications. It is not notarised by Apple yet, so the first time Control-click it, choose *Open* and confirm; on macOS 15 or later, try once and then click *Open Anyway* in System Settings > Privacy & Security.
- **Linux:** \`sudo apt install ./rustyoffice_${DV}_amd64.deb\`, \`sudo dnf install ./rustyoffice-*.rpm\`, \`sudo zypper install ./rustyoffice-*.rpm\`, \`sudo pacman -U ./rustyoffice-bin-*.pkg.tar.zst\`, \`flatpak install --user ./rustyoffice-*.flatpak\` (it fetches the runtime from Flathub), or make the AppImage executable and run it. The \`.tar.gz\` installs into \`~/.local\` without root: unpack it and run \`./install.sh\` (\`./install.sh --uninstall\` removes it).
NOTES
