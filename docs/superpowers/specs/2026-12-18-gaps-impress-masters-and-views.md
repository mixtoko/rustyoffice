# RustyImpress: gaps against everyday LibreOffice Impress use

Branch `feature/impress-masters-and-views`, 18-12-2026.

## Inventory (what already works)
- Normal view: thumbnail panel (new slide from a layout, change layout, duplicate, delete, hide, reorder), slide canvas with shapes, text, tables (write in cells, rows and columns), images, basic shapes, groups, rotation, colours, find and replace, zoom, speaker notes pane, undo and redo.
- Slide sorter (grid, drag to reorder) and a read-only master view (list of layouts with a preview).
- Transitions (none, fade, push, wipe, cover) and entrance or exit effects (appear, fade, fly in, wipe, zoom), one click each.
- Full-screen show and presenter console; printing slides, notes pages and handouts (3 or 6 per page); PDF export; exporting the slide in view as PNG.
- ODP: slides, masters (flattened per layout), shapes, text, tables, images, transitions with auto-advance, footers, date and slide number fields, notes, hidden slides. Object animations and media are dropped with a warning.

## Missing, by how much people use it (top first)
1. **Edit the master and its layouts** (View > Master): move, resize and format placeholders, add a logo, a text box or a shape, delete, change the background; undo and redo; saved in PPTX (only the changed parts are rewritten) and ODP (through the master model). Slide and master **background** (colour or picture). **Apply a design**: built-in colour schemes and font pairs written to the theme.
2. **Header and footer** dialog: footer text, slide number, date (fixed or updated automatically), not on the title slide, to this slide or all. Automatic date fields show today's date.
3. **Animations beyond entrance and exit**: emphasis (spin, grow or shrink, transparency, colour pulse), motion paths (straight lines and the usual presets), start on click, with previous or after previous, delay and duration, change the order, an animation list. The show plays them. Object animations survive ODP (read and written as SMIL `anim:` nodes).
4. **Slide show settings and timings**: advance after N seconds, rehearse timings (records the time spent on each slide during a show), loop until Esc, custom slide shows (create, edit, present), in PPTX (`custShowLst`, `advTm`, `showPr`) and ODP (`presentation:show`, `presentation:settings`).
5. **Audio and video**: keep them on save in both formats, show their frame (poster image or a placeholder with a play mark), insert audio or video from a file.
6. **Outline view**: titles and bullet text of every slide as one editable outline.
7. **Export every slide as PNG** into a folder.
8. **Notes page view** (slide above, notes below, as printed).
9. Editable charts on slides (reusing RustyCalc's chart editor) and merged cells in slide tables.

Items 8 and 9 are the least used and the largest; they go last.

## Status at the end of the branch
- 1 done: View > Master edits masters and layouts on the canvas (panel of masters and layouts, undo shared with the slides); Design > Background (colours, picture, no own background, this background on all slides) and Colours and Fonts (eight built-in designs written to the theme). Saved in PPTX rewriting only the changed parts, and through ODP. The toolbar's last menus go into a "»" menu when the window is narrow.
- 2 done: Insert > Header and Footer (date automatic or fixed, slide number, footer text, not on the title slide, this slide or all), in PPTX and ODP (fixed dates as `presentation:date-time-decl`).
- 3 partly: Pulse and Spin emphasis, straight motion paths (four directions), start on click, with previous or after previous; read, written and played in the show. Not yet: delay and duration editing, reordering, an animation list, triggers, and object animations in ODP (still dropped with a warning).
- 4 partly: advance after N seconds (one slide or all), in PPTX and ODP, played in the show. Not yet: rehearse timings, loop, custom shows.
- 7 done: File > Export All Slides as PNG.
- 5, 6, 8 and 9: not started.

## Wave 5 (branch `feature/impress-animation-pane`)

What is still missing after wave 4, in the order it is tackled:
1. **Animation pane** (Animation > Animation Pane…): the slide's effects in order, move up or
   down, remove, change the effect, start (on click, with previous, after previous), delay,
   duration and direction where it applies, and a preview that plays the slide's effects.
   The show honours delay and duration. Object animations survive ODP both ways (written and
   read as SMIL `anim:` nodes) instead of being dropped with a warning.
2. **Slide show settings**: loop until Esc, start from slide N, custom shows (named subsets of
   slides; PPTX `custShowLst` + `showPr`, ODP `presentation:settings` / `presentation:show`),
   rehearse timings (a show that records the time spent on each slide into its advance-after).
3. **Outline view** (titles and bullet text of every slide, editable, Tab and Shift+Tab change
   the level) and **Notes Page view** (the slide over its notes on a page, notes editable).
4. **Audio and video**: kept on save in both formats, drawn as their poster frame or a
   placeholder with a play mark, and played in the show by handing the file to the system player.
5. **More transitions**: split, uncover, dissolve, zoom and shape (circle), read, written and
   played.

Done in wave 5: all five items above. Still missing after it:
- Animation pane: no trigger animations (on click of another shape), no text-by-paragraph
  builds, no sound on effects; effects with structures it does not understand are listed as
  "Other effect" and kept as they are but cannot be edited. Motion paths are offered only as
  the four straight ones.
- Outline view: long lines are not wrapped; formatting (bold, size) is not shown; Enter in a
  title always starts a slide with the "Title and content" layout; no drag to reorder.
- Notes Page view: the notes are one plain text block without wrapping, as in the normal view's
  notes pane; the page has no header or footer.
- Media: clips cannot be inserted yet, only kept and played; playback hands the file to the
  system player (no built-in decoder, no start/end trimming, no auto-play on slide entry). An
  ODP `draw:plugin` without a poster image is still dropped with a warning. The play mark in the
  normal view appears once the presentation is open for editing.
- Transitions: split keeps in/out and orientation; zoom and shape have no direction or variant
  (diamond, plus and wedge are shown as a circle but kept as they are unless changed).
