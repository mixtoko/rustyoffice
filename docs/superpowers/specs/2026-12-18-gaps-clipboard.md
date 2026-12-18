# Gaps: clipboard with other programs (wave 6, 18-dic-2026)

Copy and paste between RustyOffice and other programs should work as people expect on
Wayland, X11, Windows and macOS. This lists what was missing, by priority, and what this
branch (`feature/clipboard-everywhere`) did about it.

## Inventory before this branch

| Area | Wayland | X11 | Windows | macOS |
|---|---|---|---|---|
| Plain text both ways | yes (smithay-clipboard) | yes (wave 5) | yes | yes |
| HTML (paste with formatting) | RustyWriter only | RustyWriter only | no | no |
| RustyCalc range to other programs | TSV only | TSV only | TSV only | TSV only |
| HTML table pasted into RustyCalc | no (one cell per line of text) | no | no | no |
| RustyWriter selection through a table, copied | paragraphs, table lost | same | text only | text only |
| Images in | no | yes (wave 5) | no | no |
| Images out (shapes, slides, charts, pictures) | no | no | no | no |
| Shapes between RustyImpress and RustyDraw windows | only within one window | same | same | same |
| PRIMARY (select, middle click) | no | documents only | n/a | n/a |
| Formats made only when asked | HTML made on every copy | same | n/a | n/a |

## Prioritized gaps and status

1. **RustyCalc ranges out as a table** - done. Copy offers tab-separated text (as before) and
   `text/html`: a table with values, `sdval`/`x:num` exact numbers (LibreOffice, Excel),
   column widths, merges as `rowspan`/`colspan`, bold, italic, underline, strike, font,
   size, text and fill colours and alignment. Filtered-out rows are skipped as in the text.
   `spreadsheet::clip_table`.
2. **HTML tables and TSV into cells** - done. The first `<table>` of the HTML becomes cells
   in one undo step: numbers parsed per locale, or the exact value from `sdval`, `x:num` or
   Google's `data-sheets-value`; bold/italic/underline/strike/colours/fill/alignment from
   inline CSS, Excel's class rules in `<style>`, `bgcolor`, `align`, `<th>`, `<b>`, `<font>`;
   `rowspan`/`colspan` placed; nested tables flattened to text; limits on size, cells, spans
   and depth. Text without a table goes in by tabs, as before. Our own copy still pastes
   through the internal path (formulas, paste special).
3. **RustyWriter tables** - done. Pasting an HTML table already made a real table; a selection
   that crosses a table is now copied with the rows it touches as an HTML table (`rowspan`,
   `colspan`, cell shading), and Calc cells pasted into RustyWriter become a table.
4. **Images out** - done. Selected shapes (RustyImpress, RustyDraw) as a PNG with
   transparency (painted twice, on black and on white), the slide as a picture when nothing is
   chosen, a RustyCalc chart drawn at twice its size, pictures of sheets and RustyWriter as they
   are plus PNG.
5. **Images in on Wayland, Windows and macOS** - done. Wayland reads any offered type;
   Windows reads "PNG", CF_DIBV5 or CF_DIB (BI_RGB, BITFIELDS, alpha, palettes) converted to
   PNG; macOS reads public.png, public.tiff, JPEG, GIF and BMP. WebP and TIFF become PNG.
6. **Lazy offers, no stalls** - done everywhere. `clip::Offer` keeps the text and a renderer;
   each format is made once, the first time another program asks (Wayland: on a thread per
   request; X11: on the selection thread; Windows: `WM_RENDERFORMAT`; macOS:
   `pasteboard:provideDataForType:`). A 10 MB copy returns at once; nothing runs while idle.
7. **Shapes between windows** - done. `application/x-rustyoffice-shapes`: the shapes' XML with
   their namespaces plus the pictures and media they use, pasted as new parts in the other
   presentation or drawing, still editable, one undo step. Shapes that use what cannot travel
   (charts, diagrams, embedded objects) are left out.
8. **PRIMARY on Wayland** - done where the compositor has `zwp_primary_selection_device_manager_v1`
   (GNOME, KDE, wlroots compositors, COSMIC, Hyprland). Weston has none, so it could not be
   tested against a compositor here; its logic is the X11 one, shared through the window.
9. **PRIMARY in fields and text boxes** - done. Find and formula bars, dialog fields, the
   sheet name, notes and RustyImpress text boxes offer their selection; a middle click on a
   field or on the text box being written in pastes there; elsewhere on a slide it does nothing.
10. **Windows and macOS formats** - done. Windows: "HTML Format" with its header (both ways,
    including Excel's `StartHTML:-1`), "PNG", CF_DIB, shapes; all formats rendered before the
    program exits. macOS: public.html, public.png, shapes; promised types provided on exit.
    Both type-checked on Linux with `--cfg clip_check`; built and tested natively in CI.

## Not done

- RTF out of RustyWriter (LibreOffice and Word prefer it to HTML for some formatting).
- Excel's BIFF12/XML Spreadsheet formats; Calc formulas between programs (only values travel).
- Wayland clipboard after the window closes needs a clipboard manager (the compositor's or
  `wl-clip-persist`); X11 hands over to the manager as in wave 5.
- Copying a picture as a file (`text/uri-list`, CF_HDROP) for file managers.
- PRIMARY on Wayland could only be tested against weston, which lacks it.

## Tests

- `spreadsheet::clip_table` (TSV, HTML out, HTML in from LibreOffice, Excel, Google Sheets,
  merges, limits), `document` excerpt, `presentation::edit::transfer` (pictures travel, broken
  bytes refused), `app::clip` (laziness, CF_HTML, DIB both ways, transparency, WebP/TIFF),
  `app::ui::clip_io` and `ui::impress::clip` (Calc, Writer, Impress round trips).
- X11: `RUSTYOFFICE_X11_TEST_DISPLAY` against Xvfb (CI).
- Wayland: `tools/wayland_clipboard_tests.sh` starts a headless weston (fake seat, kiosk
  shell) in a private runtime folder and checks formats made only when asked and only once,
  large copies, images, and `wl-copy`/`wl-paste` both ways (CI too).
