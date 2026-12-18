# Gaps: tools common to every app (December 18, 2026)

Area: what people use every day in all of LibreOffice's apps, made the same in RustyWriter,
RustyCalc, RustyImpress and RustyDraw. Branch `feature/suite-common-tools`.

## Inventory (before this branch)
| Tool | Writer | Calc | Impress | Draw |
|---|---|---|---|---|
| Find and replace bar (Ctrl+F, Ctrl+H) | yes | yes | yes | yes |
| Match case | yes | no (always ignores case) | engine only, never offered | same as Impress |
| Whole words | yes | no | no | no |
| Regular expressions | no | no | no | no |
| Find all (list of results) | no | no | no | no |
| Document properties (title, author, keywords…) | no | no | no | no |
| Special characters | dialog with search, no recents | no | no | no |
| Hyperlinks | insert, open, remove | insert, edit, open | no | no |
| Export | PDF, TXT, HTML | PDF, CSV | PDF, PNG | PDF, PNG, SVG |
| Zoom in the status bar | yes | yes | yes | yes |
| Keyboard-only menus | arrows, Enter, Esc once a menu is open; no way to open one from the keyboard | same | same | same |
| Dialogs with the keyboard | Tab, Enter, Esc, arrows | same | same | same |
| High contrast theme | no (light and dark) | no | no | no |
| Undo list | no | no | no | no |

## Prioritised list
1. **Find and replace the same everywhere**: match case, whole words and regular expressions
   (with `$1`/`&` in the replacement) in all four apps, from the same toggle buttons; Calc
   learns case and whole words. A small regular expression engine of our own (Unicode case
   folding, step budget so a bad pattern cannot hang the window), no new dependency.
2. **Find all**: a list of every result with its context (cell, page or slide), clicking or
   Enter goes there.
3. **Document properties** (File > Properties): title, subject, author, keywords, comments,
   plus statistics and dates; read from and written to `docProps/core.xml` (OOXML) and
   `meta.xml` (OpenDocument) by rewriting only that part.
4. **Special characters in every app**, with search and the recently used ones first
   (remembered across sessions).
5. **Keyboard access**: F10 (and Alt+F) opens the File menu, Left/Right move along the
   top-bar menus, menu entries are reachable by their first letter; visible focus in the
   find bar; a high contrast theme in Preferences.
6. **Export**: the slide in view as SVG from RustyImpress (Draw already has it); RTF from
   RustyWriter.
7. Hyperlinks in RustyImpress and RustyDraw (insert, edit, open, remove on shape text).
8. Undo history with a list (needs named undo steps in every engine).

Anything not done by the end of the branch stays here as the next steps.

## Status at the end of the branch
1. Done: `crates/busqueda` (literal search without allocations, own backtracking regex
   engine with a step budget, `$0`-`$9`/`&` replacements); the find bar of all four apps
   has the three toggles (Alt+C, Alt+W, Alt+R) and reports a bad expression in place.
2. Done: the list button (☰, Alt+Enter) shows up to every result with its place and
   context; arrows, Page Up/Down, wheel and Enter/click.
3. Done: File > Properties in all four; edits are kept in the tab and written with the
   next save into `docProps/core.xml` or `meta.xml` (only those elements change). ODF files
   keep subject, keywords and comments across a round trip, which they used to lose.
4. Done: one panel for all four, search by name or code (`U+20AC`), recents remembered in
   the settings (read lazily when the panel first opens).
5. Done: F10 and Alt+letter open the top-bar menus, Left/Right move along them, letters
   jump to entries, the keyboard entry has an accent outline; high contrast light and dark
   themes (tested for 7:1 text and 4.5:1 accent). Also fixed a missing-glyph box after the
   menu check marks.
6. Done: RTF from RustyWriter (checked by opening it in LibreOffice), SVG of the slide in
   view from RustyImpress, Save As filters coherent between DOCX/ODT and PPTX/ODP.
7. Done: insert, edit, open and remove hyperlinks in the text of slides and drawings.
8. Not done: an undo list needs every engine to name its steps (the Writer, Calc and
   Impress editors keep unnamed snapshots); next step.

Shortcuts: the hyperlink dialog is Ctrl+Alt+K in RustyWriter, RustyCalc, RustyImpress and
RustyDraw, as in LibreOffice in Spanish (Ctrl+K is italic there and here). Zoom and status
bar were already the same in all four.
