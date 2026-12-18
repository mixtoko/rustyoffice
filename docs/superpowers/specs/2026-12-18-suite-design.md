# Full suite: Folio, Ábaco and Proyector

User request on 18-12-2026: keep adding features until Oficina can replace LibreOffice in the most common tasks of all its parts, split into components with distinct names, with subagents in parallel and never losing performance.
Marks: **[U]** said by the user. **[P]** decision by the builder, open to correction.

Note: the working names used here were later changed. Folio is now RustyWriter, Ábaco is RustyCalc, Proyector is RustyImpress, Trazo is RustyDraw and the Oficina launcher is RustyOffice.

## Components [U] (names [P])
| Component | For | Own formats |
|---|---|---|
| **Folio** | text documents (like Writer) | docx, docm, dotx, odt, ott; later doc and rtf |
| **Ábaco** | spreadsheets (like Calc) | xlsx, xlsm, xltx, ods, ots, csv, tsv; later xls |
| **Proyector** | presentations (like Impress) | pptx, ppsx, potx, odp, otp; later ppt |
| **Oficina** | launcher: new document, open and recent files | hands each file to the right component |

- [P] A single `oficina` binary; `folio`, `abaco` and `proyector` are links to it (chosen by the name it is called with or by `--componente`). That way the size is not tripled and all of them share engines, fonts and theme.
- [P] Each component has its own window, icon, `.desktop` file, application ID (the desktop groups them separately) and single instance with tabs of its type. A file of another type is passed to the right component.
- The names live only in one table in the app: changing them is trivial.

## Formats
- **ODF [P]:** the engines keep speaking only OOXML. On open, `odf` translates ODT, ODS and ODP to their Office equivalent in memory; when saving to ODF, it translates back. Anything that is not translated is reported. The tab remembers the original format: Save writes that format and Save As lets the user choose.
- Legacy formats (doc, xls, ppt): second wave, with the same scheme (translation to OOXML in memory).

## Performance (kept, measured in every delivery)
Startup < 0.2 s until a small file is visible, PSS < 80 MB, 0 % CPU at idle, only what is visible is drawn, heavy work in another thread or only when needed (dictionaries, conversions). New dependencies only if small, pure Rust and justified. `herramientas/medir.sh` before and after.

## First wave, in parallel
1. Components and launcher, recent files, installer.
2. ODT ↔ DOCX and the app's format layer (open by content, save in the original format).
3. ODS ↔ XLSX.
4. ODP ↔ PPTX.
5. Proyector: edit presentations (text, shapes, images, slides, transitions) without losses.
6. Spelling: own spell checker with the system's hunspell dictionaries, in Folio.
7. Ábaco: function library at the level of everyday Calc use, and formula autocompletion.
8. Ábaco: cell formatting, conditional formatting, validation, chart editing, comments, links, paste special.
9. Folio: track changes, comments, notes, table of contents, links, formatted headers, word count, paste with formatting.

10. Legacy doc, xls and ppt formats (`binario` crate, read-only).

## Second wave, in parallel with the first [U]
11. Equations in Folio (`ecuaciones` crate): view OMML, editor with LibreOffice Math syntax, MathML for ODT.
12. Ábaco, data: pivot tables, grouping and outline, subtotals, CSV import with options, goal seek.
13. Folio, layout: styles panel, navigator, editable floating images and shapes, text boxes, table properties.
14. Common: automatic recovery, templates and preferences.
15. Own printing (CUPS) and PDF options (range, bookmarks, links, images).
16. Performance: benchmark with a baseline and optimisation of `dibujo`, `ooxml` and `pdf`.
17. Mail merge in Folio.

## Third wave (once what it needs is merged)
Trazo (drawing and ODG, on top of the Proyector engine), presenter console, spell checker in Ábaco and Proyector.
