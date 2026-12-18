#!/bin/bash
# Writes draft manifests for Flatpak, winget, Homebrew and the AUR that point at the
# release's files and checksums. They are not submitted anywhere: they are a starting
# point for whoever publishes in those stores.
# Usage: herramientas/paquetes/manifiestos.sh VERSION DIST_DIR OUT_DIR
set -euo pipefail
V=${1:?version}; D=${2:?dist dir}; O=${3:?out dir}
URL=https://github.com/mixtoko/rustyoffice/releases/download/v$V
suma() { sha256sum "$D/$1" | cut -d' ' -f1; }
mkdir -p "$O/flatpak" "$O/winget" "$O/homebrew" "$O/aur"
DESC="Fast, lightweight office suite for Word, Excel and PowerPoint files (pre-alpha)"

# Flatpak: repackages the portable Linux build. Flathub prefers building from source;
# that needs the crates vendored with flatpak-cargo-generator.
cat > "$O/flatpak/io.github.mixtoko.rustyoffice.yml" <<YML
app-id: io.github.mixtoko.rustyoffice
runtime: org.freedesktop.Platform
runtime-version: '24.08'
sdk: org.freedesktop.Sdk
command: rustyoffice
finish-args:
  - --socket=wayland
  - --socket=fallback-x11
  - --share=ipc
  - --filesystem=home
modules:
  - name: rustyoffice
    buildsystem: simple
    build-commands:
      - install -Dm755 bin/rustyoffice /app/bin/rustyoffice
      - for c in rustywriter rustycalc rustyimpress rustydraw; do ln -s rustyoffice /app/bin/\$c; done
      - for c in rustyoffice rustywriter rustycalc rustyimpress rustydraw; do install -Dm644 share/icons/hicolor/scalable/apps/\$c.svg /app/share/icons/hicolor/scalable/apps/io.github.mixtoko.\$c.svg; done
      - for c in rustyoffice rustywriter rustycalc rustyimpress rustydraw; do bin/rustyoffice --escritorio \$c \$c | sed "s/^Icon=.*/Icon=io.github.mixtoko.\$c/" > \$c.desktop; install -Dm644 \$c.desktop /app/share/applications/io.github.mixtoko.\$c.desktop; done
      - install -Dm644 share/metainfo/io.github.mixtoko.rustyoffice.metainfo.xml /app/share/metainfo/io.github.mixtoko.rustyoffice.metainfo.xml
    sources:
      - type: archive
        only-arches: [x86_64]
        url: $URL/rustyoffice-$V-linux-x86_64.tar.gz
        sha256: $(suma rustyoffice-$V-linux-x86_64.tar.gz)
      - type: archive
        only-arches: [aarch64]
        url: $URL/rustyoffice-$V-linux-aarch64.tar.gz
        sha256: $(suma rustyoffice-$V-linux-aarch64.tar.gz)
YML

# winget: the Inno Setup installers, per user.
W=$O/winget/manifests/m/mixtoko/RustyOffice/$V
mkdir -p "$W"
cat > "$W/mixtoko.RustyOffice.yaml" <<YML
PackageIdentifier: mixtoko.RustyOffice
PackageVersion: $V
DefaultLocale: en-US
ManifestType: version
ManifestVersion: 1.9.0
YML
cat > "$W/mixtoko.RustyOffice.installer.yaml" <<YML
PackageIdentifier: mixtoko.RustyOffice
PackageVersion: $V
InstallerType: inno
Scope: user
InstallModes: [interactive, silent, silentWithProgress]
UpgradeBehavior: install
FileExtensions: [docx, docm, dotx, odt, rtf, doc, xlsx, xlsm, ods, csv, xls, pptx, ppsx, odp, ppt]
Installers:
  - Architecture: x64
    InstallerUrl: $URL/rustyoffice-$V-windows-x64-setup.exe
    InstallerSha256: $(suma rustyoffice-$V-windows-x64-setup.exe | tr a-f A-F)
  - Architecture: arm64
    InstallerUrl: $URL/rustyoffice-$V-windows-arm64-setup.exe
    InstallerSha256: $(suma rustyoffice-$V-windows-arm64-setup.exe | tr a-f A-F)
