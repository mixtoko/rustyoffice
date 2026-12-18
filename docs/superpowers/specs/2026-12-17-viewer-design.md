# Oficina, phase 1: Excel and Word viewer

Working name: `oficina` (the suite is now called RustyOffice). Status: approved by the user on 17-12-2026.
Marks: **[U]** said or chosen by the user. **[P]** decision proposed by Claude, open to correction.

## Intent
[U] An own office suite in Rust, fast and light on resources, for basic use and to always be able to view whatever Word and Excel files one has.

## Phases (each with its own design) [U]
1. **Excel and Word viewer (this document)**
2. Basic Excel editing
3. Basic Word editing
4. PowerPoint, view-only at first

## Phase 1 goals
- Open `.xlsx` and `.docx` in a single application with tabs.
- Every file ends up as something visible: own view, view with warnings, or "View with LibreOffice".
- Performance [P], measured on the user's PC with a release build:

| Measure | LibreOffice 26.8 (measured, no window) | Target, with window |
|---|---|---|
| Small file, warm disk cache | 0.57 s (convert and exit) | under 0.2 s until content is visible |
| Memory (PSS) with a small file | 380 MB | under 80 MB |
| xlsx with 100,000 rows x 10 columns | 1.47 s (convert to csv) | under 1 s until the first rows are visible |
| Memory with that xlsx | 413 MB | under 200 MB |
| CPU at idle | not measured | 0 %, only redraws when something changes |

The LibreOffice figures are for headless conversion: they are a guide, not a like-for-like comparison.

## Outside phase 1
Editing and saving, PowerPoint, printing, macros, collaboration, Windows and macOS, password-protected files. `.doc`, `.xls`, `.odt`, `.ods` and `.pptx` have no own view: they go through LibreOffice. `.csv` does open as a sheet (detecting the separator and UTF-8 or Windows-1252) because the user has hundreds of them and it reuses the same view [P].

## What would count as failure
- Modifying an original file: in this phase files are opened read-only.
- Hiding content without warning.
- Closing or hanging on a damaged file.
- Needing LibreOffice for everyday files.

## Approaches considered
- **A, chosen [U]: native engine and interface in Rust.** The lightest; Word fidelity grows step by step.
- B: Rust window with the LibreOffice engine. Faithful from the start, but inherits its weight.
- C: web interface with Tauri. Easier for text, but loads a browser and paginates poorly.

## Behaviour

```
+----------------------------------------------------------+
| [Open]  expenses.xlsx x | report.docx x                  |
+----------------------------------------------------------+
| 100% - +   Find [        ]      [View with LibreOffice]  |
+----------------------------------------------------------+
| B3 | =SUM(B1:B2)                                         |
|      A          B          C                             |
| 1  Power      42.10                                      |
| 2  Water      18.00                                      |
| 3  Total      60.10                                      |
+----------------------------------------------------------+
| January | February | March  Warning: 1 chart not visible |
+----------------------------------------------------------+
```

**Common:** open by dialog, command-line argument, drag and drop or double click; tabs; zoom; find (Ctrl+F); select and copy text; mouse and keyboard; light and dark interface theme, with the document always on white. Interface in Spanish. Opening another file while the application is running adds a tab to the existing window. It registers as an option in "Open with", without changing the default program.

**Excel, essential:** multiple sheets, saved formula values (no recalculation) and the formula text in the bar, the usual number and date formats, fonts, colours, borders, alignment, line wrapping, merged cells, widths and heights, hidden rows and columns, frozen panes, the usual conditional formatting (comparisons, text, duplicates, colour scales and data bars), images. Bar, line, pie and area charts, from the data saved in the file. Functions are shown with their Spanish names. A formula with no saved value shows the formula and a warning.

**Word, essential:** pages with size, margins and breaks; styles and inheritance; formatted text; numbered and bulleted lists; tables with merged cells and borders; inline and floating images; headers, footers and page numbers; links; footnotes; simple text boxes. Fields show their last saved result, except the page number, which is calculated. Tracked changes are shown as if accepted, with a warning.

