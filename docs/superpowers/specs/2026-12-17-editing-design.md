# Phases 2 to 4: editing, PowerPoint and PDF

On 17-12-2026 the user asked for the product to be finished without further questions. Decisions taken by the builder.

## Main rule
Saving never loses what is not understood. It always starts from the original file: only the changed parts are rewritten and, within them, only what was edited. The rest of the ZIP is copied byte for byte. It is written to a temporary file in the same folder, reopened to check it, and swapped for the original atomically, keeping permissions. If the file changed on disk since it was read, the user is warned and it is not overwritten without confirmation.

## Excel
- Edit values and formulas (in Spanish, with `;` and decimal comma), delete, paste, undo and redo, AutoSum.
- Bold, italic, underline, fill and font colour, alignment, number format, column width.
- Insert and delete rows and columns, add and rename sheets.
- Recalculate whatever depends on the edit. Anything that cannot be calculated is saved without a result and with recalculation on open, never with a stale value.
- New workbook; save as xlsx or csv.

## Word
- The original XML tree is edited. Every drawn piece of text remembers which node it comes from; after each change it is read and laid out again.
- Type, delete, split and join paragraphs, paste, bold, italic, underline, size, colour, alignment, headings, bulleted and numbered lists if the document has them, undo and redo.
- The body, tables and text boxes are editable. Headers and notes are read-only.
- New document.

## PowerPoint
- Its own view: master, layout and slide inheritance; text, shapes, images, tables, charts and backgrounds. No editing or animations.

## PDF and printing
- Export to PDF from the same drawing commands, with selectable text and embedded fonts. Printing opens that PDF in the viewer.
