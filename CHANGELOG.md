# Changelog

All notable changes to RustyOffice are listed here. Versions follow [Semantic Versioning](https://semver.org/); before 1.0, minor versions may change behaviour.

## [Unreleased]

## [0.2.0-alpha] - 2026-12-18

### Highlights
- The source code is now in English (crates, files, identifiers, tools and command-line options); old option spellings still work.
- Password-protected documents open and stay encrypted when saved again.
- Native clipboard on X11, RustyCalc Function Wizard, RustyImpress animation pane, and a much more complete RustyDraw.
- Every package is installed and tested on the common Linux distributions, Windows and macOS before a release is published.

### RustyWriter
- Drop caps; automatic hyphenation and a thesaurus (Ctrl+F7) with LibreOffice's hyphenation and MyThes dictionaries; line numbering; columns of different widths; picture watermark.
- Fields: date, time, author, title, subject and file name, updated on open, print and PDF export.
- Page Format dialog per section (paper, orientation, margins, page numbering, vertical alignment), different odd and even headers, "Page X of Y", page borders, a line between columns and text watermarks.
- Line spacing modes, keep lines together, page break before, a Tabs dialog with leaders, and numbering restart, continue or start at N.
- Captions with SEQ fields and a table of figures.

### RustyCalc
- Function Wizard (Ctrl+F2 or the fx button) with categories, search, live argument values and help in your language; AutoInput completes text from the same column.
- Split window with draggable split bars; named cell styles (apply, create, update, delete); fill handle continues weekday and month names; sort options (case, natural order, custom order, left to right).
- Sheet and workbook protection with passwords (Excel SHA-512 and LibreOffice SHA-256 hashes, never stored in clear) and per-sheet permissions.
- Name Box and Manage Names; Standard Filter and top/bottom N filters; sheet printing scale, fit to pages, repeated columns and manual page breaks; images anchored to cells.

### RustyImpress
- Animation pane: reorder, remove and retime effects, change effect, start and direction, with preview; object animations kept in ODP.
- Slide show settings (loop, start slide, timings), custom shows, rehearse timings; Outline and Notes Page views; video and sound clips kept and played by the system player; uncover, split, dissolve, zoom and shape transitions.
- Editable masters and layouts (View > Master), slide backgrounds, theme colours and fonts, header and footer with date, slide number and footer text.
- Emphasis animations, motion paths, animation start options, timed slide advance; export every slide as PNG.

### RustyDraw
- Standard (elbow), straight and curved connectors; a gallery of about 100 shapes; gradients, hatches and transparency; page name, size and orientation; rulers and snapping to shapes; layers; dimension lines; export of the selection; SVG import as editable shapes.

### Every app
- Password-protected docx, xlsx, pptx, odt, ods, odp and odg open (Agile and Standard encryption, AES with PBKDF2 or Argon2id, old Blowfish), stay encrypted with the same password when saved, File > Save with Password… and Remove Password; no plaintext copies of protected documents.
- X11: native clipboard without xclip (text, HTML and images, PRIMARY selection with middle-click paste, clipboard manager hand-over), and a window opened from the file manager comes to the front.
- Find and replace with regular expressions, whole words and match case, and Find All; File > Properties; special characters with search; hyperlinks in Impress and Draw (Ctrl+Alt+K everywhere).
- RTF export from RustyWriter and SVG export of a slide; keyboard access to menus (F10, Alt+letter) and high contrast themes.

### Security
- Media clips are only handed to the system player with an allowlisted media extension, after checking their content, from a private folder.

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
