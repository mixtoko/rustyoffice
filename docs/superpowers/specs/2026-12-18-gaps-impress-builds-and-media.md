# RustyImpress wave 6: builds, triggers, media and the sorter

Branch `feature/impress-builds-and-media`. Starts from what wave 5 left missing (see
`2026-12-18-gaps-impress-masters-and-views.md`, "Still missing after it").

## Missing, in the order it is tackled

1. **Text by paragraph** ("bullets appear one by one"): an effect on a text shape can come in as
   one object or by 1st, 2nd or 3rd level paragraphs, chosen in the animation pane. The show
   draws each paragraph's commands only when its click comes. PPTX: one effect per paragraph
   with `p:txEl/p:pRg` and `p:bldP build="p"`; ODP: as LibreOffice writes it, each effect aimed
   at a paragraph with an `xml:id`/`text:id`.
2. **Triggers**: an effect starts on a click on another shape. PPTX: an `interactiveSeq` with
   `p:cond evt="onClick"` and `p:tgtEl/p:spTgt`; ODP: `presentation:node-type="interactive-sequence"`
   with `smil:begin="<shape>.click"`. In the show, a click on the trigger shape plays its effects
   and does not advance; going back undoes them.
3. **Insert > Audio or Video…**: from a file, embedded as PowerPoint does (`a:videoFile` /
   `a:audioFile`, `p14:media`) with a neutral poster frame (a play mark or a loudspeaker and the
   file name). The file must be a known media kind by its content (the same allowlist and
   sniffing as the hand-off to the system player), never by its name only.
4. **Slide sorter**: Ctrl and Shift pick several slides (also in the panel); they drag together,
   and Duplicate, Delete and Hide act on all of them. Hidden slides are greyed and struck
   through, skipped in the show, written as `show="0"` / `presentation:visibility="hidden"`.
5. **Presenter console**: check current and next slide, notes, timer and clock, and the second
   screen.
6. **Wrapping** of the speaker notes (panel and notes page) and of the outline view.

## Status at the end of the branch

Done: all six. Notes on each:
- Builds: by paragraph at levels 1 to 3 for the effects the pane knows; LibreOffice's own ODP
  files with paragraph effects and triggers are read (checked against what `soffice` writes);
  PowerPoint's `build="whole"`/`allAtOnce` variants and "by word/letter" (`iterate`) are kept as
  they are but not offered.
- Triggers: any shape of the slide can be the trigger; one interactive sequence per trigger
  shape. A trigger whose shape is deleted goes with it.
- Media: the poster is a drawn placeholder, not the clip's first frame (no decoder). Clips up to
  512 MB are embedded. Linked (not embedded) clips cannot be inserted.
- Console: it already had everything asked; verified in a screenshot on one screen (C switches
  between show and console). The two-screen path (`open_presenter`) was reviewed but cannot be
  exercised without a second monitor here.
- Wrapping: Up and Down in the notes field still move by paragraph, not by row.

## Still missing after wave 6

- Effects: no sound on effects, no "by word/letter", no "dim after", no repeat or rewind.
- Media: no first-frame poster, no start/end trimming, no auto-play on slide entry, no volume.
- Outline view: formatting (bold, size) is not shown; no drag to reorder.
- Sorter: no sections; Ctrl+A does not pick every slide.
