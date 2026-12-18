# Packaging matrix: gaps (2026-12-18)

Goal: packages people can install on the most common systems, each one installed and run
automatically before a release is published.

## Before this wave

`release.yml` built, for each tag: Linux `.tar.gz`, `.deb`, `.rpm` and AppImage (x86_64,
aarch64), Windows `.zip` and Inno Setup installer (x64, arm64) and a universal macOS
`.dmg`. They were only inspected (`dpkg-deb -I`, `rpm -qp`, the AppImage extracted, the
`.dmg` mounted), never installed on the systems they target; nothing checked the glibc
baseline the README promises (2.35).

## Gaps, by priority

1. **Install tests on real systems** (done). `packages.yml`, called by `release.yml`,
   installs every Linux package in clean containers (Debian 12 and 13, Ubuntu 22.04 and
   24.04, Fedora latest, openSUSE Leap 16.0 and Tumbleweed, Arch Linux; x86_64 and
   aarch64, Arch x86_64 only), the Windows `.zip` and the silent installer on x64 and
   arm64 runners, and the `.dmg` on Apple silicon and Intel runners. Each runs
   `tools/packaging/smoke.sh`: `--help`, `--version`, `--components` (and the old `--componentes`), and
   `--screenshot` plus `--pdf` of a generated `.docx`, `.xlsx` and `.pptx`
   (`tools/samples.py`). The release job needs all of it.
2. **glibc baseline and libraries** (done). `elf-check.sh` fails the Linux build if a
   symbol needs glibc newer than 2.35 or the binary links a library other than libc,
   libm, libgcc_s and fontconfig; the containers resolve every library with the dynamic
   loader (what `ldd` does) after installing the package on a bare system.
3. **Flatpak bundle** (done). `flatpak.sh` builds `rustyoffice-VERSION-linux-ARCH.flatpak`
   with flatpak-builder in a Fedora container from the manifest `manifests.sh` writes
   (now runtime 25.08, exported files named after the app id), installs it and runs the
   smoke test through `flatpak run`.
4. **Arch Linux package** (done). `arch.sh` builds `rustyoffice-bin-*.pkg.tar.zst` for
   both architectures with makepkg in the archlinux container, from the same PKGBUILD as
   the AUR draft (pkgver fixed so pre-releases sort before the release).
5. **Windows MSI** (skipped). The WiX Toolset needs Windows (it builds the database with
   `msi.dll`), so it does not run in a Linux container. The Linux alternative, msitools'
   `wixl`, only targets x86 and x64 and supports a subset of WiX, so it would need a
   second generator for the shortcuts and "Open with" registry entries next to the Inno
   one. The Inno installer already covers silent and per-machine installs
   (`/VERYSILENT /ALLUSERS`) and winget.
6. **Snap** (skipped). snapcraft only ships as a snap and builds in LXD or Multipass; its
   `--destructive-mode` needs snapd to install snapcraft itself, which plain Docker
   images do not run, and the old `snapcore/snapcraft` Docker image is deprecated. A
   strictly confined snap would also need `stage-packages` for fontconfig and the
   `home`/`removable-media` plugs reviewed by the Store.

## Not done yet

- Code signing (Windows Authenticode, Apple Developer ID and notarisation): needs
  certificates the project does not have.
- Flathub submission builds from source with vendored crates (flatpak-cargo-generator);
  the bundle here repackages the release binary.
- Arch Linux on aarch64 is built but not install-tested: there is no official Arch Linux
  ARM container image.
- Desktop integration is checked by file (desktop entries, icons, Start menu shortcuts,
  registry), not by opening a file from a file manager.
