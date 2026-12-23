# Changelog

All notable changes to RustyOffice are listed here. Versions follow [Semantic Versioning](https://semver.org/); before 1.0, minor versions may change behaviour.

## [Unreleased]

### RustyImpress and RustyDraw
- Inner shadows and reflections of shapes, pictures and letters are drawn, also in PDF and SVG. A page to be redacted is drawn without them.
- Slide Show > Settings has the kiosk mode: clicks and keys do not change the slide, only the timings and the links, and it starts again when nobody uses it. The text that a link or a click action shows under the pointer can be written in their dialogs.
- The "Slide title" field shows the title in LibreOffice too, instead of "page 3": slides without a name are saved in ODP with that of their title.
- The date or the time of a slide with a format unlike that of its master keeps it in ODP.
- The red line under an unknown word no longer shows over a picture or a shape that covers it.
- In text from right to left, the cursor stands after the last word typed and not between two of them, a click goes to the letter it points at, and what is selected is marked where it is.
- The toolbar shows the two buttons for the direction of the text only in paragraphs with right-to-left text, as in RustyWriter: they pushed others into the "»" menu. Both are always in Format > Align.
- A rectangular gradient that fades away no longer leaves thin lines in the PDF.
- After moving slides in the sorter, or undoing it, the panel of the normal view shows the slide in view.
- Saving pictures with rounded corners, or cut with another shape, as ODP or ODG says that other programs show them as rectangles.
- Saving a drawing as `x.pptx` makes `x.odg` instead of `x.pptx.odg`, and so with any document given the extension of another kind.
- Snap to Shapes also works while drawing and resizing, not only while moving. The context menu offers Ungroup only on a group.
- Position and size of an object can be protected: Format > Protect Position and Size, its context menu, or F4. It is then not moved, resized or deleted by accident, and what cannot be done says so. Kept in PPTX and ODF, and read from other programs.
- Glow, soft edges, gradients towards the sides of a rectangle, letters one under another and tiles turned over are drawn as in PowerPoint, also in PDF and SVG. Automatic dates are shown in their own format and in the language of their text, with the local day.
- Between PPTX and ODP these are kept too: the text of a link under the pointer, the size of bullets in points, the colour and size of numbers, tiles turned over, resolved comments and the kiosk mode.
- A button of a master that goes to a slide no longer leaves the file with a link to nothing when that slide is deleted, or when the design is taken to another presentation: PowerPoint could call it damaged.
- RustyDraw redacts drawings and PDFs (Tools > Redact): areas marked by dragging or by looking for a text, and a new PDF where what was under them is not there, neither as text nor in the pixels of the pictures, the outlines, the fonts, the links or the metadata. A page where that is not certain goes as a picture, and it is told.
- Charts pasted from another program, and charts or SmartArt copied again before saving (also by duplicating their slide), are saved as what they are: PowerPoint could call the presentation damaged.
- The table styles that a presentation brings can be chosen for its other tables.
- Charts pasted from another program, and charts or SmartArt copied again before saving (also by duplicating their slide), are saved as what they are: PowerPoint could call the presentation damaged. Those saved by 0.4.4 or before are put right when they are saved again.
- Large presentations and drawings take less memory to open and to save as ODP and ODG.
- A chart deleted from a slide leaves the file, with its data. If it had been copied, a piece of the copy could stay in it, broken.
- The alternative text and the title of a group are kept between ODP and PPTX.
- Between PPTX and ODP a lot more is kept: gradients that fade away, the fill of a group, dashes and the ends of lines, every kind of underline, hollow and shaded letters, hidden shapes, sections, the format of dates, turned text in cells, bent connectors and where they join round shapes, glow and soft edges. The ODP looks in LibreOffice as the PPTX did (margins, table borders, letters of other scripts), and what ODP cannot hold is told.
- The 57 preset shapes of PowerPoint that were drawn as rectangles have their own outline, and the area of their text: callouts, curved arrows, ribbons, scrolls, gears, action buttons and the rest.
- Subject, keywords, description, dates and custom properties of a presentation are kept between PPTX and ODP.
- Old PPT presentations open with their links, comments, hidden shapes, alternative texts, turned text, patterns, repeated pictures and the brightness, contrast and grey of their pictures. Animations, which are not read, are told.
- Text turned on its own inside its shape is drawn turned.
- Enter on a chart of a slide opens it, as a double click does; accepting File > Page as it was changes nothing; and the options of a clip are greyed out when a picture is chosen.
- Shapes copied to another slide or presentation take along the XML namespaces only their slide declared. Without them, PowerPoint could call the file damaged.
- Groups with one fill for all their shapes, outlines with formulas, and right margins of paragraphs are drawn as in PowerPoint.
- Spaces at the end of a paragraph, or on both sides of a change of format, are kept in ODP and ODG.
- Correcting the text of a PDF with a letter that its embedded font lacks changes that line to a similar font, fitted to the same width, instead of mixing two fonts in a word. The words that no longer fit and go to the next line change with it. It is told in the status bar.
- A title of a PDF with its letters spaced out opens as words, spaced as they were, instead of as letters with a space between each: it can be searched and corrected.
- Letters of a PDF that are only drawings (Type 3 fonts) and do not say which they are no longer disappear. The known ones have their right size. Opening a PDF tells whether it has letters that cannot be searched or corrected, or that are missing from the file.
- PDFs name the bold and the italic of a family apart, and those saved before open with each word in its own font: a corrected one mixed bold and italic letters.
- Saving a PDF that was corrected asks whether to export another PDF or to save an ODG drawing, and either counts as saved.
- A damaged or malicious PDF of a few kilobytes can no longer take hundreds of megabytes by growing when it is decompressed.
- PDF files open with what was written over their pages: filled-in form fields, marker pen, underlines, stamps and drawings, with their own look, and the notes as comments. What cannot be shown is told.
- PDF forms can be filled in (File > Fill In the PDF Form…) and are saved in a copy, or in the PDF itself if asked; either is still a form, and filling it in again starts from what was typed. Opening one tells it. Encrypted PDFs too, if their permissions let it: what is added is encrypted as the rest. Scripts of the PDF are not run.
- RustyDraw inserts pages of another drawing or of a PDF (Page > Insert Pages from File…), so PDFs can be joined. The fonts embedded in a PDF go with its pages, also when they are copied to another window, and away with them when it is undone.
- Videos and sounds can start by themselves, on a click, with or after the effect before them, or from another shape; sounds loop, go on over the next slides and stop when told, and the clip can be hidden in the show (Audio or Video Playback… in its menu and in Format). Kept in PPTX and ODP.
- File > Send the Outline to RustyWriter makes a document of the titles and bullets, and File > Create a Presentation from the Outline in RustyWriter makes a slide of each Heading 1, with the headings under it and the lists as bullets.
- The screen no longer goes off during a slide show.
- On Windows, the sounds of effects, transitions and clips are heard in the slide show with no other window, and they loop and stop as on the other systems.
- Presenter console: a click on the slide does the same as on the show (clips, buttons, next step), the laser pointer follows the pointer over it and has its own button, the slide number being typed is seen, and the notes of each slide begin at their first line, with a mark of how far they go.
- Two slide shows that start the same clip at the same moment no longer get in each other's way, which could leave one of them without it.
- Text written in the Outline view gets smaller when it does not fit its slide.
- Comments carry the local time, as in PowerPoint.
- Eight designs to start a presentation from or to give one that exists (Slide > Slide Designs), for all the slides or the chosen ones; the design can also be taken from another presentation or from a template of yours.
- Slide > Colours and Fonts shows the twelve colours and the two letters of the theme, to change any of them.
- Connectors can be written on: choose one and type its label, which stays beside it. Glued to the same side of two shapes, they go round them; an end dropped on a point of a shape stays at it when the shapes move.
- Drawing scale (File > Page): dimension lines and the status bar give the real measures, in the unit chosen. It is kept in ODG and read from the drawings of LibreOffice. Pages from A0 to A6.
- The masters and layouts of the master view show their placeholders in the panel, and the prompt of an empty placeholder no longer shows through a picture put over it.
- Slides copied from another window can be pasted with the design of the presentation (Ctrl+Shift+V).
- Text that does not fit its placeholder gets smaller in new presentations, new charts follow the colours of the theme, and typing on the Data page of a chart goes to its cells.
- ODP, ODG and PPT files keep the language of their text when they are opened and saved, and new text is marked with that of the program.
- The date and the footer of new presentations have the right font in LibreOffice.
- Shapes copied in RustyImpress or RustyDraw paste into RustyWriter as shapes, with their text, instead of as a picture (tables, charts and media still go as a picture).
- The shapes of a group can be animated on their own: enter the group (F3) and choose the effect.
- With a list dropped down from the toolbar, a click on another button works at once instead of only closing the list.
- Arrange greys out what needs a shape chosen, or a group.
- Printed notes have the number of their slide, not that of the sheet.
- Duplicating the slide puts the curve tool away, and a turned connector says in the status bar what it takes up as it is seen.
- Header and Footer opened from the title slide shows the footer of the others, instead of an empty one that took it off all of them.
- Pictures mirrored in LibreOffice open mirrored; saved in ODP they stay so, and pictures put in a placeholder keep what was cropped of them.
- Tab stops of the text are kept between ODP and PPTX, and those that centre it or align it to the right are followed.
- Fills with a pattern of dots, checks or bricks go to ODP as they are, instead of as a plain colour. In LibreOffice the footers of an ODP no longer have a blue box, nor the charts a white one, and the slide number is seen.
- Moving to another slide with the keys leaves only that one chosen: Delete could take all those chosen before.
- Changing the design keeps the text of the right column at the right when a picture or a video has the left one, a chart inserted under a title no longer covers it, and connectors leave turned shapes by the right side.
- Fills repeated over the background of a slide (textures and patterns) are drawn repeated.
- The text of shapes centred in their box (as in the drawings of LibreOffice, and in PowerPoint with Centred) is drawn in its place: it went to the right, out of the shape.
- The black or white screen of a slide show (B, W) also hides a transition or an effect that is moving: they stayed on it, for ever if they had no end.
- Fontwork being written is seen bent in the slide show, the thumbnails and what is printed or exported, not only after leaving it.
- Accepting a dialog without changing anything, or choosing what was already chosen, does not mark the document as changed nor leave a step to undo.
- A chart that came with a slide pasted from another presentation, and a master, leave the file when they are undone or deleted.
- Copying a shape, or duplicating it, no longer leaves in the file copies of the notes, the comments and the charts of its slide that nothing used, and that stayed there when the notes were deleted.
- Slides and drawings exported as SVG keep the bold and the italic of their text.
- Curves are drawn with finer steps: the corners were seen on a big screen and in PDF.
- In several languages, some labels of the dialogs of transitions, duplicating, gradients and joining curves said something else.

### In every app
- Recovery copies include what is being typed at that moment in a text box, in the notes of a slide or in a cell, which stay open as they were. Before, half an hour of notes typed without leaving them had no copy. The copy of a CSV can be recovered.
- F1 opens a user guide, in the twelve languages and without internet: 66 short topics, found also by the names LibreOffice and Word use, with buttons that carry out their steps.
- Insert Table takes any number of rows and columns: More… under the grid or, in RustyWriter, Table > Insert Table of Any Size… (Ctrl+F12), with its style and the heading row repeated on every page. The grid works with the arrow keys.
- The macros of an OpenDocument file, and the buttons and events that call them, are kept when it is saved in the same format. They never run. Their signature is not kept, and saving in another format tells that they stay behind.
- `--screenshot` and `--pdf` do not write over a file of another kind: with the document and the result the other way round, the document was lost.
- Autocorrect no longer puts a capital after an ellipsis, where the sentence may go on.
- Emoji are drawn in colours, with their skin tones, if the system has a font for them: some came out as an odd black sign.
- Tools > Change Keyboard Shortcuts: search a command by its name, press the shortcut it should have (it says so if another command has it), take it away or put all of them back as they were. It applies at once to every open window, and menus and tooltips show the shortcuts in force.
- Closing while a PDF is being exported, a mail merge is under way or a document is being signed asks first, and can wait for it to finish; if it fails, the document stays open and says why.
- Several windows of the same program (Window > New Window), without starting it again: the Window menu lists them and goes from one to another. A document can be moved to another window, or to a new one, from that menu or from its tab. A file is open in one window only; opening it again shows that window. Quitting asks about the changes of all of them first, and cancelling leaves every window as it was.
- The fonts embedded in a presentation, drawing or PDF leave the memory when it is closed: they stayed in it for as long as the program was open.
- Everything the programs can put in a document, saved in each of their formats, is now checked as strictly as other programs read it, and opened with LibreOffice.
- `--convert` says what the new format could not keep.
- A menu bar with File, Edit, View, Insert, Format, Tools and Help, and the menus of each app, in the order of LibreOffice and with their shortcuts. It takes the place of the buttons that opened menus; Save, Slide Show, Open and the theme stay at its right while there is room, and nothing is lost in a narrow window. On macOS the bar at the top of the screen has the same menus.
- Posters: Print > Poster puts a page of a text, slide or drawing on several sheets of paper, at its size or 2 to 8 sheets across, with an overlap to glue them and crop marks.
- New documents can start with a template: choose it in File > New from Template.
- Tools > Language > Added Words lists the words added to the dictionary and takes them out.
- The File menu of RustyOffice has the four kinds of new document at the top, whatever is open, and Format > Format Picture is greyed out without a picture chosen.
- With many documents open the tabs keep a width that lets their names be read: they scroll with the wheel, a button lists them all, and the whole name shows under the mouse.
- Pictures with their brightness, contrast, greys, black and white or transparency changed in Word, PowerPoint, Excel or LibreOffice are drawn so, and keep it when saved in the other family of formats. Right-click > Format Picture changes it.
- Photos taken with the phone on its side go in upright: the orientation in the file (EXIF) is followed when a picture is inserted, pasted, dropped or opened, without compressing it again (except progressive JPEG and a few odd sizes). The pictures of other people's documents are still drawn as Word and LibreOffice do.
- Letters of charts: font, size, bold, italic and colour of the title, the legend, the axes, their titles and the data labels, each on its own or all at once, in the Font page of the chart dialog. Those of files are drawn as they say, and kept in DOCX, XLSX, PPTX and ODF.
- The labels under a chart can be turned (Axes page of its dialog), and lean on their own when they do not fit instead of being skipped.
- The numbers of the vertical axis of a low chart no longer overlap, and charts that do not say the size of their letters use 10 points, as in other programs.
- The letters and line widths of the charts of a sheet follow the zoom.
- A copied chart pastes as a chart, with its data, in RustyWriter, RustyCalc, RustyImpress and RustyDraw; other programs get a picture as before. In its own workbook it goes on reading the same cells; in another one its data goes to a new sheet.
- **A lighter copy to send** (File menu): the pictures with 220, 150 or 96 dots per inch and without what is cropped, showing what they take before and after. The open document stays as it is.
- Sheets saved as ODS keep the height of their rows, also when they come back to XLSX: they came out lower, and charts one under another overlapped. Sheets whose rows are hidden by default keep them hidden.
- A picture dropped on an open document, sheet or slide is inserted where it falls, several one after another; before, it opened in another tab. Documents still open.
- In narrow or low windows the toolbars of every app put what does not fit in a "»" menu, and dialogs, Preferences, the recent files and long menus stay within the window and scroll.
- A protected document exported to a PDF with a password of its own no longer says that it goes without one.
- Typing the first letters of an option chooses it in the lists of the dialogs.
- Buttons that only show a sign (close a tab, zoom, new sheet, tab stops of the ruler, name box) say what they do under the mouse.
- Texts that were cut, covered or too faint in some languages, in dark mode or in small windows can be read whole: dialogs, the print preview, templates, the box to find and replace, and menu entries that are off.
- Without a window (`--screenshot`, `--convert`…) nothing outside the program is touched: no file dialogs, downloads, printing, mail or other programs.
- SmartArt is drawn in RustyWriter and RustyCalc as in RustyImpress, also when the file does not carry its drawing, and is saved in ODT, ODP and ODS as shapes; groups of shapes are drawn in RustyCalc.
- Closer to Office and LibreOffice when opening: lighter and darker faces of 3D-looking shapes, smooth lines and labels of charts, brackets of formulas in old documents, page borders, inline shapes and raised pictures of DOC, and conditional formats of XLS and ODS.
- Large CSV files open in a third less time, and slides with many big shapes over each other are painted five times faster.
- The program is 2 MB smaller, and most windows take 2 to 3 MB less memory.
- Then another 3.5 MB smaller, and most files open, scroll and are typed in with 5 to 15 % less work; large photos, with 30 % less. Windows take 2 to 4 MB less memory.
- The start window cuts long file names in the middle, so that their ends can be told apart, and writes dates in German and Basque as those languages do.
- Measures in every dialog are shown in the unit chosen in Preferences, which can now also be millimetres or points, and any other can be typed: «2 cm», «0.5"». What is not touched keeps its exact value.
- Accepting Change Keyboard Shortcuts right after pressing a combination gives it to the command, without Assign in between.
- Ctrl+Z and Ctrl+Y undo and redo in the document with the panel of special characters open.

### RustyCalc
- The text of a turned shape is drawn turned with it, and also when only the text is turned.
- A sheet saved as a CSV copy has as many fields in every line, also the empty ones at the end, as in Excel and LibreOffice.
- Tables saved in ODS come back as tables, with their style, totals row, calculated columns and the formulas that name them; other programs see the same cells as before. A protected sheet with a table, or a table of more than a million cells, can be saved as ODS.
- Between XLSX and ODS more is kept: distributed and centred-across text, reading order, accounting underlines, `?` and `_x` in number formats, dates and times that follow the system, slanted dashes, very hidden sheets, draft, black and white, comments and errors when printing, page-break and page-layout views, and panes that are split without being frozen.
- Form controls over the cells (check boxes, options, lists, drop-down lists, bars, buttons): seen, printed and used with the mouse and the keyboard, and they change their cell. Insert > Insert Control makes them, a right click edits or removes them, and rows and columns can be inserted and removed in their sheet: they, their cell and their list follow. Buttons run nothing. Kept in XLSX and ODS.
- A CSV says over the sheet how it was read (separator, order of the dates, encoding) and Change… reads it again in another way. It stands out when something looks wrong: dates with the month first, everything in one column, misread accents.
- Shapes, lines and groups of a sheet can be copied and cut, and pasted as shapes in another sheet, a slide or a text. It did nothing, without a word.
- A picture is left chosen when it is inserted, Fit to Pages starts at one page wide and as many high as needed, Format > Align has Justify, and a pie chart with repeated categories says that each row is a slice.
- Conditional formats of so many standard deviations from the average are shown, and kept in ODS.
- XLSB workbooks with thousands of links open in about a second, not in minutes.
- Shift+F11 inserts a sheet, as the menu and the help said.
- A picture in the header or footer of the pages (Header and Footer > Picture…), with its size: a logo, for instance. The ones of Excel files are seen and printed too. ODS keeps one in each header and footer.
- Check boxes, option buttons, lists, bars and buttons over the cells are drawn and printed, and a click on a check box or an option changes its cell. Buttons run nothing: macros are never run. Kept in XLSX and ODS.
- Formulas can read other workbooks: `='[prices.xlsx]Sheet1'!B2`, or as LibreOffice writes them. A file shows the values it was saved with and never opens another one by itself; Edit > Links to Other Workbooks updates them, changes where they lead or turns them into values. Workbooks of the network are not read. Kept in XLSX and ODS.
- Dates and amounts filled with Fill > Series, Ctrl+D, Ctrl+J or Ctrl and the handle widen their column, as those of the handle did, and do not come out as ####.
- Charts of columns that are not together, chosen with Ctrl, as long as they have the same rows; the box with the name of the cell also takes several ranges («A1:A9;D1:D9»).
- Insert > Chart on a pivot table makes a pivot chart, and those with several fields in columns name their series and leave out subtotals.
- Find and replace can look in all the sheets of the workbook (Alt+S); what is replaced in them is undone in one step.
- Importing a CSV: texts of fixed width, cut where you say, and a list of types for each column with "Number", that reads 007, 1.234,50- or (12,50). Dates may come without separators (20261231) or with a time.
- Lists of your own for the fill handle and for sorting (Tools > Preferences > Fill lists).
- Importing a CSV with options takes a third of the time and half the memory, and one of more than 1 MB is read without holding up the window. Accents that first appear far into a file that is not UTF-8 are no longer lost, and a date that does not exist stays as the file has it. A last line ending in a separator, with no line break after it, was left out.
- Saving a CSV with no rows or columns moved takes less than half the time, and about a third less after moving them.
- A workbook with a character that XML does not allow (U+FFFE or U+FFFF) in a cell can be saved.
- A workbook with the same picture in many sheets, such as a logo, keeps it in memory once and can be saved as ODS, where it is one file.
- `_xlfn.IFERROR`, `_xlfn.SUMIFS` and the other functions of Excel 2007 that some files bring with a prefix they should not have are read as what they are, and written in ODS and XLSX as Excel and LibreOffice know them.
- Pictures in a sheet can be cropped, replaced by another in the same place, made brighter, greyer or more transparent, and given an alternative text (right-click > Format Picture); the crop and colours of the file are now drawn.
- A CSV or TSV with a single column keeps the commas, semicolons and tabs of its texts: they were read as more columns.
- Number formats with a section for texts, as the accounting ones, keep it in ODS, and those of LibreOffice show zeros as they should.
- What a merged range covers is no longer lost when opening an ODS, and shows again when the range is split.
- Sheets with thousands of columns: sorting them, making a table of them or removing their rows takes tenths of a second
  instead of half a minute or hanging, and a filter put with the selection beyond the data works.
- A small ODS that says it repeats millions of full cells no longer takes half a gigabyte, and `=1/0:n` no longer closes the program.
- IFERROR, SUMIFS, COUNTIFS and others of an XLS are saved with the name that other programs know.
- Grouped rows and columns are kept in ODS, folded or not, both on opening and on saving.
- The last items of a long list can be reached when choosing the ones a pivot table shows.
- A CSV is worked on like any other sheet: rows and columns inserted, removed, moved or sorted keep the letters each field had
  in the file, dates and amounts are written as they are shown, and lines stay as wide as each other. What a CSV cannot
  hold is said once, before saving, with the choice of an Excel or ODS file.
- Inserting a row in a CSV of 200,000 rows takes 15 ms instead of 4 seconds, and lists of more than a million cells can be sorted.
- Amounts with a plus in a CSV (`+1.250,00`), as many banks write them, are numbers.
- Timelines of pivot tables (Data > Timeline): years, quarters, months or days, chosen with a click, by dragging or with
  Shift. They are read from and saved to XLSX; an ODS file keeps the filter, not its buttons.
- Pivot tables by dates and by intervals: Group Field, in the panel or over the table, puts dates by years, quarters, months, days
  or smaller, several at once, and numbers from, to and every so many. The groups that an Excel or LibreOffice file brings, also
  those made by hand, can be refreshed, changed and taken away.
- Pivot tables show each value as a percentage of the total, the row or the column, with any of the eleven functions and a title of
  its own; the items of a field are sorted by their name or by a value, and only the largest or the smallest ones can be left.
  Tables that bring this from an XLSX or ODS file can be refreshed and changed.
- The items a pivot table leaves out for not being among the largest ones are written in XLSX as Excel does, also from ODS.
- What is hidden among the dates and numbers of a pivot table is kept hidden when LibreOffice refreshes it in an ODS file.
- Slicers with a style of the workbook are drawn with it, and Slicer Settings makes new ones from a colour.
- Bars and areas start where the axes cross when that is the end of the scale, as in Excel and LibreOffice.
- Hours worked out with `MOD(end-start,1)` are shown as hours, and their total counts past 24 (`37:00`).
- A formula that depends on its own cell says so, and notices with no room beside the menus are shown whole over the page.
- Small amounts of a CSV whose large ones have their thousands grouped have the same format, so what is added up from them does too.
- The help of the functions and their arguments is also in Galician, Basque, Dutch and Polish.
- Equal rows, one after another, keep their cells once: an ODS that repeats a row a million times (a column filled down to
  the end) takes a twentieth of the memory and opens ten times faster, and is saved as short as it was.
- Formulas of an ODS that were written without a result are computed on opening.
- Deleting a cell of an XLSX that does not say where its cells are no longer moves the ones after it.
- A formula with a bracket that is not closed, or that reads a table that does not exist, is not accepted. One that ODS
  has no way to write is kept as text instead of leaving the cell empty.
- `#CALC!` and `#SPILL!` are no longer read from an ODS as `#VALUE!`.
- Function names, errors, and the labels of subtotals and pivot tables in Galician, Basque, Dutch and Polish, as LibreOffice shows them.
- Slicer settings (Insert > Slicer Settings, or a double click): title, columns, button height, order, values without data and 14 styles.
- Filter buttons no longer cover the titles of their columns, undo also takes back the column that widened by itself, and
  both axes of scatter and bubble charts write their numbers with the format of the cells.
- Subtotals sort the table first when it needs it, replace the ones there are, can be taken out, and look like their data;
  any number of filtered rows can be deleted at once, and the columns of a pivot table fit their totals.
- The print and PDF dialogs fit a sheet to the width of a page or to one page, and turning the paper shares the cells out again.
- Merging cells with data asks whether to keep the first or join the texts; AutoSum skips blank rows, takes several
  columns at once and never writes over something.
- ODS and XLSX keep between them the margins of sheets without header or footer (they went to 0.3 inches at the top and bottom), the letters, colours and file name of headers and footers, the title, author and other data of the document, hairlines, cells filled by repeating their text, and conditional formats of the newer Excel kinds, with their icons hidden, reversed or in stars.
- Values hidden with the format `;;;` stay hidden in ODS instead of showing, and formats in thousands of the exponent, minutes over the hour, and dates in another language come back as they were.
- ODS and XLSX also keep between them the messages of cells without a rule, hidden names and their comments, the text under the pointer of a link, links on cells with several formats, what a protected sheet lets do, groups with their total above or to the left, rows and columns to repeat among groups, and the hole of a ring chart. Shapes both mirrored and turned lean the right way in LibreOffice.
- Lists of allowed values with an “and” or a semicolon in them are read from ODS. A copy as CSV keeps the spaces around texts, and pictures of LibreOffice's own kind no longer make an XLSX that Excel calls damaged.
- A workbook opens on the sheet that was in front when it was saved, in XLSX and ODS.
- A larger font or a heading style on whole columns or rows makes their rows grow, and undoing a format gives back the height of the row and the width of the column it changed.
- Printing the whole sheet or whole columns ends where there is something written: the preview never finished.
- A chart saved after changing its cells has their names, values and title: LibreOffice showed the old title, and viewers the old values.
- The frame of the chosen cell has its four sides next to the headers and to the line of the frozen rows and columns.
- The tables of a new XLSX have in LibreOffice the colours they have here: they were green.
- A bubble chart made here keeps its bubbles in ODS.
- Accepting Change… in the bar of a CSV as it comes no longer takes the zeros from the codes (`007`).
- Doing again the insertion of a sheet, or of a report on a new one, shows that sheet.
- Pivot tables have calculated fields: Calculated Field… in the panel of the table or in its menu makes one with a formula over the other fields (`=Sales*21%`), and it can be changed and removed. Those of Excel are read and worked out again when the table is refreshed. ODS has none, and it is told when saving.
- A formula that ODF cannot say, such as one still half written, comes back from an ODS as it was typed instead of as a text in the names of the file.
- Alt+= over a selection with a blank column at the end adds the rows too, and the grand total.
- Typing something the column already has, such as a `T` under the title `Turno`, no longer completes it to the longer word on Enter. Nor does a single letter in a column that already has others.
- Rows and columns put in among others take their format, as a line more in an invoice; just under the titles, that of the data.
- Columns of a CSV or a pivot table with texts in capitals are wide enough to read them whole.
- The comment of a cell is written in one field, with its lines and with the long ones going on in the next row. It was eight separate lines, and what did not fit ended up together in the last one.
- Dates grouped in a pivot table before they are placed bring their years with them. Only the months went in, and those of every year were added up together.
- Renaming a table, or turning it into cells, also reaches the formulas with its name alone (`=ROWS(Table1)`), validations, conditional formats, names, charts and links.
- The axes of a chart whose cells have a format such as that of a currency show it in LibreOffice too: in XLSX they came out as plain numbers.
- CSV files of DOS (CP850 and CP437) are read and saved in their encoding. CP850 is recognized by its accents, and when in doubt the file is read as before; the encoding can be chosen when importing or in the band over the sheet.
- A CSV with a text of exactly 32,767 characters, the most that fit in a cell, is imported.
- The menu of a cell with a link copies its address.
- Columns widened for a date or an amount leave some room for the letters of another program: without Calibri or Carlito, LibreOffice showed `###` in an ODS.
- Justified cells open their spaces to fill the width of the cell in every line but the last of each paragraph, also printed and in PDF.
- Lists over the cells where several can be chosen can be used, with the mouse or with the arrows and the space bar. What is chosen is kept in XLSX, and in ODS for RustyCalc.
- Shapes copied in RustyImpress or RustyDraw are pasted in a sheet as shapes, with their colours, text, pictures and links. They came as a picture.
- A formula that reads another workbook, written before this one had been saved, reads it when it is accepted again: it had to be typed anew.

### RustyWriter
- Tracked changes of format, tables with text around them and the space between cells are kept in ODT. In ODT, the columns at the end of a document are filled one by one, as in Word.
- Mail merge to e-mail drafts (Mail Merge > E-mail Drafts…): an `.eml` for each record in the folder you choose, with the document as its text or attached as DOCX, ODT or PDF, and fields in the subject and in the name of the attachment. RustyOffice sends nothing: the drafts open in your e-mail program.
- Master documents of LibreOffice (ODM) open with their chapters joined, and say which ones are missing. Only files in the folder of the master, or below it, are opened, and the master is never written over: saving makes another document.
- Linked text boxes: the text that does not fit in one goes on in the next (right click > Link To…, and a click on an empty one). Those of DOCX and ODT are read, drawn and saved; the cursor goes from one to another, and deleting one leaves its text to the rest.
- A field of a database registered in LibreOffice keeps its database, its table and the value it shows when an ODT is saved.
- A section that starts with a numbered heading or an item of a list keeps its page, header and footer when an ODT is opened.
- DOCX, ODT and RTF keep more of each other: uncommon underlines and list numbers, emphasis marks, embossed and boxed letters, the look of the number of a list, the data of the document and the fields that show it, mirrored margins and gutters, what the old form fields ask, and shapes and pictures that are turned and flipped. What a format has no place for is said on saving. Citations read in LibreOffice as they do here.
- What is typed in a document that was just opened goes in where the text begins, and Ctrl+End to its end: it was lost without a click first.
- What is written after a check box of a form keeps the font of the text.
- Table styles (Table > Table Style): those the document brings and 30 of Word's, in the colours of its theme, chosen from a sample, with header row, total row, first and last column and bands. Rows added later get the look of their place. They are saved in DOCX as real styles, and in ODT as the look of each cell. They replace AutoFormat.
- User fields and properties of the document: a name with its value, shown wherever it is put, which changes everywhere at once (Insert > Fields > User Fields and Properties…). Those of DOCX (`DOCVARIABLE`, `DOCPROPERTY`) and of LibreOffice are read and written, instead of becoming plain text in ODT.
- Conditional text in letters: one text or another depending on the data of each record (Insert > Fields > Conditional Text…). Word's `IF` fields, also one inside another, are now followed when merging; in ODT they are LibreOffice's conditional text. Conditions that Word does not have are kept as they are.
- Deleting a field that has others in its instruction no longer leaves their text behind.
- Citations and bibliography in ISO 690 (first element and date), MLA (9th edition), Chicago (author-date, 18th edition) and Harvard (Anglia), besides APA and IEEE. Documents of Word that use them are now updated instead of left as they were, and ODT keeps the style.
- Shapes, lines and text boxes are drawn on the page by dragging (Insert > Shape and Insert > Text Box), or put with their usual size with a click; Enter gives their measures instead.
- Frames of Word (`w:framePr`: the address of a letter or an envelope, the page number of a header) are drawn where they say, with the text around them, instead of among the paragraphs, and are saved in ODT as text boxes.
- The page styles of an ODT keep their names when it is saved, instead of becoming «Standard».
- Works of the same author and year are told apart with a letter (2021a, 2021b), also in APA.
- The alternative text of a group of shapes is kept when an ODT is opened, and a heading of a list marked as having no number has none.
- Saving a DOCX as ODT says when the data other programs keep in it (`customXml`) stays out.
- Insert > Fields > Fixed Date or Another Format puts the date of today as it is written in the language of the text («22 de
  diciembre de 2026», with the day of the week, short…), as text that stays or as a field that is updated.
- Table > Cell Margins changes the room between the edges and the text, in the chosen cells or in the whole table, and
  Table > Cell Properties turns the text of the cells to read upwards or downwards.
- Typing after a double click on the header no longer closes the program when the text it was opened from changed meanwhile.
- A list that starts at its second level keeps its numbers when saved as ODT: the first item of the level above came back as 2.
- An EPUB with text in another font opens in other programs.
- A DOCX that a version before 0.4.4 left so that other programs do not open it is said on opening it: saving it repairs it.
- A paragraph that takes off the list of its style has no number, nor its indent, when it is saved as ODT or RTF.
- Small capitals of an ODT are seen in LibreOffice.
- The numbers that paragraphs take from their styles (clauses of a contract, numbered headings) are seen in LibreOffice when a DOCX is saved as ODT.
- Pictures, tables and charts put in a table cell fit in it, and the page numbers of an index end where the text of its section does.
- F5 opens the navigator, as in LibreOffice, which also moves chapters one level up or down.
- The header and footer dialogs have three zones of several lines, with fields, keep the letters there were and can reach
  every section of the document.
- Indexes and references write page numbers as their section does (i, ii, iii…).
- Text pasted from a web page keeps merged cells, paragraphs inside cells and line breaks.
- An index takes the place of the empty paragraph it is asked for in.
- After a page break at the end of a paragraph, the cursor is shown on the page where typing goes.
- The handles of a selected object are no longer drawn over dialogs.
- A document that was just opened has its cursor at the start: menus such as File > Page Setup were empty until the text was clicked.
- Page Down no longer gets stuck on a page with little text, such as a cover.
- Typing in the last paragraph of a section takes as little as anywhere else (about ten times less in a document of 15 pages).
- Tracked changes and comments carry the name set in Preferences, and the local time.
- A citation is set apart from the word before it, and a bibliography under a heading has no second title.
- The second citation of the same source in a paragraph no longer stays as «?».
- A column break leaves what follows in another paragraph, so a heading after it does not take the text before it too.
- Pictures, tables and charts are inserted as wide as their column at most, and never taller than the page.
- Accepting the page format without changes no longer modifies the document.
- Citations in a style that RustyWriter does not write (GOST, Turabian…) stay as they are when the document is updated with F9, and
  the style of the document is kept. They were rewritten in APA.
- Typing in a paragraph with footnotes, in a table with them or in the text of a footnote takes about ten times less in a document
  of 300 pages, and so does Enter in a cell or a footnote.
- Typing next to a comment, a field or a picture takes about a third of the work in a document of thousands of paragraphs.
- Typing just after hiding the selected letters no longer fails or replaces the ones that come next.
- The edges of the cells that have no lines are hinted on screen (View > Table boundaries), a click in the empty part of a cell stays in
  it, and Borders can be given to the whole table without selecting it.
- The caption of a table is proposed with its label and above it, and a picture no longer leaves its caption on the next page.
- A table asked for at the start of a paragraph goes before it.
- Moving a chapter from the navigator renumbers the references to it in the same step, and a reference to a bookmark takes only
  the marked text.
- What is typed after inserting a checkbox is its label, and a space right after one no longer ticks it.
- ODT files keep which comments are replies and which are resolved, in both directions and with LibreOffice; a new reply goes after
  the earlier ones.
- In ODT, tables have the cell margins they have in Word, and the entries of an index are not blue in LibreOffice.
- Columns go only to the selected text, with the rest of the page as it was, as in Word and LibreOffice; without a selection, to
  the section of the cursor. In ODT, a page that starts in columns and goes on without them is no longer all in columns.
- The menu of a picture, a shape, a chart and a table has Insert Caption…; a caption below the last paragraph of a section stays in it.
- Any colour for the background of the cells (Cell Background Colour… in the menu of the table), and not only nine.
- The menu of a link also opens it and copies its address; in RustyImpress and RustyDraw too.
- A new index takes the place of the selected text, instead of going before it.
- The fields of labels and business cards are chosen from a list, which can come from the file with the data.
- Overline, of the same kinds and with its own colour as the underline (Format > Character…). It is kept between ODT and DOCX, although Word has
  none and does not show it, which is told.
- The fields with the name of the file, the title, the subject and the author follow Save As and the properties at once, and in a document never saved they show something instead of nothing.
- The particle of a surname is kept in the bibliography («Cervantes, M. de», not «M. D.»), and so is the hyphen of a double name.
- The number of a footnote of an ODT is set apart from its text in LibreOffice.
- The charts of a new DOCX were black in LibreOffice.
- Undoing a page break in a table cell, a «Page X of Y» or a special character no longer takes what was typed before it.
- The cursor after a field (date, file name, page number) was drawn after its first letter, and only that letter
  looked selected.
- The line above the letters is kept in RTF, in EPUB and when copying and pasting.
- Repeating what was typed (Ctrl+Shift+Y) is a step of its own to undo, apart from the typing before it.

### RustyDraw
- PDF import: JPEG 2000 pictures, also as soft masks.
- Each page can have its own size: File > Page changes this page or all of them, ODG files keep the sizes, and a PDF opens
  with the real size of every page instead of the largest one for all.
- In Writer, the arrow keys and Page Down no longer take the cursor from the last line of a page into its footer or its footnotes, where what was typed went unnoticed.
- In Writer, there is a cursor after replacing everything, and going to a search result takes the cursor there: before, what was typed next was lost or went elsewhere.
- The macros of an ODS, ODP or ODG file are told to be left out when it is saved, as those of ODT were.
- Cut, Copy and Paste are in the context menu of pictures, shapes and charts in Writer and Calc too.

## [0.4.4-alpha] - 2026-12-22

### Fixed
- **RustyImpress and RustyDraw closed** on a double click right before an accented letter, an "ñ" or any other letter outside plain
  English. All earlier versions have this problem.
- **DOCX files that other programs could not open.** RustyWriter wrote them after changing the text wrapping of a picture or chart
  inserted with it, or after typing `&` in the text of a shape that was already there. Pictures and links put in a header, a footer
  or a note were also written where other programs do not look for them. To repair such a file, open it in this version and save it.
  0.4.3 and earlier have this problem.
- A number too big in a formula (`=1E399`) stopped RustyCalc from saving the workbook.

## [0.4.3-alpha] - 2026-12-22

### Fixed
- **Data loss in CSV and TSV files.** Inserting or deleting rows or columns, undoing it and doing it again emptied the sheet, and
  saving then left an empty file. 0.4.0, 0.4.1 and 0.4.2 have this problem: please update.

## [0.4.2-alpha] - 2026-12-22

### Fixed
- LibreOffice could not open an ODS file with shapes (rectangles, arrows, text boxes…) saved by RustyCalc, also when the file was
  its own. Opening such a file in this version and saving it again repairs it. 0.3.0, 0.4.0 and 0.4.1 have this problem.
- In RustyWriter the ruler covered what the buttons of the toolbar say when the mouse is over them; the same help in panels and
  in the list of recent files was drawn behind them.

## [0.4.1-alpha] - 2026-12-22

### Fixed
- With autocorrection on, as it is by default, typing a word of a single capital letter and a space ("Plan B and", "A letter")
  closed the program, in RustyWriter and in RustyCalc. The earlier versions do it too: please update.

## [0.4.0-alpha] - 2026-12-22

### In every app
- Digital signatures: signed ODF and OOXML documents are checked on opening (XML-DSig, XAdES; RSA and ECDSA) and shown in
  File > Digital Signatures; File > Sign Digitally signs with a `.p12`/`.pfx` certificate (XAdES-BES, in the layout LibreOffice writes).
- PDF signatures (PAdES): signed PDFs are checked when RustyDraw opens them, and any document can be exported as a
  signed PDF (File > Export as Signed PDF…) or an existing PDF signed again in an incremental update.
- Fontwork (WordArt) in RustyWriter, RustyImpress and RustyDraw: a gallery of styles, text bent along the 40 OOXML text warps with fill, outline, shadow and adjust handles, kept in PPTX, DOCX, ODP, ODG and ODT and exported to PDF as vectors.
- Interface in Dutch, Polish, Galician and Basque, with their locales in RustyCalc (dates, currency, separators, month names).
  Date fields in RustyWriter write months and days in the language of the text.
- Right-to-left text (Arabic, Hebrew, Persian, Urdu) in every app with the Unicode Bidirectional Algorithm: paragraph direction, mirrored alignment, indents,
  lists and tables, cursor and arrows in visual order in RustyWriter; right-to-left sheets in RustyCalc and paragraphs in RustyImpress and RustyDraw; kept in DOCX, ODF, XLSX and PPTX, and searchable in PDF.
- Charts write the numbers of an axis with the format of their cells, and have marks closer to those of Excel and LibreOffice.

### RustyWriter
- Esc, the Close button or a click on the page leave the header and go back to the text; a page break starts a new paragraph,
  so a heading after it does not change what comes before.
- Esc in a footnote goes back to its mark in the text, and what is typed after the mark is not raised.
- Indexes and references show the number each page has when the numbering does not start at 1.
- Text pasted from a web page keeps nested lists, a numbering for each list, superscripts, program text and cells over several columns or rows, and leaves out what the page hides.
- Words replaced with tracked changes are no longer marked as misspelled; a right click on a comment opens its menu.
- RTF export keeps headers and footers (first and even pages too), inline and floating pictures, shapes and text boxes,
  notes, comments, tracked changes with their dates, styles, fields, form fields, columns, table styles, nested tables
  and equations, and says what RTF cannot hold; opening RTF reads comments, bookmarks, form fields, equations,
  drop caps, page borders, unequal columns and watermarks.
- Rows of tables inside other tables are split across pages, no row leaves the first line of a paragraph alone, and rules take
  the place their rows keep for them. Text boxes grow with their text (DOCX, ODT and RTF), sections of ODT keep the line between
  their columns, and the space after a field is no longer lost.
- Find and replace changes formats and styles too; whole cells of a table are selected, formatted, copied, pasted and
  merged as a block; several rows or columns at once and columns fitted to their text.
- Move and sort paragraphs, go to a page, word count dialog, language of the selected text, lists and lines while
  typing, styles updated from the selection, pictures replaced, saved and flipped, and the order of floating objects.
- List of tracked changes (Review menu): author, date, kind and text of each one, filtered by author or kind, to go to
  it and accept or reject one, several or all of those shown.
- Accessibility check (Review menu, and before exporting a tagged PDF): alternative texts, table headers, merged cells,
  heading levels, contrast, links that only show the address, language and title; go to each one and fix it from there.
- Styles from another document (DOCX, ODT and the rest it opens): choose which ones, and whether they replace those already here;
  the styles and lists they need come with them.
- Several selections at once: Ctrl adds one, and Alt takes a block of lines cut by the same columns; format, copy, delete
  or type over all of them.
- Redaction: mark text and objects, by hand or every place that says something, and export a PDF made from a copy of the
  document without them, checked before it is written.
- Exports EPUB 3 books (File > Export as EPUB, `--convert x.docx y.epub`); PDF export can make
  fillable forms from the document's form fields and tagged, accessible PDFs (PDF/UA) with their structure.

### RustyCalc
- CSV files are edited as any other workbook: numbers, amounts, percentages, dates and times are values that sort, add up and take
  formulas, formats, filters, pivot tables and charts; saving the CSV rewrites only what changed and says what a CSV does not keep.
- Tab and Enter go from one unlocked cell to the next in a protected sheet; the status bar adds up amounts and percentages
  as such. RustyWriter: the footer dialog offers the page number. Find a Command also finds words of the same family.
- Enter goes back to the column where the row was begun with Tab, and goes round the chosen range; columns widen when a format makes a number not fit.
- A formula in a cell without a format takes that of the cells it uses (euros, percentages, dates); merged cells keep their borders when an ODS is opened again. A new chart does not cover the columns beside its data.
- Tables in RustyCalc (Data > Table): Excel table styles, totals row, filter buttons, structured references and
  automatic growth, kept as tables in XLSX and database ranges in ODS; pivot charts that follow their pivot table.
- The help and the argument names of every RustyCalc function in French, German, Italian, Portuguese (with its Brazilian
  variants) and Catalan, unpacked only when shown.
- Indian digit grouping (`12,34,567`): in the en-IN locale, and in any other with the formats `#,##,##0` and `[$-4009]`,
  kept in XLSX and ODS.
- Slicers of tables and pivot tables in RustyCalc (Data > Slicer), read from and saved to XLSX; columns inserted and
  deleted across a table, tables without a header row, and pivot charts with a kind and field buttons that filter.
- Insert sheets from another file, duplicated sheets keep their charts, images and notes, show or hide grid lines, headers and zeros,
  value highlighting, bulk cell commands (Cells > More Cell Commands), more print options, and z and chi-square tests, smoothing and sampling.
- Data form (Data > Form) to see, type, add and delete the records of a list one at a time.
- Manual calculation (F9, with a notice while results are pending) and circular references with iterations, kept in XLSX and ODS.
- Several sheets selected at once (Ctrl or Shift on their tabs): edits, formats, rows and columns go to all of them in one undo step, and they print
  and export on their own.
- Format part of the text of a cell (font, size, color, bold, italic, underline, strikethrough, superscript, subscript) while editing it,
  in the cell or in the input line; kept in XLSX, ODS and HTML copy and paste, and by find and replace.

### RustyImpress
- Picture bullets, in PPTX and ODP; pictures that fill shapes keep in ODP and PPTX their size, corner, offset and transparency,
  or appear only once. Old PPT files bring numbered paragraphs, footers, ruler indents, transparency, shadows and textures.
- The patterns that are not made of lines (shades, checks, bricks, weaves, confetti...) are drawn as they are, and not as a plain colour.
- Draw on the slides during the show with a pen or a highlighter, and keep the strokes as shapes; links to files, opened after asking.
- Slide properties (name, size with the content made to fit, first number, master objects), go to a slide by number or name, move slides to the start or the end, and a field with the number of slides.
- Find and replace changes formats too, as in RustyWriter (also in RustyCalc); hidden slides can go into the PDF and the print job.
- Fields for the slide title, the file and its author, in texts and footers; a pause between the rounds of a show that loops.
- Speaker notes with bold, italics, colour and lists, in the console and on paper too, and a basic notes master; a slide expanded into one for each topic.
- The look of the end of a paragraph no longer reaches its other letters when a presentation is saved as ODP.

### RustyDraw
- Opens PDF files to edit them: text in editable boxes joined by paragraph, vector paths as
  shapes, images, encrypted PDFs with their password; saved as ODG, never over the PDF.
- Imported PDFs look like the original: text drawn with the fonts embedded in the file (kept in the drawing), clipping paths,
  gradients, patterns, and scanned pages in fax (CCITT) and JBIG2; pages of different sizes all get the largest one, so none is cut.
- Yellow handles on preset shapes, several shapes resized and rotated together, Shift, Alt and Ctrl while drawing and
  dragging, Area and Line dialogs, pictures as fill, and shape names and descriptions (also in RustyImpress).
- Export as Image: PNG, JPG or SVG at any resolution, with a transparent background, one page or all; layers can be
  renamed, deleted, drawn on and left out of print; moved connector bends are kept in ODG.
- Groups are edited from inside (F3 or a double click), nested ones too, also in RustyImpress; turned and flipped
  groups keep their place in ODG and ODP.
- In front of or behind a chosen object, lines split and connected, position and size in the status bar, grid spacing,
  centimetres or inches, and dash-dot and long dashes drawn as they are.
- Opens pictures (PNG, JPEG, GIF, BMP, WebP, TIFF and SVG, this one as shapes) as a new drawing of their proportions;
  text boxes and shapes, also those of the library, are drawn with the mouse where they go.

### Performance
- With all of the above the program is 35 MB (33 MB in 0.3.0-alpha): one JPEG decoder instead of three, the interface
  built for size in its own package (`crates/rustyoffice` links it; build the binary with `cargo build -p rustyoffice`),
  and identical functions folded.
- Long sheets take a fraction of the memory to export or print (600,000 rows: 128 MB instead of 590): pages are drawn while the file is written.
- Large documents answer sooner: running totals, `COUNTIFS`, `SUMIFS` and `COUNTIF` with `<` or `>` over whole columns, conditional formats that
  count, typing at the end of a long text document, and the first change and every save of an ODF file.
- Neither a key nor the first click waits for a whole text document: Enter, Backspace and undo lay out the pages in view and the rest follows in another thread. Documents that
  say "page X of Y" were laid out whole, twice, with every key.
- `COUNTIF` with `<` or `>` over a column of texts keeps them in order, and fonts asked for again and again are found sooner: sheets export with 3 % less work.
- RustyCalc compares two texts without copying them: sorting, lookups and criteria over columns of text take less time.
- `tools/measure.sh` follows the window the launcher opens when it is given a file without `--component`.

### Fixed
- New documents and presentations are marked with your language, the one in Preferences or the system's. They were always marked as Spanish, so in RustyWriter every word written in another language was underlined as misspelt.
- In RustyImpress and RustyDraw, new slides follow the footer of the others, a slide expanded keeps the look of its letters, a format asked for
  while typing notes goes to what comes next, copied shapes go into RustyWriter as they look and at their size, and the slide number and
  dimension lines are seen in LibreOffice too; templates are chosen with the arrows and Enter.
- RustyImpress and RustyDraw: the lists of fonts, sizes and colours open; the drawing toolbar has the letter size and a » menu; pictures, tables and charts
  take the empty placeholder; Ctrl+Enter, Shift+Enter and Page Up/Down work as in LibreOffice; a shape pasted over itself goes a little aside; spelling is
  right inside tables; what is typed over a text keeps its look; drawings have page backgrounds. The launcher is fully usable from the keyboard.
- RustyCalc functions compared with LibreOffice over tens of thousands of formulas: range operators between functions, lookups in unsorted or computed
  lists, empty cells given as arguments, limits of statistical functions, dates before March 1900 and many error codes.
- Number formats with text among the digits (telephone numbers, `##\,##\,##0`) keep it when saving as ODS.
- The packages bring the licences of the libraries inside the program (`THIRD-PARTY-LICENSES.txt`, written by `tools/third_party.py`).
- Sheets of more than 3,000 pages are exported and printed whole, up to 20,000 pages, and `--pdf` now says when some are left out.
- Closer to LibreOffice when opening and saving: date formats and today's date in templates, page breaks before tables, endnotes on their own page, hidden slides left out of the PDF, old presentation backgrounds, empty files, printed sheet columns, and grouped shapes from DOC files; `tools/fidelity.py --import` measures PDF import.
- Damaged files that hung the program, closed it or took hundreds of MB: thousands of sheets, table columns or slides with the same name or content, a signature that declares a huge size, table ranges written backwards. Also turned text above 325 pt in RustyCalc.
- Closer to LibreOffice in print too: placeholders are not printed, running headings, chart axes and titles, clauses numbered with their headings, room around tables, headers and repeated titles of printed sheets, and RTF lists; `tools/fidelity_samples` adds contracts, theses, leaflets, budgets and other everyday documents.

## [0.3.0-alpha] - 2026-12-22

### Highlights
- Screen reader support, the interface in five more languages, spell checking on every system,
  and a clipboard that carries tables, images and shapes to and from other programs.
- Editable charts in every app, kept as real charts in OOXML and OpenDocument; 523 spreadsheet
  functions with spilled arrays and `LAMBDA`; cross-references, indexes, sections, envelopes and labels.
- Passwords to modify and password-protected `.doc`, `.xls` and `.ppt` files; `.xlsb` workbooks and
  `.rtf` documents open natively; far fewer losses when saving as OpenDocument.
- Native printing on Windows, a real menu bar on macOS, and new MSI, Snap and Alpine packages.

### RustyWriter
- Superscript, subscript and a Character dialog (small capitals, capitals, letter spacing, kinds and
  colour of underline, double strikethrough, hidden text), change case (Shift+F3) and a format brush.
- A library of bullets and numbers, lists made to measure by level, numbered headings (1, 1.1,
  1.1.1) tied to the heading styles, and formatting marks (Ctrl+F10).
- Rulers (View > Rulers) with margins, indents and tab stops to drag, and one Paragraph dialog with
  spacing, text flow, tab stops with leaders, borders, shading and drop cap; kept in DOCX and ODT.
- Cross-references to headings, captions, notes and numbered paragraphs, table of contents options,
  citations and bibliography, all updated with F9 and kept in DOCX and ODT.
- Table columns change through merged cells; exact widths and heights, even columns and rows, and
  borders by side. Pages turned for a selection, up to 12 columns of any width, note numbering,
  Insert > Document, every shape of the drawing gallery, AutoText (Ctrl+F3) and dragging the
  selected text.
- Named sections (rename, protect, hide), kept in ODT and DOCX, hidden text included; floating
  shapes and pictures in groups; notes that restart by page or section, below the text or at the end.
- Alphabetical index: mark entries and subentries (Insert > Index Entry), then build or update the
  index with page numbers and letter headings; kept as Word `XE`/`INDEX` fields and LibreOffice
  alphabetical indexes.
- Hyphenation options: hyphenation zone, consecutive hyphen limit and no hyphenation of capitals.
- Soft hyphens (Ctrl+-), non-breaking hyphens (Ctrl+Shift+-) and non-breaking spaces
  (Ctrl+Shift+Space).
- Formulas in table cells (`=SUM(ABOVE)`, `=A2*B3`, AVERAGE, MIN, MAX, COUNT, ROUND…) with number
  formats, updated on demand; kept as Word fields and LibreOffice table formulas.
- Table Properties (width, alignment, indent, repeated header row, rows breaking across pages),
  Table AutoFormat with six looks, and split or join tables.
- Frame position against the page, margin or text, and text wrapping on both sides, only before,
  only after or on the wider side.
- Selections through tables copy as HTML tables; RustyCalc cells paste as a table.
- `.rtf` files open natively, with styles, lists, nested tables, sections, notes, fields, tracked
  changes, floating pictures, text boxes and shapes; text copies as RTF too, and pastes from
  programs that only offer RTF.
- Text turned up or down in table cells and shapes, kept in DOCX and ODT.
- Review > Compare Document shows the differences with another version (DOCX, ODT, DOC or RTF) as
  tracked changes, word by word and table row by table row; Merge Document adds the changes
  recorded in a reviewed copy.
- Deleted table rows and pictures stay visible, struck out, until the change is accepted.
- Envelopes (Insert > Envelope), and sheets of labels and business cards (File menu) with the
  measures of Avery sheets or custom ones; with mail merge, each label takes its own record.
- Merge fields and their data source are kept in ODT; lists are exported to RTF as real lists.

### RustyCalc
- Locales fr-FR, de-DE, it-IT, pt-PT, pt-BR, ca-ES, es-MX, en-AU, en-CA and en-IN: separators,
  dates, month and day names, currency, booleans and error names.
- Function names as LibreOffice shows them in each language (SOMME, SUMME, SOMMA, SOMA…); English
  names are always accepted and files keep English formulas.
- 206 more functions, 523 in all: distributions and tests, bonds, engineering and complex numbers,
  matrices, exponential smoothing, regular expressions, `GETPIVOTDATA`, and `LAMBDA` with `MAP`,
  `REDUCE`, `SCAN`, `BYROW`, `BYCOL` and `MAKEARRAY`. Results checked against LibreOffice.
- Formulas with several results spill into their neighbours, with `#SPILL!`, `A1#` and `@`, and array
  formulas over a range with Ctrl+Shift+Enter; both kept in XLSX and ODS. `GETPIVOTDATA` finds fields
  and items in compact pivot tables.
- Ranges copy to other programs as an HTML table with values and basic formatting, plus
  tab-separated text; HTML tables from spreadsheets and web pages paste as cells.
- Several ranges at once with Ctrl; cells inserted and deleted in any direction; ranges dragged to move
  or copy them, with formulas, merged cells, conditional formatting, validation, charts and names corrected.
- Row height and column width by number or optimal, fill in four directions, more series and lists,
  format brush, show formulas, paste as link, and the usual spreadsheet shortcuts.
- Data tools: three-zone headers and footers with fields and first and even pages, page breaks to drag,
  filters by colour and with criteria in cells, formula tracer and error list, consolidate, scenarios,
  multiple operations, solver, regression, ANOVA, t and F tests, histogram and table looks.
- Sparklines and drawn shapes can be inserted and edited, and are kept in XLSX and ODS.

### RustyImpress and RustyDraw
- Curves, polygons and polylines, point editing (F8), merging and subtracting shapes, own glue points, fixed guides and a searchable shape library.
- Import slides from other presentations and copy them between windows; several masters; date, time and number fields; change picture; photo album and summary slide.
- ODP files keep the title and outline styles of their masters when LibreOffice opens them.
- Exact position, size, rotation, text margins, columns, shadow, transparency and rounded corners (F4); picture cropping; paragraph spacing, indents and numbering; duplicate with offset.
- The Character dialog, letter case and format brush of the documents also work on slides and drawings.
- Table styles, cell borders and fills, merged and split cells; links to slides and click actions in the show; slide comments. All kept in PPTX, ODP and ODG.
- Text animations build paragraph by paragraph (by 1st, 2nd or 3rd level), in the show, PPTX and ODP.
- Trigger animations start on a click on another shape.
- Many more entrance, exit and emphasis effects and motion paths (lines, arcs, curves, shapes or
  drawn by hand), text by words or letters, repeats, auto-reverse, rewind and smooth start and end.
- Embedded WAV sounds on effects and transitions; blinds, comb, strips, wheel, newsflash and other
  transitions, with their exact length. All kept in PPTX and ODP.
- Insert > Audio or Video… embeds a clip, checked by its content, with a poster frame.
- Multi-selection in the slide sorter and panel: drag, duplicate, delete and hide several slides.
- Hidden slides are greyed and struck through in the sorter and skipped in the show.
- Long speaker notes and outline lines wrap.
- Shapes travel between RustyImpress and RustyDraw windows and stay editable; shapes, slides,
  charts and pictures copy out as PNG.

### Every app
- Zoom to the page width, the whole page or an exact percentage, several pages side by side, full
  screen (Ctrl+Shift+J), command palette (Shift+Esc) and repeat the last command (Ctrl+Shift+Y).
- Save a copy, save all, close all, go back to the saved version, and pinned recent documents.
- Form fields in DOCX and ODT can be filled in and created; find by format and style; QR codes;
  send a copy by email; links to local files open after asking, never programs or network paths.
- Fewer losses between formats: shapes are kept in ODT and DOCX in both directions; pivot tables in ODS
  and XLSX, with groups, order and hidden items; `.xls` files bring pictures, shapes, charts,
  conditional formatting and validation.
- RustyWriter opens and saves `.txt` (same encoding and line breaks), `.md` and `.html`; RustyCalc,
  `.tab` besides `.tsv`, always split by tabs. A note says what the format cannot hold.
- WebP, TIFF and SVG pictures can be inserted from a file; the SVG is kept with a PNG for older programs.
- The font list has every installed font, drawn with itself, with search and recent ones; any size
  and any colour.
- LibreOffice's keyboard shortcuts in each interface language: in English Ctrl+N is now New and
  Ctrl+K a hyperlink (before, bold and italic). Spanish keeps its own, or takes LibreOffice's in
  Preferences. Help > Keyboard Shortcuts lists them, and menus and tooltips show the real ones.
- Charts in RustyWriter and RustyImpress: insert them, type or paste their data and edit them later,
  with the same dialog as RustyCalc, now with every option: data labels, stacking, axis scales, second
  axis, markers, trend lines, error bars, colours by point, smooth lines and rows or columns.
- New kinds of chart: ring, net, bubbles, stock and columns with lines.
- Print: odd or even pages, reverse order, greyscale, 1 to 16 pages per sheet, brochures, one side at
  a time, comments in RustyWriter, and handouts and outline in RustyImpress, all seen in the preview.
- PDF export: PDF/A-2b, image resolution, keywords, and AES-256 passwords and permissions; the
  options are remembered, the passwords never.
- Charts are kept as real, editable charts in ODS, ODT and ODP, in both directions: type, series,
  ranges, titles, axes, legend, labels, colours, position and size. In ODS they follow the cells.
- Old `.doc`, `.xls` and `.ppt` files with a password open with it (XOR, RC4 and RC4 CryptoAPI) and
  are saved in the modern format, encrypted with the same password. Workbooks with Excel's default
  password (`.xls` and `.xlsx`) open without asking.
- "Password to modify" and "read-only recommended" are honoured in Word, Excel, PowerPoint and
  OpenDocument files: they open read-only until unlocked, and can be set or removed when saving.
- Recovery copies and autosave work for documents with a password, encrypted with it.
- Screen readers through AccessKit: Orca on Linux, NVDA and Narrator on Windows, VoiceOver on
  macOS, built only when a reader asks. Menus, toolbars, tabs, status bar, dialogs, the Writer
  page, the active Calc cell and the current slide are exposed; password fields never reveal
  their content.
- F6 and Shift+F6 cycle through the bars with a visible focus frame; Shift+F10 and the Menu key
  open the context menu.
- Interface in French, German, Italian, Portuguese (Portugal and Brazil) and Catalan (also for
  Valencian), with LibreOffice's terminology and Alt+letter menu keys in each language.
- The 600 warnings and errors of the file readers and editors are translated into every
  interface language, instead of always appearing in Spanish.
- Spell checking on every system: the system spell checker on Windows 8+ and macOS, Hunspell on
  Linux. Tools > Languages and Dictionaries downloads LibreOffice's official dictionaries on
  demand (HTTPS, pinned catalog, SHA-256 per file) or installs them from an `.oxt`.
- Clipboard with every format on Wayland, X11, Windows and macOS, made only when another program
  asks; images paste from other programs; PRIMARY selection on Wayland.
- Printing on Windows without leaving the program: printers, copies, both sides, colour, paper and
  tray, with the pages drawn at the printer's resolution. CUPS printers offer their trays too.
- macOS: menu bar with Open Recent, Command in shortcuts, menus and help, and a question before
  quitting from the Dock with unsaved changes. Windows: recent documents in the Jump List. Both:
  input methods, the system theme as it changes, and fonts installed anywhere the system looks.
- WMF, EMF and EMF+ pictures are drawn in every format, as vectors in PDF, and keep their original
  when saving.
- Old `.doc` files bring their comments, text boxes, floating pictures and shapes; old `.ppt` files
  their tables, embedded charts and objects (as pictures), gradients, free forms and transitions.
- `.xlsb` workbooks open in RustyCalc (values, formulas, formats, names, notes, charts and pictures)
  and are saved as `.xlsx`.
- Documents look closer to LibreOffice: line and paragraph spacing, table rules, justified lines,
  columns, notes, headers, text that shrinks to fit its box, curves and gradients; and less is lost
  when saving as ODF or opening RTF and XLS. `--convert` saves in another format without a window.
- SVG pictures inside ODT, ODS, ODP, ODG and Office files are shown and printed as vectors, and data
  bars with negative values draw their axis, colours and gradient.

### Packages
- New packages: MSI for Windows (x64 and Arm64; for one user or for everyone, with optional "Open with"
  entries), Snap and Alpine Linux (x86_64 and aarch64). Draft manifests for Snap and Scoop too.
- Flat OpenDocument, `.xlsb`, template, text, Markdown and HTML files are declared on every system, and
  never become the default. The `.deb` and `.rpm` recommend the libraries the window needs.
- The menus of Linux desktops show the programs in English, or in any language of the interface,
  instead of always in Spanish.

### Security
- Foreign clipboard data is parsed under strict limits (size, cells, nesting, time) and can never
  end the program; formulas in pasted HTML from other programs arrive as text.
- Dictionary downloads only happen on a click, and nothing downloaded is ever run.

### Performance
- About 4 MB less memory (PSS) per window: the code that runs at startup is packed at the front of the binary (`tools/startup_order.py`, `crates/app/startup.ld`).
- `tools/compare_libreoffice.py` evicts the RustyOffice binary from the page cache first, as an installed one is read, instead of counting up to 5 MB of a freshly copied binary.
- `tools/bench.sh` drops the binaries from the page cache before measuring and takes the median of as many window starts as runs, so a freshly built binary no longer shows up to 2 MB of phantom PSS.
- The program is 10 % smaller (28.5 to 25.6 MB) with the same startup and memory.
- Large documents: typing in a table cell or a footnote no longer lays out the whole document again, saving a big workbook takes half as long and recomputing a long column 40 % less. Ctrl+End no longer lands in the last footnote.
- Fuzzing of the newest readers of untrusted files (`crates/fuzz`, `docs/fuzzing.md`).
- Tests clean up every temporary file and folder they create.

### Fixed
- `rustyoffice --help | head` no longer panics on a closed pipe.
- 23 damaged-file cases found by fuzzing no longer crash, hang or take gigabytes: huge list texts, font names, number formats and header paragraphs, absurd coordinates, ids and dates, ZIP and .doc sizes that ask for memory the file does not have.

## [0.2.0-alpha] - 2026-12-18

### Highlights
- The source code is now in English (crates, files, identifiers, tools and command-line options); old option spellings still work.
- Password-protected documents open and stay encrypted when saved again.
- Native clipboard on X11, RustyCalc Function Wizard, RustyImpress animation pane, and a much more complete RustyDraw.
- Every package is installed and tested on the common Linux distributions, Windows and macOS before a release is published.

### RustyWriter
- Drop caps; automatic hyphenation and a thesaurus (Ctrl+F7) with LibreOffice's hyphenation and MyThes dictionaries; line numbering; columns of different widths; picture watermark.
- Fields: date, time, author, title, subject and file name, updated on open, print and PDF export.
- Page Format dialog per section (paper, orientation, margins, page numbering, vertical alignment), different odd and even headers, "Page X of Y", page borders, a line between columns and text watermarks.
- Line spacing modes, keep lines together, page break before, a Tabs dialog with leaders, and numbering restart, continue or start at N.
- Captions with SEQ fields and a table of figures.

### RustyCalc
- Function Wizard (Ctrl+F2 or the fx button) with categories, search, live argument values and help in your language; AutoInput completes text from the same column.
- Split window with draggable split bars; named cell styles (apply, create, update, delete); fill handle continues weekday and month names; sort options (case, natural order, custom order, left to right).
- Sheet and workbook protection with passwords (Excel SHA-512 and LibreOffice SHA-256 hashes, never stored in clear) and per-sheet permissions.
- Name Box and Manage Names; Standard Filter and top/bottom N filters; sheet printing scale, fit to pages, repeated columns and manual page breaks; images anchored to cells.

### RustyImpress
- Animation pane: reorder, remove and retime effects, change effect, start and direction, with preview; object animations kept in ODP.
- Slide show settings (loop, start slide, timings), custom shows, rehearse timings; Outline and Notes Page views; video and sound clips kept and played by the system player; uncover, split, dissolve, zoom and shape transitions.
- Editable masters and layouts (View > Master), slide backgrounds, theme colours and fonts, header and footer with date, slide number and footer text.
- Emphasis animations, motion paths, animation start options, timed slide advance; export every slide as PNG.

### RustyDraw
- Standard (elbow), straight and curved connectors; a gallery of about 100 shapes; gradients, hatches and transparency; page name, size and orientation; rulers and snapping to shapes; layers; dimension lines; export of the selection; SVG import as editable shapes.

### Every app
- Password-protected docx, xlsx, pptx, odt, ods, odp and odg open (Agile and Standard encryption, AES with PBKDF2 or Argon2id, old Blowfish), stay encrypted with the same password when saved, File > Save with Password… and Remove Password; no plaintext copies of protected documents.
- X11: native clipboard without xclip (text, HTML and images, PRIMARY selection with middle-click paste, clipboard manager hand-over), and a window opened from the file manager comes to the front.
- Find and replace with regular expressions, whole words and match case, and Find All; File > Properties; special characters with search; hyperlinks in Impress and Draw (Ctrl+Alt+K everywhere).
- RTF export from RustyWriter and SVG export of a slide; keyboard access to menus (F10, Alt+letter) and high contrast themes.

### Security
- Media clips are only handed to the system player with an allowlisted media extension, after checking their content, from a private folder.

### Command line
- English options and help: `--help`, `--version`, `--new`, `--templates`, `--component`; release builds report their full version.
- The development options are English too: `--screenshot`, `--components`, `--desktop-entry`, `--package`, `--size`, `--scale`, `--sheet`, `--scroll`, `--find`, `--dark`, `--script` (with English key names), `--donation-banner`, `--recover`. The Spanish spellings still work. `install.sh --uninstall` replaces `--quitar`.
- Environment variables `RUSTYOFFICE_DICTIONARIES` and `RUSTYOFFICE_MEASURE`; the old `OFICINA_DICCIONARIOS` and `OFICINA_MEDIR` are still read.
- The personal dictionary is now `dictionary.txt` and the recent files list `recent`; the old files are renamed on first use.

### Packages
- Every package is installed and run before a release is published: the `.deb`, `.rpm`, Arch package, `.tar.gz` and AppImage on Debian 12 and 13, Ubuntu 22.04 and 24.04, Fedora, openSUSE Leap and Tumbleweed and Arch Linux (x86_64 and aarch64), the Flatpak, the Windows `.zip` and installer on x64 and Arm64, and the `.dmg` on Apple silicon and Intel Macs.
- New formats: a Flatpak bundle (`.flatpak`) and an Arch Linux package (`.pkg.tar.zst`).
- The Linux build is checked against its glibc 2.35 baseline and its list of shared libraries.

## [0.1.0-alpha] - 2026-12-18

The first public release: a preview to try on everyday documents. Keep backups of anything important.

### The suite
- Four apps and a launcher in one small binary: **RustyWriter** (text), **RustyCalc** (spreadsheets), **RustyImpress** (presentations), **RustyDraw** (drawings) and **RustyOffice** (new document, open, recent files).
- Opens and saves Word, Excel and PowerPoint (`.docx`, `.xlsx`, `.pptx` and their templates) and OpenDocument (`.odt`, `.ods`, `.odp`, `.odg`). Legacy `.doc`, `.xls` and `.ppt` open and can be edited; saving offers the modern format.
- Saving starts from the original file, rewrites only what changed and is atomic: what RustyOffice does not understand is kept.
- Interface in English or Spanish, following the system; light and dark themes; spell checking with Hunspell dictionaries; AutoCorrect and word completion.
- Print and export to PDF with options; templates, preferences and crash recovery.

### RustyWriter
- Styles, fonts, paragraphs, lists, tables, images and shapes; headers and footers.
- Track changes, comments, footnotes, table of contents, hyperlinks, word count, paste with formatting.
- Equations (OMML and MathML) with an editor in LibreOffice Math syntax; mail merge.

### RustyCalc
- 317 functions with fast recalculation, formula autocompletion and help.
- Locales: en-US, en-GB and es-ES for function names, separators, numbers, dates and currency; files never change with the locale.
- Format Cells, conditional formatting (colour scales, icon sets, data bars), sparklines, data validation, charts, comments, paste special.
- Filters, multi-column sort, pivot tables, outline and subtotals, CSV import, goal seek and descriptive statistics.

### RustyImpress and RustyDraw
- Edit slides: text, shapes, images, slide order, transitions and entry animations; slide show and presenter console.
- RustyDraw opens and edits drawings (`.odg`) with zoom, rotate, group and export.

### Platforms
- Linux x86_64 and aarch64 (`.tar.gz`, `.deb`, `.rpm`, AppImage), Windows x64 and Arm64 (installer and portable `.zip`), macOS universal (`.dmg`).
- Installers and the disk image are not signed yet: Windows SmartScreen and macOS Gatekeeper will warn the first time (see the README).

### Performance
- Documents show in tens of milliseconds and the apps use no CPU while idle. On the same machine, LibreOffice took 1.4 to 4 seconds and about 500 to 600 MB to show the same files that RustyOffice showed in 0.04 to 0.27 seconds with 22 to 51 MB (see the README for the method).

### Known limitations
- Password-protected files do not open; macros are kept but never run.
- Windows and macOS builds have only been tested automatically; Linux (Wayland) is the main target, and on X11 pasting is not available yet.
- No Function Wizard in RustyCalc yet; three locales only.

[0.4.4-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.4.4-alpha
[0.4.3-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.4.3-alpha
[0.4.2-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.4.2-alpha
[0.4.1-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.4.1-alpha
[0.4.0-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.4.0-alpha
[0.3.0-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.3.0-alpha
[0.2.0-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.2.0-alpha
[0.1.0-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.1.0-alpha
