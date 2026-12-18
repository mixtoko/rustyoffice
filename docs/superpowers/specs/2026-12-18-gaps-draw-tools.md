# RustyDraw: gaps against everyday LibreOffice Draw use

Branch `feature/draw-tools`, 18-12-2026.

## Inventory (what already works)
- A drawing is the RustyImpress editor without placeholders, notes or slide show: ODG is
  translated to PPTX on opening and back to ODG on saving (`odf::laminas`), so undo, pages,
  printing and PDF are the RustyImpress ones.
- Toolbar: select, line, arrow, connector (straight only, glued to the four side sites of a
  shape and following it when it moves), freehand line, rectangle, ellipse, a "Shapes" menu with
  20 basic shapes, text box, insert image, fill colour, line colour, line width, dash, arrowheads,
  arrange (front/back), align (six ways) and distribute (needs three shapes), snap to a 0.5 cm
  grid shown as dots, bold/italic/underline, font colour and font.
- Context menus: rotate 90 degrees, flip horizontally or vertically, group and ungroup, cut,
  copy, paste, new/duplicate/delete page; pages panel with drag to reorder; zoom (wheel, Ctrl+0).
- File: save as ODG (atomic, reread), export to PDF, export the page in view as PNG or SVG, print.
- ODG read: shapes, custom shapes, polygons, paths, lines, connectors with glue points, groups,
  text, images, gradients, markers, dashes, transparency. Hatches are read as a plain colour;
  dimension lines, controls and 3D objects are dropped with a warning; custom layers are lost
  (every shape is written to the `layout` layer).

## Missing, by how much people use it (top first)
1. **Connector types**: LibreOffice's default connector is the *standard* (elbow) one; also
   straight and curved. The elbow must leave each shape perpendicular to the glued side
   (horizontal first from left/right sites, vertical first from top/bottom ones).
2. **Shape library**: a gallery like LibreOffice's toolbar groups: basic shapes, symbol shapes,
   block arrows, flowchart, callouts and stars, drawn as previews (the geometry engine already
   knows these presets).
3. **Fill styles**: transparency (0-100 %), gradients (linear in four directions, radial, from
   the current colour), and hatch patterns that are drawn as hatches (read from ODG
   `draw:hatch` and kept on saving instead of becoming a plain colour).
4. **Pages**: rename a page (ODG `draw:name`), page size and orientation (A3, A4, A5, Letter,
   Legal; portrait or landscape) for the whole drawing.
5. **Export the selection** as PNG or SVG, not only the whole page.
6. **Snap to other objects**: while moving or resizing, edges and centres snap to the edges and
   centres of the other shapes and of the page, with guide lines shown.
7. **Rulers** in centimetres along the top and left of the canvas, showing the selection's extent.
8. **Layers** (ODG `draw:layer-set`, `draw:layer` on each shape): kept on saving; a Layers menu
   to show or hide a layer, lock it, add one and move the selection to a layer.
9. **Dimension lines** (`draw:measure`): read, drawn with extension lines and the measured
   length, kept on saving, and a tool to draw them.
10. **Import SVG** (Insert > Image accepts .svg): basic SVG shapes and paths become editable
    shapes.
11. Enter a group to edit its members without ungrouping; custom glue points.

Items 10 and 11 are the largest and least used; they go last.

## Status at the end of the branch
- Done, with tests: 1 (connector kinds, toolbar menu and right-click), 2 (shape gallery with six
  groups, about 100 shapes), 3 (fill menu: plain, four gradients, five hatches, 0/50/75 %
  transparency; ODG hatches drawn and kept exactly), 4 (File > Page…: name, A3/A4/A5/Letter/Legal/
  16:9 or custom size, orientation; undoable), 5 (File > Export the selection as PNG or SVG),
  6 (snap to shapes and page with guides, off by default as in LibreOffice; page right-click
  menu), 7 (rulers in cm, selection extent marked, can be hidden), 8 (layers kept; File >
  Layers…: visible, printed, locked, add, move the selection; hidden layers not drawn, locked
  ones not selectable), 9 (dimension lines read, drawn with their length, kept, and a tool),
  10 (SVG import of paths and basic shapes with transforms and styles).
- Checked with LibreOffice 26.8 (headless, temporary profile): a drawing saved by RustyDraw with
  a new layer, a dimension line, a radial gradient, a hatch and a page name opens with all of
  them.
- Also fixed: saving a new document after undoing back to its start dropped its parts.
- Still missing: 11 (enter a group, custom glue points); the "printed" switch of a layer is
  kept but printing does not yet leave those shapes out; `draw:control` and 3D scenes are
  still dropped with a warning; snapping applies to moving, not to resizing.
