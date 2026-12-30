<p align="center">
  <img src="install/rustyoffice.svg" width="96" alt="RustyOffice logo">
</p>

<h1 align="center">RustyOffice</h1>

<p align="center">
  <b>A fast, lightweight office suite written in Rust.</b><br>
  It opens and edits Word, Excel and PowerPoint files, shows them in a few dozen milliseconds and uses no CPU while idle.
</p>

<p align="center">
  <a href="https://github.com/mixtoko/rustyoffice/actions/workflows/ci.yml?query=branch%3Adevelop"><img src="https://github.com/mixtoko/rustyoffice/actions/workflows/ci.yml/badge.svg?branch=develop" alt="CI (develop)"></a>
  <a href="https://github.com/mixtoko/rustyoffice/releases"><img src="docs/images/release.svg" alt="Latest release, including pre-releases"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MPL--2.0-blue" alt="License: MPL-2.0"></a>
  <a href="https://ko-fi.com/mixtoko"><img src="https://img.shields.io/badge/Ko--fi-support-FF5E5B?logo=ko-fi&logoColor=white" alt="Support on Ko-fi"></a>
</p>

<p align="center">
  <a href="#download">Download</a> · <a href="#features">Features</a> · <a href="#languages">Languages</a> · <a href="#why-rustyoffice">Benchmarks</a> · <a href="docs/guide.md">Guide</a> · <a href="#build-from-source">Build</a> · <a href="README.es.md">Leer en español</a>
</p>

![RustyWriter, RustyCalc, RustyImpress and RustyDraw](docs/images/hero.png)

