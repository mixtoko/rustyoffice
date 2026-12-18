# RustyCalc gaps: function wizard, data entry and everyday tools (2026-12-18)

Branch `feature/calc-wizard-and-input`. Wave 5. Complements
`2026-12-18-gaps-calc-locale.md` (item 10, the Function Wizard) and
`2026-12-18-gaps-calc-sheets-and-ranges.md` (items 7 and 8, cell styles and split window).

## Already there (checked in code)
- Function completion while typing (`interfaz/formulas.rs`) with syntax and help from
  `hoja::catalogo`, names and separators in the engine locale.
- Freeze rows and columns (context menu), stored in XLSX `pane state="frozen"` and ODS settings.
- Fill handle: numeric series from two or more numbers, single dates by day, "Text 7" → "Text 8",
  formulas copied with relative references; double click fills down; Ctrl+D.
- Sort dialog with three keys, ascending or descending and a header row option.
- Fill Series dialog (linear, growth, dates).
- Cell formats are kept as `cellXfs`; only the "Normal" named cell style exists.

## Missing, in priority order
1. **Function Wizard** (Ctrl+F2 and an fx button on the formula bar): category list, search,
   function list in the locale, argument fields with the value of each argument, the whole
   formula and its live result, the help in the interface language. Opens on the function of the
   cell being edited and fills its arguments; inserts at the cursor while typing a formula.
2. **AutoInput**: while typing text in a cell, propose the completion from the same column
   (selected, so typing replaces it and Enter accepts it). Tools toggle, saved in preferences.
   A per-column index built lazily and bounded (rows near the cursor, a cap on entries), never a
   full column scan per key.
3. **Split window** (Window > Split): two or four panes with independent scrolling, a draggable
   split line, removed by dragging it to the edge or with the same command. XLSX
   `pane state="split"` (twips) and ODS `HorizontalSplitMode=1` (pixels).
4. **Cell styles**: built-in list (Default, Heading, Heading 1, Heading 2, Good, Neutral, Bad,
   Note, Accent, Accent 1-3, Warning, Error, Result) applied from the styles box of the toolbar;
   new style from the selection; the document's named styles listed. XLSX `cellStyleXfs` +
   `cellStyles` + `xfId`; ODS `style:style family="table-cell"` in `office:styles` and
   `style:parent-style-name` on the automatic styles.
5. **Fill handle polish**: single number counts up by one (LibreOffice behaviour), Ctrl while
   dragging copies instead; day and month names continue (Monday → Tuesday, Jan → Feb, in
   Spanish and English, full and short).
6. **Sort options**: case sensitive, natural order, custom sort order (weekdays, months) and
   left-to-right (sort columns).

## Status
Updated at the end of the branch.
