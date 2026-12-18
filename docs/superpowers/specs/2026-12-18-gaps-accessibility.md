# Gaps: screen readers and keyboard (wave 6, 18-dic-2026)

RustyOffice draws its whole interface itself (winit + softbuffer), so before this branch
(`feature/accessibility`) assistive technologies saw an empty window. This lists what a blind
or keyboard-only user missed, by priority, and what the branch did about it.

## Inventory before this branch

| Area | State |
|---|---|
| Screen readers (Orca, NVDA, Narrator, VoiceOver) | Nothing exposed: no accessibility tree, the window had no children |
| Menus from the keyboard | F10 and Alt+letter open them, arrows move, Enter runs (wave 4) |
| Toolbars from the keyboard | Not reachable: no F6, no focus on buttons |
| Context menus from the keyboard | Not reachable (no Shift+F10, no Menu key) |
| Dialogs from the keyboard | Generic dialogs: Tab and Shift+Tab between controls, Esc closes. Older hand-made dialogs: fields take keys, Esc closes |
| Focus visible | Menus and generic dialogs outline the keyboard choice; toolbars had nothing to outline |
| High contrast | Light and dark high contrast themes (wave 4) |

## Design

- **AccessKit** 0.25 (`accesskit`, MIT/Apache-2.0). On Linux `accesskit_unix` 0.24 directly
  (feature `async-io`, no tokio); on Windows and macOS `accesskit_winit` 0.34
  (`default-features = false`, `rwh_06`), the version that matches winit 0.30.13. All new
  crates (zbus and its async-io stack; `windows` crates on Windows) are under licences that
  `deny.toml` allows; checked against its allowlist with a script, `cargo deny` is not installed
  here and CI does not run it either.
- **Lazy.** On Linux the adapter is created after the first frame is on screen, so startup does
  not wait for it. Until a screen reader runs, the adapter only watches `org.a11y.Status
  IsEnabled` on the session bus from its own thread: no connection to the accessibility bus, no
  tree. The tree is built only when the AT asks (activation handler), and from then on after
  each frame that was painted anyway. The paint code notes what it draws (texts, check marks,
  pressed buttons, field boxes) only while a reader listens: a thread-local flag, one branch per
  label otherwise. `NO_AT_BRIDGE=1` or `RUSTYOFFICE_NO_ACCESSIBILITY` turn it off completely.
  On Windows and macOS the adapter must exist before the window is shown, so the window is
  created invisible and shown right after; there the platform itself asks for the tree only
  when an AT runs.
- **Generic exposure.** The UI is immediate mode, so the tree comes from what was painted: the
  clickable areas (`App::areas`) named by the texts drawn inside them, or by their tooltip
  when they show only a symbol («+», «%», «N»), with roles from what the action does (menu
  buttons have a popup, toggles report pressed, sheet and document tabs are selected tabs).
  Full-window areas (menu and dialog backdrops) split the frame into layers: the base window,
  then each menu (role Menu) or dialog (role Dialog, modal). Node ids are hashes of what the
  node stands for, so they stay stable from frame to frame and a reader only announces real
  changes.
- **Text fields** report their value, caret and selection (text runs with character lengths
  and word starts), take SetValue and SetTextSelection, and password fields are
  `PasswordInput` with bullets as value: the password itself never leaves the field.
- **Actions** from the reader (Click, Focus, Expand, ShowContextMenu, SetValue,
  SetTextSelection) are turned into the same press and release a mouse would make on that
  area, so they run through the normal code paths.

## Prioritized gaps and status

1. **Window, bars, menus and buttons** - done. Window titled like the title bar; tab list
   "Documentos"; toolbars "Barra principal", "Barra de formato" (or "Barra de diapositivas"),
   "Barra de fórmulas"; status bar; menus with menu items, check items (checked state) and
   their shortcuts; translated labels everywhere (the names are the drawn texts, already
   translated). The launcher too: its buttons, the recent files (the chosen one has the focus)
   and the remove buttons.
2. **Dialogs and fields** - done for the generic dialog framework (Format, Find, Paragraph,
   Page, Properties, Preferences, Password...): modal Dialog named by its title, text fields with
   value and caret, check boxes and radio buttons with their state, combos, lists with
   position in set, tab lists, and the keyboard focus of the dialog is the tree's focus.
   Hand-made dialogs are exposed generically (buttons by their text, fields with values,
   check marks detected where they are drawn) but without the precise roles.
3. **Focus and notices** - done. The focus follows the document caret, the focused field, the
   keyboard choice in menus, dialogs and bars. Status messages (the notice in the tab bar:
   saved, not found, errors) go to a polite live region.
4. **RustyWriter text** - done for the page with the caret: its visual lines as text runs (a
   reader reads lines, words and characters), the caret and the selection, paragraphs grouped,
   and headings with their level (outline level of the paragraph style, cached by document
   version). Read-only documents are a Document, editable ones a multiline text input with the
   tab's name and "Página N de M".
