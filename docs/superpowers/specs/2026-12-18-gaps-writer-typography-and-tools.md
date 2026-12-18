# RustyWriter: typography and writing tools gaps (18-Dec-2026)

Continues `2026-12-18-gaps-writer-page-layout.md` (items 9, 10 and 11 of that list and the image
watermark are done here). Each feature is read, drawn, edited, saved to DOCX and ODT and printed
or exported to PDF with the same layout.

## Done in this pass
- **Drop caps**: DOCX `w:framePr w:dropCap` frame paragraphs and ODT `style:drop-cap`
  (`style:lines`, `style:length`, including `word`, `style:distance`). The line breaker indents
  the first lines of the paragraph around the letter, which sits on the first baseline and spans
  the lines; Insert > Drop Cap... makes, changes and removes it (one undo step each).
- **Automatic hyphenation**: own Liang reader for libhyphen `hyph_*.dic` files (encoding line,
  `LEFTHYPHENMIN`/`RIGHTHYPHENMIN`, `NEXTLEVEL`; non-standard `/` rules are skipped), searched in
  the spell checker's folders, `/usr/share/hyphen`, `/usr/share/myspell`, mythes folders,
  LibreOffice's bundled extensions and `~/.local/share/hyphen`. DOCX `w:autoHyphenation` +
  `w:suppressAutoHyphens`, ODT `fo:hyphenate` (default style and paragraph styles). Only the
  word that overflows a line is hyphenated; points are cached per language and word, so typing
  costs nothing extra unless a word crosses the margin. Tools menu switches for the document and
  the paragraph.
- **Thesaurus** (Tools > Thesaurus..., Ctrl+F7): MyThes `th_*.idx/.dat` from the same folders;
  only the index is loaded, each lookup reads one entry. The dialog lists the synonyms of the
  word at the cursor (keeping its capital letter) and replaces it.
- **Fields**: DATE, TIME (Word date pictures `\@`, `\*` case switches), AUTHOR, TITLE, SUBJECT and
  FILENAME (`\p` for the path) are live: worked out when the document is laid out, so they are
  up to date on open, print and PDF. Insert > Fields gains time, author, title, subject and file
  name. ODT `text:date`/`text:time` with `text:fixed="true"` and Word's CREATEDATE, SAVEDATE and
  PRINTDATE keep their saved text.
- **Line numbering**: DOCX `w:lnNumType` (countBy, start, distance, restart) and
  `w:suppressLineNumbers`, ODT `text:linenumbering-configuration` and `text:number-lines`; drawn
  in the left margin (every N lines, restarting per page, section or never). Tools > Line
  Numbering... and a per-paragraph switch.
- **Unequal column widths**: `w:cols w:equalWidth="0"` with `w:col` widths and gaps, ODT
  `style:column style:rel-width` with indents; laid out and drawn with their own widths, with the
  separator line between them.
- **Picture watermark** (Page > Picture Watermark...): Word's `WordPictureWatermark` VML shape in
  every header, centred behind the text, optionally washed out (VML `gain`/`blacklevel`,
  DrawingML `a:lum`, ODF `draw:color-mode="watermark"`).

## Missing, by priority
Items 1 and 2 are done in `2026-12-18-gaps-writer-index-tables-frames.md` (except the per-paragraph
character counts).

1. **Alphabetical index**: `XE` entries and the `INDEX` field (DOCX), `text:alphabetical-index`
   and `text:alphabetical-index-mark` (ODT); Insert > Index entry and Insert > Alphabetical index
   with page numbers. Today `XE` is ignored and an existing index shows its saved text.
2. **Hyphenation options**: hyphenation zone (`w:hyphenationZone`), consecutive hyphen limit
   (`w:consecutiveHyphenLimit`), "do not hyphenate capitals" (`w:doNotHyphenateCaps`), ODT
   `fo:hyphenation-remain-char-count`/`push-char-count` per paragraph (the file's minimums are
   used). Manual optional hyphens (U+00AD, `w:softHyphen`) are not break points yet.
3. **Dictionaries**: none are installed on most machines; a way to download or point to
   LibreOffice hyphenation and thesaurus extensions (`.oxt`), and the thesaurus for the language
   of the selection when it differs from the paragraph's.
4. **Field picture switches**: number formats (`\#`), `\* Upper/Lower` on non-text fields, date
   formats from ODT data styles (`style:data-style-name`, today written as Word's default), and
   F9 "update fields" for SEQ written as complex fields.
5. **Drop caps**: `margin` drop caps are drawn as `drop`; a drop cap of a whole word in a
   different font (Format > Drop Cap > font), and drop caps in table cells and text boxes.
6. **Line numbering**: `w:lnNumType` differing per section in ODT (ODT has one setting for the
   whole document), numbers on the right or on the outside of facing pages, counting lines of
   tables and text boxes.
7. **Columns**: editing unequal widths from a dialog (today only kept and drawn), and unequal
   columns in continuous sections written to ODT as `text:section` (equal widths there).
8. **Picture watermark**: choosing the file with the system file chooser (the dialog takes a
   path), scale, and pictures in the watermark of only some sections.

## Performance
Typing in the 300-page bench document stays under 4 ms per key and 10 ms per Enter: hyphenation
only looks at the word that overflows a line, only in reflowed paragraphs, with cached points;
line numbers and drop caps are worked out per paragraph as it is laid out; live fields are
formatted when their line is laid out. Dictionaries are opened the first time a language needs
them, never at startup.
