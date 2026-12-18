# RustyWriter: page and layout gaps (18-Dec-2026)

Inventory of what RustyWriter already does in page layout, compared with what people use every
day in LibreOffice Writer, and the prioritised list of what is missing. Every item must read and
save in DOCX and ODT without losing anything (the ODT path goes through the neutral model in
`crates/odf/src/texto/modelo.rs`) and look the same on screen and in `--pdf`.

## Already there
- Sections: page size and margins (presets from the Page menu), orientation, columns (1 to 3,
  equal width), page colour, section break (next page), page and column breaks.
- Layout: headers and footers (normal, first page, even pages), page number and page count fields,
  number format of the section (`pgNumType fmt`) and start number, vertical alignment of the page,
  footnotes and endnotes, floating objects with square and top-and-bottom wrap, text boxes,
  keep with next, keep lines together, widow control, tabs with leaders, line spacing (multiple,
  exact, at least), paragraph spacing, borders and shading.
- Editing: header and footer in place, "first page different", paragraph dialog (indents, spacing,
  multiple line spacing, keep with next, widows, border, shading), bookmarks and cross references,
  table of contents, footnotes and endnotes, lists with bullets and numbers, list levels.

## Missing, by priority
1. **Page setup dialog** (Format > Page): custom paper size, orientation, the four margins,
   header and footer distances, page number format (1, i, I, a, A) and start, vertical alignment.
   Applies to the section of the cursor, so a landscape page in the middle of a document is a
   section break plus this dialog. ODT: number format and start must survive the round trip.
2. **Odd and even pages with different headers and footers** (toggle; `evenAndOddHeaders`,
   `style:header-left`).
3. **"Page X of Y"** in one go from the header and footer fields menu.
4. **Page borders** (`w:pgBorders`, `fo:border` on the page layout): read, draw, PDF, edit
   (box with width, style and colour), ODT both ways.
5. **Text watermark** (Format > Watermark): diagonal or horizontal text, colour, in every page.
   DOCX writes it the way Word does (VML `textpath` in the header); ODT the way LibreOffice does
   (fontwork shape in the header). Read, draw, PDF, edit, remove.
6. **Paragraph dialog**: keep lines together, page break before, line spacing type
   (proportional, at least, exact), and tab stops with alignment and leader.
7. **Lists**: restart numbering at 1 (or at N) and continue the previous list.
8. **Captions and table of figures**: Insert > Caption for the selected image or table
   ("Figure n" / "Table n" with a `SEQ` field and the Caption style), and an index of figures.
   ODT: `text:sequence`.
9. **Drop caps** (`w:framePr dropCap`, `style:drop-cap`): read, draw, edit, ODT.
10. **Column separator line and unequal columns**: read, draw, edit (separator), ODT.
11. Line numbering, gutter position and mirrored margins: rare; read-only at most.

## Status at the end of the first pass
Done: 1 to 8 and the separator line of 10, each read, drawn, saved to DOCX and ODT and tested.
Left for later: 9 (drop caps need the line breaker to indent the first lines around the letter),
unequal columns (not edited or drawn with their own widths yet), 11,
image watermarks, and updating `SEQ` numbers written as complex fields by Word (they are counted
but only simple fields are renumbered).
Second pass: 9, unequal columns, 11 (line numbering) and image watermarks are done; see
`2026-12-18-gaps-writer-typography-and-tools.md`.

## Performance rule
None of this may add work per keystroke proportional to the document: page decorations
(borders, watermark) are drawn per page when the page is drawn, the watermark text is shaped once
per layout, and typing in a 300-page document stays under 4 ms (`letter_max_ms`, `enter_max_ms`).
