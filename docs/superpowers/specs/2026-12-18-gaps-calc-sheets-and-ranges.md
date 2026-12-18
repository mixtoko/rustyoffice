# RustyCalc gaps: sheets, ranges, protection and printing (2026-12-18)

Branch `feature/calc-sheets-and-ranges`. Inventory of what RustyCalc already does in this area,
compared with what people use every day in LibreOffice Calc, and the prioritised list of what
is missing. Find and replace, hyperlinks and export belong to the "common functions" branch.

## Already there (checked in code)
- Insert, delete, rename, move, copy, hide and show sheets; tab colour (sheet tab menu).
- Hide and show rows and columns; freeze rows and columns (context menu).
- Autofilter by values, multi-column sort (3 keys), remove duplicates, text to columns, fill series.
- Comments, data validation, conditional formatting, merge cells.
- Print area (set and clear), page setup (paper, orientation, margins, fit to one page), header and footer.
- Sheet protection without a password; locked and hidden-formula cell flags in Format Cells.
- Defined names are read, used by formulas and translated to and from ODS, but cannot be created or changed.
- Manual page breaks and print titles are read and honoured when printing, but cannot be set.

## Missing, in priority order
1. **Protection with passwords.** Protect sheet with a password and the LibreOffice options
   (select cells, insert and delete rows and columns, format, sort, autofilter); protect the
   workbook structure. XLSX: SHA-512 with salt and 100,000 spins (what Excel writes) and the
   legacy 16-bit hash when reading; ODS: SHA-256 of the UTF-8 password (what LibreOffice writes),
   the legacy Excel hash and LibreOffice's double hash. The password is never stored in clear.
   Unprotecting asks for it and checks every known hash. ODS keys survive the round trip.
2. **Named ranges.** Name Box left of the formula bar (shows the cell or the name of the
   selection; typing a reference or a name goes there; typing a new name defines it) and a
   Manage Names dialog (Ctrl+F3): add, change, delete, workbook or sheet scope.
3. **Standard filter and custom autofilter conditions.** Conditions per column (equals, not
   equal, greater, less, begins with, contains, ends with, top N), joined with AND or OR,
   written as `customFilters`/`top10` in XLSX and `table:filter-condition` in ODS.
4. **Print ranges.** Rows and columns to repeat, fit to N pages wide by M tall, manual row and
   column page breaks (insert and remove), kept in XLSX and ODS.
5. **Insert an image** anchored to the active cell.
6. **References to other workbooks:** show the cached values (`externalLink` parts), read only.
7. **Cell styles:** apply the built-in and the document's named cell styles.
8. **Split window** into two or four panes.

Whatever is not done at the end is listed in the report.

## Status at the end of this branch
- Done: 1 to 5. Along the way: ODS named ranges, print ranges and conditional formats on
  sheets whose name has a space were lost; ODS text filter conditions used names LibreOffice
  does not read (`begins` instead of `begins-with`); manual page breaks were lost through ODS
  and those LibreOffice writes in XLSX (`man="true"`) were not read; pictures with an absolute
  position were drawn in the first cell.
- Not done: 6 (formulas that point to other workbooks keep the value saved in the file until
  they are recalculated), 7 and 8.