> **Status: beta.** v0.14.3-beta is the latest release. RustyOffice handles everyday documents, and what was planned for 1.0.0 is in: from here on, the work is on faults. Keep backups of anything important, and please [report what breaks](https://github.com/mixtoko/rustyoffice/issues).

## In a minute
- **What it is:** a text processor, a spreadsheet, presentations and drawings in one small program that opens at once. Free software, for Windows, macOS and Linux, without an account and without sending your documents anywhere.
- **Who it is for:** anyone who opens, writes and prints letters, reports, accounts and slides, also those that come in `.docx`, `.xlsx`, `.pptx` or OpenDocument, and wants it fast or has an old computer.
- **Who it is not for yet:** those who depend on macros, databases or writing several people at once in the cloud, and those who cannot keep a copy of what matters: it is a beta. [What does not work](#status-and-roadmap).
- **To start:** get [the package for your system](#download), press F1 for the [guide](docs/guide.md), and if you come from another suite, see [where everything is](docs/coming-from-office.md).

## The suite
| App | For | Opens and saves | Also opens |
|---|---|---|---|
| **RustyWriter** | text documents | `.docx`, `.docm`, `.dotx`, `.dotm`, `.odt`, `.ott`, `.rtf`, `.txt`, `.md`, `.html` | `.doc`, `.dot`, `.fodt`, `.odm` |
| **RustyCalc** | spreadsheets | `.xlsx`, `.xlsm`, `.xltx`, `.xltm`, `.ods`, `.ots`, `.csv`, `.tsv`, `.tab` | `.xls`, `.xlt`, `.xlsb`, `.fods` |
| **RustyImpress** | presentations | `.pptx`, `.pptm`, `.ppsx`, `.ppsm`, `.potx`, `.potm`, `.odp`, `.otp` | `.ppt`, `.pps`, `.pot`, `.fodp` |
| **RustyDraw** | drawings and diagrams | `.odg`, `.otg` | `.fodg`, `.pdf` |
| **RustyOffice** | launcher | new document, open, recent files | |

What is only opened can be edited too: saving it offers the modern format instead of overwriting it. Before writing over an `.rtf`, RustyWriter says what would be lost. OpenDocument and the old Office formats go through an in-memory translation; a file that cannot be translated can be seen with LibreOffice, if it is installed. Shapes, charts and pivot tables cross between both families, and old `.xls` files bring their pictures, shapes, charts, conditional formatting and validation.

<p align="center"><img src="docs/images/launcher.png" width="640" alt="The RustyOffice launcher with recent files"></p>

## Why RustyOffice
- **Fast.** A document is on screen in tens of milliseconds, and a 100,000-row spreadsheet in about 0.2 seconds. Only what is visible gets drawn, and nothing runs while you are not doing anything.
- **Light.** One 51 MB program for the whole suite, a 25 MB download, and tens of megabytes of memory with a document open.
- **Safe saving.** Edits are applied to the original file: parts RustyOffice does not understand are copied byte for byte, the new file is read back to check it before it replaces the old one, and the swap is atomic. If another program changed the file in the meantime, RustyOffice asks first.
- **Your files, as they are.** Word, Excel and PowerPoint formats are the native ones, not an import.

### RustyOffice and LibreOffice on the same machine

![Time until the document is on screen and memory use, RustyOffice against LibreOffice](docs/images/performance.png)

| File | | Window on screen | Document ready | Memory (PSS) | CPU while idle |
|---|---|---:|---:|---:|---:|
| Report, 2 pages (docx) | **RustyOffice** | **0.02 s** | **0.04 s** | **25 MB** | 0 |
| | LibreOffice | 1.29 s | 1.55 s | 301 MB | 0 |
| 300 pages (docx) | **RustyOffice** | **0.02 s** | **0.12 s** | **43 MB** | 0 |
| | LibreOffice | 1.33 s | 4.14 s | 312 MB | 0 |
| 100,000 rows (xlsx) | **RustyOffice** | **0.02 s** | **0.22 s** | **52 MB** | 0 |
| | LibreOffice | 3.00 s | 3.21 s | 335 MB | 0 |
| Pitch deck, 4 slides (pptx) | **RustyOffice** | **0.02 s** | **0.04 s** | **25 MB** | 0 |
| | LibreOffice | 1.17 s | 1.43 s | 232 MB | 0 |
| 50 slides with photos (pptx) | **RustyOffice** | **0.02 s** | **0.12 s** | **51 MB** | 0 |
| | LibreOffice | 1.33 s | 1.65 s | 276 MB | 0 |

| Size | RustyOffice 0.14.3-beta | LibreOffice 26.8.3 (Arch package) |
|---|---:|---:|
| Download | 24.2 MiB (`.tar.gz`) | 148.6 MiB |
| Installed | 48.7 MiB | 424.5 MiB, plus the system libraries it needs |

<details>
<summary>How this was measured</summary>

On 29 December 2026, on a virtual machine of GitHub Actions with 4 threads of an AMD EPYC 7763 and 16 GB of RAM, in an Arch Linux container; LibreOffice 26.8.3 from the Arch package and the published RustyOffice 0.14.1-beta. It was measured on two more machines, with other processors: on the three of them each file was ready between 11 and 48 times sooner in RustyOffice, and the memory was the same within 3 MB. The RustyOffice binary is evicted from the page cache before measuring, so it is read in as an installed one is.

[`tools/compare_libreoffice.py`](tools/compare_libreoffice.py) runs both apps the same way: each file opens in an invisible Weston compositor (headless, 1600×1000) on a private D-Bus session with empty XDG folders, LibreOffice with a fresh throwaway profile (`-env:UserInstallation`) and its GTK 3 window. One warm-up run, then the median of 5 runs. *Window on screen* is the first frame of the window whose title holds the file name, read from Weston's protocol log. Both apps show that window before the document is ready, so *Document ready* runs until the app's process stops using the CPU (no more than one 10 ms tick in 300 ms); for RustyOffice it is the later of that and its own "document drawn" mark. *Memory* is the proportional set size (PSS) of `soffice.bin` or `rustyoffice` 3 s later; *CPU while idle* is the CPU time used in the next 2 s, in 10 ms ticks. The two large files are the ones `tools/bench.sh` generates; the others come from `tools/samples.py`.
</details>

## Features

The short version. [Every feature is listed here](docs/features.md).

### RustyWriter
![RustyWriter with a report: tracked changes, a comment in the margin, a floating shape and a picture](docs/images/writer.png)

Pages with headers, footers, footnotes, tables, images, shapes and columns; styles, track changes and comments in the margin, equations, mail merge and a navigator.

- Styles, multilevel lists and numbered headings, rulers, page formats by section, columns and drop caps.
- Tables with formulas, sorting and AutoFormat; pictures, shapes, charts and equations with text around them.
- Track changes with a list to review them, comments, comparing and merging versions.
- Table of contents, alphabetical index, captions, cross-references, footnotes, citations and a bibliography.
- Cover pages, table styles, linked text boxes, master documents, mail merge (also to e-mail drafts), envelopes and labels.

[Everything RustyWriter does](docs/features.md#rustywriter)

![The equation editor, with LibreOffice Math syntax and a live preview](docs/images/writer-equation.png)

### RustyCalc
![RustyCalc with a sales workbook: data bars, icon sets, a colour scale, autofilters and two charts](docs/images/calc.png)

523 functions with recalculation, Format Cells, conditional formatting, charts, pivot tables, filters, sorting and frozen panes.

- Dynamic arrays, `LAMBDA`, tables with structured references, slicers, timelines and pivot charts.
- Form controls over the cells, and links to other workbooks that are only updated when you ask.
- Conditional formatting, sparklines, data validation, 19 kinds of chart (some also in 3D), filters and multi-column sort.
- Flash Fill, forecast sheets, goal seek, solver, scenarios, subtotals, consolidation and statistics.
- Track changes with who, when and what there was before, to accept or reject them; in ODS files they go to LibreOffice and come from it.
- Function names, separators, dates and currency as each of 17 locales writes them; the file stays the same.

[Everything RustyCalc does](docs/features.md#rustycalc)

| Conditional formatting | Pivot tables |
|---|---|
| ![The Conditional Formatting dialog with a data bar, an icon set and a colour scale](docs/images/calc-conditional.png) | ![The Pivot Table dialog: Product in rows, Region in columns, the sum of Revenue](docs/images/calc-pivot.png) |

### RustyImpress
![RustyImpress editing a pitch deck, with the slide panel and speaker notes](docs/images/impress.png)

Slides with shapes, tables, charts, SmartArt, gradients and images; transitions and animations, a slide sorter and a presenter console.

- Masters and layouts, eight built-in designs, slides imported from other presentations, photo albums.
- About 120 shapes, curves with point editing, groups edited from inside, guides, align and distribute.
- 22 transitions, entrance, exit and emphasis effects, motion paths, triggers, audio, and videos that play inside their slide.
- A presenter console with notes, timer and thumbnails; laser pointer, pen and highlighter during the show.

[Everything RustyImpress does](docs/features.md#rustyimpress)

![The presenter console: current and next slide, notes, timer and thumbnails](docs/images/impress-presenter.png)

### RustyDraw
![RustyDraw with a flowchart: process, decision and data shapes joined by connectors](docs/images/draw.png)

Diagrams and drawings on the RustyImpress engine, with connectors that stay glued to their shapes.

- Connectors, dimension lines, curves, layers, glue points and rulers.
- **Opens PDF files to edit them**: text in editable boxes, paths as shapes, images as pictures. PDFs can be joined.
- **Fills in PDF forms**, and **redacts** drawings and PDFs: what was under the marked areas is not in the new file.
- Exports PDF, PNG, JPG and SVG.

[Everything RustyDraw does](docs/features.md#rustydraw)

### In every app
- **Spelling, hyphenation and synonyms** with the system's dictionaries or LibreOffice's, and AutoCorrect.
- **PDF export** with bookmarks, links, PDF/A, PDF/UA for screen readers, forms and passwords.
- **Password-protected files** and **digital signatures**, in Office and OpenDocument formats.
- **Printing** with preview, brochures and several pages per sheet.
- **Diagrams** from a list of texts and **equations**, in the four applications.
- A **menu bar** in the order of LibreOffice, several windows, and shortcuts you can change.
- **Recovery copies**, autosave, templates, and find and replace with formats and regular expressions.
- **Right-to-left text**, Fontwork, SVG, EPUB and RTF export, QR codes.
- **AI agents**, if you want: a built-in MCP server lets the one you already use read and change the documents of the folders you choose. [How to connect it](docs/mcp.md).
- **Screen readers**, keyboard access and high contrast themes.
- **[Twelve interface languages](#languages)**: English, Spanish, French, German, Italian, Portuguese (Portugal and Brazil), Dutch, Polish, Catalan, Galician and Basque.

[Everything the apps share](docs/features.md#in-every-app)

**How do I…?** Press F1 in any app, or [read the guide here](docs/guide.md).

**Coming from Microsoft Office or LibreOffice.** The commands are in menus and toolbars, or in a ribbon with tabs laid out as people who come from Microsoft Office know them: *View > Interface*. The keyboard shortcuts of Microsoft Office are one choice away in *Tools > Preferences*. And *Help > Find a Command* (Shift+Esc) understands the names that those programs use: type "Freeze Panes" or "Merge and Center" and it takes you there, in any of the twelve languages. **[Where everything is, and what there is not](docs/coming-from-office.md)**.

![RustyWriter with the ribbon in place of the menus](docs/images/writer-ribbon.png)

| Dark theme | |
|---|---|
| ![RustyWriter in the dark theme](docs/images/writer-dark.png) | ![RustyCalc in the dark theme](docs/images/calc-dark.png) |
| ![RustyImpress in the dark theme](docs/images/impress-dark.png) | ![RustyDraw in the dark theme](docs/images/draw-dark.png) |

## Languages
The interface comes in **twelve languages**. RustyOffice starts in the system's language; *Tools > Preferences* changes it, and the text of your documents is never translated.

| Language | Interface | RustyCalc function names and help | Dictionaries | Formats of dates, numbers and currency |
|---|:---:|:---:|---|---|
| **English** | ✓ | ✓ | spelling, hyphenation, synonyms | US, UK, Australia, Canada, India |
| **Spanish** | ✓ | ✓ | spelling, hyphenation, synonyms | Spain, Mexico |
| **French** | ✓ | ✓ | spelling, hyphenation, synonyms | France |
| **German** | ✓ | ✓ | spelling, hyphenation, synonyms | Germany |
| **Italian** | ✓ | ✓ | spelling, hyphenation, synonyms | Italy |
| **Portuguese** | ✓ (Portugal and Brazil) | ✓ | spelling, hyphenation, synonyms | Portugal, Brazil |
| **Dutch** | ✓ | ✓ | spelling, hyphenation | Netherlands |
| **Polish** | ✓ | ✓ | spelling, hyphenation, synonyms | Poland |
| **Catalan and Valencian** | ✓ | ✓ | spelling, hyphenation, synonyms | Spain |
| **Galician** | ✓ | ✓ | spelling, hyphenation, synonyms | Spain |
| **Basque** | ✓ | names in English, help in Basque | the system's, if it has one | Spain |

Dictionaries for Aragonese, Croatian, Czech, Danish, Greek, Hungarian, Norwegian, Occitan, Romanian, Russian, Slovak, Slovenian, Swedish and Ukrainian can be downloaded too, from *Tools > Language > Languages and Dictionaries*. Arabic, Hebrew, Persian and Urdu are written from right to left in every app.

## Download
Pre-release packages are on the [releases page](https://github.com/mixtoko/rustyoffice/releases). `SHA256SUMS` lists the checksum of every file. None of the packages changes your default applications: the apps just appear in "Open with".

| System | x86_64 / x64 | aarch64 / Arm64 |
|---|---|---|
| **Windows 10 and 11** | [installer `…-windows-x64-setup.exe`, package `…-windows-x64.msi`, portable `…-windows-x64.zip`](https://github.com/mixtoko/rustyoffice/releases) | [installer `…-windows-arm64-setup.exe`, package `…-windows-arm64.msi`, portable `…-windows-arm64.zip`](https://github.com/mixtoko/rustyoffice/releases) |
| **macOS 11 or later** | [universal `…-macos-universal.dmg`](https://github.com/mixtoko/rustyoffice/releases) (Intel and Apple silicon) | same `.dmg` |
| **Debian, Ubuntu, Mint** | [`rustyoffice_…_amd64.deb`](https://github.com/mixtoko/rustyoffice/releases) | [`rustyoffice_…_arm64.deb`](https://github.com/mixtoko/rustyoffice/releases) |
| **Fedora, openSUSE, RHEL 10** | [`rustyoffice-….x86_64.rpm`](https://github.com/mixtoko/rustyoffice/releases) | [`rustyoffice-….aarch64.rpm`](https://github.com/mixtoko/rustyoffice/releases) |
| **Arch Linux, Manjaro** | [`rustyoffice-bin-…-x86_64.pkg.tar.zst`](https://github.com/mixtoko/rustyoffice/releases) | [`rustyoffice-bin-…-aarch64.pkg.tar.zst`](https://github.com/mixtoko/rustyoffice/releases) |
| **Alpine Linux** | [`rustyoffice-…-alpine-x86_64.apk`](https://github.com/mixtoko/rustyoffice/releases) | [`rustyoffice-…-alpine-aarch64.apk`](https://github.com/mixtoko/rustyoffice/releases) |
| **Any Linux** | [`rustyoffice-…-linux-x86_64.flatpak`](https://github.com/mixtoko/rustyoffice/releases), [`….snap`](https://github.com/mixtoko/rustyoffice/releases), [`RustyOffice-…-x86_64.AppImage`](https://github.com/mixtoko/rustyoffice/releases), [`rustyoffice-…-linux-x86_64.tar.gz`](https://github.com/mixtoko/rustyoffice/releases) | [`rustyoffice-…-linux-aarch64.flatpak`](https://github.com/mixtoko/rustyoffice/releases), [`….snap`](https://github.com/mixtoko/rustyoffice/releases), [`RustyOffice-…-aarch64.AppImage`](https://github.com/mixtoko/rustyoffice/releases), [`rustyoffice-…-linux-aarch64.tar.gz`](https://github.com/mixtoko/rustyoffice/releases) |

### Install
#### Windows (10 and 11, x64 or Arm64)
- **Installer:** run `rustyoffice-VERSION-windows-x64-setup.exe` (or `-arm64-`). It installs for your user only, with no administrator rights, and adds RustyOffice, RustyWriter, RustyCalc, RustyImpress and RustyDraw to the Start menu. The installer is not code-signed yet, so SmartScreen may say the publisher is unknown: click *More info*, then *Run anyway*. Uninstall it from *Settings > Apps*.
- **MSI package**, for administrators and unattended installations: `msiexec /i rustyoffice-VERSION-windows-x64.msi /qn` installs for the current user; add `ALLUSERS=1` (from an administrator's console) to install for everyone, and `ADDLOCAL=Main` to leave RustyOffice out of "Open with". Opened with a double click, it asks what to install. A newer `.msi` replaces the previous one, in the same scope; `msiexec /x FILE.msi /qn` uninstalls it. The installer and the MSI package cannot be installed at the same time.
- **Portable:** unzip `rustyoffice-VERSION-windows-x64.zip` anywhere and run `rustyoffice.exe`. `rustyoffice.exe --component rustywriter` (or `rustycalc`, `rustyimpress`, `rustydraw`) opens a component directly.

#### macOS (11 Big Sur or later, Apple silicon and Intel)
Open `rustyoffice-VERSION-macos-universal.dmg` and drag **RustyOffice** to *Applications*. One app holds the whole suite: it opens the launcher, and documents open in RustyWriter, RustyCalc, RustyImpress or RustyDraw windows.

RustyOffice is signed ad hoc but not by an Apple Developer ID, so Gatekeeper blocks it the first time:
- **macOS 14 and earlier:** Control-click (or right-click) RustyOffice in *Applications*, choose *Open*, then *Open* again.
- **macOS 15 and later:** open it once and dismiss the warning, then go to *System Settings > Privacy & Security*, scroll down and click *Open Anyway*.
- **Or, in Terminal:** `xattr -dr com.apple.quarantine /Applications/RustyOffice.app`

You only need to do this once.

#### Linux (x86_64 or aarch64)
| Distribution | Package | Install with |
|---|---|---|
| Debian, Ubuntu, Mint | `rustyoffice_VERSION_amd64.deb` (`_arm64.deb`) | `sudo apt install ./rustyoffice_*.deb` |
| Fedora, RHEL 10 and its rebuilds | `rustyoffice-VERSION.x86_64.rpm` (`.aarch64.rpm`) | `sudo dnf install ./rustyoffice-*.rpm` |
| openSUSE | the same `.rpm` | `sudo zypper install --allow-unsigned-rpm ./rustyoffice-*.rpm` |
| Arch Linux, Manjaro | `rustyoffice-bin-VERSION-1-x86_64.pkg.tar.zst` (`-aarch64`) | `sudo pacman -U ./rustyoffice-bin-*.pkg.tar.zst` |
| Alpine 3.22 or later | `rustyoffice-VERSION-alpine-x86_64.apk` (`-aarch64`) | `sudo apk add --allow-untrusted ./rustyoffice-*.apk` |
| Any distribution, Flatpak | `rustyoffice-VERSION-linux-x86_64.flatpak` (`-aarch64`) | `flatpak install --user ./rustyoffice-*.flatpak` (gets the runtime from Flathub) |
| Any distribution with snapd | `rustyoffice-VERSION-linux-x86_64.snap` (`-aarch64`) | `sudo snap install --dangerous ./rustyoffice-*.snap` (it is not in the store, so snapd asks for that option) |
| Any distribution | `RustyOffice-VERSION-x86_64.AppImage` (`-aarch64`) | `chmod +x RustyOffice-*.AppImage`, then run it |
| Any distribution, no root | `rustyoffice-VERSION-linux-x86_64.tar.gz` (`-aarch64`) | unpack it and run `./install.sh` (into `~/.local`; `./install.sh --uninstall` removes it) |

It works on Wayland and X11, with a native clipboard on both (no `wl-clipboard` or `xclip`): text, formatting, tables and images both ways and middle-click paste of the selection; on X11 the copied content stays available after the window closes. Linux builds need glibc 2.35 or later (Ubuntu 22.04, Debian 12, Fedora 36 or newer); the Alpine package is built for musl.

## Build from source
You need a recent stable Rust toolchain.

```sh
git clone https://github.com/mixtoko/rustyoffice
cd rustyoffice
./install.sh            # Linux: builds and installs into ~/.local, no root needed
./install.sh --uninstall   # uninstalls
```

On Windows and macOS, `cargo build --release -p rustyoffice` builds `target/release/rustyoffice`; the packages are made by `tools/packaging/` (see `.github/workflows/release.yml`).

## Status and roadmap
RustyOffice is a beta: it handles everyday documents, but expect rough edges. What it does not do, with what affects most people first:

**Before relying on it**
- It has not been tested with Microsoft Office itself: what it writes is checked with LibreOffice. Keep a copy of what matters.
- OpenDocument support is newer than the Office formats and less tested: keep a copy of important `.odt`, `.ods` and `.odp` files.
- Windows and macOS builds are new and less tested than Linux, and are not signed by a publisher known to the system, so that it warns when installing them.

**What there is not**
- Macros never run. They are kept when saving in the same family of formats, except those of `.xlsb` and the old binary formats.
- No databases, no connections to them, and no writing several people at once.
- In RustyCalc, no chart sheets, no picture behind the cells and no calculated items in pivot tables (calculated fields, yes). Charts on maps and 3D models are not made. Comments kept in view over the cells are not printed there: they can go at the end.
- [What to do in each case](docs/coming-from-office.md#what-there-is-not).

**PDF and e-books**
- Opening a PDF draws the text with the fonts embedded in it, which usually carry only the letters the document uses: other letters typed into it are drawn with the installed font of that name, or a similar one. Type 3 fonts that say which letters they draw, and those of right-to-left and Indic scripts, are replaced by installed ones. Mesh and function shadings, and patterns repeated hundreds of times, become plain colours; and soft masks of whole groups are ignored.
- Tagged PDFs only claim PDF/UA when every picture has alternative text, and have not been checked with a PDF/UA validator; slides are tagged as paragraphs in drawing order. In PDF forms, a date with the month in words, in a language other than English, is a plain text field.
- EPUB books have no charts, only their alternative text.

**Digital signatures**
- Revocation is not checked (no OCSP or CRL: nothing goes to the network), signatures carry no timestamp (XAdES-T, PAdES-T), and macro signatures are not read.
- On Windows, certificates are shown as not verified, since the system's roots are not read.
- Signatures with SHA-1 or RSA keys under 2048 bits are shown as valid with a weak algorithm, and certificates not meant for signing documents (such as those of web servers) as not valid.

## Contributing
Contributions are welcome in English or Spanish: see [CONTRIBUTING.md](CONTRIBUTING.md). Development follows git flow: **pull requests go to `develop`**. Code and comments are in English; interface strings are written in Spanish and translated in `crates/app/i18n/<lang>.tsv` (`tools/i18n_extract.py` lists what each language lacks).

- `cargo test --workspace`
- `rustyoffice --screenshot FILE out.png` draws the window into an image without opening it, and can simulate clicks and keys (`--script`); `rustyoffice --pdf FILE out.pdf` exports without a window, and `rustyoffice --convert FILE out.odt` saves in another format.
- `cargo test -p odf -- --ignored libreoffice` checks that LibreOffice opens the ODS files RustyCalc writes (headless, throwaway profile); `ODF_COMPARAR=a.ods:b.ods cargo test -p odf -- --ignored comparar_con_libreoffice --nocapture` compares the translation of real ODS files with LibreOffice's.
- `tools/measure.sh` measures startup, memory and idle CPU in an invisible compositor. Performance is a feature: every change is measured before and after.
- **Before every merge**, `tools/bench.sh --compare`: builds, generates small and large test files in `target/bench` (100,000-row Excel and CSV, a 300-page Word document, a 50-slide PowerPoint with photos) and measures reading, first draw, keystroke latency in RustyWriter and RustyCalc (first click, letters and Enter apart), PDF export, memory, idle CPU and binary size. Anything more than 10 % worse than `tools/baseline.txt` shows in red and the script exits with 1. On a busy machine use `--against OLD_BINARY`, which measures both in turns. `--save` rewrites the baseline; `--quick` measures only the small files, without a window.
- `tools/startup_order.py` packs the code that runs when a component starts at the front of the binary (`crates/rustyoffice/startup.ld`, used by release builds on Linux and the BSDs), so each window maps about 4 MB less of it. Run it again after big changes to what happens at startup; a stale list only helps less. The bench drops the binaries from the page cache before measuring, because PSS depends on how they got there.
- `tools/fidelity.py` compares pages, text and looks with LibreOffice, opening files and after saving them, and lists the worst first; `tools/fidelity_samples` writes documents of every kind to try it with.
- `tools/compare_libreoffice.py` produces the comparison above; `tools/screenshots.sh` takes the screenshots in `docs/images` from the sample documents written by `tools/samples.py`.

## Architecture
A Cargo workspace of small crates: `ooxml` (ZIP, XML, themes, formats) → `spreadsheet`, `document` (text documents) and `presentation` (slides) → `layout` (pages) → `render` (CPU rendering, no GPU) and `pdf` → `app` (windows, input, the four apps). `odf` and `binary` translate OpenDocument, legacy files and RTF to OOXML in memory; `equations` lays out equations and `spellcheck` checks spelling.

## Support
If RustyOffice saves you time, you can support it on Ko-fi.

[![Ko-fi](https://img.shields.io/badge/Ko--fi-support-FF5E5B?logo=ko-fi&logoColor=white)](https://ko-fi.com/mixtoko)

## License
[Mozilla Public License 2.0](LICENSE), the same license as LibreOffice. The bundled Carlito and Caladea fonts keep their own licenses (in `crates/render/fonts`), and so do the libraries inside the program ([list and texts](THIRD-PARTY-LICENSES.txt)).
