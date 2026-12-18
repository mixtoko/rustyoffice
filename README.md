# RustyOffice

**A fast, lightweight office suite written in Rust.** It opens and edits Word, Excel and PowerPoint files, starts in a few dozen milliseconds and uses no CPU while idle.

> **Status: pre-alpha.** RustyOffice is usable for everyday documents on Linux, but it is young and under heavy development. Keep backups of anything important. Windows and macOS builds are on the way.

[Leer en español](README.es.md)

## The suite
| App | For | Opens and saves |
|---|---|---|
| **RustyWriter** | text documents | `.docx`, `.docm`, `.dotx` |
| **RustyCalc** | spreadsheets | `.xlsx`, `.xlsm`, `.xltx`, `.csv`, `.tsv` |
| **RustyImpress** | presentations | `.pptx`, `.pptm`, `.ppsx`, `.potx`, `.odp` |
| **RustyOffice** | launcher | new document, open, recent files |

Legacy Office files (`.doc`, `.xls`, `.ppt` and their templates) open in the matching app through an in-memory translation and can be edited; saving one offers the modern format instead of overwriting it. Password-protected files do not open yet. OpenDocument (`.odt`, `.ods`, `.odp`) support is being built; whatever cannot be translated opens through LibreOffice, if it is installed.

## Why
| | LibreOffice | RustyOffice |
|---|---|---|
| Time to show a small document | about 0.6 s | about 0.03 s |
| Memory with a small document | about 380 MB | about 15 MB |
| CPU while idle | low | 0 % (it only redraws when something changes) |

Measured on the author's Linux PC with a release build. LibreOffice figures are for a headless conversion, so they are a rough guide, not a like-for-like comparison.

**Saving never loses what RustyOffice does not understand.** Edits are applied to the original file: unknown parts are copied byte for byte, the new file is read back to check it before it replaces the old one, and the swap is atomic. If another program changed the file in the meantime, RustyOffice asks first.

## What works today
- **RustyWriter:** pages with headers, footers, footnotes, tables, images, columns and comments. Editing of text, styles, character and paragraph formatting (paragraph dialog with indents, spacing, borders and shading), lists, tables, images, page, column and section breaks, page setup, headers and footers edited in place (double-click) with page number, page count and date fields. Track changes (shown like LibreOffice, recorded with Ctrl+Shift+C, accept or reject one or all), comments in the margin (add, reply, edit, resolve, delete), footnotes and endnotes, table of contents, hyperlinks (Ctrl+click opens web and mail links), bookmarks and cross-references, special characters, word count in the status bar, find and replace with match case and whole words, paste with formatting from other applications (HTML) and copy as HTML, and Save As plain text or HTML.
- **RustyCalc:** 149 functions with recalculation, number formats, conditional formatting, charts (create, move, resize), images, comments, filters, sorting, fill, merge, freeze panes, rows, columns and sheets, page setup.
- **RustyImpress:** slides with shapes, tables, charts, SmartArt, gradients and images. Editing with a thumbnail panel (new slide from a master layout, duplicate, delete, hide, reorder by dragging), shapes (select, move, resize, copy and paste between slides, front and back, fill and outline), in-place text with formatting, bullets and levels, text boxes, images, basic shapes and tables, speaker notes, undo and redo, and new presentations from a built-in 16:9 template. Full-screen presentation with fade, push, wipe and cover transitions (chosen per slide) and appear and fade entrance animations in click order. Shortcuts: Ctrl+M new slide, Ctrl+D duplicate, arrows nudge (Ctrl for fine steps), Tab and Shift+Tab change the list level, F2 or Enter edits the selected shape's text, F5 presents.
- Everything exports to PDF with searchable text, and prints through your PDF viewer.

## In progress
Equations, pivot tables, mail merge, autosave and recovery, templates, native printing, an English interface, and Windows and macOS packages. See the [design document](docs/superpowers/specs/2026-12-18-suite-design.md) (in Spanish).

