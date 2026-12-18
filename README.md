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
| **RustyDraw** | drawings and diagrams | `.odg` (also opens `.otg` and `.fodg`) |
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
- **RustyWriter:** pages with headers, footers, footnotes, tables, images, columns and comments. Editing of text, styles (styles panel with F11: apply, create, modify, delete), character and paragraph formatting (paragraph dialog with indents, spacing, borders and shading), lists, tables (rows and columns, merge and split, borders, shading, header rows, sorting, column widths by dragging, text to table and back), images and shapes (select, move, resize, rotate, wrapping, border, crop, alt text, text boxes), page, column and section breaks, page setup (including columns and page colour), a navigator (Ctrl+F5) with headings, tables, images, comments and bookmarks that also moves whole chapters, headers and footers edited in place (double-click) with page number, page count and date fields. Track changes (shown like LibreOffice, recorded with Ctrl+Shift+C, accept or reject one or all), comments in the margin (add, reply, edit, resolve, delete), footnotes and endnotes, table of contents, hyperlinks (Ctrl+click opens web and mail links), bookmarks and cross-references, special characters, word count in the status bar, find and replace with match case and whole words, paste with formatting from other applications (HTML) and copy as HTML, and Save As plain text or HTML, and mail merge from Excel, ODS or CSV data, with preview, into a new document, one PDF or one PDF per record. Equations from Word (OMML) and OpenDocument (MathML), inline or as their own paragraph, on screen, in PDF and in print; Insert > Equation and double-click open an editor in LibreOffice Math syntax with a live preview and a palette.
- **RustyCalc:** 317 functions with recalculation; Format Cells (numbers, alignment, font, borders, fill, protection); conditional formatting with icon sets and data bars, and sparklines; data validation with drop-down lists; charts (create, edit type, data, titles, legend and colours, move, resize); comments, hyperlinks and paste special; filters, multi-column sort, fill series, remove duplicates, text to columns; merge, freeze panes, rows, columns and sheets (hide, move, copy, tab colour, protect); print area and page setup. Data menu: pivot tables (create, change fields, refresh, fold), grouping with outline buttons and subtotals, CSV import with a preview and CSV save options, goal seek and descriptive statistics.
- **RustyImpress:** slides with shapes, tables, charts, SmartArt, gradients and images. Editing with a thumbnail panel (new slide from a master layout, change a slide's layout, duplicate, delete, hide, reorder by dragging), a slide sorter (grid of thumbnails, drag to reorder) and a read-only master view; shapes (select, move, resize, rotate with a handle or by 90°, group and ungroup, copy and paste between slides, front and back, fill and outline), in-place text with formatting, bullets and levels, text boxes, images, basic shapes, tables (write in the cells, Tab to the next one, insert and delete rows and columns), find and replace across every slide, zoom, speaker notes, undo and redo, exporting the slide in view as PNG, and new presentations from a built-in 16:9 template. Full-screen presentation with fade, push, wipe and cover transitions (chosen per slide) and entrance and exit animations (appear, fade, fly in, wipe, zoom) in click order. During the show: a number and Enter jumps to that slide, Home/End, the mouse wheel, B or W for a black or white screen, L for a laser pointer, a right-click menu (next, previous, go to slide, end), the cursor hides after 3 s, Esc ends. Presenter console with the current and next slides, speaker notes in an adjustable size, a timer with pause and reset, the clock, the slide counter and a strip of thumbnails to jump: with two monitors the show goes full screen on one and the console on the other (they can be swapped); with one, C switches between them. Shortcuts: Ctrl+M new slide, Ctrl+D duplicate, arrows nudge (Ctrl for fine steps), Tab and Shift+Tab change the list level, F2 or Enter edits the selected shape's text, Ctrl+wheel or Ctrl+plus/minus zoom (Ctrl+0 fits), F5 presents.
- **RustyDraw:** drawings on the RustyImpress engine: A4 landscape pages with a thumbnail panel (add, duplicate, delete, reorder). Tools for lines, arrows, connectors that stay glued to their shapes when these move, freehand lines (closed when they end where they began), rectangles, ellipses and 20 basic shapes, text boxes and images; line width, dash and arrowheads, fill and outline colour, rotation with a handle or by 90°, flips, grouping, align and distribute, snap to grid (also 15° rotation steps), zoom with Ctrl+wheel and scrolling, undo and redo for everything. Saves ODG; exports PDF (all pages) and the current page as PNG or SVG.
- **Spelling and AutoCorrect** in all three apps: wavy red underline with the system Hunspell dictionaries (text, visible cells, the cell being edited, slides and speaker notes), suggestions on right click, F7 to review word by word, and the document language in Tools. AutoCorrect while typing, LibreOffice style: capital at the start of sentences, two initial capitals, a replacement table per language (editable), typographic quotes, dashes, and in RustyWriter `*bold*`, `_underline_`, web and mail links and optional word completion. Ctrl+Z right after a correction undoes just the correction; nothing is corrected inside RustyCalc formulas.
- Everything exports to PDF with searchable text, and prints through your PDF viewer.
- **All three:** recovery copies of unsaved work (offered back after a crash) and optional autosave; templates (File > New from template, with built-in letter, CV, report, fax, invoice, quote, monthly budget, weekly timetable and blank presentations, plus your own from the XDG templates folder; File > Save as template); Tools > Preferences (your name, recovery interval, theme, spell checker language, units, default font).
- **Printing (Ctrl+P):** an in-app dialog with the CUPS printer and its state, copies and collation, page range (all, current, selection or "1-3, 5"), duplex on the long or short edge, orientation, paper size, 1, 2 or 4 pages per sheet, and a live preview. RustyCalc prints the selection, the active sheet or the whole workbook, keeping the print area and repeated title rows; RustyImpress prints slides, notes pages or handouts with 3 or 6 slides per page. Without CUPS or printers, it opens the PDF in your viewer.
- **Interface in English or Spanish:** it follows the system language (Spanish if it is Spanish, English otherwise). To choose, set `RUSTYOFFICE_LANG=en` or `es`, or add `idioma_interfaz=en` or `es` to `~/.config/rustyoffice/ajustes` (the preferences file). Document text is never translated.
- **Export as PDF:** searchable text, with options for page range, lossless or JPEG images at 300 or 150 dpi, bookmarks from headings, sheets or slides, active links (web and table of contents jumps), comments as PDF notes, and title, author and subject.

## In progress
Windows and macOS packages. See the [design document](docs/superpowers/specs/2026-12-18-suite-design.md) (in Spanish).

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
- **Before every merge**, `herramientas/banco.sh --compare`: builds, generates small and large test files in `target/banco` (100,000-row Excel and CSV, a 300-page Word document, a 50-slide PowerPoint with photos) and measures reading, first draw, keystroke latency in RustyWriter and RustyCalc (first click, letters and Enter apart), PDF export, memory, idle CPU and binary size. Anything more than 10 % worse than `herramientas/linea_base.txt` shows in red and the script exits with 1. On a busy machine use `--against OLD_BINARY`, which measures both in turns. `--save` rewrites the baseline; `--quick` measures only the small files, without a window.

Identifiers and older comments are still in Spanish while they are being translated to English. Contributions are welcome in English or Spanish: see [CONTRIBUTING.md](CONTRIBUTING.md). Development follows git flow: pull requests go to `develop`.

## Architecture
A Cargo workspace of small crates: `ooxml` (ZIP, XML, themes, formats) → `hoja` (spreadsheets), `documento` (text documents) and `presentacion` (slides) → `maquetacion` (page layout) → `dibujo` (CPU rendering, no GPU) and `pdf` → `app` (windows, input, the four apps). `odf` and `binario` translate OpenDocument and legacy files to OOXML in memory.

## Support
If RustyOffice saves you time, you can support it on Ko-fi.

[![Ko-fi](https://img.shields.io/badge/Ko--fi-support-FF5E5B?logo=ko-fi&logoColor=white)](https://ko-fi.com/mixtoko)

## License
[Mozilla Public License 2.0](LICENSE), the same license as LibreOffice. The bundled Carlito and Caladea fonts keep their own licenses (in `crates/dibujo/fuentes`).
