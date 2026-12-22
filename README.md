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
  <a href="https://github.com/mixtoko/rustyoffice/releases"><img src="https://img.shields.io/github/v/release/mixtoko/rustyoffice?include_prereleases&label=release" alt="Latest release, including pre-releases"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MPL--2.0-blue" alt="License: MPL-2.0"></a>
  <a href="https://ko-fi.com/mixtoko"><img src="https://img.shields.io/badge/Ko--fi-support-FF5E5B?logo=ko-fi&logoColor=white" alt="Support on Ko-fi"></a>
</p>

<p align="center">
  <a href="#download">Download</a> · <a href="#features">Features</a> · <a href="#why-rustyoffice">Benchmarks</a> · <a href="#build-from-source">Build</a> · <a href="README.es.md">Leer en español</a>
</p>

![RustyWriter, RustyCalc, RustyImpress and RustyDraw](docs/images/hero.png)

> **Status: alpha.** v0.3.0-alpha is the latest release. RustyOffice handles everyday documents, but it is young and changing fast: keep backups of anything important, and please [report what breaks](https://github.com/mixtoko/rustyoffice/issues).

## The suite
| App | For | Opens and saves |
|---|---|---|
| **RustyWriter** | text documents | `.docx`, `.docm`, `.dotx`, `.txt`, `.md`, `.html` |
| **RustyCalc** | spreadsheets | `.xlsx`, `.xlsm`, `.xltx`, `.xlsb`, `.csv`, `.tsv`, `.tab` |
| **RustyImpress** | presentations | `.pptx`, `.pptm`, `.ppsx`, `.potx`, `.odp` |
| **RustyDraw** | drawings and diagrams | `.odg` (also opens `.otg`, `.fodg` and `.pdf`) |
| **RustyOffice** | launcher | new document, open, recent files |

Legacy Office files (`.doc`, `.xls`, `.ppt` and their templates), `.xlsb` and `.rtf` open in the matching app through an in-memory translation and can be edited; saving one offers the modern format instead of overwriting it. OpenDocument files (`.odt`, `.ods`, `.odp`, `.odg`) open and save through the same in-memory translation; whatever cannot be translated opens through LibreOffice, if it is installed. Shapes, charts and pivot tables cross between both families, and old `.xls` files bring their pictures, shapes, charts, conditional formatting and validation.

<p align="center"><img src="docs/images/launcher.png" width="640" alt="The RustyOffice launcher with recent files"></p>

## Why RustyOffice
- **Fast.** A document is on screen in tens of milliseconds, and a 100,000-row spreadsheet in about 0.3 seconds. Only what is visible gets drawn, and nothing runs while you are not doing anything.
- **Light.** One 29 MB program for the whole suite, a 15 MB download, and tens of megabytes of memory with a document open.
- **Safe saving.** Edits are applied to the original file: parts RustyOffice does not understand are copied byte for byte, the new file is read back to check it before it replaces the old one, and the swap is atomic. If another program changed the file in the meantime, RustyOffice asks first.
- **Your files, as they are.** Word, Excel and PowerPoint formats are the native ones, not an import.

### RustyOffice and LibreOffice on the same machine

![Time until the document is on screen and memory use, RustyOffice against LibreOffice](docs/images/performance.png)

| File | | Window on screen | Document ready | Memory (PSS) | CPU while idle |
|---|---|---:|---:|---:|---:|
| Report, 2 pages (docx) | **RustyOffice** | **0.01 s** | **0.04 s** | **19 MB** | 0 |
| | LibreOffice | 2.24 s | 2.45 s | 589 MB | 0 |
| 300 pages (docx) | **RustyOffice** | **0.01 s** | **0.08 s** | **37 MB** | 0 |
| | LibreOffice | 2.20 s | 3.76 s | 600 MB | 0 |
| 100,000 rows (xlsx) | **RustyOffice** | **0.01 s** | **0.27 s** | **47 MB** | 0 |
| | LibreOffice | 2.09 s | 2.28 s | 608 MB | 0 |
| Pitch deck, 4 slides (pptx) | **RustyOffice** | **0.01 s** | **0.03 s** | **20 MB** | 0 |
| | LibreOffice | 1.04 s | 1.24 s | 507 MB | 0 |
| 50 slides with photos (pptx) | **RustyOffice** | **0.01 s** | **0.07 s** | **45 MB** | 0 |
| | LibreOffice | 1.08 s | 1.30 s | 554 MB | 1 |

| Size | RustyOffice (22 December 2026) | LibreOffice 26.8.3 (Arch package) |
|---|---:|---:|
| Download | 14.9 MiB (`.tar.gz`) | 148.6 MiB |
| Installed | 31.4 MiB | 424.5 MiB, plus the system libraries it needs |

<details>
<summary>How this was measured</summary>

On 22 December 2026, on an Intel Core i9-12900K (24 threads) with 94 GB of RAM and a SATA SSD, EndeavourOS with Linux 7.2.15; LibreOffice 26.8.3 from the Arch package and a release build of RustyOffice. The machine was otherwise idle (load average below 0.5). The RustyOffice binary is evicted from the page cache before measuring, so it is read in as an installed one is.

[`tools/compare_libreoffice.py`](tools/compare_libreoffice.py) runs both apps the same way: each file opens in an invisible Weston compositor (headless, 1600×1000) on a private D-Bus session with empty XDG folders, LibreOffice with a fresh throwaway profile (`-env:UserInstallation`) and its GTK 3 window. One warm-up run, then the median of 7 runs. *Window on screen* is the first frame of the window whose title holds the file name, read from Weston's protocol log. Both apps show that window before the document is ready, so *Document ready* runs until the app's process stops using the CPU (no more than one 10 ms tick in 300 ms); for RustyOffice it is the later of that and its own "document drawn" mark. *Memory* is the proportional set size (PSS) of `soffice.bin` or `rustyoffice` 3 s later; *CPU while idle* is the CPU time used in the next 2 s, in 10 ms ticks. The two large files are the ones `tools/bench.sh` generates; the others come from `tools/samples.py`.
</details>

## Features

### RustyWriter
![RustyWriter with a report: tracked changes, a comment in the margin, a floating shape and a picture](docs/images/writer.png)

Pages with headers, footers, footnotes, tables, images, shapes and columns; styles, track changes and comments in the margin, equations, mail merge and a navigator.

<details>
<summary>Everything RustyWriter does today</summary>

- Pages with headers, footers, footnotes, tables, images, columns and comments.
- Editing of text, styles (styles panel with F11: apply, create, modify, update from the selection, delete), character and paragraph formatting (paragraph dialog with indents, spacing, outline level, text flow, tab stops with leaders, borders, shading and drop cap) and lists.
- Character dialog and x² menu: superscript and subscript (or raised by points), small capitals and capitals, spacing between letters, single, double, thick, dotted, dashed or wavy underline with its own colour, single or double strikethrough and hidden text. Change case (Shift+F3 cycles) and a format brush (double-click to use it several times).
- Lists to choose from a library of bullets and numbers or made to measure level by level, and numbered headings (1, 1.1, 1.1.1, "Chapter 1"...) tied to the heading styles, kept in DOCX and ODT.
- Rulers (View > Rulers, Ctrl+Shift+R), in centimetres or inches: drag margins, indents and tab stops; click to add a tab stop, drag it off to remove it, double-click for the exact measures.
- Formatting marks (Ctrl+F10): paragraph ends, spaces, tabs, line and page breaks, on screen only.
- Tables: rows and columns, merge and split, columns added and removed through merged cells, exact widths and heights, columns and rows shared out evenly, borders side by side with their line, thickness and colour, shading, header rows, sorting, column widths by dragging or fitted to their text, several rows or columns at once, text to table and back, table properties (width, alignment, indent, repeated header, rows kept whole), AutoFormat with built-in looks, split and join tables.
- Selecting from one cell to another takes whole cells: format, erase, copy, paste and merge them as a block; Table > Select chooses the cell, row, column or table.
- Formulas in table cells (`=SUM(ABOVE)`, `=A2*B3`, AVERAGE, MIN, MAX, COUNT, ROUND...) with number formats, updated on demand; kept as Word fields and as LibreOffice table formulas.
- Images and shapes: select, move, resize, rotate, flip, bring to front or send to back, replace or save the picture, wrapping, border, crop, alt text, text boxes; exact position against the page, margin or text, and text on both sides, only before, only after or on the wider side. Shift+click chooses several floating ones, to delete them or group them (right-click > Group); a group moves and scales as a whole, and can be taken apart.
- Named sections (Insert > Named Sections): put paragraphs in one, rename it, protect it, hide it or remove it; kept in ODT as sections and in DOCX as content controls that Word respects. Hidden text is never lost on saving.
- Page, column and section breaks; page setup, including columns and page colour.
- Page Format dialog per section: paper size (or custom), orientation, margins, header and footer distance, page number format and start, vertical alignment; "Rotate the Page of the Selection" in the page menu turns some paragraphs sideways in one step. Up to 12 columns, equal or each with its width. Insert > Document brings in a whole DOCX, ODT, DOC or RTF.
- Different odd and even headers and footers, "Page X of Y" in one step, page borders, a line between columns and a text watermark (saved as Word and LibreOffice do).
- Line spacing (multiple, exact, at least), keep lines together and page break before, a Tabs dialog with leaders, and restart, continue or start numbering at N.
- Captions (Figure, Table, Equation, Drawing) numbered with SEQ fields, and a table of figures with page numbers and links.
- A navigator (Ctrl+F5) with headings, tables, images, comments, bookmarks and named sections that also moves whole chapters.
- Charts (Insert > Chart) with a small grid to type or paste their data, edited later with a double-click; the data travels in a workbook inside the DOCX, as Word does.
- Headers and footers edited in place (double-click) with page number, page count and date fields.
- Track changes (shown like LibreOffice, recorded with Ctrl+Shift+C, accept or reject one, one and on to the next, or all; and a list of them in a side panel, filtered by author or kind), comparing two versions of a document, merging reviewed copies, and comments in the margin (add, reply, edit, resolve, hide, delete one or all).
- Footnotes and endnotes with their numbering, which can restart on each page or section, and footnotes at the foot of the page, below the text or at the end of the document; hyperlinks (Ctrl+click opens web and mail links), bookmarks, special characters.
- Cross-references to headings, captions, notes and numbered paragraphs, by text, number or page; a table of contents with its title, levels, leader and links; citations and a bibliography (APA or IEEE) from sources shared with Word and LibreOffice. F9 updates them all, also the ones other programs made.
- Drag the selected text to move it, with Ctrl to copy it. AutoText (Ctrl+F3): keep a selection under a name and write it anywhere by its name.
- Word count in the status bar and in a dialog (Tools > Word Count: words, characters with and without spaces, paragraphs and pages, of the document and of the selection); find and replace with match case and whole words, also of formats and styles: what is found can take another look, with or without another text. Go to a page (View > Go to Page; Ctrl+G where the language leaves it free).
- Paragraphs move up and down with Ctrl+Alt+Up and Ctrl+Alt+Down and sort by their text or their numbers; more or less space between them in the line spacing menu; `- ` or `1. ` at the start of a paragraph begins a list, and `---` with Enter draws a line. Tools > Language of Selected Text sets the language of some words, or leaves them unchecked.
- Paste with formatting from other applications (HTML) and copy as HTML, with tables as real tables both ways; a chosen picture copies as an image; Save As plain text or HTML.
- Drop caps; automatic hyphenation and a thesaurus (Ctrl+F7) with LibreOffice's hyphenation and MyThes dictionaries; line numbering; columns of different widths; a picture watermark.
- Hyphenation options (zone, consecutive hyphens, no capitals), soft hyphens (Ctrl+-), non-breaking hyphens (Ctrl+Shift+-) and non-breaking spaces (Ctrl+Shift+Space).
- Alphabetical index: mark entries and subentries (Insert > Index Entry), then build or update the index with page numbers and letter headings; kept as Word `XE`/`INDEX` fields and as LibreOffice's alphabetical index.
- Fields: date, time, author, title, subject, file name, page and page count, updated on open, print and PDF export.
- Mail merge from Excel, ODS or CSV data, with preview, into a new document, one PDF or one PDF per record.
- Envelopes (DL, C6, C6/C5, C5, C4, #10 or custom) in the document or on their own; sheets of labels and business cards with the measures of the usual Avery sheets or custom ones, all the same, a single one or a different mail merge record on each.
- Equations from Word (OMML) and OpenDocument (MathML), inline or as their own paragraph, on screen, in PDF and in print. Insert > Equation and double-click open an editor in LibreOffice Math syntax with a live preview and a palette.
</details>

![The equation editor, with LibreOffice Math syntax and a live preview](docs/images/writer-equation.png)

### RustyCalc
![RustyCalc with a sales workbook: data bars, icon sets, a colour scale, autofilters and two charts](docs/images/calc.png)

523 functions with recalculation, Format Cells, conditional formatting, charts, pivot tables, filters, sorting and frozen panes.

<details>
<summary>Everything RustyCalc does today</summary>

- 523 functions with recalculation: nearly all those of LibreOffice and Excel (not the ones that read cubes or the network, `GROUPBY`, `PIVOTBY`, `MULTIPLE.OPERATIONS` or the option pricing `OPT_*`). There is `LAMBDA` (also in a defined name that calls itself), `GETPIVOTDATA`, regular expressions, statistics, bonds, engineering and complex numbers.
- Dynamic arrays: `FILTER`, `SORT`, `UNIQUE`, `SEQUENCE`, `=A1:A5*2`… spill into the cells next to them and grow or shrink with their data, `#SPILL!` when something is in the way, `A1#` for the whole result and `@` for one value; classic array formulas `{=…}` with Ctrl+Shift+Enter, and array constants. Ranges, intersections and unions built by functions (`A1:INDEX(…)`), lookups in computed arrays and R1C1 references in `INDIRECT` and `ADDRESS`. Kept in XLSX as Excel does and in ODS as matrix formulas.
- Follows a locale (es-ES, es-MX, en-US, en-GB, en-AU, en-CA, en-IN, fr-FR, de-DE, it-IT, pt-PT, pt-BR, ca-ES): function names as LibreOffice shows them in that language (SOMME, SUMME, SOMMA, SOMA, SUMA…), argument separator, decimals and thousands, dates, month and day names, currency, booleans and error names are typed and shown in its conventions; the English names are always accepted too. The help and argument names in autocompletion and the Function Wizard are in the interface language, in all eight. en-IN groups thousands in lakhs and crores (`12,34,567`), as do the formats `#,##,##0` and `[$-4009]#,##0` in any locale, kept in XLSX and ODS. Files do not change with it: `=SOMME(A1;A2)` typed in French is saved as `SUM(A1,A2)` and opens as `=SUMME(A1;A2)` in German. Tools > Preferences > Locale chooses it; by default it follows the interface language and the system.
- Pivot tables, subtotals and new sheets get labels in the locale's language ("Sum of", "Grand Total", "Sheet1"); CSV uses its separator and decimal point.
- Format Cells: numbers, alignment, font, borders, fill, protection.
- Conditional formatting with colour scales, icon sets and data bars (with axis and negative values).
- Sparklines (line, column, win or loss) and shapes with text, arrows and callouts: insert, move and edit; kept in XLSX and ODS.
- Data validation with drop-down lists.
- Charts: columns, bars, lines, areas, pies, rings, scatter, bubbles, nets, stock and combined, stacked or 100%. One dialog with a live preview changes the data (by columns or rows, or series by series), titles, legend, data labels, axes (limits, logarithmic, reversed, grid lines, second axis), colours by series or point, markers, trend lines with their equation and error bars. Kept as real charts in XLSX and ODS, undone in one step.
- Comments, hyperlinks and paste special (add, subtract, multiply, divide, transpose, skip empty cells, link, shift cells; only formulas, values, formats, comments or validation).
- Select several ranges, rows or columns with Ctrl, to format, clear, copy (when they line up) or total them in the status bar. Drag a selection to move it, with Ctrl to copy it.
- Insert and delete cells shifting the rest down, right, up or left; formulas, merged cells, conditional formatting, validation, charts and names follow.
- Row height and column width with a number or optimal; hide and show; fill in four directions and series (linear, growth, date, AutoFill, with day and month lists in seven languages).
- Format brush, show formulas, freeze the first row or column.
- Shortcuts: Ctrl+Shift+1…6 number formats, Ctrl+; date and Ctrl+Shift+; time, Ctrl+Shift++ and Ctrl+Shift+- insert and delete cells, Ctrl+D and Ctrl+J fill down and right, Ctrl+Space column, Shift+Space row, Ctrl+* data around, Ctrl+` formulas, Ctrl+Shift+Enter array formula, F9 recalculate.
- Copy a range into LibreOffice Calc, Excel, Google Sheets, a mail or RustyWriter as a table (values and basic formatting) or tab-separated text; tables pasted from other spreadsheets and web pages become cells with numbers, bold, italics and colours. Charts and pictures copy as images.
- Function Wizard (Ctrl+F2 or the fx button): categories, search, argument fields with live values and help in your language. AutoInput completes text from the same column as you type.
- Split window into two or four panes with draggable split bars; named cell styles (Good, Bad, Heading, Accent, Note…) to apply, create, update and delete; both saved in XLSX and ODS.
- The fill handle continues weekday and month names (Ctrl-drag toggles series and copy); sort options for case, natural order, custom weekday or month order and left to right.
- Filters (AutoFilter, Standard Filter with one or two conditions joined by AND or OR, largest or smallest N or N %), by cell or text colour, advanced filter with criteria in cells and copy to another place, multi-column sort, fill series, remove duplicates, text to columns.
- Name Box, Manage Names (Ctrl+F3) and F3 to insert one while typing a formula, for named ranges with workbook or sheet scope.
- Merge cells, freeze panes; insert, hide, move and copy rows, columns and sheets (charts, images and notes go with the copy), insert sheets from another file, tab colour. Protect a sheet or the workbook structure with an optional password and a choice of what stays allowed; Excel and LibreOffice passwords are understood and kept, never stored in clear.
- Show or hide grid lines, headers and zeros, and highlight values (Ctrl+F8). Turn formulas into values, clear only texts, numbers, dates, formulas, comments or formats, change case, fill with random numbers, shuffle rows, name ranges from their titles and select invalid data (Cells > More Cell Commands).
- Print area, page setup, actual size, scale or fit to N × M pages, rows and columns to repeat, grid lines, row and column headers, centring, page order and first page number. Headers and footers with three zones, fields (page, pages, date, time, file, sheet) and different first and even pages; page break view with breaks to drag. Insert Image anchored to a cell.
- Data menu: pivot tables (create, change fields, refresh, fold), grouping with outline buttons and subtotals, CSV import with a preview and CSV save options, goal seek, consolidate, scenarios, multiple operations (data tables) and a solver: simplex with whole numbers, and simple nonlinear problems.
- Tables as in Excel (Data > Table; Ctrl+T where the interface language leaves it free, Ctrl+Alt+T otherwise): 60 table styles with a preview, banded rows and columns, filter buttons, a totals row with a function per column, structured references (`Table1[Column]`, `[@Column]`) that follow renames, and growth when typing beside them; saved as tables in XLSX and as database ranges in ODS. The header row can be removed and put back, and columns can be inserted and deleted across a table. Slicers of tables and pivot tables (Data > Slicer): click to filter, Ctrl for several, kept in XLSX; ODS has none and keeps only the filter. Pivot charts of eight kinds that redraw with their pivot table and have field buttons that filter it.
- Statistics on a new sheet: descriptive, correlation, covariance, regression, ANOVA, t, F, z and chi-square tests, moving average, exponential smoothing, random or periodic sampling and histogram. Table looks in any colour.
- Trace precedents, dependents and errors with arrows, and a list of the errors of the sheet.
</details>

| Conditional formatting | Pivot tables |
|---|---|
| ![The Conditional Formatting dialog with a data bar, an icon set and a colour scale](docs/images/calc-conditional.png) | ![The Pivot Table dialog: Product in rows, Region in columns, the sum of Revenue](docs/images/calc-pivot.png) |

### RustyImpress
![RustyImpress editing a pitch deck, with the slide panel and speaker notes](docs/images/impress.png)

Slides with shapes, tables, charts, SmartArt, gradients and images; transitions and animations, a slide sorter and a presenter console.

<details>
<summary>Everything RustyImpress does today</summary>

- Slides with shapes, tables, charts, SmartArt, gradients and images. Charts are inserted and edited with the same dialog as in RustyWriter and RustyCalc, with their data in a workbook inside the PPTX.
- A thumbnail panel: new slide from a master layout, change a slide's layout, duplicate, delete, hide, reorder by dragging. A slide sorter (grid of thumbnails, drag to reorder); Ctrl and Shift pick several slides to drag, duplicate, delete or hide together, and hidden slides are greyed and skipped in the show.
- View > Master edits masters and layouts on the canvas, with undo. Design > Background (colour, picture or none, for one slide or all) and Design > Colours and Fonts (eight built-in designs written to the theme).
- Several masters: add, duplicate, rename and delete masters and layouts (right click on the master panel).
- Import slides from another presentation (all or some, with their design or with yours), copy slides between windows with Ctrl+C and Ctrl+V, a photo album from a set of pictures, and a summary slide with the titles.
- Insert > Header and Footer: automatic or fixed date, slide number and footer text, optionally not on the title slide.
- Date, time, slide number and number of slides as fields anywhere in a text.
- Slide properties: a name, screen, paper or custom size with the content made to fit, the number of the first slide, and whether the slide shows the objects of its master. Go to a slide by its number or name.
- Shapes: select, move, resize, rotate with a handle or by 90°, group and ungroup, edit a group from inside (F3 or a double click; Esc or Ctrl+F3 to leave), copy and paste between slides and between RustyImpress and RustyDraw windows (still editable), front and back, fill and outline. Copied shapes also go to other programs as a transparent PNG, and with nothing chosen the slide copies as a picture.
- Position, Size and Effects (F4): exact position, size and rotation with an optional fixed ratio, text margins, autofit, columns, wrapping and vertical alignment, shadow, transparency and rounded corners. Pictures crop with the mouse or by numbers.
- Bring forward and send backward one step, or in front of or behind the object you click, the format brush on shapes and texts, duplicate with an offset (Ctrl+D repeats the last one) or several copies at once.
- Yellow handles that adjust preset shapes, several shapes resized or rotated together, Area and Line dialogs, a picture as fill, and a name, title and description for each shape.
- Bézier curves, polygons and polylines, drawn by clicking and dragging. Edit Points (F8) moves, adds and deletes points, makes them corner, smooth or symmetric, and opens or closes the curve; any shape converts to a curve. Merge, subtract, intersect or combine shapes, split an outline into its lines, and connect lines end to end.
- Align, distribute and give the same width or height; snap to a grid, to other shapes and to fixed guides, which are dragged with the mouse and saved in PPTX, ODP and ODG.
- In-place text with formatting, bullets and numbering to choose from, levels, line and paragraph spacing, indents, and every character format of the documents (superscript, small capitals, spacing, kinds of underline, highlight, letter case); text boxes, images (which can be replaced by another in the same place), and a library of about 120 shapes with search by name.
- Tables: write in the cells, Tab to the next one, insert and delete rows and columns, merge and split cells, even rows and columns, table styles with their options, and borders, fill and margins for the chosen cells (drag or Shift+click).
- Links to web pages, files, other slides and moves of the show (next, last viewed, end…) on text and on whole objects, followed during the show (files only after asking).
- Slide comments: add, edit, delete and go from one to another.
- Animation pane: reorder, remove and retime effects, change effect, start and direction, with preview; repeats (a number of times, until the click or until the slide ends), auto-reverse, rewind and smooth start and end; text that comes in all at once, by paragraphs, by words or by letters; a WAV sound per effect; triggers (an effect starts on a click on another shape); all kept in PPTX and ODP.
- Slide show settings: loop until Esc, start from any slide, use timings or not; custom shows; rehearse timings.
- Outline view (edit every slide's title and bullets, Tab/Shift+Tab levels) and Notes Page view; long notes and outline lines wrap.
- Insert > Audio or Video… embeds a clip with a poster frame; clips are kept in PPTX and ODP and played in the show by the system player; an embedded WAV sound can go with any transition.
- Find and replace across every slide, zoom, speaker notes, undo and redo, export the slide in view or every slide as PNG, new presentations from a built-in 16:9 template.
- Full-screen presentation with 21 kinds of transition (fade, push, wipe, cover, split, blinds, comb, wheel, newsflash…), the common PowerPoint entrance, exit and emphasis effects with their directions, and motion paths: straight lines, arcs, curves, shapes or drawn by hand. Effects start on click, with the previous one or after it. Slides can advance on click or after 2 to 60 seconds.
- During the show: a number and Enter jumps to that slide, Home/End, the mouse wheel, B or W for a black or white screen, L for a laser pointer, a pen and a highlighter (Ctrl+P, Ctrl+I) to draw on the slides, also from the console, with what is drawn kept as shapes if you want; a right-click menu (next, previous, go to slide, draw, end); the cursor hides after 3 s; Esc ends.
- Presenter console with the current and next slides, speaker notes in an adjustable size, a timer with pause and reset, the clock, the slide counter and a strip of thumbnails to jump. With two monitors the show goes full screen on one and the console on the other (they can be swapped); with one, C switches between them.
- Shortcuts: Ctrl+M new slide, Ctrl+D duplicate, arrows nudge (Ctrl for fine steps), Tab and Shift+Tab change the list level, F2 or Enter edits the selected shape's text, Ctrl+wheel or Ctrl+plus/minus zoom (Ctrl+0 fits), F4 position and size, F3 enters a group, F8 edits points, Ctrl+Shift+PgUp/PgDn one step forward or back, Shift+F3 duplicates with options (while writing, changes the case), Ctrl+Alt+K link, Ctrl+Alt+C comment, F5 presents.
</details>

![The presenter console: current and next slide, notes, timer and thumbnails](docs/images/impress-presenter.png)

### RustyDraw
![RustyDraw with a flowchart: process, decision and data shapes joined by connectors](docs/images/draw.png)

Diagrams and drawings on the RustyImpress engine, with connectors that stay glued to their shapes.

<details>
<summary>Everything RustyDraw does today</summary>

- Pages with a thumbnail panel (add, duplicate, delete, reorder); File > Page for name, size (A3, A4, A5, Letter, Legal, 16:9 or custom) and orientation.
- Tools for lines, arrows, connectors (standard elbow, straight and curved) that stay glued to their shapes when these move, freehand lines (closed when they end where they began), dimension lines, text boxes and images.
- Curves, polygons, point editing and combining shapes, as in RustyImpress; own glue points on any shape for the connectors (right click).
- A shape gallery with about 120 shapes: basic shapes, symbols, block arrows, flowchart, callouts and stars.
- Fills: plain colour, linear and radial gradients, hatches and transparency.
- Area and Line dialogs: colours of the gradient, hatch and angle, a picture as fill, exact width, transparency, dashes and arrowheads.
- Layers: show or hide, print or not, lock, add, rename, delete, choose the one new shapes go to, and move shapes between them (kept in ODG).
- Rulers in centimetres or inches (as in Preferences), position and size of the selection in the status bar, a grid with the spacing you choose, snap to other shapes and to the page with guide lines; fixed guides, dragged from the rulers.
- Line width, dash and arrowheads, fill and outline colour, rotation with a handle or by 90°, flips, grouping with groups edited from inside, align and distribute, snap to grid (also 15° rotation steps). Several shapes resize and rotate together from one frame.
- Yellow handles to adjust any preset shape; Shift for squares and straight lines, Alt to draw or size from the centre, Ctrl+drag to leave a copy, and a double click on a tool to draw several shapes.
- Zoom with Ctrl+wheel and scrolling, undo and redo for everything.
- Saves ODG; exports PDF (all pages), and the current page, every page or the selection as PNG, JPG or SVG, at a resolution or size and with a transparent background if wanted; Insert > Image also takes SVG files as editable shapes.
- **Opens PDF files to edit them**, like LibreOffice Draw: each page becomes a drawing page, with the text in editable boxes (lines of a paragraph joined in one box, fonts matched to installed ones by name, bold, italic and colour), the vector paths as shapes and the images as pictures. Encrypted PDFs ask for their password. The PDF is never overwritten: saving offers ODG, and it exports to PDF again. It is never the default program for PDF.
</details>

### In every app
- **Spelling and AutoCorrect:** wavy red underline (text, visible cells, the cell being edited, slides and speaker notes), suggestions on right click, F7 to review word by word, and the document language in Tools. It works out of the box on every system: the Windows (8 and later) and macOS spell checkers for the languages you have there, or the Hunspell dictionaries of Linux and LibreOffice. **Tools > Languages and Dictionaries** shows what each language has (spelling, hyphenation, synonyms) and downloads LibreOffice's official dictionaries for a language when you ask (size and licence shown first; each file verified against a pinned catalog), installs an `.oxt` extension you already have, and removes them again. AutoCorrect while typing, LibreOffice style: capital at the start of sentences, two initial capitals, a replacement table per language (editable), typographic quotes, dashes, and in RustyWriter `*bold*`, `_underline_`, web and mail links and optional word completion. Ctrl+Z right after a correction undoes just the correction; nothing is corrected inside RustyCalc formulas.
- **Export as PDF:** searchable text, with options for page range, odd or even pages, lossless or JPEG images at 75 to 600 dpi, bookmarks from headings, sheets or slides, active links (web and table of contents jumps), comments as PDF notes, in the margin or at the end, PDF/A-2b, tagged PDF for screen readers (Universal Accessibility, PDF/UA: headings, paragraphs, lists, tables, figures with their alternative text, links and notes, with headers, footers and page numbers left out of the reading), fillable PDF forms from RustyWriter's form fields (text, check boxes and drop-down lists), title, author, subject and keywords, and passwords to open and for permissions (AES-256). The options are remembered; the passwords never are.
- **Printing (Ctrl+P):** an in-app dialog with the system's printers (CUPS on Linux and macOS, the Windows spooler) and their state, copies and collation, page range (all, current, selection or "1-3, 5"), odd or even pages, reverse order, greyscale, duplex on the long or short edge or one side at a time, orientation, paper size and tray, 1 to 16 pages per sheet, brochures, and a live preview. RustyWriter prints comments in the margin, at the end or on their own. RustyCalc prints the selection, the active sheet or the whole workbook, keeping the print area and repeated title rows; RustyImpress prints slides, notes pages, handouts with 1 to 9 slides per page, or the outline. Without printers, or if a job is refused on Windows or macOS, it opens the PDF in your viewer.
- **Recovery and templates:** recovery copies of unsaved work (offered back after a crash) and optional autosave; File > New from template, with built-in letter, CV, report, fax, invoice, quote, monthly budget, weekly timetable and blank presentations, plus your own from the XDG templates folder; File > Save as template.
- **View:** zoom to the page width, the whole page or an exact percentage (the last one is remembered), two, three or four pages side by side in RustyWriter, Ctrl+wheel, and full screen editing with Ctrl+Shift+J.
- **Files:** save a copy, save all, close all, reload or go back to the saved version, and recent documents with preview and pinned ones first.
- **Command palette** (Shift+Esc): find any menu command by its name. Ctrl+Shift+Y repeats the last command.
- **Form fields** in DOCX and ODT: fill in check boxes, lists, dates and text (content controls and the old form fields), going from one to the next with Tab, also in documents protected as forms; Insert > Form Fields makes them.
- **Links to files** ask before opening, and never open programs or network paths.
- **Send by email** (File menu): your mail program opens with a copy attached, and you send it.
- **QR codes** as pictures, made on your computer.
- **Find and replace** with match case, whole words and regular expressions (Alt+C, Alt+W, Alt+R), by format and by style (Alt+F: font, size, colour, bold, italic, underline, strikethrough, paragraph or cell style), and **Find All** with a list of every match and where it is.
- **Passwords:** opens password-protected docx, xlsx and pptx (Agile and Standard encryption) and odt, ods, odp and odg (AES with PBKDF2 or Argon2id, and the old Blowfish), and old `.doc`, `.xls` and `.ppt` (XOR, RC4 and RC4 CryptoAPI; saved as docx, xlsx or pptx with the same password); keeps them encrypted with the same password when saving, and offers File > Save with Password… and File > Remove Password. Documents with a password to modify, or recommended read-only, open read-only (docx, xlsx, pptx, OpenDocument, `.doc` and `.xls`) until you type it or choose to edit; Save As makes an unrestricted copy, and both can be set or removed when saving. Passwords are never stored, and protected documents never get plaintext copies: recovery copies and autosave are encrypted with the same password, print previews are removed with the document, and copies in plain formats are asked about first.
- **Digital signatures:** documents signed with XML-DSig or XAdES (odt, ods, odp, odg and docx, xlsx, pptx, as LibreOffice and Microsoft Office sign them) are checked when they open, without delaying it: the bar says whether the signature is valid, whether the document changed after it was signed, or whether the certificate could not be verified, and File > Digital Signatures… shows who signed, when, the issuer, the validity of the certificate and whether it reaches a trusted root of the system. File > Sign Digitally… signs (XAdES-BES, RSA-SHA256 or ECDSA) with a personal certificate in a `.p12` or `.pfx` file, such as the FNMT one; its password is never stored, only where the file is. Saving a changed signed document asks first and removes the signatures. Signed PDFs (PAdES and adbe.pkcs7, as poppler or OpenSSL sign them) are checked the same way when they open in RustyDraw, telling apart signatures added later and harmless additions from changes to what was signed; File > Export as Signed PDF… signs any document as it is exported, and Sign Existing PDF… adds one more signature to a PDF as it is on disk (an incremental update, so earlier signatures and PDF/A stay valid; PDF/UA too with the first signature, but the invisible field of any later one is left out of the tags so as not to touch what was signed), warning first if the PDF has annotations, layers, an XFA form, actions or hidden objects that RustyDraw does not draw. Anything added after a signature other than another invisible signature, metadata or data nothing shows, such as an annotation, counts as a change, as does anything other readers might take differently; a PDF with remains of a signature that was taken out of it says so.
- **File > Properties:** title, subject, author, keywords, comments, category, dates and statistics, saved in the file's metadata.
- **Clipboard:** copy offers every format another program may want (text, HTML, PNG, editable shapes) and makes each one only when it is pasted; images from other programs paste into documents, cells and slides. Works on Wayland, X11, Windows and macOS; the middle-click selection (PRIMARY) works on X11 and on Wayland compositors that have it, in documents, text boxes and text fields.
- **Special characters** with search by name or code and recently used ones first; **hyperlinks** with Ctrl+Alt+K in every app.
- **Fonts, sizes and colours:** the list has every installed font, each drawn with itself, found as you type and with the recent ones on top; any size and any colour (palette, spectrum or `#RRGGBB`).
- **Keyboard shortcuts** are LibreOffice's in each interface language (Ctrl+N, B, I, U, K, L, E, R, J and Ctrl+1 to 5 for headings in English; Ctrl+G bold in French; Ctrl+Shift+F bold in German). In Spanish, Tools > Preferences chooses between the usual ones and LibreOffice's. Help > Keyboard Shortcuts lists the ones that work in the open document. On macOS they use Command, as in its menu bar.
- **Text files:** `.txt` keeps its encoding and line breaks, `.html` its head and scripts, and `.md` the source of what has no other place (images, HTML, footnotes); after saving, a note says what the format cannot hold.
- **Pictures from a file:** PNG, JPEG, GIF, BMP, WebP, TIFF and SVG (kept in the document with a PNG for older programs; editable shapes in RustyImpress and RustyDraw). SVG pictures inside documents, sheets and slides are drawn too, and stay vectors in the PDF.
- **Export** RTF and EPUB 3 e-books from RustyWriter (File > Export as EPUB, or `--convert doc.docx book.epub`: one chapter per main heading or page break, a table of contents, styles, images with their alternative text, notes at the end of each chapter and an optional cover), and SVG of the current slide from RustyImpress, besides PDF, PNG, HTML, Markdown, text and CSV.
- **Fontwork (WordArt):** Insert > Fontwork in RustyWriter, RustyImpress and RustyDraw, with a gallery of styles; the text bends along the 40 text warps of OOXML, keeps its fill, outline and shadow, is typed in as plain text and reshaped with its yellow handles (in slides and drawings). Kept in PPTX, DOCX, ODP, ODG and ODT so that PowerPoint, Word and LibreOffice open it as theirs, and exported to PDF as vector outlines.
- **Right-to-left text** (Arabic, Hebrew, Persian, Urdu), with the Unicode Bidirectional Algorithm: mixed text, numbers and brackets in the right order, line by line. In RustyWriter, Format > Paragraph > Text direction, Format > Left-to-Right (Ctrl+Shift+A) and Right-to-Left (Ctrl+Shift+D) and two buttons on the bar; alignment, indents and list numbers go to the other side, right-to-left tables start on the right, and the cursor, clicks and arrows follow the text. RustyCalc aligns right-to-left text to the right and turns whole sheets round (column A on the right, from the cells menu or the sheet tab); RustyImpress and RustyDraw have right-to-left paragraphs in text boxes. Kept in DOCX (`w:bidi`, `w:rtl`, `w:bidiVisual` and the complex-script font, size, bold, italic and language), ODT, ODS, ODP and ODG (`writing-mode`), XLSX (`rightToLeft`) and PPTX (`rtl`); exported PDFs search and copy it in reading order. Letters missing from a font come from an installed one that has them.
- **Keyboard and accessibility:** works with screen readers (Orca on Linux, NVDA and Narrator on Windows, VoiceOver on macOS, through AccessKit): menus, toolbars, tabs, dialogs and their fields, the RustyWriter page as text with heading levels, the active RustyCalc cell with its formula, and the slide and selected shape in RustyImpress and RustyDraw; nothing of it is built or connected unless a screen reader asks. F10 and Alt+letter open the menus, F6 goes round the bars like in LibreOffice, Shift+F10 or the Menu key opens the context menu, the keyboard choice is outlined, and there are high contrast themes (light and dark).
- **Preferences:** your name, recovery interval, theme, spell checker language, units, default font, interface language and spreadsheet locale.
- **At home on Windows and macOS:** input methods for Chinese, Japanese and Korean, the system's light or dark theme as it changes, and recent documents in the Jump List and the Dock; on macOS, a menu bar with Open Recent, Option to type symbols and Control-click for context menus.
- **Light and dark themes**, and an **interface in English, Spanish, French, German, Italian, Portuguese (Portugal and Brazil) and Catalan** (also for Valencian), with LibreOffice's terminology in each: it follows the system languages in order (LANGUAGE and LANG on Linux, the Windows display language, the macOS language list), English for any other. Tools > Preferences > Interface language chooses it, as does `RUSTYOFFICE_LANG=fr` (`es`, `en`, `fr`, `de`, `it`, `pt`, `pt-BR`, `ca`). Document text is never translated.

| Dark theme | |
|---|---|
| ![RustyWriter in the dark theme](docs/images/writer-dark.png) | ![RustyCalc in the dark theme](docs/images/calc-dark.png) |
| ![RustyImpress in the dark theme](docs/images/impress-dark.png) | ![RustyDraw in the dark theme](docs/images/draw-dark.png) |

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
- **Portable:** unzip `rustyoffice-VERSION-windows-x64.zip` anywhere and run `rustyoffice.exe`. `rustyoffice.exe --component rustywriter` (or `rustycalc`, `rustyimpress`) opens a component directly.

#### macOS (11 Big Sur or later, Apple silicon and Intel)
Open `rustyoffice-VERSION-macos-universal.dmg` and drag **RustyOffice** to *Applications*. One app holds the whole suite: it opens the launcher, and documents open in RustyWriter, RustyCalc or RustyImpress windows.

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
RustyOffice is an alpha: it is used for real documents every day, but expect rough edges. Things that do not work yet:
- Macros are kept when saving (except those of `.xlsb` and the old binary formats), but never run. The "password to modify" of old `.ppt` files is not read.
- Digital signatures: revocation is not checked (no OCSP or CRL: nothing goes to the network), signatures carry no timestamp (XAdES-T, PAdES-T), signatures added to a PDF are invisible (no signature box on the page), macro signatures are not read, and password-protected documents cannot be signed yet. Signatures with SHA-1 or RSA keys under 2048 bits are shown as valid with a weak algorithm, and certificates not meant for signing documents (such as those of web servers) as not valid. On Windows, certificates are shown as not verified, since the system's roots are not read.
- OpenDocument support is newer than the Office formats and less tested: keep a copy of important `.odt`, `.ods` and `.odp` files.
- In RustyCalc and RustyImpress, find by format finds text with a format, but replacing only changes the text, not the format.
- Windows and macOS builds are new and less tested than Linux.
- Tagged PDFs only claim PDF/UA when every picture has alternative text, and have not been checked with a PDF/UA validator; slides are tagged as paragraphs in drawing order. PDF forms are left out of PDF/A files (their fonts are not embedded) and dates are plain text fields. EPUB books have no embedded fonts, equations as MathML or charts (only their alternative text).
- PDF import does not use the fonts embedded in the PDF (it picks an installed one by name), clips shapes only by their bounding box, turns gradients and patterns into plain colours, leaves JPEG 2000, JBIG2 and fax images out, and gives every page the size of the first one.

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