## Install
Pre-release packages for Linux, Windows and macOS are on the [releases page](https://github.com/mixtoko/rustyoffice/releases). None of them changes your default applications: RustyWriter, RustyCalc and RustyImpress appear in "Open with". `SHA256SUMS` lists the checksum of every file.

### Windows (10 and 11, x64 or Arm64)
- **Installer:** run `rustyoffice-VERSION-windows-x64-setup.exe` (or `-arm64-`). It installs for your user only, with no administrator rights, and adds RustyOffice, RustyWriter, RustyCalc and RustyImpress to the Start menu. The installer is not code-signed yet, so SmartScreen may say the publisher is unknown: click *More info*, then *Run anyway*. Uninstall it from *Settings > Apps*.
- **Portable:** unzip `rustyoffice-VERSION-windows-x64.zip` anywhere and run `rustyoffice.exe`. `rustyoffice.exe --componente rustywriter` (or `rustycalc`, `rustyimpress`) opens a component directly.

### macOS (11 Big Sur or later, Apple silicon and Intel)
Open `rustyoffice-VERSION-macos-universal.dmg` and drag **RustyOffice** to *Applications*. One app holds the whole suite: it opens the launcher, and documents open in RustyWriter, RustyCalc or RustyImpress windows.

RustyOffice is signed ad hoc but not by an Apple Developer ID, so Gatekeeper blocks it the first time:
- **macOS 14 and earlier:** Control-click (or right-click) RustyOffice in *Applications*, choose *Open*, then *Open* again.
- **macOS 15 and later:** open it once and dismiss the warning, then go to *System Settings > Privacy & Security*, scroll down and click *Open Anyway*.
- **Or, in Terminal:** `xattr -dr com.apple.quarantine /Applications/RustyOffice.app`

You only need to do this once.

### Linux (x86_64 or aarch64)
| Distribution | Package | Install with |
|---|---|---|
| Debian, Ubuntu, Mint | `rustyoffice_VERSION_amd64.deb` (`_arm64.deb`) | `sudo apt install ./rustyoffice_*.deb` |
| Fedora, openSUSE, RHEL | `rustyoffice-VERSION.x86_64.rpm` (`.aarch64.rpm`) | `sudo dnf install ./rustyoffice-*.rpm` |
| Any distribution | `RustyOffice-VERSION-x86_64.AppImage` | `chmod +x RustyOffice-*.AppImage`, then run it |
| Any distribution, no root | `rustyoffice-VERSION-linux-x86_64.tar.gz` | unpack it and run `./install.sh` (into `~/.local`; `./install.sh --uninstall` removes it) |

It is designed for Wayland; on X11, copying needs `xclip` and pasting is not available yet. Linux builds need glibc 2.35 or later (Ubuntu 22.04, Debian 12, Fedora 36 or newer).

### From source (Linux)
You need a recent stable Rust toolchain.

```sh
git clone https://github.com/mixtoko/rustyoffice
cd rustyoffice
./instalar.sh            # installs into ~/.local, no root needed
./instalar.sh --quitar   # uninstalls
```

On Windows and macOS, `cargo build --release -p app` builds `target/release/rustyoffice`; the packages are made by `herramientas/paquetes/` (see `.github/workflows/release.yml`).

## Development
- `cargo test --workspace`
- `rustyoffice --captura FILE out.png` draws the window into an image without opening it, and can simulate clicks and keys (`--guion`).
- `rustyoffice --pdf FILE out.pdf` exports without a window.
- `cargo test -p odf -- --ignored libreoffice` checks that LibreOffice opens the ODS files RustyCalc writes (headless, throwaway profile); `ODF_COMPARAR=a.ods:b.ods cargo test -p odf -- --ignored comparar_con_libreoffice --nocapture` compares the translation of real ODS files with LibreOffice's.
- `herramientas/medir.sh` measures startup, memory and idle CPU in an invisible compositor. Performance is a feature: every change is measured before and after.

Identifiers and older comments are still in Spanish while they are being translated to English. Contributions are welcome in English or Spanish: see [CONTRIBUTING.md](CONTRIBUTING.md). Development follows git flow: pull requests go to `develop`.

## Architecture
A Cargo workspace of small crates: `ooxml` (ZIP, XML, themes, formats) → `hoja` (spreadsheets), `documento` (text documents) and `presentacion` (slides) → `maquetacion` (page layout) → `dibujo` (CPU rendering, no GPU) and `pdf` → `app` (windows, input, the four apps). `odf` and `binario` translate OpenDocument and legacy files to OOXML in memory.

## License
[Mozilla Public License 2.0](LICENSE), the same license as LibreOffice. The bundled Carlito and Caladea fonts keep their own licenses (in `crates/dibujo/fuentes`).
