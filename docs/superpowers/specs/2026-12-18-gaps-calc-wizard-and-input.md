# RustyCalc gaps: function wizard, data entry and everyday tools (2026-12-18)

Branch `feature/calc-wizard-and-input`. Wave 5. Complements
`2026-12-18-gaps-calc-locale.md` (item 10, the Function Wizard) and
`2026-12-18-gaps-calc-sheets-and-ranges.md` (items 7 and 8, cell styles and split window).

## Already there (checked in code)
- Function completion while typing (`interfaz/formulas.rs`) with syntax and help from
  `spreadsheet::catalogo`, names and separators in the engine locale.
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
5. **Fill handle polish**: Ctrl while dragging toggles series and copy; day and month names continue (Monday → Tuesday, Jan → Feb, in
   Spanish and English, full and short).
6. **Sort options**: case sensitive, natural order, custom sort order (weekdays, months) and
   left-to-right (sort columns).

## Status
1. Function Wizard: done (`spreadsheet::wizard`, `ui/dialog/function_wizard.rs`). Ctrl+F2 and the fx
   button; categories, recently used, search by name and help, live value of each argument and
   of the whole call, help in English or Spanish.
2. AutoInput: done (`spreadsheet::autoinput`, `ui/calc_tools.rs`). Index of the 3,000 rows around the
   cell (at most 2,000 texts), built once per column and edit; Tools > AutoInput.
3. Split window: done (`spreadsheet::split`, `sheet_view/split.rs`). Tools and the cell menu, bars
   dragged with the mouse, the wheel scrolls the pane under it; XLSX and ODS.
4. Cell styles: done (`spreadsheet::cell_styles`, `ui/dialog/cell_styles.rs`, ODS in
   `write_ods/cell_styles.rs` and `read_ods/cell_styles.rs`). Presets follow Excel's built-in
   names (Normal, Title, Heading 1-2, Good, Neutral, Bad, Warning Text, Note, Accent1-3, Total,
   Input, Output, Calculation). There is no full style editor: «update the style from the
   selection» is how a style is modified. The style box only shows in windows 1120 px wide or more.
5. Fill handle: day and month names continue (es/en, full and short, any case). The existing
   tests fix Excel's behaviour for a single number (it copies), so Ctrl toggles as in Excel:
   a single number counts up, a series is copied (`spreadsheet::fill`).
6. Sort options: done (`spreadsheet::sort_options`, `ui/dialog/data/sort_dialog.rs`). Not saved in the
   file (a sort is an action; autofilter `sortState` is untouched).