5. **RustyCalc** - done. A Grid named after the sheet ("Hoja N de M" as description) with the
   active cell as focus: address as label, shown value, formula and selection range as
   description, row and column index. Moving to another cell gives a new focused node, which
   the reader announces.
6. **RustyImpress and RustyDraw** - done. A group "Diapositiva N de M: title" (or "Página")
   with the selected shapes: name from the file (`cNvPr`), their text as a label, and the text
   being edited as a text input with caret.
7. **Keyboard** - done. F6 and Shift+F6 go round the tab bar, the main bar, the formatting bar,
   the formula bar and the status bar (Ctrl+F6 back to the document), arrows, Tab, Home and End
   move inside a bar, Enter or Space press, Down opens a menu button, Esc leaves; the button
   with the keyboard is outlined with a 2 px accent frame. Shift+F10 and the Menu key open the
   context menu at the caret, the active cell or the selected shape, and its first entry is
   chosen so arrows work at once. Esc closes menus and dialogs (it already did).

## Still missing

- **Character positions and widths** in text runs (`character_positions`,
  `character_widths`): readers that track the caret by pixels (magnifiers, Orca's flat review)
  get only the line box. Needs the shaper's advances per run; cheap but not done.
- **Other Writer pages**: only the page with the caret (or the visible one) is exposed;
  reading the whole document with "say all" stops at the page end and continues once the caret
  moves. SetTextSelection on the document body (selecting with the reader's own commands) is
  not wired; selecting with the keyboard works and is reported.
- **Tables, lists, links and images in Writer** are read as text lines, without table, list item
  or link roles; images and their alternative text are not exposed.
- **Calc**: other cells than the active one (and the selected range) are not in the tree, so a
  reader's table navigation commands only see the active cell; headers are not marked as
  column or row headers.
- **Impress**: unselected shapes, speaker notes and the slide sorter are not exposed; alt text
  of pictures (`descr`) is not read.
- **Hand-made dialogs** (Sort, Pivot table, Conditional formatting, Chart, Charts...) lack
  precise roles and Tab navigation between all their controls.
- **Sidebars and side panes** (Navigator, styles, slide panel) are not in the F6 cycle.
- **Windows and macOS** are compiled by CI only; they were not tried with NVDA, Narrator or
  VoiceOver. The window being created invisible and then shown is the documented
  `accesskit_winit` way.
- **Real AT test**: checked on Linux with a private D-Bus session, a private accessibility bus
  and a headless weston (no Orca installed): the AT-SPI tree of RustyCalc (frame, tab list,
  toolbars with buttons and toggle buttons, formula field, table with the active cell, status
  bar) and pressing "Archivo" through AT-SPI opened the menu with its items. Not tried with Orca
  speaking.

## Performance (no screen reader running)

Measured against a release build of `develop` (c0d0e02) on the same machine, alternating runs:

| | develop | this branch |
|---|---|---|
| `bench.sh --quick --against` (capture, keys, PDF) | | within noise (load 16 on 24 cores; a direct rerun of the Calc keystroke script gave 0.6 ms per key on both) |
| Window startup, small docx and xlsx (`measure.sh`) | 9-19 ms | 12-19 ms |
| Idle CPU over 2 s | 0 ticks | 0 ticks |
| PSS, small docx | 21.6-22.0 MB | 23.9-24.9 MB (22.9 MB with `RUSTYOFFICE_NO_ACCESSIBILITY=1`) |
| Threads | 3 | 6 |
| Binary | 23.0 MiB | 25.8 MiB (+13 %) |

The memory and thread cost is the AT-SPI watcher of `accesskit_unix`: a session bus connection
(zbus) that waits for `IsEnabled`, as GTK and Qt do; about 1-1.5 MB of its code gets paged in.
The other ~1 MB is the bigger binary. No tree, no notes and no accessibility-bus connection
exist until a reader turns up. `RUSTYOFFICE_NO_ACCESSIBILITY=1` (or `NO_AT_BRIDGE=1`) skips the
watcher. A hand-written watcher (raw D-Bus over the socket, creating the AccessKit adapter only
once `IsEnabled` is true) could save that megabyte and the threads; not done, as a protocol
mistake there would leave a blind user with a silent window.

## Tests

`crates/app/src/ui/access/tests.rs` and the launcher's tests build the tree with
`accesskit_consumer` (no AT needed): nothing noted while no reader listens; bars, toggles and
symbol buttons; Writer lines, caret, words and headings; Calc active cell, formula and moves;
Impress slide and shape; menus and context menus from the keyboard; dialog fields, check
boxes and tabs; password fields never told; F6 cycle; reader actions pressing buttons and
setting field values; live notices; launcher buttons and focus.
