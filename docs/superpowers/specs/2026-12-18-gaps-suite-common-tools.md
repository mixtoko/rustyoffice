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