ManifestType: installer
ManifestVersion: 1.9.0
YML
cat > "$W/mixtoko.RustyOffice.locale.en-US.yaml" <<YML
PackageIdentifier: mixtoko.RustyOffice
PackageVersion: $V
PackageLocale: en-US
Publisher: RustyOffice contributors
PackageName: RustyOffice
License: MPL-2.0
LicenseUrl: https://github.com/mixtoko/rustyoffice/blob/main/LICENSE
PackageUrl: https://github.com/mixtoko/rustyoffice
ShortDescription: $DESC
Tags: [office, word, excel, powerpoint, docx, xlsx, pptx]
ManifestType: defaultLocale
ManifestVersion: 1.9.0
YML

# Homebrew cask.
cat > "$O/homebrew/rustyoffice.rb" <<RB
cask "rustyoffice" do
  version "$V"
  sha256 "$(suma rustyoffice-$V-macos-universal.dmg)"

  url "https://github.com/mixtoko/rustyoffice/releases/download/v#{version}/rustyoffice-#{version}-macos-universal.dmg"
  name "RustyOffice"
  desc "$DESC"
  homepage "https://github.com/mixtoko/rustyoffice"

  depends_on macos: ">= :big_sur"

  app "RustyOffice.app"
  binary "#{appdir}/RustyOffice.app/Contents/MacOS/rustyoffice"

  zap trash: [
    "~/Library/Application Support/rustyoffice",
    "~/Library/Caches/rustyoffice",
  ]
end
RB

# AUR: rustyoffice-bin, from the portable builds.
PV=${V//-/_}
cat > "$O/aur/PKGBUILD" <<PKG
# Draft: not submitted to the AUR.
pkgname=rustyoffice-bin
pkgver=$PV
_ver=$V
pkgrel=1
pkgdesc="$DESC"
arch=('x86_64' 'aarch64')
url="https://github.com/mixtoko/rustyoffice"
license=('MPL-2.0' 'OFL-1.1')
depends=('fontconfig' 'gcc-libs' 'glibc')
optdepends=('xdg-utils: open links and PDFs' 'libreoffice: view formats RustyOffice cannot read yet')
provides=('rustyoffice')
conflicts=('rustyoffice')
source_x86_64=("$URL/rustyoffice-\$_ver-linux-x86_64.tar.gz")
source_aarch64=("$URL/rustyoffice-\$_ver-linux-aarch64.tar.gz")
sha256sums_x86_64=('$(suma rustyoffice-$V-linux-x86_64.tar.gz)')
sha256sums_aarch64=('$(suma rustyoffice-$V-linux-aarch64.tar.gz)')

package() {
  cd "rustyoffice-\$_ver-linux-\$CARCH"
  install -Dm755 bin/rustyoffice "\$pkgdir/usr/bin/rustyoffice"
  for c in \$(bin/rustyoffice --componentes); do
    [ "\$c" = rustyoffice ] || ln -s rustyoffice "\$pkgdir/usr/bin/\$c"
    install -Dm644 "share/icons/hicolor/scalable/apps/\$c.svg" "\$pkgdir/usr/share/icons/hicolor/scalable/apps/\$c.svg"
    install -dm755 "\$pkgdir/usr/share/applications"
    bin/rustyoffice --escritorio "\$c" "/usr/bin/\$c" > "\$pkgdir/usr/share/applications/\$c.desktop"
  done
  install -Dm644 -t "\$pkgdir/usr/share/metainfo" share/metainfo/*.xml
  install -Dm644 -t "\$pkgdir/usr/share/licenses/\$pkgname" share/doc/rustyoffice/LICENSE share/doc/rustyoffice/LICENCIA-*
}
PKG
find "$O" -type f | sort