**What is not supported:** a box with its name is drawn in the place it would occupy when that is known, and it is added to the warnings in the bottom bar.

**View with LibreOffice:** converts a temporary copy to PDF in the background, with its own profile, macros disabled and a 60 s time limit, and opens the PDF with the default viewer. It can be cancelled. If LibreOffice is not installed, the user is told. Formats with no own view show a tab with that same button.

**Errors:** damaged, password-protected or inaccessible file: a clear message in its tab, without affecting the others.

## Fidelity
- Excel: the same values shown in the cells as LibreOffice, except for documented differences.
- Word: no text is lost and the order is respected. Very similar appearance; neither pixel-perfect matching nor the same page breaks are promised.
- Carlito (metric equivalent of Calibri) and Caladea (Cambria) are bundled; for the rest, the system's Liberation fonts or the closest font. Respect their licences. Substituted fonts are reported.

## Architecture [P]
Cargo workspace with independent pieces:
- `ooxml`: ZIP, relationships, themes and streaming XML. Keeps the identity of the original parts so phase 2 can save without losing what it does not understand.
- `hoja`: compact Excel model, number formats and conditional formatting.
- `documento`: Word model, style inheritance and numbering.
- `maquetacion`: fonts, text and pagination.
- `dibujo`: list of drawing commands and charts, independent of the window.
- `app`: window, tabs, input and warnings.

Only what is visible is drawn. Reading happens in another thread and shows content as soon as there is some. The four engines are tested without a window.

Security: files are untrusted data. Limits on decompressed size, depth and number of elements; no network access or loading of external resources; links are only opened when clicked, and only http, https and mailto.

## Clarifications after review [P]
- **Performance targets:** they drive the choice of libraries. The phase is not considered finished if any of them fails, unless the user accepts the actual figure.
- **Drawing:** `dibujo` and `maquetacion` do not depend on the windowing library, so it can be swapped without redoing the engines.
- **Locale:** es-ES by default, unless the cell format sets another language. Covers Excel's built-in formats and custom ones with sections, colours, thousands, percentage, currency, accounting, date, time, fraction and scientific, with the 1900 and 1904 date systems. An unrecognised code shows the value in General format and warns.
- **Word:** separate pages on a grey background with continuous scrolling; header, footer and number on every page.
- **Charts:** recognisable and with correct data: clustered and stacked, title, legend, formatted axes and theme colours. No trend lines, 3D or secondary axis: if they appear, a warning is shown.
- **Installation:** in the user's folder (`~/.local`), without root: binary, fonts with their licences, icon and `.desktop` file. Single window through a socket in `XDG_RUNTIME_DIR`.
- **LibreOffice:** the `soffice` on the `PATH` is used. Temporary files go in a private folder under `~/.cache/oficina`, which is cleaned on startup if they are more than a day old. Macros are disabled in the own profile's configuration and this is checked by a test.
- **Real files:** the builder may analyse them locally and read-only. Census taken on 17-12-2026. Word (13): lists 9, headers 8, tables 7, images 7, floating 2, text boxes 2, footnotes 1, fields 1. Excel (9): formulas, merged cells, conditional formatting and validation 6 each, charts 3. No macros, SmartArt, pivot tables, equations or tracked changes.

## Left to the builder
- Windowing library: first task, compare on Hyprland a minimal CPU-drawn window (winit and softbuffer) with a full library (egui or Slint), measuring startup, memory and text, and choose from the data. It must work on Wayland with scaling.
- Text library, and whether to use `calamine` (it does not give all the style information).
- Visual details of the interface and shortcuts.

## Tests
- Small purpose-made files, one per feature, inside the repository.
- Automatic comparison of values and text with LibreOffice.
- The user's real files are used only locally: they are never copied into the repository, and their names or content are never quoted.
- Damaged files and fuzzing of the readers.
- Repeatable performance measurements against the targets table.

## Done when
The 13 docx and 9 xlsx files found on the PC open without crashes or unreported text loss, the targets are met (or the user accepts the actual figure), and the user has reviewed several of their files and considers them readable.
