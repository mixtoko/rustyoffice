# RustyWriter: index, hyphenation options, table tools and frames (18-Dec-2026)

Continues `2026-12-18-gaps-writer-typography-and-tools.md` (items 1 and 2 of its list) and
`2026-12-18-gaps-writer-page-layout.md`. Each feature is read, drawn, edited, saved to DOCX and
ODT and printed or exported to PDF with the same layout.

## Inventory before this pass
Already there: table of contents, captions and table of figures, drop caps, automatic
hyphenation, thesaurus, live fields, line numbering; tables with rows and columns before and
after, merge and split cells, cell shading, borders and vertical alignment, header rows and rows
kept whole (per cell selection), sort rows, table to text and back, column drag; text boxes and
shapes with square, tight, top-and-bottom, behind and in-front wrapping, moved by dragging.

## Done in this pass
- **Alphabetical index**: Insert > Index Entry... marks the selection (or a typed entry with an
  optional subentry) with Word's `XE` field; Insert > Alphabetical Index... builds or updates the
  index from the body's entries: sorted ignoring case and accents (with `ñ` after `n`), merged,
  with the pages they are on, letter headings optional, subentries indented. Kept as Word's
  `INDEX \h "A" \e ", "` field around the generated paragraphs, so Word can update it too.
  ODT: `text:alphabetical-index-mark` (point and start/end marks, `text:key1` as main entry) and
  `text:alphabetical-index` with its source templates and body, both ways.
- **Hyphenation options** (Tools > Hyphenation Options...): hyphenation zone, consecutive hyphen
  limit and "do not hyphenate capitals"; DOCX `w:hyphenationZone`, `w:consecutiveHyphenLimit`,
  `w:doNotHyphenateCaps`, ODT `loext:hyphenation-zone`, `fo:hyphenation-ladder-count`,
  `loext:hyphenation-no-caps` on the default paragraph style. The line breaker honours them.
- **Optional and non-breaking characters**: Ctrl+- types a soft hyphen (U+00AD, Word's
  `w:softHyphen`), which only shows and breaks at a line end; Ctrl+Shift+- a non-breaking hyphen
  (U+2011) and Ctrl+Shift+Space a non-breaking space (U+00A0).
- **Formulas in table cells** (Table > Formula..., Table > Update Formulas): Word's `=` field with
  `SUM`, `AVERAGE`, `MIN`, `MAX`, `PRODUCT`, `COUNT`, `ABS`, `INT`, `SIGN`, `ROUND`, `MOD`,
  `ABOVE`/`BELOW`/`LEFT`/`RIGHT`, cell names and ranges, `+ - * / ^ %`, and number pictures
  (`\# "#,##0.00 €"`). Numbers are recognised in cells with either decimal mark, thousands
  separators, `%`, currency signs and `(3)` negatives; the result uses the table's or the
  language's decimal mark. Updates run on demand, in order, in one undo step. ODT: the cell's
  `table:formula` in LibreOffice's syntax (`ooow:sum <B1:B3>`, `<A1>*<B2>`, `mean`, `|`
  separators) with `office:value`, both ways; directions become ranges.
- **Table properties** (Table > Table Properties...): width (the columns scale with it),
  alignment, indent from the left, repeat the first row on each page, allow rows to break across
  pages.
- **Table AutoFormat**: six built-in looks (grid, grey, blue, green, orange, simple) applied as
  direct formatting (header fill and text, banded rows, borders), so Word and LibreOffice show
  them the same.
- **Split and join tables** (Table > Split Table, Join with the Next Table).
- **Frame position and wrap side** (object menu > Position...): floating text boxes, shapes and
  images placed against the page, the margin or the text (column across, paragraph down) with
  exact distances; text on both sides, only before (left), only after (right) or on the wider
  side. DOCX `wp:positionH/V relativeFrom` and `wrapText`, ODT `style:horizontal-rel`,
  `style:vertical-rel` and `style:wrap` `parallel`/`left`/`right`/`dynamic`; the layout keeps the
  text on the chosen side.

## Missing, by priority
1. **Index options**: concordance files, `XE \r` page ranges, `\b`/`\i` bold and italic page
   numbers, run-in subentries, entries in headers, footnotes and text boxes (only the body is
   searched), and index columns (`INDEX \c`). ODT keys beyond `text:key2` and per-level styles.
2. **Hyphenation**: minimum word length and the characters kept on each side per paragraph
   (ODT `fo:hyphenation-remain-char-count`/`push-char-count`; Word has no home for them, so they
   are kept only in ODT); hyphenation zone per paragraph.
3. **Table formulas**: `DEFINED`, `IF`, `AND`/`OR`/`NOT`, `FALSE`/`TRUE`, bookmarks as operands,
   references to other tables (`Table1::A1` in LibreOffice), number recognition switched off per
   table, and formulas outside tables.
4. **Tables**: Word's table styles (`w:tblStyle` with conditional formatting) are drawn from the
   file but not offered in AutoFormat; cell spacing (`w:tblCellSpacing`) and default cell margins
   in the properties dialog; nested table properties; text wrapping around a table
   (`w:tblpPr`).
5. **Frames**: text on both sides of the same line (the layout puts a line on the wider side),
   anchoring to a character (`relativeFrom="character"`), linked text boxes (`wps:linkedTxbx`,
   `draw:chain-next-name`), Word's old `w:framePr` frames as editable frames (they are read as
   paragraphs), contour wrap.
6. **Envelopes and labels**: Insert > Envelope and File > New > Labels with Avery-like presets.
7. **Compare documents**: Edit > Compare Document, producing tracked changes.

## Performance
Index and table formula updates only run when asked for. The hyphenation options add a counter
and a compare per break; soft hyphens are only looked at in words that contain U+00AD. Typing in
the 300-page bench document keeps within 4 ms per key and 10 ms per Enter.
