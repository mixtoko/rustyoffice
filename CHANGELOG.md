# Changelog

All notable changes to RustyOffice are listed here. Versions follow [Semantic Versioning](https://semver.org/); before 1.0, minor versions may change behaviour.

## [Unreleased]

### RustyWriter
- Page Format dialog per section (paper, orientation, margins, page numbering, vertical alignment), different odd and even headers, "Page X of Y", page borders, a line between columns and text watermarks.
- Line spacing modes, keep lines together, page break before, a Tabs dialog with leaders, and numbering restart, continue or start at N.
- Captions with SEQ fields and a table of figures.

### RustyCalc
- Sheet and workbook protection with passwords (Excel SHA-512 and LibreOffice SHA-256 hashes, never stored in clear) and per-sheet permissions.
- Name Box and Manage Names; Standard Filter and top/bottom N filters; sheet printing scale, fit to pages, repeated columns and manual page breaks; images anchored to cells.

### RustyImpress
- Editable masters and layouts (View > Master), slide backgrounds, theme colours and fonts, header and footer with date, slide number and footer text.
- Emphasis animations, motion paths, animation start options, timed slide advance; export every slide as PNG.

### Every app
- Find and replace with regular expressions, whole words and match case, and Find All; File > Properties; special characters with search; hyperlinks in Impress and Draw (Ctrl+Alt+K everywhere).
- RTF export from RustyWriter and SVG export of a slide; keyboard access to menus (F10, Alt+letter) and high contrast themes.

### Performance
- About 4 MB less memory (PSS) per window: the code that runs at startup is packed at the front of the binary (`tools/startup_order.py`, `crates/app/startup.ld`).
- `tools/bench.sh` drops the binaries from the page cache before measuring and takes the median of as many window starts as runs, so a freshly built binary no longer shows up to 2 MB of phantom PSS.
- Fuzzing of the newest readers of untrusted files (`crates/fuzz`, `docs/fuzzing.md`).
- Tests clean up every temporary file and folder they create.

### Command line
- English options and help: `--help`, `--version`, `--new`, `--templates`, `--component`; release builds report their full version.
- The development options are English too: `--screenshot`, `--components`, `--desktop-entry`, `--package`, `--size`, `--scale`, `--sheet`, `--scroll`, `--find`, `--dark`, `--script` (with English key names), `--donation-banner`, `--recover`. The Spanish spellings still work. `install.sh --uninstall` replaces `--quitar`.
- Environment variables `RUSTYOFFICE_DICTIONARIES` and `RUSTYOFFICE_MEASURE`; the old `OFICINA_DICCIONARIOS` and `OFICINA_MEDIR` are still read.
- The personal dictionary is now `dictionary.txt` and the recent files list `recent`; the old files are renamed on first use.

### Packages
- Every package is installed and run before a release is published: the `.deb`, `.rpm`, Arch package, `.tar.gz` and AppImage on Debian 12 and 13, Ubuntu 22.04 and 24.04, Fedora, openSUSE Leap and Tumbleweed and Arch Linux (x86_64 and aarch64), the Flatpak, the Windows `.zip` and installer on x64 and Arm64, and the `.dmg` on Apple silicon and Intel Macs.
- New formats: a Flatpak bundle (`.flatpak`) and an Arch Linux package (`.pkg.tar.zst`).
- The Linux build is checked against its glibc 2.35 baseline and its list of shared libraries.

## [0.1.0-alpha] - 2026-12-18

The first public release: a preview to try on everyday documents. Keep backups of anything important.

### The suite
- Four apps and a launcher in one small binary: **RustyWriter** (text), **RustyCalc** (spreadsheets), **RustyImpress** (presentations), **RustyDraw** (drawings) and **RustyOffice** (new document, open, recent files).
- Opens and saves Word, Excel and PowerPoint (`.docx`, `.xlsx`, `.pptx` and their templates) and OpenDocument (`.odt`, `.ods`, `.odp`, `.odg`). Legacy `.doc`, `.xls` and `.ppt` open and can be edited; saving offers the modern format.
- Saving starts from the original file, rewrites only what changed and is atomic: what RustyOffice does not understand is kept.
- Interface in English or Spanish, following the system; light and dark themes; spell checking with Hunspell dictionaries; AutoCorrect and word completion.
- Print and export to PDF with options; templates, preferences and crash recovery.

### RustyWriter
- Styles, fonts, paragraphs, lists, tables, images and shapes; headers and footers.
- Track changes, comments, footnotes, table of contents, hyperlinks, word count, paste with formatting.
- Equations (OMML and MathML) with an editor in LibreOffice Math syntax; mail merge.

### RustyCalc
- 317 functions with fast recalculation, formula autocompletion and help.
- Locales: en-US, en-GB and es-ES for function names, separators, numbers, dates and currency; files never change with the locale.
- Format Cells, conditional formatting (colour scales, icon sets, data bars), sparklines, data validation, charts, comments, paste special.
- Filters, multi-column sort, pivot tables, outline and subtotals, CSV import, goal seek and descriptive statistics.

### RustyImpress and RustyDraw
- Edit slides: text, shapes, images, slide order, transitions and entry animations; slide show and presenter console.
- RustyDraw opens and edits drawings (`.odg`) with zoom, rotate, group and export.

### Platforms
- Linux x86_64 and aarch64 (`.tar.gz`, `.deb`, `.rpm`, AppImage), Windows x64 and Arm64 (installer and portable `.zip`), macOS universal (`.dmg`).
- Installers and the disk image are not signed yet: Windows SmartScreen and macOS Gatekeeper will warn the first time (see the README).

### Performance
- Documents show in tens of milliseconds and the apps use no CPU while idle. On the same machine, LibreOffice took 1.4 to 4 seconds and about 500 to 600 MB to show the same files that RustyOffice showed in 0.04 to 0.27 seconds with 22 to 51 MB (see the README for the method).

### Known limitations
- Password-protected files do not open; macros are kept but never run.
- Windows and macOS builds have only been tested automatically; Linux (Wayland) is the main target, and on X11 pasting is not available yet.
- No Function Wizard in RustyCalc yet; three locales only.

[0.1.0-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.1.0-alpha
