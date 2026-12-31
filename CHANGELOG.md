# Changelog

All notable changes to RustyOffice are listed here. Versions follow [Semantic Versioning](https://semver.org/); before 1.0, minor versions may change behaviour.

## [Unreleased]

### Fixed
- RustyCalc: a series of working days down a whole column, and a moving average of many thousands of values, no longer leave the program working for minutes or hours. The chi-square test of a long table is told at once too.
- RustyCalc: `BETA.INV` and `GAMMA.INV` with huge numbers no longer leave the program working for ever; `XLOOKUP` and `XMATCH` that look for the closest value of thousands of them, `COMBIN`, `ASC`, `CONVERT`, `WEEKNUM`, `WORKDAY`, `NETWORKDAYS`, `COUPNUM` and the others of bonds over a whole column, and `CHISQ.INV`, `GAMMA.DIST`, `POISSON.DIST` and `BINOM.DIST` with millions, take a moment. `BETA.INV` with parameters over a million gave a wrong number, and `POISSON.DIST`, `BINOM.DIST` and `COMBIN` gave none.
- RustyCalc: goal seek, the statistical analyses, the forecast sheet, consolidating and data tables no longer freeze the window in a big workbook, and can be cancelled with Esc. A data table that would take too long each time that something changes is not made, and it says why.
- When a document cannot be saved because of something that it has, the message says where it is (the cell, some words of the paragraph or the slide) and what can be done: change it, save in another format or save a copy anyway, with all the rest. There is a recovery copy from that moment. In a text or a presentation there was none, as it was refused too.
- RustyCalc: the chi-squared, gamma and beta functions and their inverses give `#NUM!` with more than 10,000,000,000 degrees of freedom, as Excel does with the first. They took seconds.
- RustyCalc: a number format of only spaces is still there when an ODS is opened again. It was General.
- RustyWriter, RustyImpress and RustyDraw: a typeface with a name as long as a page no longer stops the document from being saved. What goes beyond 400 letters is left out.
- RustyImpress and RustyDraw: a text of more than ten thousand paragraphs is whole when an ODP or ODG is opened again. It lost the rest without a word.
- RustyCalc: in a big workbook, cells could be dragged to another place only a few times: then it said that the file was too big, until it was opened again.
- RustyCalc: in a sheet of 100,000 rows, dragging some cells to another place, or typing or filling a few that a running sum depends on, takes about half the time, and undoing it is immediate.
- RustyWriter: a DOCX, DOC or RTF whose top or bottom margin is exact (below zero in the file) has its header or footer over the text, as in Word and LibreOffice, instead of pushing it. It stays so when saved in DOCX, RTF and ODT.
- RustyCalc: a number too big to be one is `#NUM!`, as in Excel, and the workbook can be saved. It could not be, and the message only named a cell, if a formula (`COVAR`, `SLOPE`, `SUMX2PY2`, `FVSCHEDULE`...), a pivot table, a series dragged down or a fill of random numbers went over 1.8E308.
- RustyCalc: `PERMUT`, `VDB`, `CUMIPMT` and `CUMPRINC` with huge numbers no longer leave the program working for ever, and `SUBTOTAL`, `EDATE` and `EOMONTH` with them give an error. `VDB`, `CUMIPMT` and `CUMPRINC` go up to a million periods.
- RustyCalc: a formula with a column of a table that has a bracket in its name (`Table1[a']b]`) is understood when it is typed with the functions in another language than English.
- RustyCalc: the name of a sheet does not take two characters that no file can have (U+FFFE and U+FFFF). In an ODS it was lost.
- RustyCalc: a line of text at the edge between two pages, in a row taller than the paper, is printed whole in the first one. Half of it was in each.
- RustyWriter: a header and a footer that take the whole page no longer go over the text. As in LibreOffice, the text keeps a line on each page and what does not fit of them is cut. A picture as tall as the page stays under the text.
- RustyWriter: the text boxes of a header or footer grow with their text, and those that do not fit under it go up, as in LibreOffice, instead of being cut by the edge of the paper. The same with what the text goes round.
- RustyImpress and RustyDraw: the dots, dashes or lines that fill the tabs of an ODP or ODG are drawn. They were kept in the file but not seen.
- RustyCalc: an XLS says which of its comments are always shown, and whether they are printed at the end. They were all hidden, and never printed.
- RustyCalc: the text that comes out of a shape is printed whole, also after the last row with something and in the next page. It was cut.
- RustyCalc: a letter at the edge between two pages, in a cell wider than the paper or in a text that goes on over the next cells, is printed whole in the first one. Half of it was in each.

### Added
- RustyCalc: the comments that are always shown can be printed in their place, beside their cell (Print Titles and Gridlines, in the Format menu). An XLSX, XLSB or XLS that asks for it, and an ODS with comments in view, are printed so, as LibreOffice does.

## [0.14.7-beta] - 2026-12-31

### Fixed
- RustyCalc: a workbook with a formula that gives a carriage return, as `=A1&CHAR(13)&CHAR(10)&B1`, is saved. It was refused, with a message that the check of a cell had failed. The same happened with some texts brought from an XML file.
- RustyImpress and RustyDraw: the percentage of the zoom is that of the real size, as in PowerPoint and in RustyWriter: 100 % is no longer whatever fits in the window, which has its own order. It stays when the window changes its size. The first time, they open fitted to the window.
- In Markdown, a note written after a block of HTML stays a note when the file is saved: the empty line between them was lost, and the note became part of the HTML.
- RustyWriter: in an ODT, a section that begins in the middle of a page keeps its own headers and footers, and its different first page. When it was opened again it had those of the section before. Saving says that other programs show those.
- RustyWriter: a phonetic guide over a citation, a merge field or another field is kept in ODT. It was lost without a word; one over only a part of the field, which ODT cannot have, is lost still, and it is said when saving. Saving as RTF says that it does not keep those over more than text.
- PDF: scanned pages in JBIG2 coded as fax (MMR) are shown. Any with more than a few dozen rows was taken for one that asks for too much work, and left out. One that is cut before its picture is told, instead of being a white page
- Charts: category names so long that they took half of the height go in several lines or, if their words do not fit, are cut before. The bars were flattened. Those that were seen well are as they were.
- RustyCalc: Text to Columns proposes the separator that the texts have when the first one is a title, and also the bar (`|`). The comma of decimal numbers is not taken for one.
- RustyWriter: in an exported PDF form, a field with nothing in it is wide enough for a name, and a list for its longest item, if there is room. They were as narrow as the hint they had, and what was typed was cut. They no longer go out of the cell of a table or into the margin.
- RustyWriter: an ODT, FODT or RTF with form fields exported to PDF just after opening it makes a form that can be filled in, as a DOCX did. The option was not there, and the fields went as plain text.
- `--convert` and `--pdf` make a form that can be filled in from a text with form fields, as Export as PDF does. The fields went as plain text.
- A workbook cut short before its first sheet, or a presentation before its first slide, says that there is not enough in it to be shown. It opened blank, as if there had been nothing. The file was not written over then either.
- The light and dark themes are easier to read: the text in grey is darker (or lighter in the dark theme), the main buttons of the dark theme are a deeper blue under their white letters, and the edges of the fields and the scroll bars stand out from what is around them.
- Screen readers: buttons that show only a sign (those of finding and replacing, printing, reading, the groups and filters of a sheet, the crosses of the panels) are told by their name, and also the empty cells of the data of a chart, the index and shortcut lists and the search boxes that had none.
- F6 also goes to the panels beside the document (styles, navigator, changes, objects, watched cells, mail merge): the arrows go through what they have, Enter presses it, Page Up and Page Down move a long list and Esc goes back to the document.
- User guide: numbering the pages, a letterhead only on the first page, the logo on every slide and the notes for the speaker now say the steps that do it. Followed as they were, the number went into the text, the letterhead to every page but the first, the logo to a single layout, and the notes were hidden. The list of figures and splitting names say where to put the cursor and to leave empty columns first.
- RustyWriter: the box of the styles says the name of the style of a list as soon as it is made. It said `ListParagraph`, its key in the file. The styles of code, lines and captions that come from Markdown and web pages, and the usual ones of envelopes and alphabetical indexes, have their name in every language.
- RustyWriter: "Added to each line" in the line spacing of the paragraph dialog puts it. It put "At least".
- RustyWriter: the watermark of an RTF is in the middle of the page in LibreOffice too. It was seen at the top, because it takes the margins of the page as those of the header.
- RustyWriter: a first page with its own header is called the same in the menu, the ribbon, the guide and its dialog. In Spanish and other languages they had two names; the command box still finds it by the other one.
- RustyWriter: Chapters of the Master Document tells the text of the master as it is read. The words of its paragraphs and of its index were run together and out of order.
- RustyWriter: in an ODT, a watermark in a page with no margin above or below stays where it was. It moved some points when the document was opened again.
- RustyCalc: when something that is not in the list of a cell is typed, the warning says the first values that it takes, unless whoever made the list wrote another message.
- RustyCalc: the list of what a column already has (Alt+Down) no longer offers its title as one more value.
- RustyCalc: undoing what made a row taller leaves its height out of the file if it was not there.
- RustyCalc: when all the rows from one on are hidden at once, one that gets something in it, like the results of an array, is still hidden when the workbook is opened again.
- RustyImpress: a video or a sound shows its play mark as soon as the file is opened, and not only once something is changed.
- RustyImpress: in an ODP, an equation alone in a list comes back to its place and with its bullet or its number. Saving says that other programs do not show the bullet.
- RustyImpress: in an ODP, the colours of a gradient that are of the theme are still of the theme when it is opened again, or saved as PPTX.
- RustyImpress: saving an ODP as PPTX says that the thumbnails of other pages that are in a slide are lost, and the footer of the slides whose master has no place for it.
- Accessibility: Find a Command tells the order that is chosen while typing and with the arrows, and so do the lists of fonts and sizes.
- Accessibility: F6 also goes into the fields of the panels beside the document and of the find bar; Esc or F6 leave them.
- Accessibility: the pin and the cross of a recent document, and a template that is seen only in part, have a name, with that of the document or the template. So do the lists and colours of the Properties panel in RustyImpress and RustyDraw.
- Accessibility: two things of the same window are no longer called the same: the Replace field and its button, the crosses of the tabs and of the panels, the two rulers, the colours of a letter and of its underline, the options of printing and the fields of a dialog in rows.
- Screen readers: the options and rows of printing, the tabs of preferences and printing, the lists of styles, fonts, templates, objects and special characters, and what opens a list to choose from are told as what they are, with the one that is chosen.
- Launcher: a recent file that is only half in view is told to screen readers too.
- PDF: a JPEG 2000 picture that is cut before its end is still shown, but opening the file says that it has less detail or other colours, instead of taking it for good.
- What the system says when a file cannot be read (it is no longer there, it is a folder, no permission) is in the language of the interface, and not in English
- Find a Command: in a saved file, "sign" gives Sign Digitally before the pencil to sign by hand.
- In Spanish, the places to fill in of a slide speak to one as the rest of the program does («Haz clic»).
- User guide: a topic about citing a book and making the bibliography.
- The page about AI agents says which texts that look like a formula can be written in a CSV, and how changes are signed when there is no name of an author.

### Added
- RustyWriter: the merge fields, the address block and the greeting line are in the menus too (Tools > Merge Fields), and not only in the ribbon.

## [0.14.6-beta] - 2026-12-30

### Fixed
- RustyWriter: a picture dragged from a header, a footer or a note to the text, or the other way, is still that picture. It was seen as one that cannot be opened, or as another one.
- RustyCalc: filling down, up or to a side several chosen ranges that share a cell, or the same one twice, no longer leaves a workbook that cannot be saved.
- RustyWriter: a paragraph that begins or ends with two page breaks, as a blank page leaves it, does not stop the document from being saved in ODT.
- RustyWriter: with tracked changes, a text that has a text box cannot be dropped inside that box. Accepting the change lost both.
- RustyWriter: a shape made in Word that is deleted with tracked changes is seen struck out until the change is accepted, as any other. It vanished, and in an ODT so did all those of what was deleted, when it was opened again.
- RustyCalc: deleting the sheet of a table leaves `#REF!` in the formulas that named it, and undoing it brings them back. They kept the name of a table that was not there.
- Choosing something else with the keyboard with the button of the mouse still down, as with select all, gives up what was being dragged. It was done to everything: changing the height of a row changed all of them.
- RustyCalc: a drag no longer goes on in another sheet or workbook when the keyboard goes to it half way: the fill, the moved range or the new width ended up there.
- RustyCalc: Escape with the button of the mouse still down leaves everything as it was when what is dragged is a range, the fill, the width of a column, the height of a row, the tab of a sheet, the bar of a split window, a page break, a box around objects, a timeline or a control. It was dropped all the same on letting the button go.
- RustyWriter: a note put with the cursor inside a citation goes after it. It was lost when the citations were updated, or in an ODT.
- RustyWriter: a field that is locked (Ctrl+F11 in Word) stays locked, and with its format, in ODT and RTF. LibreOffice changed the date of a letter to that of today.
- RustyCalc: a note of more than 4,000 characters is no longer cut when it is changed.
- RustyWriter: with one of its windows open (Page, Table, Section, Drop cap…), the keys and the buttons behind it wait until it is closed.
- RustyWriter: letting go of a picture, a shape or a table after moving, sizing or turning it no longer takes the view to where the cursor is.
- RustyWriter: a picture or a shape that the text goes round, moved below the last line that fits in the page, stays where it is left. It went back up.
- RustyWriter: Escape also gives up the drag of the border of a table column and of the selected text.
- RustyWriter: a heading in a cell covered by one merged from above takes no number, as in Word: the ones after it changed when an ODT was opened again.
- RustyWriter: in an ODT, borders of the page that do not fit in its margins leave the text where it was, instead of taking it to one page more.
- RustyWriter: in an ODT, a page or column break that begins the text does not make an empty paragraph before it, with its own line number.
- RustyWriter: in an ODT, a drop cap in the first entry of an index is still one when it is opened again.
- RustyWriter: a picture, an object, an equation or a field put with the cursor after the letter of a drop cap goes with the text. It was in the frame of the letter, where it is not seen.
- RustyWriter: in an ODT, a page break inserted with tracked changes before several paragraphs that are all deleted is still there when it is opened again.
- RustyWriter: the lines of the endnotes are not numbered in the margin, as in Word: only those of the text.
- RustyWriter: the numbers of the lines of a section that begins in the middle of a page are those of that section. It had none, or went on with those of the section before it.
- RustyWriter: putting paragraphs in a named section takes along the drop cap of the first one. It was left outside, as a paragraph of its own. A table or an index no longer goes in between a drop cap and the rest of its text.
- RustyWriter: in an ODT, a page break followed by a column break keeps the page left empty; a section in the same page with paper of another size begins a new one, as is seen; and an index whose title is in a list, or has a drop cap, stays in its page and keeps it.
- RustyWriter: in an ODT, a first page with its own empty header does not push the text of the other pages, which have none.
- RustyWriter: in an ODT, the letters of a list whose text is in capitals, or in small capitals, are so too when it is opened again.
- RustyWriter: a drop cap no longer takes the colour, font or bold of a style given only to its paragraph when it goes to ODT.
- RustyWriter: saving as ODT no longer says that the vertical alignment of the page and the borders of only some pages are lost: they are kept, and it says that other programs do not show them.
- RustyWriter: saving as DOCX or RTF says that the letters of an ODT with a border on some sides only get a box.
- RustyWriter: an index that is locked stays locked in ODT and RTF.
- RustyWriter: in an ODT, a page or column break in the middle of a paragraph no longer makes two of it when it is opened again.
- RustyWriter: opening an ODT with letters that have a border on some sides only says that in DOCX and RTF it becomes a box.
- RustyWriter: in an ODT, sections of a single column keep the space for when they have more also when each has its own.
- RustyCalc: the button of a group of rows or columns that a file brings hidden, without saying that it is folded, opens it with one click instead of two.
- RustyCalc: a range dragged beyond the edge of the window is left where it was being shown, not some rows further.
- RustyCalc: a folded group of columns is saved as folded, and one click on its button opens it. The button had to be pressed twice after opening the file.
- RustyCalc: a hidden row that is shown by giving it a height, dragging its border or in its dialog, is counted again by the subtotals that leave out the hidden ones.
- RustyCalc: how a sheet is seen, by pages or not, is saved also when nothing else in it has changed.
- RustyCalc: undoing a number format also undoes it in the axes of a chart, when its cells were empty, and in the numbers it keeps of them, which are the ones other programs show. In a scatter chart, words across are counted again after undoing numbers written over them, and an empty cell among numbers no longer keeps its old one.
- RustyCalc: the notes of an XLS come with their letters.
- RustyCalc: the notes of an ODS keep the letters that all of the note has, and when it was written. Changing a few words of a note leaves the rest with its letters.
- RustyImpress and RustyDraw: a connector dragged on its own goes with the mouse, and lets go of the shapes that stay, as in PowerPoint. It went back to its place.
- RustyImpress and RustyDraw: Escape also gives up the drag of a guide, of one of the shapes of a group (it left the group, and the shape moved), of the size, turn or slant of several, and of the other handles.
- RustyImpress: in an ODP, a title from right to left whose master aligns it on the left is still on the left.
- RustyImpress: a field with the title of the slide follows it while it is typed.
- RustyImpress: an ODP keeps the paragraph margins that go out of the text box, and the font of the numbers of a list from a PPTX.
- RustyImpress: saving as ODP says that other programs do not show the coloured outline of letters; saving as PPTX, that they do not show slanted pictures; and opening an ODP, that some slanted shapes are upright.
- RustyImpress and RustyDraw: a line or a connector with no words yet keeps the letter format given to it in ODP and ODG.
- RustyDraw: what is written beside the length of a dimension line, or instead of it, is seen and is kept in ODG.
- The format brush paints what is chosen next, not what was chosen when a bar at the side, the border of a column or a shape is dragged on the way there.
- Escape while choosing text with the format brush puts the brush away without painting, also with Shift held.
- On Linux, the library that talks to the screen readers (zbus and zvariant) is up to date: another program of the same session could close that connection or use up memory (RUSTSEC-2026-0740 and RUSTSEC-2026-0741).
- Dialogs refuse decimals where only whole numbers are kept, instead of rounding them without saying so: copies, lines of a drop cap, first page of a sheet, seconds between passes of a show, percentages of charts and others.

## [0.14.5-beta] - 2026-12-30

### Fixed
- RustyCalc: in an ODS, a merged range with a line around it keeps its right side and its bottom, also in LibreOffice. Only what its first cell said was left, as in most of the files that come from Excel.
- RustyCalc: in an ODS, a scatter or bubble chart whose column of X values, or of sizes, is deleted keeps them. The points were put at 1, 2, 3…
- RustyCalc: accepting Standard filter, Row height, Column width, Table design or Validation as they open changes nothing. The filter hid the rows with something in the column of the cursor, and the sizes were made all the same.
- RustyWriter: with several paragraphs chosen, what is changed in Paragraph is all that changes. One border, one tab stop or the left indent took the others of each paragraph with it; so did the border buttons of the ribbon and the tab stops of the ruler.
- RustyWriter: Cell margins and Cell size change only what was typed in them. With several cells, one margin gave them all four, and the width gave all the rows the same height.
- RustyCalc: in Format cells, another line or another colour is for the borders that there are. With several cells chosen, those without a border got one, and changing the colour also changed the line.
- RustyWriter, RustyImpress and RustyDraw: making letters transparent, or outlining them in the slides, leaves each one its colour. They all took that of the first.
- RustyImpress: moving, inserting, duplicating or deleting slides changes at once the number of each slide, and how many there are, in the panel, in the PDF, when printing and in the text that is saved for other programs. The slides that had not been edited kept the old ones.
- RustyWriter: in an ODT, a page break inside a table cell, or before a mark of an index, stays where it was when it is opened again. The table, or what came next, went lower.
- RustyWriter: a drop cap keeps its height and goes with its paragraph when a list, a style or more space is put over several paragraphs, and an ODT keeps the size given to it.
- RustyWriter: a column break in a text with a single column begins a page in what is saved as ODT, also in LibreOffice, and does nothing in an ODT that has one, as there.
- RustyWriter: a drop cap is as tall as the lines beside it, whatever the size of the mark at the end of the paragraph. In an ODT, which does not keep that size, it was another when opened again.
- RustyWriter: in an ODT, a text of one column keeps the space that is set for when it has more.
- RustyWriter: a column wider than what fits in the page says how much of it is seen, and the shadow of a paragraph with no borders puts them, as it is drawn around them.
- RustyWriter and RustyImpress: accepting Image map with a polygon still open closes it and asks where it leads, instead of leaving it out.
- RustyWriter: an ODT keeps which parts of its style a table wears (header row, total row, banded columns…), that the numbers of the lines have no distance of their own, and how far from the edge a header or a footer that is still empty will be.
- RustyWriter: what is typed, or a field that is inserted, beside or in place of a picture that hangs below its line is not as low as the picture. It happened next to any picture of an ODT written by LibreOffice.
- RustyWriter: in an ODT, a first page with its own header and footer, still empty, goes on being so in a document that had none.
- RustyWriter: in an ODT, a paragraph with only the number of a note keeps the size of that number.
- RustyWriter: in an ODT with sections, a list put over several of them does not skip a number where one ends.
- RustyWriter: a list put over all the text does not count the letters of a WordArt, which show no number.
- RustyWriter: in an ODT, LibreOffice shows the number of a heading that was put in a list. It left it without one, and the next ones with another.
- RustyWriter: an order that leaves everything as it was is no longer a step to undo.
- RustyWriter: an ODT keeps the line over the footnotes when there are none yet, and a digit or a percent sign beside the number of a list.
- RustyCalc: the empty cells that a file says one by one go on taking the style of their column or row after inserting, deleting or moving rows and columns.
- RustyCalc: `KURT` and `SKEW` of a range without numbers give `#DIV/0!`, as Excel and LibreOffice do, and not `#NUM!`.
- RustyCalc: a text that wraps in a hidden column no longer makes its row very tall when the workbook is opened.
- RustyCalc: Lists to fill in says when there are more, or longer, than are kept. The rest was left out.
- RustyCalc: an ODS keeps the icons that go from the lowest value, and the distances and the pages of a header that is still empty.
- RustyCalc: opening a CSV with a separator of your own, or changing it when saving, uses the one in the field; more than one character, or none, is refused, and so is a first row that is not a number.
- RustyCalc: unmerging cells, or merging each row, makes the rows as tall as their text needs. It was cut until the workbook was opened again.
- RustyCalc: a style given to a whole column or row also reaches the empty cells that an ODS says one by one. They lost it when the workbook was opened again.
- RustyCalc: the decimals of a number format that are not a number are refused, instead of being taken for zero, and a validation formula that is a name such as `nan` is not taken for a number.
- RustyImpress: in an ODP, the footer, the date or the number of one slide keep the shape they are changed to. They were a box again.
- RustyImpress and RustyDraw: ODP and ODG keep the letter and paragraph format given to a shape or a text box with no words yet, and the names of the sets of colours and fonts of the design. In ODG, its two fonts too.
- RustyImpress: in an ODP, a letter by letter effect that just appears keeps its delay between letters. It came back as none.
- RustyImpress and RustyDraw: slanting several shapes slants those that can and says why the others cannot. One picture among them stopped all.
- RustyImpress and RustyDraw: with several shapes chosen, taking the bullet colour off the text's gives each one the colour of its own letters, and picking "Solid colour" again no longer paints them all like the first.
- RustyImpress and RustyDraw: a blend asked for with 1.5 steps is refused, instead of making 2.
- RustyImpress and RustyDraw: ODP and ODG keep a block of text centred across, the paragraph format of an empty placeholder, the font of the notes and the number of the first page.
- RustyImpress: "Expand slide" makes the letters of a long title as small as it takes. They went out of the slide until the presentation was opened again.
- RustyImpress and RustyDraw: the text of a line stays in its middle after aligning it and saving in ODP or ODG.
- RustyImpress: in an ODP, the lines of a subtitle that are moved to a deeper level do not get bullets, which were gone when it was opened again.
- RustyImpress and RustyDraw: a Fontwork that only has a field, such as the date, keeps its colours in ODP and ODG. It turned black.
- Transparencies with decimals are kept in ODS, ODP and ODG, also in charts. They were rounded to the whole percent.
- Links to files are shown with their spaces when they are edited, and not with `%20`. Where they lead does not change.
- All programs: Special characters no longer offers the two codes that no file can hold, U+FFFE and U+FFFF. They were lost when saving.

## [0.14.4-beta] - 2026-12-30

### Fixed
- RustyCalc: a column wider than the paper, or a row taller than it, goes on in the next pages when printing and in the PDF. What did not fit in the first one was lost. Fitting the sheet in a number of pages counts them.
- RustyCalc: titles that take the whole page are no longer repeated in the ones after it, where they left the rows that came next out of the paper.
- RustyWriter: a table row of an exact height taller than the page goes on in the next one. The rest of its text was lost.
- PDF: text in Hindi, Thai and other scripts of India and south-east Asia, or with accents that are added to a letter, is copied and found as it was written. Vowels and marks were missing or were others.
- Numbers written with Arabic or Persian digits are read from left to right. They came out backwards, `321` for `123`, on the screen and on paper.
- RustyImpress: typing a letter in a list of a dialog with nothing chosen no longer closes the program.
- RustyCalc: a shape turned about a quarter is, when the workbook is opened again, as it was on the screen after changing the widths or heights of its cells or putting rows before it, in XLSX and ODS. It came back wider, or shorter.
- RustyWriter: in an ODT, two page breaks in a row, or one where a page begins, leave their empty page; one of them was lost. A paragraph with only a page break takes no more room than on the screen: under a full page it made another one, and with a mark after it, a line in the next page.
- RustyWriter: the number of the page written in the text is that of the page where it is seen. In a paragraph, a table row, a footnote, a frame or a text box that went to the next page, whole or in part, it was that of the page before, and in repeated table headings always that of the first one.
- RustyCalc: undoing an order that changed nothing, such as filling a series of one cell, leaves no column wider, and what comes after it is undone whole.
- RustyCalc: a header or footer longer than the paper is wide goes on in more lines, and all its lines are printed. It went out by both sides, and only six lines were.
- RustyImpress: a long header or footer of the notes pages and handouts goes on in more lines, beside the date and the number of the page. It was written over them and went out of the paper.
- RustyCalc: opening an XLS written by LibreOffice keeps its titles to repeat and its several print areas, and any XLS whether the letters of the columns and the numbers of the rows are printed.
- RustyWriter: a `STYLEREF` field in the text shows the heading it is under. It showed the first one of its page.
- RustyWriter: the table of contents and the references to a page say the right one for a heading that begins with a page break. They said the page before.
- RustyWriter: in an ODT, a section break that goes on in the same page is still one when RustyWriter opens it again. The borders and the space of what was before and after it were joined.
- RustyWriter: in an ODT, different headers for odd and even pages go on being so when there are none yet, or only that of the even pages. Asking for them no longer puts empty headers where there are none, which took an envelope to two pages.
- RustyWriter: a list put over cells that were merged downwards, or over a paragraph with a drop cap, counts only what is seen. It went over a number.
- RustyWriter: typing in a shape with a numbered list does not change its numbers.
- RustyWriter: in an ODT, a list that goes on at its second level keeps its numbers, an underlined tab goes on being underlined, and a page or column break at the end of a paragraph keeps its line.
- RustyWriter: in an ODT, the first pages without header or footer do not get an empty one, and the margin under a tall header is the same when it is opened again.
- RustyWriter: the field that says how many pages a section has (`SECTIONPAGES`) says those of its section, in the text, in headers and footers, on the screen, in the PDF and in what is saved. It said those of the whole document. In an ODT, which does not have it, and in an RTF, each section gets its own number, although they share the header.
- RustyWriter: saving a DOCX brings up to date the title and the file name written in a paragraph that also has a locked field. All of them stayed as they were.
- RustyWriter: the frames of an ODT that are as wide as their text, as those LibreOffice makes from the headers of a DOCX, have a letter in each line no longer.
- RustyWriter: opening a DOC keeps the numbers of the lines and the columns of different widths.
- RustyWriter: a footnote with something taller than the page is seen from its beginning, and not from its end.
- RustyWriter and RustyImpress: a row grows until the turned text of its cells fits, instead of writing it over the next cell.
- RustyWriter: a footnote in the heading of a table that is repeated in each page is at the foot of the first one only.
- RustyCalc: something over the cells that begins or ends in a column that was made narrower, or below the last row in use, has the same place and size in an ODS.
- RustyCalc: a turned shape or picture over hidden rows or columns goes on hidden with them in an ODS, and is what it was when they are shown again. Hiding rows, or a filter, left it in sight once the file was opened again.
- RustyCalc: the row of the names of a new table grows when their letters are large.
- RustyCalc: a chart whose names were in a deleted column keeps them in an ODS, and so do the sizes of its bubbles when they are typed values. A shape over hidden rows stays in its place, and one that ends where a cell begins does not reach it.
- RustyCalc: printed at a small scale, the first column of a page no longer leaves its text in the PDF of the page before, where it was found and copied twice.
- Charts whose letters have no size of their own look the same in ODT, ODS and ODP: in a small chart they were larger, and some names and series were not seen.
- RustyImpress: the footer, the date or the number of one slide with letters, size, colour, alignment or level of its own keeps them in an ODP. They became those of the master.
- RustyImpress: the date and the number of the slides stay in their place in an ODP. They moved 7 points towards the edge.
- RustyImpress: mirroring the title or another text that is in the place of its layout does it. Nothing happened.
- RustyImpress: after changing the layout of a slide, putting it back as it was, joining several texts or changing the outline of a shape, the text that was made smaller to fit does so again. It went out of its box, or changed its size when the file was opened.
- RustyImpress: a title with a field that says the title of the slide does not grow each time the presentation is opened.
- RustyImpress and RustyDraw: a text upside down, a title with another outline and one read from right to left, the points of a subtitle, and light letters over a dark background of one slide alone are the same in an ODP. A line without paint is no longer seen in one.
- A space after an emoji is as wide as the others.

### Changed
- RustyWriter: typing in columns that end at the same height, or in a section that begins in the middle of a page, only lays out the pages that change, as in the rest of the text. Each key laid out the whole document.

## [0.14.3-beta] - 2026-12-30

### Fixed
- RustyWriter: a drawing canvas of Word is saved in an ODT with all its shapes, texts and pictures. It was left empty without a word.
- RustyWriter: a freeform shape made in Word keeps its line when it is cut and pasted, or when the changes beside it are accepted or rejected. Its first point was deleted, and the shape could not be drawn any more.
- RustyCalc: opening a CSV reads as numbers those with many decimals, as `0.3333333333333333`, and those in powers of ten, as `1.5E+10` or `2e-07`, that other programs and RustyCalc itself write. They were left as text, and a sum passed over them. `12E4`, with neither a decimal mark nor a sign, is still a text.
- RustyCalc: the validations that Excel keeps apart, as those with a list in another sheet, are there: their list is shown and what is typed is checked. They were not read, so another one could be set over them, and they stayed behind when their cells were cut or copied.
- RustyCalc: opening an XLS or XLSB keeps what its automatic filters let through; before, the rows stayed hidden by a filter with no criteria. Criteria that have no translation are told. From an XLS also come the colour of the tab, the number of the first page and the order of the pages.
- RustyCalc: opening an ODS completes the functions that OpenDocument lets one write with fewer arguments than Excel takes, such as `ROUND(2.5)`, `IF(A1>0)`, `NORMDIST(1;0;1)` or `POISSON(1;2)`. The cell showed its formula instead of a number, and it went incomplete to an XLSX. `CHISQDIST` and `CHISQINV` get the names they have in Excel.
- RustyCalc: `CRITBINOM` and `BINOM.INV` gave one success too many when the probability was reached exactly.
- RustyCalc: a formula that reads the cells of an array that is not calculated here, as that of `GROUPBY`, has no value either when its data change. It took them as empty, and a sum gave 0.
- RustyCalc: a shape linked to a cell shows what the cell says now, on the screen, on paper and in the file. It went on showing what it said when Excel saved the workbook. What is typed in one of them stays: Excel put the text of the cell back.
- RustyCalc: deleting rows with sparklines or notes leaves nothing of them in the XLSX. What was left could not be read by Excel.
- RustyCalc: changing a cell that gives its label to a point of a chart saves an XLSX that Excel can read.
- RustyWriter: the signs that Word inserts from the Symbol and Wingdings fonts are the ones that they are: the micro of 10 μm was read as an m, and replacing the m took it away. LibreOffice shows those of Wingdings in an ODT too.
- All the colours that DrawingML calls by their name are read: more than half of them were black. Also the complementary one, and grey as bright as the colour that it comes from.
- RustyImpress: a slide that is duplicated, pasted or brought from another presentation keeps what is drawn in its notes: pictures, shapes and links. Only the text came.
- RustyImpress: the sections of a PowerPoint presentation that have no slides stay when it is saved. Adding, moving or deleting any slide deleted them.
- RustyImpress: a button that starts a custom show of a PowerPoint presentation still starts the same one after any change in the settings of the slide show. They were numbered again, and it could start another one or none.
- RustyWriter: a paragraph with a border in an ODT stays where it is each time that the document is saved. What the border and its padding take was added to its margins again and again.
- RustyWriter: colours, highlighting, borders and heights that a paragraph or some words take away from their style (`transparent`, "none", position 0) are gone in ODT, RTF and DOCX, on the screen and in the file. Those of the style came back.
- RustyWriter: the margins of an ODT given all at once (`fo:margin`) or as a part of those of the parent style are read. They were taken as none.
- RustyWriter: the lengths of a DOCX that say their unit, as those of the strict format do, are read: `18pt` or `2.5cm`. They were ignored.
- RustyWriter: highlighting is seen over shading, and taking it away shows the shading below.
- RustyWriter: a paragraph of an ODT with the style of a heading that is not a heading is not one in the outline either.
- RustyWriter: in an ODT, a list level without text has no number, one whose first line goes forward does not become a hanging one, and the bullets of Wingdings are their drawing and not a dot. The mark of a level keeps all its look in RTF.
- RustyWriter: in RTF, a line height of exactly 50 points, the borders of the page measured from the edge of the paper, the line between paragraphs, the shadow of a border, how letters of several sizes are aligned, and the list levels that do not start again or only use figures are kept.
- RustyWriter and RustyImpress: languages with a script or a variant, such as `sr-Latn-RS` or `ca-ES-valencia`, are whole in ODT, ODP and RTF.
- RustyWriter: an ODT keeps the paragraphs that do not join their border with the next one.
- RustyWriter: paragraphs, cells and tables that go from right to left say so in HTML and EPUB, with their text on its own side, and are read from a web page. They went from left to right, and those aligned to the left went to the right.
- RustyWriter: a text box of a DOCX that reads upwards is in its place when LibreOffice opens the ODT.
- RustyWriter: the separators of the notes of a DOCX that are texts or lines of its own are kept in an ODT and come back. They became the usual line without a word.
- RustyWriter: an index entry in bold or italics, with a range or a text instead of the page, keeps it in an ODT.
- RustyWriter: saving a DOCX as ODT says when building blocks (AutoText), reactions to comments, moved text, XML and smart tags, ink, the macros and status texts of old form fields, or the frames and strikes of equations are not kept or are only seen here.
- RustyWriter: saving as RTF says what stays behind in an RTF, and not what an ODT would keep: letter effects, cell diagonals, hidden rows, the paper tray, picture bullets, replies to comments and others.
- RustyWriter: typing in a field that takes its value from the data of the document says that it no longer does.
- RustyWriter: saving as EPUB says that headers, footers, comments and hidden sections do not go.
- RustyWriter: opening an ODT says that fields that run a macro, DDE fields, frames with a web page, and videos are not kept.
- RustyWriter: the white letters that the shapes of Word have by their style go on being white in an ODT. They became black.
- RustyWriter: a DOCX with a content control at the beginning of a paragraph, before a space, can be saved as ODT. It was refused.
- RustyWriter: a horizontal line of Word has its width in an ODT. It was so narrow that it was not seen.
- RustyWriter: a check box of Word with signs of its own keeps them in an ODT and back.
- RustyWriter: saving a DOCX as ODT says when ActiveX controls, online videos, the parts of a master document, or the content controls around pictures, rows and cells do not get there. It was not said.
- RustyCalc: the long date of the system is written as in the language of the program: `Friday, March 15, 2024` in English, and not `Friday, 15 de March de 2024`.
- RustyCalc: the widths of the columns are those of the letter of the workbook: Times New Roman 12, Arial 12 or Verdana 10 have wider digits than Calibri 11, and with them the columns came out narrower on screen, on paper, and between XLSX, XLS and ODS.
- RustyCalc: charts keep in an ODS the base of a logarithmic scale, which texts of the categories are seen and how they are placed, the times of the standard deviation and the ends of the error bars, and how bubbles are measured.
- RustyCalc: in an ODS, the cells that a conditional format highlights keep their letter, size and bold in LibreOffice. They took those of the default style.
- RustyCalc: a chart made by a program that does not write its values in it keeps in an ODS the slices set apart, and the colours and labels of single points.
- RustyCalc: a text such as `_x0041_` in an XLS or XLSB is no longer read as the letter it would stand for.
- RustyCalc: opening an ODS keeps `0.##` in the number formats of older files, which got the decimals that are zeros, a page margin given for the four sides at once, and a letter size given as a percentage of that of the parent style.
- RustyCalc: a conditional format that takes away the bold, italics, underline or strikethrough of a cell does so on screen, and keeps it in an ODS. The rules of dates have in an XLSX saved from an ODS the formula that other programs read.
- RustyCalc: validation lists whose values have commas or quotation marks go from an ODS to an XLSX and back whole. Saving as XLSX cuts the messages of validations at the length Excel takes, and says it.
- RustyCalc: threaded comments that are copied or cut to another sheet keep their mentions and the accounts of who wrote them, and an ODS keeps the mentions.
- RustyCalc: a link that is cut to another place keeps the text it shows.
- RustyCalc: saving an XLSX as ODS says that its custom XML data do not go; opening an ODS, that dimension lines have no measurement and that ranges with filter buttons lose the database or the criteria they came from.
- RustyCalc: the copy of a sheet called as a column could be, such as `Jan`, has its own print area and titles. In a workbook of Excel they were of the other sheet, so the copy printed all of it.
- RustyCalc: the filters that each person has in a shared workbook, and the cells of an XML map, follow their rows and columns.
- RustyCalc: saving as ODS says that the queries and connections, what is drawn on a chart, the background picture of a sheet, the sheet views of each person and the XML maps do not go.
- RustyCalc: a table that is changed, as when a header is renamed, keeps how it was sorted; and filtering a list or a table leaves without a button the columns that did not show it.
- RustyCalc: the text of a shape linked to a cell, the ranges to consolidate, the parameters of a query and the sparklines follow the cells that they name when rows, columns or cells are moved, or a sheet gets another name. They went on naming the old place. The sparklines and the linked shapes of a copied sheet show the cells of the copy.
- RustyCalc: cutting the source of a pivot table, or cells named in a calculated column of a table, is followed by them also when no formula uses those cells.
- RustyCalc: a conditional format or a validation that is cut to another sheet goes on looking at the cells that were not cut. It looked at those of the new sheet.
- RustyCalc: opening a flat ODS (`.fods`), or one that has lost its pictures, says when the one that fills a shape is not kept. It became a colour without a word.
- Charts: the number format of the percentages in the labels, as `0.0%`, goes to LibreOffice in an ODF file and comes from it.
- RustyImpress and RustyDraw: the thinnest line of an ODP or ODG (a width of 0) is the thinnest one. It was drawn, and saved, as one of 0.75 points.
- RustyImpress and RustyDraw: in an ODP or ODG, letters measured in centimetres, inches or as a part of those of their style have their size, and paragraphs their margins when they are given all at once or as a part.
- RustyImpress and RustyDraw: the dashes of a line, what fills a tab and what its decimals are aligned at are kept in an ODP or ODG as they were.
- RustyImpress and RustyDraw: letters without a shadow, not raised, struck through once, or with the usual line height, over a style that says the opposite, stay so in ODP and ODG.
- RustyImpress: the text of a shape that is upside down is turned over, as in LibreOffice and in RustyWriter.
- RustyImpress and RustyDraw: a tab without a stop of its own goes as far as in LibreOffice in an ODP or ODG (1.25 cm, or what the file says), and a PPTX saved as ODP keeps the distance that it had. It always went one inch.
- RustyImpress and RustyDraw: vertical text in columns from right to left (`eaVert`, `tb-rl`) stays on its side of the shape in ODP and ODG. What was on the right went to the left, and the other way round.
- RustyImpress and RustyDraw: what some letters of an ODP or ODG say of their underline or strike, as only its colour, leaves the rest as in their style.
- RustyImpress: saving a PPTX as ODP keeps its empty sections, the colours of its guides and of the pointer, whether the controls of the media are shown, and the links that act when the pointer goes over, with their tooltip.
- RustyImpress: saving a PPTX as ODP says that the tags and data of add-ins, the custom XML data, the sounds of links that act when the pointer goes over, and the guides of a single slide, master or layout are lost.
- RustyImpress: opening an ODP says that frames with a web page, extruded shapes, and what runs a macro, hides or moves when it is clicked are not kept.
- RustyImpress: a button of a slide master that leads to a slide keeps its link when both come from another presentation.
- RustyImpress: it says when a link of the slides or shapes that are pasted or brought led to a slide that did not come. The link disappeared without a word.
- RustyImpress and RustyDraw: shapes pasted in another window come also when an add-in had put its labels on them, and so do a zoom, ink, a 3D model or a picture with an artistic effect, as pictures. They were left out without a word. Of those that cannot come, such as SmartArt, it is said.
- RustyImpress: it says when a new design takes away the pictures, texts or drawings of the slide master there was.
- RustyImpress and RustyDraw: saving as PPTX says that other programs see dimension lines as arrows without a figure.
- RustyImpress: a link to a custom show does not start another one with the same number when its slide or its shape is pasted or brought in another presentation: it is taken away, and it says so.
- RustyImpress: the guides of a PowerPoint presentation keep their colour when one is moved, added or deleted, and when the size of the slides changes.
- RustyImpress: saving a PPTX as ODP says that the ActiveX controls of the slides are lost.
- RustyImpress: saving a PPTX as ODP says that ink and 3D models become pictures, and that what is drawn on the notes and handout masters is lost.
- Converting a workbook to CSV from the command line says what a CSV does not keep, as saving it does.
- Windows: the first document after installing opens without waiting for all the fonts of the system to be read, which took seconds. It waits only for those it uses, and the rest are read meanwhile.
- AI agents can add text, tables, pictures and charts at the end of a document that has notes, a header or a footer without saying after which paragraph. It was refused.
- Equations: in an ODT, the lines of Word aligned at a sign no longer have an ∧ and a question mark in LibreOffice, and what goes between the parts of a parenthesis is kept. It became a vertical line. An & of LibreOffice is its ∧.

## [0.14.2-beta] - 2026-12-29

### Added
- A new version can be installed from RustyOffice itself: one button downloads it and checks it, and your documents stay open meanwhile. On Linux (the AppImage, or the `.tar.gz` with its `install.sh`) and on macOS it takes the place of the old one; on Windows its installer starts when you close the program, after asking about anything not saved. It is only offered for versions signed by the project, and never for an older one. This version is the first that can do it, so the next one is the first that is installed this way.
- Whoever opens documents without going through the launcher sees a small sign in the status bar when there is a new version. It never appears while you write nor in a slide show.
- RustyOffice can look for new versions once a week, if you say so: the launcher asks the first time, and without a yes nothing is asked of anybody. It only asks GitHub which versions there are, and sends nothing of yours. It says what is new in the one it finds, and when it corrects lost data or wrong results. In Preferences it is turned on and off, and Help > Check for Updates does it at any time. Installed with a package of the system, nothing is asked, and it says the command that installs the new one.

### Fixed
- RustyCalc: a shape filled with a picture is seen and printed with it, and keeps it when an ODS is saved, in tiles, stretched or once, and also from ODS to XLSX and back. It became a plain colour in an ODS, and in an XLSX it was not seen.
- RustyCalc: the scenarios of an ODS keep the colour of their border, what is copied with them and which one is active when it is saved.
- RustyCalc: saving an ODS as XLSX says when a form list has its own lines, which are empty in Excel. It was not said.
- RustyWriter: the form controls of LibreOffice Writer in an ODT (buttons, check boxes, options, lists, fields for text, numbers, dates or passwords, also in a group or a table) are seen and printed, and go back to the file with their place, their value, their lines and their form when it is saved. They were not there, and saving deleted them. They cannot be filled in here. In a DOCX or an RTF they go as a picture, and it is said.
- RustyImpress and RustyDraw: a gradient over the gradient of a named style of LibreOffice stays when an ODP or ODG is saved. It was there in the file, but LibreOffice showed the one of the parent style, so whole backgrounds of its own templates turned grey.
- RustyImpress and RustyDraw: the picture of a page background that is seen only once, in its place and with its size, is seen so and saved so. It filled the whole page.
- RustyImpress and RustyDraw: the hatch of a page background is seen and saved with its own angle and distance. It was much denser.
- RustyImpress and RustyDraw: a circular gradient in the background of a master of an ODP or ODG has its size.
- RustyImpress: subtitle boxes of an ODP have the fill and the line that their style gives them. They were seen without either.
- RustyImpress: the automatic date of the footer of an ODP is written in the PPTX with today's date. Other programs showed nothing until it was updated.
- RustyImpress: it says that what is drawn on the notes and handout masters of an ODP is lost.
- Charts in ODF: the second and later series of a bubble chart of LibreOffice keep their places and sizes, and a wall without a line has no line.
- Charts: the lines across the names go through the points when these begin on the axis. They were between them.
- Charts: see-through lines of the grid let what is behind be seen. Over something dark they were almost white.
- Shadows: a dark shadow with a narrow soft edge is soft. It looked hard and wider.
- RustyCalc: the ranges of *Data > Define Range* of an ODS, and those of a standard or advanced filter, keep their filter, their order and their subtotals when the file is saved. They were wiped without a word.
- RustyCalc: curves, dimension lines, callouts and parts of an ellipse drawn in LibreOffice Calc are seen. They were not, and saving the ODS deleted them. The text on a line stays too.
- RustyCalc: the form controls of an ODS keep their name, their lines, their value, their format and their hint when it is saved. A list came back empty, a number or a date field became one for text, and image buttons and file fields disappeared. The text of a field is seen.
- RustyCalc: a stock chart made in LibreOffice is seen when it has empty series behind, and goes to XLSX as one. Only its axes were there.
- RustyCalc: a date of an ODS that only shows its quarter, its week or its era is not an empty cell.
- RustyCalc: the negative data bars of an ODS that say no colour of their own have that of the others, as in LibreOffice. They were red.
- RustyImpress: the hollow letters of a presentation saved as PPTX by LibreOffice are seen. They were white on white.
- RustyImpress: the line around the letters of a PowerPoint presentation is seen, with its colour and its width. White letters with a black line could not be read on a light slide.
- RustyImpress and RustyDraw: a text typed on a picture, in an ODP or an ODG of LibreOffice, is seen and stays there. It did not show, and saving the file deleted it without a word.
- RustyImpress and RustyDraw: the glue points of LibreOffice that are measured from a corner or a side of their shape are where they were put, and keep the way in which their lines leave. They went to another place, and saving moved them for LibreOffice too.
- RustyImpress and RustyDraw: a picture repeated as the fill of a shape has the size that its file says. The bricks and tiles of LibreOffice were bigger or smaller than there.
- RustyOffice: the thinnest lines of LibreOffice, those that its shapes have when just drawn, are seen in DOCX, XLSX and PPTX, with arrowheads of the size that they have there. The outlines were hardly there and the arrows were tiny.
- RustyWriter: a table of LibreOffice that goes on in another page has its line at the top there too. It began without one.
- RustyWriter: a text drawn in LibreOffice Writer lets what is behind it be seen after saving the ODT. It came back with a white background that hid it.
- RustyWriter: the text of a shape drawn in LibreOffice Writer is placed as there, without room around it, and without going to another line when its shape does not ask for it.
- RustyWriter: a frame of LibreOffice keeps its columns when the document is saved, and the colour of its border when not all its sides are the same.
- RustyWriter: a table of an ODT with a background shows it, and has it in a DOCX. Its cells stay protected and its formulas stay, also those that Word does not have, and with wide margins it is not wider than in LibreOffice.
- RustyWriter: a paragraph from right to left of an ODT is aligned to the side that it says. Left and right were swapped.
- RustyWriter: a formula among words, in an ODT saved as DOCX, stays in its line. Word showed it centred on a line of its own.
- RustyWriter: the author of an ODT field, the fixed title and subject, the next record on a condition, the placeholders for a table, a picture or a frame, and the references to the chapter of a mark are kept. They became the author of the document, plain text, or an error.
- RustyWriter: the second key of an index entry, and the ISBN, the chapter, the note and the own fields of a source of the bibliography, are still there after saving an ODT.
- RustyWriter: a shape with a text box, made in LibreOffice Writer, has its fill in an ODT, and a text drawn there has its line. Saving the document took them away.
- RustyWriter: a rectangle, an ellipse, a line or any other shape just drawn in an ODT with LibreOffice Writer is seen, with its blue fill and its line. It was not there, and saving the document wiped it for LibreOffice too.
- PDF forms: a list filled in with another program that does not say how it is drawn is shown with all its options and the chosen ones marked, also when several are chosen, which left it empty.
- RustyDraw: the layers of an ODG keep the title and the description given to them in LibreOffice.
- RustyWriter: a paragraph with a border and an indent, in an ODT of LibreOffice, stays where it is. It moved a bit to the left each time that the file was saved.
- RustyWriter: rejecting a tracked format put on plain text with LibreOffice takes it away. The change disappeared from the list and the bold, or the underline, stayed for good.
- RustyWriter: the table of contents of an ODT made with LibreOffice has its page numbers at the right, after the dots. They were just after each title.
- RustyCalc: sorting a list, or removing its duplicates, keeps what its formulas read in other sheets. `=Sheet2!B5` moved with its row and showed the data of another one, or `#REF!`.
- RustyCalc: *Replace > All* leaves the rows that a filter hides, and says how many there were. It changed them without a word.
- RustyCalc: an advanced filter copied again to the same titles leaves nothing of the copy before. With fewer rows now, the last ones of then stayed below as if they passed.
- RustyCalc: dates copied between a workbook that counts them from 1900 and one from 1904 are pasted as the same dates. They came as numbers, four years away.
- RustyCalc: a duplicated sheet has its own names for its cells, as in Excel and LibreOffice. The totals of the copy that used them went on adding up the first sheet, and the names that were only of that sheet gave `#NAME?`.
- RustyCalc: a group of columns inside another one, or beside hidden columns, is still there when the file is opened again. Being of the same width, they were saved as one.
- RustyCalc: the cells of a name typed without their sheet, as in `=LAMBDA(x;x*$B$1)`, are of the sheet that is seen, as in Excel. They did not move when a row was inserted above, and the formulas with that name read another cell.
- RustyCalc: copying a data table brings all its results. Only the first one was pasted, and the others were empty.
- RustyWriter: a damaged Word file that can be opened can be saved too. With a quote out of place in what declares its parts, it was refused, though nothing had been touched.
- RustyImpress: a slide that is cut, or copied, and pasted in its presentation keeps its links to the other slides, and a slide cut and pasted elsewhere is still where the others lead. The links disappeared without a word, also between the pages of a drawing in RustyDraw.
- RustyWriter: a form control that has not been filled in goes on so where it is copied or cut and pasted. Its hint (*Choose an option*) became the answer.
- RustyWriter: in a mail merge, the fields in the header, the footer and the notes have the data of each letter, and so does the preview. All the letters said `«Name»` there.
- RustyWriter: in a mail merge to one document or PDF, each letter has its notes. Only the first one had them.
- RustyWriter: in a mail merge to one document or PDF, the numbered lists and clauses of each copy start again. The second contract started at clause 5, while what refers to its clauses said the right numbers.
- RustyWriter: in a mail merge to one document or PDF, a cover without a header does not get the one of the letter before.
- RustyWriter: cutting several clauses and pasting them elsewhere takes along what refers to the last one, also when its paragraph mark is not selected. The reference stayed on the empty paragraph, with the old number.
- RustyCalc: sorting a list leaves the totals below it where they are. They were sorted as one more row, so a quick descending sort put the total first with `#REF!`. A list with subtotals among its rows is not sorted, and says why: they ended up adding rows of other groups, without a word.
- RustyCalc: sorting the columns of a list from left to right leaves the one with the totals of each row at the end, too.
- RustyCalc: *Remove Duplicates* keeps the totals below the list, which add up what is left. They could be taken as repeated rows, or end up adding the title too.
- RustyCalc: a row typed just below a chapter, before its `SUBTOTAL`, counts in it. Only the grand total had it.
- RustyCalc: a row or a column inserted inside a group of the outline is of that group. It stayed in sight when the group was folded, and split it in two.
- RustyWriter: a chapter cut or copied with its section break and pasted elsewhere in the same document keeps its page: a sideways sheet, its margins, its columns, its header. They were lost, and only the text went. What is around it stays as it was. With the changes tracked, and in cells, notes or another document, only the text goes.
- RustyWriter: deleting a whole section leaves the next one starting as it did. It took from the deleted one whether to start a page and whether its first page is different.
- RustyImpress: in the notes of a slide, a format asked for the letters to come goes only to those typed there. Typing fast in another place of the notes could give it to other letters, or close the program.
- RustyCalc: copying several shapes of a damaged file does not close the program. What cannot be read goes only as a picture.
- RustyCalc: a pivot table can be refreshed after inserting, deleting or moving columns in its source. It was refused, and the table went on with the old numbers.
- RustyCalc: one cell, or one row, pasted over several of a list with a filter goes only into the rows that are seen. It also wrote over the hidden ones, without a word.
- RustyCalc: with a row typed just below a list, its mean, its count, its maximum and its minimum count it too, as the sum already did. The sum had the new number and the mean beside it did not.
- RustyCalc: computing with a number written with the point of another language, which is a text here (`7.5` in Spanish), gives `#VALUE!` as in Excel and LibreOffice. The cell showed the formula instead. What a file already had is not changed.
- RustyWriter: in an ODT with a chapter deleted with the changes tracked, the next one goes on starting its page when it is opened again. It lost its page break, both accepting and rejecting the change.
- RustyWriter: moving a chapter from the navigator with the changes tracked is one more change, that can be seen and rejected. It moved without a trace.
- RustyCalc: a double click on the fill handle does not write over what comes after empty cells: it went through a total written below, with everything that was there.
- RustyCalc: typing the total or the mean of a list below it, or a row of notes after an empty one, no longer fills the cells beside it with the formulas of the list.
- RustyCalc: dragging the fill handle down a list with a filter copies, as Excel does, and only the rows that are seen count. The hidden ones were counted, so the numbers jumped. *Series* goes on with them one by one.
- RustyCalc: a sheet that is moved keeps its cursor, its scroll and its zoom. It took those of the sheet that was in its place.
- RustyWriter: an ODT with a section that starts on the same page, as a menu in columns under its title, has no empty line before it in LibreOffice. An empty line of an ODT that is there is seen here too.
- When a file cannot be opened, the reason is said in the language of the interface. Nine of them, as that the file is empty, damaged or no longer there, were always in Spanish.
- RustyWriter: a date or a time that is locked in a Word file, so that it does not change, says what it said. It showed the one of today, and was saved so as ODT.
- RustyWriter: the title, the subject and the file name that a text shows are saved as they are seen. The file kept those there were when the field was put, which is what Word shows. *Update Indexes and References* (F9) brings up to date too the date, the author and the number of pages that are saved, and the tables of contents list the fields that a heading has.
- RustyWriter and RustyImpress: a file saved with another name, or a copy, says its own name in the fields that show it. It said the name it had before until it was saved once more.
- RustyWriter: a cross-reference to a caption inside a text box follows its number at once, as the others do.
- RustyImpress: how many slides there are, the name of the slide, the file and the author, in the fields that say them, are saved as they are seen. PowerPoint shows what is saved: after adding slides it went on saying how many there had been.
- RustyImpress: a zoom to another slide, brought with its slide from another presentation, goes to its slide and not to the one here that has the same number.
- **Signing a PDF form** also says so when a field is covered by another annotation or out of the page, when another part of the form has its name, or when what says the colour of its letters is too long to be read whole.
- **Signing a field of a PDF form**: what the form requires of the signature and cannot be read is refused, instead of being left aside. An earlier signature with more locked fields than are read counts as locking them all.
- **Digital signatures**: with more than twenty, the ones that are not valid come first, and it says how many of those not shown are not valid.
- **Signing a PDF** also says so when a page is not drawn whole: too many objects, a picture or some content that cannot be read, annotations that are not understood. It was only told on opening it.
- **Mail merge**: the file of data that a document names is not looked for nor read until you have seen its whole path and said yes. A letter from somebody else could make Windows send your credentials to another computer, just by opening the panel. If it is in another computer, or its kind is not one that is opened, you are asked where the data is.
- RustyWriter: deleting, moving or cutting text takes with it the entries of the alphabetical index that it has. They stayed where the text was, so the index listed words that were no longer there or on another page, and a moved text had its entry twice. Copying a line no longer copies the entries of the next one.
- RustyWriter: a cross-reference to a note goes on showing its number after the text with the note is moved.
- RustyWriter: with the changes tracked, a cross-reference to a figure that is moved follows it to its new place, and does not take the text that is struck out.
- **Signing a PDF** says so when the file has pages, or annotations over them, beyond those that are read: a file made on purpose could keep a page that you never saw, and your signature covered it.
- OpenDocument: a small file with a chart that says to repeat its rows, in a hundred series, takes less than half the memory.
- RustyCalc: a function that does not exist and is given a range, `=IFERROR(SUMM(A1:A2),7)`, gives the same in every workbook. In one without names or filters the whole formula was `#NAME?`, and it could be something else when the file was opened again. What such a function is given is no longer looked at: `=SUMM(1/0)` is `#NAME?`.
- RustyCalc: `=SUM(A:A 3:3)`, what a column and a row share, can be typed in that order too, and is worked out in the files that have it.
- RustyCalc: pasting a whole column with a format no longer fills a million cells when that column has an empty cell with another format near the end of the sheet. After it the workbook took ten times longer to edit and to save.
- RustyCalc: `=A1:A3A2`, a range that ends in a name that nobody has defined, gives `#NAME?`, as in LibreOffice. It showed its own text.

## [0.14.1-beta] - 2026-12-28

The first beta that is published. 0.14.0-beta only has its tag: before it came out, formulas were found that kept an old result with no warning. They were in 0.13.0 as well. After changing a workbook with an earlier version, open it with this one, press Ctrl+Shift+F9 and save.

### Fixed
- RustyCalc: inserting rows or columns computes again what looks for a place in a whole column or row, `=MATCH(3,A:A,0)` or `=INDEX(A:A,3)`: it kept the result there was before. So did `SUMIF` with one cell to sum from and `FORMULATEXT`.
- RustyCalc: the formulas that read a table, `=SUM(Sales[amount])`, are computed again when the table is given another size or gets a row with Tab, and those of other sheets when its sheet is deleted.
- RustyCalc: `SHEET` and `SHEETS` are computed again when sheets are added, copied, moved or deleted.
- RustyCalc: a workbook is saved after inserting or removing rows that an array with an error goes through, when another formula reads that array; before it could be refused, or the file kept the result there was before.
- RustyCalc: when what was going to be saved does not say the same as the workbook, all its results are written again before giving up; and the copy to be recovered is made even so, if it can be opened.
- RustyCalc: inserting rows through an array whose first cell shows an error no longer says that the file is damaged and does nothing.
- RustyCalc: two references with nothing between them (`=1:1A1`) are not taken when typed, as in Excel and LibreOffice. A file that has them opens and is saved as before.
- The server for AI agents answers a message that is too long with the `id` of its request, so that who sent it knows which one failed.
- RustyCalc: a formula that fills several cells and calls a function that does not exist fills the same cells in a workbook with names or a filter, and one that reads the cells it fills is still 0 when it is opened again.
- RustyCalc: a workbook can be saved with a formula that fills several cells, calls a function that does not exist and reads another formula that has no room (`#SPILL!`).
- RustyCalc: AutoSum with a whole row selected near the end of the sheet no longer stops the program for more than a minute.
- RustyCalc: a formula that fills several cells and calls a function that RustyCalc does not have keeps, on opening the file, the values it had in all of them. When it read another formula with an error, only the first was left, and one written here as `=IFERROR(A1:A3*NOBODY(1),0)` could not be saved.
- RustyCalc: `FILTER` with an error as its condition gives that error, and not `#VALUE!`.
- RustyCalc: a workbook with thousands of sheets with threaded comments opens in a moment, instead of taking longer and longer with each one.
- RustyCalc: filling a whole column with a formula that fills several cells takes a quarter less time and memory.
- RustyCalc: a formula that fills several cells and reads a whole column (`=A:A*2`) gets longer or shorter as soon as the sheet does, and not the next time it is computed.
- RustyCalc: when saving a CSV to which sheets have been added, it is said which one is saved.
- RustyWriter, RustyImpress and RustyDraw: *Linked Charts* is in the ribbon tab of a chart. In a narrow window it was only in a menu inside another.
- RustyWriter: a drop cap in a heading numbered by its style no longer takes a number for itself, which moved those of all the headings after it.
- RustyWriter: the pictures behind paragraphs, tables and cells of an ODT are no longer lost when it is saved. They are still not shown.
- RustyImpress and RustyDraw: a change to the letters of a shape made right after another change, before the window was painted, no longer leaves the slide as it was seen before that one.
- RustyDraw: opening a PDF shows the box of a field that is still to be signed or filled in, when the field says its border or its background.
- RustyWriter: a search with the cursor in a header or a footer begins there, and not in the text of the page.

## [0.14.0-beta] - 2026-12-28

The first beta. What was planned for 1.0.0 is in; from here on, the work is on faults.

### Added
- **The suite can be used by AI agents**, with a server of the Model Context Protocol in the program itself: `rustyoffice --mcp --folder FOLDER`. An agent lists the documents of the folders given and no others, reads texts, workbooks and slides by parts, searches in them, sees any page as a picture and converts to other formats, PDF included, in a new file. It also makes documents and changes them with the same editors as the window: paragraphs, styles, tables, pictures, charts and comments; cells, formulas with their result and their errors, formats, sorting, filters and sheets; slides with their layouts and notes. In texts, what it changes is noted down as tracked changes unless it is told otherwise, always with the mark of an AI agent in the author. A call does all its orders or none, and a file is only written over if it is still the one that the agent read and nobody has it open; what there was before its first change always stays beside it, in a copy with the date that takes the place of no other. It deletes no file and writes no formula that reaches outside the workbook, nor a text in a CSV that would be taken for one. If changing a page or a Markdown in its place would lose something, it says so before and needs permission. With `--read-only` it writes nothing. There is no AI in the program, nor does it use the network. *Help > Connect an AI Agent…* gives the text for the settings of the agent, with the folders that are chosen and read-only unless told otherwise; it changes nothing in other programs. [How to connect it, what it can do and what to watch](docs/mcp.md).
- **RustyWriter and RustyCalc: writing by hand over the page or the sheet** with a pencil, a highlighter and an eraser (Insert > Draw by Hand), with their colors and widths: to sign or to point at something. Each line is a shape that LibreOffice, Word and Excel show, and it is saved in DOCX, ODT, XLSX and ODS.
- RustyImpress and RustyDraw: the slides are seen in greys or in black and white (View > Color or Grayscale), to know how they will be printed. The document does not change.
- **RustyCalc: Report Filter Pages** (Data > Pivot Table), a sheet with the table for each value of one of its filters, up to 100.
- RustyCalc: the default width of the columns (Format > Columns), the formula bar can be hidden (View), and what the workbook has: cells, formulas, tables, charts and more (Tools > Workbook Statistics).
- **The password to modify of an old `.ppt` is asked for**, as that of a `.doc` or an `.xls`: until it is typed, the presentation can only be read. The ones PowerPoint encrypted only for having that password open without asking for another.
- **PDF forms have dates, and can be PDF/A**: a date field of RustyWriter keeps its format in the PDF, the viewers that know it check what is typed, and RustyDraw does too when it fills in the form. Forms are no longer left out of PDF/A files: their fonts go inside.
- **EPUB books carry their fonts, and equations are mathematics**: the fonts the document is seen with go inside, if their owner lets them and they are not too large (it says which ones are left out), and equations are MathML, which the reader draws and reads aloud, instead of plain text.
- **A file that does not open says what happens and what to do**, instead of "damaged or not valid": empty, cut, damaged, too large, without permission, moved, a folder, or of a program that RustyOffice does not read (Pages, Numbers, Keynote, OneNote, Publisher, Access, WordPerfect, Visio…), with how to get it in a format that opens. Below, buttons to open another one, its folder, or see it with LibreOffice, also with the keyboard and for screen readers.
- **Recover What Can Be Read**, for a DOCX, XLSX, PPTX or OpenDocument damaged in the middle. It is offered only if there is something, and the original is never written over.
- **A file whose name says one kind and has another inside opens as what it is**, and says so: a workbook, a PDF, a web page or a picture called `.docx`. Saving asks for another name.
- **The signature of a PDF can be seen**: a box drawn with the mouse on the page, with the name, the date, the comment and a picture of yours, when signing an existing PDF or exporting a signed one. When a signature with a box is added after another, the first one says so.
- **Documents with a password can be signed**: PDF, DOCX, XLSX, PPTX, ODT, ODS, ODP and ODG. They keep their password, and nothing decrypted is written to the disk. The signatures inside a protected Office document are checked when it opens, and an unchanged copy of a protected signed document keeps them.
- **Remove Background, in the four programs** (Format menu, first of the picture tab of the ribbon, and the right button), as in Word and PowerPoint: the object of a photo is found on its own, what will go is seen tinted, and two brushes correct it. The result is a PNG seen the same in Office and LibreOffice, one step to undo; a large photo goes down to the pixels that are seen, and the dialog says so.
- **RustyWriter: the lines of a text copied from a PDF or a mail are joined into paragraphs again** (Tools > Tidy Lines, and in the ribbon), with the words that a hyphen cut. Lists, headings, addresses and tables stay as they are. The selected lines can also be made one paragraph, and the blank lines taken away, in the selection or in the whole text.
- **RustyCalc: Remove Empty Rows and Remove Extra Spaces** (Data), for the selection or, with only a cell, the whole sheet. A row goes only if it is empty in all its columns and has no picture, comment or merged cell over it; the spaces that do not break the line, usual in what comes from the web, count too.
- **RustyImpress: a new document with the slides and their notes, or only with the notes** (File), with their bold, colors and lists: something to hand out, or to read while speaking.
- [A page for those who come from Microsoft Office or LibreOffice](docs/coming-from-office.md): where everything is, with menus and with the ribbon, the shortcuts, what happens to the files and what there is not.
- **RustyCalc: a row typed below a list goes on with it**, as in Excel: what is typed takes the format that its column has in at least three of the five rows above, the formulas that those rows share are put when the cells they read are typed, and a `SUM` of the numbers above counts the new one. It is one step to undo, it leaves alone what already has content or a format, and Preferences > Spreadsheets turns it off.
- **RustyImpress: an eraser during the show** (Ctrl+E, or Draw in its menu), also on the console: it takes away only the strokes it goes over. Ctrl+Z brings them back.
- **RustyWriter: footnotes turn into endnotes, and back**: the one under the cursor from its menu, or all of them from the Tools menu, thousands of them in less than a second. If one has something that cannot go with it, it stays and it is said.
- **RustyWriter: Select Text with Similar Formatting** (Edit), and in the list of styles, *Select All* with how many paragraphs have it.
- **RustyWriter: Fit Table to Page**, for a table that is wider than its page or that should take the whole width.
- RustyWriter: the background of a paragraph is chosen from a palette, in the ribbon and in Format, without opening a dialog.
- RustyWriter: several pictures or shapes are aligned with each other and distributed.
- **RustyCalc: Filter by This Cell** in the menu of the cells: the rows with its value, its background or the colour of its letters.
- **RustyCalc: a chart, a picture or a shape is moved to another sheet**, or to a new one, from its menu.
- RustyCalc: copied cells are pasted as a picture that does not change with them (Paste Only).
- RustyCalc: the row and the column of the active cell can be highlighted (View). It is not printed.
- **RustyWriter and RustyCalc: a list of the objects of the page or the sheet** (View > Selection Pane, Alt+F10), as in the presentations: to choose what is under something else, hide it, change its order and its name. What is hidden is not printed nor exported, and stays in DOCX, ODT, RTF, XLSX and ODS. LibreOffice shows the hidden pictures and text boxes of an ODT, and it is said when saving.
- RustyWriter: Paste as Picture (Edit). Cells, a table or text are pasted as they look.
- **RustyWriter: Find Recipient in the mail merge**, to see the letter of somebody without going through all of them, and Highlight Merge Fields, on screen only.
- RustyWriter: Join Cut Lines also joins the narrow lines of a text when they are selected and their sentence goes on. Without a selection they stay, as lists and addresses always do.
- Find a Command knows more names from other programs, most of them in the twelve languages.
- **RustyWriter: the blank between the pages can be hidden**, with their headers and footers, to read the text straight on (View, or a double click between two pages, as in Word). It is only what is seen: the document and what is printed are the same.
- **A chart of RustyCalc can be pasted linked to its workbook** in RustyWriter, RustyImpress and RustyDraw: *Paste Special > Chart linked to its workbook*. It is saved as Office does, with what it shows inside, and also in ODT, ODP and ODG, where other programs see the chart but not the link. *Edit > Charts Linked to Workbooks* updates it, gives it another workbook or breaks the link, leaving the data inside; so does the right button on the chart. The workbook is only read when that is asked for, with its whole path seen first, and never from the network.
- RustyWriter: *Paste Special*, with what was copied as a chart with its data, a picture, text with its format or plain text.

### Changed
- **RustyCalc: the band over a CSV is understood without knowing what a separator is**: "Columns separated by semicolon · Dates read as day/month/year". When something looks wrong, a button puts it right with a click.
- **RustyWriter: a document with thousands of notes answers at once**: typing in an endnote, and adding, deleting or undoing a note, only work out the page that is touched and the numbers after it. With 20,000 of them each letter of an endnote took a second. So do letters in documents with thousands of comments or of pictures beside the text, and Enter in a paragraph that has any of them.
- **Find a Command also has what was only in a key, a tab or a box**: the start and the end of a document, a vertical line, the open windows, all the sheets, the date of today, the list of a cell and the Name Box. "Slides from outline" finds the order that brings them.
- **The guide of F1 covers what is done every day**: opening and saving, printing, recovering what was not saved, lists, pictures, tables, margins, formulas, filling, sheets, a CSV from the bank, slides and presenting. It had only the less usual. It begins with what the four applications share.
- "Open in LibreOffice" is called "View with LibreOffice" in English and seven other languages, which is what it does: it shows the document as LibreOffice draws it.
- README: what it is and for whom at the beginning, every format that is opened and saved, and the known limits by how many people they affect.
- The packages say whether they are an alpha, a beta, a release candidate or a stable release. All of them said alpha, and the software centres of Linux took any version for a pre-release and 1.0.0-rc.1 for newer than 1.0.0.
- Uninstalling with the Windows installer (`.exe`) leaves no empty keys of the file types in the registry.
- **RustyWriter: a list goes on after a picture, an equation or a paragraph by typing its next number**, as in Word: `4) ` when the last item above is `3)`. Only `1)` started one.
- RustyCalc: a conditional format that compares the value of a cell takes an empty one as a 0, as Excel and LibreOffice do: "less than 5" marks it.
- **RustyImpress and RustyDraw: a curve goes smoothly through the points that are clicked**, as in PowerPoint. With clicks alone it was made of straight lines; dragging still gives each point its own bend.
- Converting a document to PDF or to another format from the command line no longer does what is only for the window: a small DOCX to PDF takes 2.4% less work.

### Fixed
- RustyWriter: in ODT and RTF, the letters of a drop cap followed by another drop cap no longer end up in the same paragraph as the ones after them.
- RustyCalc: in ODS, a function that does not exist keeps the letters it was typed with, instead of coming back in upper case.
- **RustyCalc: a workbook can be saved with a formula that reads a whole column whose first cell is a text or an error (`=A:A*2` with a heading), after writing further down in the sheet.** The check before saving failed.
- **RustyCalc: a workbook with a formula that fills several cells and calls a function that does not exist, such as a misspelt name, can be saved.** The check before saving failed and nothing was written until the formula was changed. Without room for its cells, it still says so when it is opened again.
- **RustyWriter: dragging the line between two table columns that are both very narrow no longer closes the program.** They keep the width they have.
- RustyWriter: an arrow key does not close the program if the text has changed and its cursor was left inside an accented letter.
- **RustyWriter: the numbers of a list no longer jump because the header has items of the same list**, after a section break and when saving as ODT: the header counts by itself.
- **RustyWriter: an ODT with a named section that goes on over a change of page style opens whole.** If the pages after the change had a header or a footer, it was taken for a damaged file: what came after was missing, and it could not be edited. The file was right, also when saved here.
- RustyWriter: a numbered heading with a page break inside does not get a second number when saved as ODT.
- **RustyWriter: numbered headings keep their numbers in ODT and RTF** when some take the number from their style and others have it of their own, or start again at 1. They were counted apart, or the new beginning was lost.
- RustyWriter: with Track Changes on, a document inserted from a file is noted down as inserted. It went in as if it had always been there.
- **RustyCalc: a chart made from a table grows with it**, as in Excel: rows typed below, inserted, pasted or taken away change its categories, its values, the bubbles and the error bars, and the sparklines, also those of other sheets. Only when the series was the whole column; it is one step to undo with the row.
- RustyCalc: several rows pasted right below a table become part of it, as the ones typed did.
- RustyWriter: Finish & Merge of a letter just opened waited for its data and did nothing more: the PDF, the document or the printing had to be asked for twice.
- RustyWriter: Repeat Header Rows with the cursor far from the first row looked on and repeated nothing. Now it says where the cursor has to be.
- The dialogs say in the color of the text, and not in that of the errors, that something went well.
- **RustyImpress: the footer, the date and the number asked for in Header and Footer are no longer lost when there is only the title slide** and it is not to show them, as in a template of your own. The slides that come later have them, also once the presentation is opened again, be it a PPTX, a POTX or an ODP.
- RustyImpress: a new slide in an ODP has the footer, the date and the number of the others, as in a PPTX.
- **Sign PDF: a form with a signature field is signed in it**, in its box, instead of in a new one that left the field empty. With several, the field is chosen by its name and page or on the page itself, and a new box is still possible. What the form asks for is done (the fields to lock, the kind of signature, the reason), and what RustyOffice cannot do is said instead of signing wrongly.
- Sign PDF: a box that would cover too much of a page signed before says so. It only said that RustyOffice cannot sign the document.
- **Pictures that are linked and not inside the file, from the web or from another file, are no longer lost when an ODT, ODP, ODG or ODS is saved**, nor when it is converted to DOCX, XLSX or PPTX and back. They keep their address, size, place, cut, name and alternative text, also those of a bullet, a background or the filling of a shape, and videos and sounds. A box in their place says where they are, on the page and in the PDF. RustyOffice still never goes to look for them. A picture that is missing from the file keeps its name too.
- RustyCalc: a linked picture can be copied and cut.
- Saving says that an object linked to another file loses its link, and that the picture behind a paragraph, a table or a box of an ODT, or the linked one of the header of an ODS, is lost.
- **RustyWriter: a section in columns that takes whole pages, or the whole document, keeps its columns when an ODT is saved.** They were left in one if the page itself had none, as LibreOffice writes them.
- **RustyWriter: an RTF with a page larger than 55.9 cm, such as an A2 or an A1 poster, keeps its size.** It shrank to that, and was saved so.
- **RustyWriter: LibreOffice ends the lines of an ODT saved here where it did before**, and so its pages. It measured the letters for the printer, because the file did not say otherwise.
- **RustyCalc: a pivot table made from a table (Insert > Table) counts the rows added to it when it is refreshed**, as in Excel. They were left out without a word. One saved before offers to include them, and the totals row of a table is no longer counted as data.
- **RustyCalc: Data > Refresh All also refreshes the pivot tables**, all of them and in one step. It only brought the data from HTML and XML files, and the pivot tables kept their old figures.
- **ODS and ODT that LibreOffice has saved again keep the colors of their letters.** The white titles of a table opened in black: LibreOffice leaves beside a color the name of another one of the theme, and that one was used.
- **RustyCalc: a table or a pivot table copied to a document takes the colors of its style**, as from Excel: the titles, the bands and the totals. It arrived with nothing of it.
- RustyWriter: with changes tracked, the bar of a line that changed in a table is in the margin of the page. It was drawn over the cell beside it.
- RustyCalc: a chart made from a cell of a table leaves its totals row out, as in Excel. It was one more column, as tall as all the others together.
- RustyCalc: refreshing a pivot table right after opening its file also asks whether to include the rows written below its data. They were left out until something else was changed.
- An OpenDocument file with a password that asks for an absurd amount of work is refused at once. One of 2 KB took more than ten seconds.
- RustyCalc: a formula of a file with an error and a function that RustyOffice does not know keeps the result that it had, and so does what reads it. The formula itself was shown.
- RustyWriter: a picture in the line that does not fit beside a floating object goes under it, as in LibreOffice. It ran over the object or out of the page.
- **RustyWriter: an ODT whose text is damaged no longer opens as a blank document**, which saving left without its text.
- RustyCalc: a CSV in UTF-16 that does not say so, as some programs write them, is read right. It had a blank between every two letters.
- RustyCalc: a formula written before the sheet that it names gets its result when that sheet is added. It stayed as #REF! until the file was opened again.
- RustyWriter: a line drawn straight down is upright. It ended a little to the right.
- **`./install.sh --uninstall` no longer deletes the recovery copies of unsaved documents nor the dictionaries installed from the program**, and says where what stays is. The packages never did.
- **Settings, bars, automatic texts and AutoCorrect tables that cannot be read whole are not written over** with those from the factory: one wrong letter in the file of settings was enough to lose them all with the next change. A settings file that is a link stays one.
- The AutoCorrect settings keep what a later version wrote in them, for going back and forth between two versions.
- RustyWriter: letters that a DOCX gives the style of a paragraph no longer name in ODT a style that is not there.
- **RustyWriter: a heading after a column or page break goes to the next column or page.** It skipped one, left empty, when what it stays with did not fit under the text before the break.
- RustyWriter: a drawing pasted from RustyDraw or RustyImpress takes the width of its column or cell, as pictures do. It covered the columns beside it.
- RustyWriter: a sheet put in a DOCX no longer looks smaller in LibreOffice each time that it is changed.
- RustyWriter and RustyImpress: typing in the data of a chart that Word or PowerPoint had linked to a workbook no longer breaks the link without a word: the dialog says where the data is.
- **RustyCalc: the password of a sheet or of the workbook structure protected in Excel is not lost when saving to ODS**: RustyOffice still asks for it, also after going back to XLSX. ODF has no place for it, and the notice says that in other programs the sheet stays protected but can be unprotected without it.
- RustyCalc: resting the pointer on a cell whose `HYPERLINK` has to look through more than 20,000 cells shows where it leads. It was only known with the click.
- **RustyWriter: with changes tracked, accepting everything gives what would have been written without tracking** in more long jobs: typing over a table that somebody else added no longer joins the line after it, paragraphs joined by a struck out end move as one and are not joined to the last of the document, and a new table does not cut them.
- RustyWriter: rejecting everything also removes a section break that was added, with changes tracked, before a heading or an item of a list.
- RustyWriter: with changes tracked, Enter after a struck out end of a paragraph starts the new one, and cells copied after being replaced have no empty lines more.
- RustyWriter: deleting or replacing a word beside struck out text leaves one space, and going back over a struck out end does not take the paragraph out of its list.
- **Exported videos, on Linux: the sound of an MP3, and that of an MKV with AAC, MP3 or AC-3, is on time**. It was up to 25 ms late, the silence that its encoder puts before it, when the file says how much it is.
- **RustyImpress and RustyDraw: a reply to a comment is still a reply in ODP and ODG**. It came back as a comment on its own. OpenDocument has no way to say it: LibreOffice shows them one after another, and drops it if it saves the file. Comments of drawings can be answered too.
- **RustyDraw: tables and charts turn with their page**, with their text, and can still be written in. They stayed upright. In ODG, LibreOffice shows the charts turned and the tables upright, in the same place.
- **RustyImpress: a video or a sound that is grouped still plays as it did**: when it starts, how loud and how many times. Grouping it left it waiting for a click.
- RustyImpress: changing the size of the slides changes the pictures of a summary zoom with it, also for PowerPoint.

## [0.13.0-alpha] - 2026-12-27

### Fixed first
- **RustyCalc: Remove Duplicates with only some columns of a list selected takes whole rows away.** It took the cells of those columns alone, and what was left no longer matched the rest. The dialog says so, and it can be turned off.
- **OpenDocument files keep what other programs put in them.** A file in the package that this program does not know was gone when saving, without a word. They are neither opened nor used, signatures are not carried over, and they go, saying so, when personal data has to be taken out.
- **RustyImpress: a slide duplicated in a presentation of another program keeps its pictures.** When its slides are not in the folder where PowerPoint puts them, the copy lost them, and its layout, and was saved without them.
- **RustyImpress on macOS: a presentation with sound is exported as a video to its end.** The export could wait for ever. And if the encoder of the system stops, it says so.
- **RustyWriter: LibreOffice opens an ODT with the page in columns and endnotes.** It closed. The columns go in a section there, as LibreOffice writes them, and are read here as before.
- RustyWriter: what is typed over a part of a text that is struck out goes in its order. The first letter was left after the others, and Backspace did not take it away.
- **RustyCalc: sorting leaves the row of titles where it is** when one of them is missing, when they are chosen with the rest, when only their bold or their background says that they are titles, and in a table with totals. The titles
  went among the data. What has titles is decided in the same way when sorting, taking out duplicates, making a table and in the statistics, and a list of texts with a gap in its second row no longer loses its first one.
- **RustyCalc: COUNTIF, SUMIF, AVERAGEIF, SUMIFS and the others that only take ranges say #REF! when the cells they read are deleted**, as in Excel. The cell showed its formula, and was saved without a result.

### Fixed: RustyWriter
- **RustyWriter: a table of contents updated in a long document has the right pages.** Those after the first ones were the pages from before, or a question mark.
- **RustyWriter: the numbers of the captions and the references to them follow** when a figure comes, goes or changes its place, without having to update.
- **RustyWriter: a list copied from Word or PowerPoint is pasted as a list**, not as lines with a dot in front.
- **RustyWriter: Home > Borders acts on the chosen cells of a table.** It drew the borders of the paragraphs inside them.
- **RustyWriter: the first-page header is kept in ODT for every section**, also in LibreOffice: a merged letter had its letterhead only in the first copy.
- **RustyWriter: Delete Rows and Delete Columns take away all the chosen ones**, and not only that of the cursor, in one step to undo. Two thousand rows go in a moment.
- **RustyWriter: with the changes tracked, what is typed after a commented word is no longer inside the comment**, nor what is typed after a commented link.
- **RustyWriter: a word dragged to another place with the changes tracked leaves one space**, not two, once they are accepted.
- RustyWriter: a damaged document with an endless font name no longer takes gigabytes of memory when it is saved as a web page.
- RustyWriter: the ribbon tells the font, the size and the style after finding something in a document just opened, and during the preview of a mail merge.
- RustyWriter: "Link to Previous" leaves the cursor where it was in the header. It went to its beginning.
- RustyWriter: Ctrl and a click no longer cut the sentence at a shortened word («Mr. Smith», «5 p.m. today»).
- RustyWriter: the endnotes of a document saved in RTF go after the text when it is opened again, and not on another page.
- RustyWriter: "Different First Page" from a header leaves the cursor in that of the first page, which has the same tab stops.
- RustyWriter: "Page X of Y" goes to the footer, and a page number put again replaces the one there was.
- RustyWriter: in a protected form, what is typed at the end of the line of a field goes into the field.
- RustyWriter: "Continue Previous Numbering" works from any item of the list, and takes the whole list.
- RustyWriter: Enter at the start of a table that begins the document makes room over it; there was no way to write there.
- RustyWriter: *Replace All*, and changing a misspelled word everywhere, also reach a word with a box or a picture anchored among its letters.
- RustyWriter, web pages: the color behind a paragraph is read and saved, and `<mark>` stays.
- RustyWriter and RustyCalc: the ribbon shows pressed the vertical alignment of the cell.
- RustyWriter: automatic hyphenation splits a text that does not say its language by the language it is in, not by the one in the preferences.
- RustyWriter: a DOCX that says nothing of its margins has in ODT those that Word gives it; it began higher.
- RustyWriter: the gallery of styles keeps its look when a document with no styles of its own is changed.

### Fixed: RustyCalc
- **RustyCalc: the transparency of a shape with a gradient or a pattern is told in its dialog, and changing it keeps the gradient.** It said 0 and left one solid colour.
- **RustyCalc: a name written whole in a formula is that name when pressing Enter**, and not the function that begins the same (`=E12*rate`).
- **RustyCalc: putting the filter buttons, or taking them away, leaves the rows hidden by hand or by the outline as they are.** It showed them all.
- **RustyCalc: a total with decimals makes its column grow** instead of being seen as 1.17E+09, and a date typed in a protected sheet too, instead of #####.
- **RustyCalc: shapes over the cells are drawn as they are**: what is behind a half-transparent one is seen, and so are gradients, patterns, dashes and shadows. They were of one solid colour, and an ODS lost them. Changing
  the colour or the line of one no longer takes away the rest.
- **RustyCalc: the total of hours written with AM and PM goes past a day**: 52:30, and not 4:30 AM. So does a sum of them with SUMPRODUCT, or inside IF or IFERROR, which said 14:00 for 38:00, and the time between two is not an hour of the day.
- **RustyCalc: the columns of an ODS that LibreOffice made from an Excel workbook grow for the amounts typed in them.** They were taken as chosen by hand, and ##### was seen.
- **RustyCalc: the shapes and pictures with effects keep them in ODS**: shadows, glows and soft edges are seen in LibreOffice too, and inner shadows, reflections and bevels, which ODF does not have, go along and are there again in XLSX. Saving says so. They were lost without a word.
- RustyCalc: the percentage button gives empty cells no decimals, so 12 is seen as 12%.
- RustyCalc: redoing what was done with several ranges chosen leaves them all chosen.
- RustyCalc: dotted and brick patterns are kept in an ODS, as the closest hatch in LibreOffice and exactly when opened again here.
- RustyCalc: GETPIVOTDATA has the format of the table, and INDIRECT follows a sheet whose name changes.
- RustyCalc: a screen reader says the name of each field of a dialog. *Code* was read as *Date*, and others as an option of the list beside them.
- RustyCalc: what is typed over a link that is selected in the text of a shape is all in the link, and not only its first letter.
- RustyCalc: an account or a card number kept as a text makes its column grow if the next cell has something. It was cut, and looked like another one.
- RustyCalc: sorting what is already sorted, or pasting only empty cells, no longer makes a row taller. That could not be undone, or was undone with the change before it.
- RustyCalc: `IFERROR` with a function that does not exist inside gives its second value.

### Fixed: RustyImpress and RustyDraw
- **RustyImpress: a video goes in with its real proportions**, also when its pixels are not square, and when the system cannot read it, by what the file itself says. Another picture for its poster no longer changes its shape.
- **RustyImpress: the summary zoom of an ODP does not cover its title.**
- **RustyImpress and RustyDraw: Replace Font also changes the letters of charts and notes.** They kept the old one.
- RustyImpress: the pictures of a summary zoom that is made larger or smaller are of that size in PowerPoint too.
- RustyImpress: what leads to another slide, zooms included, leads to its page in the PDF. It did nothing.
- RustyImpress: "Use Destination Theme" pastes slides with the design of the one before them. After pasting some with their own design, it took that one.
- RustyImpress: slides pasted go after all those chosen, and not after the first of them.
- RustyImpress: a design applied to a presentation gives each slide the layout that serves the same purpose. A title with text could get that of the heading of a section.
- RustyImpress: the columns and rows of a table change with it when its slide goes to a presentation with another size.
- RustyImpress: cells without a fill are not blue in LibreOffice when saved as ODP.
- RustyImpress: a photo album goes in the order of its numbers: "photo 2" before "photo 10".
- RustyImpress: in the dialogs that choose slides, the arrows and Page Down no longer mark one and take away the numbers that were typed.
- RustyImpress and RustyDraw: in a turned shape, the red line of a word goes under it, and so does the right button on it. A link in one is clicked where it is seen, in the show and in the PDF.
- RustyImpress: the bullet of a paragraph that begins with a link has the colour of the text, not that of the link.
- RustyDraw: *delete slide*, as Office calls it, finds Delete Page in every language.

### Fixed: The whole suite
- **The lists of the small bar that comes up by the selected text open under their button.** Those of the highlight opened in the corner of the window.
- **PDF: words with joined letters, as "final" in many documents, are found in what is saved**: the joined letters of another PDF went on as a single sign, that some readers do not find.
- **"Larger Font" and "Smaller Font" take each letter one step from its own size**, in texts, cells, shapes and slides. All that was chosen got the size of its beginning.
- **Find starts at the cursor, and the first Enter goes to the first result from there.** It started at the top of the page, the slide or the sheet, and Enter went to the second one. Going on typing looks from the same place.
- **Mail merge: "Preview with data" works with the ribbon on its Home tab.** It went back to the fields at once.
- **Linux: in an exported MP4 the voice comes with its picture.** It was 43 thousandths of a second late, because of the silence that the encoder puts before it.
- A screen reader says that a zoom is one, and the names of other objects written in two ways. It called them "Shape".
- `--convert` and `--pdf` to a folder that does not exist say so before starting.
- Several letters typed in an open list choose the entry that begins with all of them: "A1" went to A5.
- Insert > Table with the keyboard alone opens the grid under its button, or beside its menu, with the first cell chosen. It could open in the corner of the window.

### Changed
- **RustyWriter: Ctrl and a click choose the sentence**, as in Word. On a link they still follow it.
- RustyWriter: "Normal margins" are those of a new document, and in RustyCalc those of a new sheet.
- RustyWriter: the ribbon leaves the header or the footer when the search or a jump takes the cursor to the text.
- RustyWriter: without a dictionary of synonyms, the way to install one is offered.
- RustyWriter: with the people of a mail merge already chosen, labels and envelopes come with their address, and an envelope in an empty document is the whole document, without a blank page after each one.
- RustyWriter: protecting a document that has form fields offers first to allow only filling them in.
- **RustyWriter and RustyImpress: replacing keeps the capitals of what was found**, as Word does: "house" for "home" makes "House" of "Home" and "HOUSE" of "HOME". With "Match case" or a regular expression it is written as it is.
- RustyWriter: the first letter of each cell of a table is made a capital when leaving it with Tab, as that of a sentence. It is one of the options of AutoCorrect.
- **RustyWriter: the lines of a list go together, with no space between them**: plain text in a list takes the List Paragraph style, as in Word.
- RustyWriter: Backspace over whole rows, whole columns or a whole table takes them away; Delete still empties them.
- RustyWriter: deleting a section break leaves the page numbers as the section that follows says, as in Word. They went on from the first number of the section that was gone.
- RustyWriter: F4 (*Repeat*) after deleting deletes again, and after pasting or cutting does it again; a letter corrected while typing is no longer in what is typed again.
- **RustyCalc: a formula with a function that does not exist is accepted and gives #NAME?**, as in Excel and LibreOffice, and the bar says which one it is. It could not leave the cell until it was right.
- **RustyCalc: a formula that depends on its own cell is explained in a dialog the first time**, with what to do and the way to the calculation options. It was only said in the bar.
- RustyCalc: an error that is wider than its column is read from its beginning.
- **RustyCalc: the % button shows the decimals that are needed**, up to two: 0.5 is 50% and 0.125 is 12.5%, and never 13%. "12.50%" in the list still gives two.
- RustyCalc: printing with several cells selected prints the sheet; the selection is one of the choices of the dialog.
- RustyCalc: the message typed for a cell in *Data Validation* is shown when it is chosen, as in Excel. A box had to be ticked too.
- RustyCalc: the results of a data table have the format of their formula, and the scenario summary closes its dialog.
- **RustyCalc: a formula that depends on its own cell shows 0**, as in Excel, and not its text, and the others that read it are calculated with that 0. The message that explains it is the same, opening a workbook with some says how many there are, and a file with a result for it keeps it while nothing that it reads changes.
- **RustyCalc: a formula typed with `HYPERLINK` is blue and underlined**, as in Excel, if the cell had no look of its own.
- **RustyCalc: an arrow ends the formula that is being typed** and goes to the next cell, as it already did with numbers and texts. After a sign or a parenthesis it still points at the cells.
- **RustyCalc: big workbooks open sooner**: a third fewer instructions for a big XLSX, and a quarter fewer for a big ODS, which is also saved with a quarter fewer. A big CSV no longer costs more than in 0.11.0.
- **RustyImpress: the right button on the mark of a comment gives Reply, Edit, Resolve and Delete.** It was the menu of the slide.
- RustyDraw: the name offered when extracting pages says which ones they are: "report 1,3-5" and not "report 1-5".
- **RustyImpress: going through slides with photos is faster**: a photo is brought to its size on the screen in two thirds of the time.
- Every application takes 3 to 6 MB less memory when it starts: the code that runs then is together again.
- **A format asked for with the cursor inside a word is for the whole word**, without selecting it, in RustyWriter and RustyImpress, as in Word, PowerPoint and LibreOffice. It was only for what was typed next.
- **The colour buttons of the ribbon put the last colour at once**, which is seen in their icon: red letters and yellow behind until another is picked. The arrow beside them opens the palette. Those of the classic bars do the same, and so does the highlighter of RustyImpress.
- **The search opens with the words that are selected**, or with what was looked for last; Enter goes to it.
- **A new document is offered to be saved, or exported as a PDF, with its first words as its name**, and a presentation with its title, instead of "Document 1".
- With Microsoft Office's shortcuts, Ctrl+Shift+V in RustyCalc pastes the values at once, the menus say Ctrl+S, Ctrl+O and Ctrl+P (or those of its language) instead of those with F12, Ctrl+Shift+8 shows the formatting marks
  and, in Spanish, Ctrl+Alt+O and Ctrl+Alt+L put a footnote and an endnote.

### Added
- **RustyWriter: a + between two rows or two columns of a table puts another one there**; it is seen when the mouse goes along the left side or over the top.
- **RustyWriter: the right button on a word offers its first synonyms**, and the way to the others.
- **RustyWriter: a click over a column of a table chooses it, and one beside a row, the row**; two clicks on the edge of a column make it as wide as its text needs. Chosen cells are painted whole, also the empty ones, and not only their text.
- RustyWriter: a right click on a table of contents offers updating it.
- **RustyCalc: a button after filling with the handle** changes what was filled: copies, a series, only the format or without it.
- RustyCalc: F9 while a formula is typed changes the part that is selected for its value, as in Excel.
- RustyCalc: VSTACK, HSTACK, TOCOL and TOROW take the same cells of several sheets, `=VSTACK(Jan:Dec!A2:D7)`, as in Excel.
- RustyCalc: a cell with HYPERLINK is a link that can be followed with Ctrl+click, and one to a sheet can be typed without its `#`: `Sheet2!B3`.
- RustyCalc: the names of the workbook and of its tables are offered while a formula is typed, with the functions.
- RustyCalc: "Values Only" is in the menu of the cells, without opening Paste Only.
- RustyCalc: the cell of a total of a table has an arrow with its functions (Alt+Down too), as in Excel.
- RustyCalc: how much is seen through a shape and the dashes of its line, in its dialog.
- RustyImpress: PowerPoint's Ctrl+L for the laser pointer and Ctrl+A for the arrow again, during the show.
- **RustyImpress: any comment of a slide can be answered**, and not only those of the newest PowerPoint. The answers are kept in the file as PowerPoint 2013 and later read them.
- **RustyImpress: the videos and sounds of the slides are in the exported video**, moving in their place and heard with the narration, as in the show: with their part, volume, fades, repetitions and the slides they go on for. The sounds of
  transitions and effects are there too. A slide waits for the clips that began by themselves, unless it has recorded times, and one that waits for a click on it starts after the last click of its slide. If the system cannot read one,
  it stays as its picture and it is said which one and why. In a GIF the videos move too, for half a minute at most.
- RustyImpress: Ctrl with the mouse button held is the laser pointer, as in PowerPoint, on the show and on the slide of the presenter console.
- **RustyImpress: PowerPoint's zooms of a slide, of a section and of a summary work.** They are seen with their picture and kept when saving; in the show, a click comes near the slide, and after the last one it goes back.
  Insert > Zoom puts them, and makes their pictures again: a summary is a slide with a picture of each part, that become sections. An ODP keeps them as pictures with a link, and says so.
- **RustyImpress and RustyDraw: an eyedropper** (Format > Eyedropper, and in every list of colours) takes a colour of the slide for the letters, the area, the outline or a field of a dialog. The colour it would take is seen beside the mouse.
- **RustyDraw: a page is turned with all it has** (Page > Rotate Page Right, and Left), also a page of a PDF. Tables and charts go to their new place, but stay upright.
- **RustyDraw: Extract Pages and Split into Several PDFs** (Page menu): the pages you choose go to a PDF or to another drawing, and all of them to several PDFs, every so many pages or by groups such as 1-3, 4, 5-8. No file is written over, and hidden pages come out too if they are chosen.
- `--convert` makes a video or a GIF of a presentation: `rustyoffice --convert deck.pptx show.mp4`.
- **A small bar with the font, the size, bold, colors and lists comes up beside a text chosen with the mouse**, in RustyWriter, in slides and in a cell being written. It is faint until the mouse goes to it, leaves with the keyboard or by going away, and can be turned off in Preferences > Writing. Screen readers do not hear of it.
- **A document whose name is almost as long as a disk takes can be saved.** The temporary file beside it had a longer one, and it failed; so did the copy of the previous version.
- Saving through a symbolic link whose file is not there yet makes the file and leaves the link. It was replaced by the document.
- Saving keeps the group, the access lists and the tags (`user.*`) of a file, and nobody else can read the new one while it is written.
- On Linux nothing is left beside a document if the program is killed while it saves; on other systems, and on disks that do not let, what was left is removed when that document is saved a day later.
- The Flatpak opens a second file in the window that is already open, as the other packages do.
- A recovery copy that cannot be encrypted is told, as any other that cannot be made.

## [0.12.1-alpha] - 2026-12-27

### Fixed
- **What was not saved is offered again after a crash also in the Flatpak.** Every program in a sandbox may have the same process number, which the names of the recovery copies had: the copies of the one that ended badly were
  not offered, and those of the next one were written over them. Two programs open at once could do the same to each other. Each start has its own names now; the copies left by earlier versions are still offered.
- **What is not saved is kept when the session closes.** Told to end (the session closes, the computer goes off, the terminal it was started from is closed) or left without its window server, the program ended at once and what had been written since the last recovery copy was lost. Now it leaves a copy of everything first, also of what is half written in a cell, a header or a comment, and offers it the next time.
- **Windows: the shortcuts with Ctrl+Alt do something.** Those of a letter that writes nothing with AltGr, which are most of them, were not heard: a comment (Ctrl+Alt+C), a footnote (Ctrl+Alt+F), a link (Ctrl+Alt+K).
- Windows: two windows that recover the same copy at the same moment no longer have it both, and one that discards it does not delete what the other has just recovered.
- Two programs that save the same file at the same moment in different sandboxes no longer share a temporary file, nor the folder of an object that is being edited.

## [0.12.0-alpha] - 2026-12-27

### Fixed first
- **RustyCalc: a postcode or an account that is a text in Excel is pasted as a text**: 08001 lost its zero, and an account of 20 figures its last ones. So it is with what LibreOffice and Google Sheets say of their
  cells. A pasted number of more than 15 figures that nobody says what it is stays as a text, with all of them.
- **RustyCalc: one cell pasted over a merged one is there once.** A hidden copy was left in the cells below, and the sums counted it twice.
- RustyCalc: nothing that is pasted stays hidden under a merged cell that was there: it comes apart if it covers something of what arrives, also with Paste Special.
- **RustyCalc: accepting what "Fill Series…" proposes changes no cell with something in it**, be it a number, a time or a text: with two texts, the second became the first. It stops at the next one written.
- **RustyCalc: the cell styles Good, Bad, Neutral and the others change only what they have in Excel.** They took away the number format and the borders: an amount lost its currency and a date became a number.
- **RustyImpress: a spelling correction in a table is written in its own cell.** F7 and the right button changed the first cell instead, and so did a synonym. The words inside a group, and in a group of
  another group, are corrected too; before it said that the text had changed.
- **RustyWriter: a section break leaves the header in the section where it was**, and the new one goes on with it. It went to the last section, and the first one was left without any.
  Deleting a section break no longer loses the header of the text before it.
- **RustyDraw: the comments written on a PDF are kept when it is saved as another PDF**, as notes. They were left out without a word.
- **RustyDraw: the comments of a PDF stay where they are when it is saved again**, however many times. They went down a little each time; those of other programs too, and those of turned pages.
- **RustyWriter: a text saved as a web page keeps the color, the size and the font of its letters**, and one that has more than a page can say (indents, spacing, borders, effects…) is told so before saving, and when a DOCX is exported. They were lost without a word.
- RustyCalc: hundreds of thousands of rows pasted from another workbook arrive whole. Only a part of them did, with a notice.
- **RustyDraw: the words of a PDF with joined letters ("ti", "ff") are whole.** Some of those letters were lost, so that the word was not found and could not be corrected.

### Fixed: RustyWriter
- **RustyWriter: the dates of a table pasted from Excel or RustyCalc are no longer split in two lines.** The columns have the margins of the cells besides their width, without going past that of the page.
- **RustyWriter: Find a Command in a table takes what is typed.** It opened a panel of colors that took it.
- **RustyWriter: a shape with text that goes from DOCX to ODT or OTT keeps its text inside in LibreOffice**; it came out in one line across the page. So do those of headers, tables and groups.
- **RustyWriter, DOCX to ODT:** signs put with *Insert symbol* keep their font; tabs to a side of the page, line breaks that go under a picture and text with a direction of its own stay; the bookmarks and comments that start between two
  paragraphs are not lost, nor is a content control around a whole paragraph; bullets with a picture have it, and not a dot; a displayed equation goes in the middle; frames keep their title, their size as a part of the page
  and whether they may cover others.
- **RustyWriter: a picture placed in parts of the page (*relative position* in Word) is where Word puts it.** It was at the edge, and could not be moved. Changing its size by hand takes away the relative one.
- **RustyWriter: shapes inside another shape keep their gradients in an ODT.** They named one that was not in the file, or that of another shape. Text boxes keep their columns, their text without wrapping and their double line.
- **RustyWriter: cells copied from a spreadsheet are pasted as a table**, with their widths, borders and colours. Their texts ended up together in one line.
- RustyWriter: a comment added right after typing, with the cursor after a space or a full stop, goes on the word before.
- RustyWriter: what is typed after adding a comment with nothing selected no longer goes over the word that has it, nor into the comment.
- RustyWriter: taking off the bold or the italics that a rule of a web page gives is saved.
- RustyWriter: a table of a web page of Excel, or with lines from a class, is saved with them.
- RustyWriter: the title of a table of a web page (its caption) is no longer lost: it is a paragraph above the table, or below it, and the title again when the page is saved.
- RustyWriter: a horizontal line of a web page keeps its thickness, its width and its colour when it is saved.
- RustyWriter: a document with page breaks, columns or notes saved as a web page says the first time that they are not kept, and not the second; and a date in it is not left out from the second time on.
- RustyWriter, RustyImpress and RustyDraw: typing over a link that is selected keeps the whole new text in the link, and not only its first letter, also when autocorrect changes something of it.
- RustyWriter: typing or pasting right after deleting or cutting a word puts back the space that went with it, so "one two three" with another word instead of "two" is no longer "onenew three". A word with its full stop has its spaces too.
  So it is if the space was selected with the word, as Ctrl+Shift+Right does, or if what comes there is a date, a note or an equation. Typing a space after the new word leaves one and not two, and so does deleting it
  letter by letter.
- RustyWriter: a word with a text box anchored in it is cut and pasted without a second box.
- RustyWriter: Ctrl+Backspace after a footnote takes the word before it and not the note.
- RustyWriter: a web page only warns of what it loses if it loses something: not for a horizontal line, a quote, code, a comment or a form, nor each time that the same file is saved.
- RustyWriter: a web page that is saved again keeps the lines of its tables. Each one has its own, also after adding or deleting a table or a column, and one left with no lines has none when it is opened again.
- RustyWriter: in an ODT whose cover has its own page style, a new header or footer in the other pages is not on the cover, as in a DOCX. Nor does a new section leave the header and the footer of its first page empty.
- RustyWriter: Find a Command knows "insert date", "double column", "read mode", "remove link", "duplicate" and other names.
- RustyWriter: a word with a text box or a shape anchored in the middle is not marked as misspelled, neither when it is placed nor when the document is opened again, and writing over the word leaves the box.
- RustyWriter: deleting a whole word takes the space that is left over, as cutting it does.
- RustyWriter: the first footer or header made in a later section is linked to the one before, as in Word. Unlinked, the number of the page goes from that section on and not to the cover.
- RustyWriter: a page or section break shows the page that begins, and not only its edge.
- RustyWriter: the line under a misspelled word is next to its letters with any line spacing.
- RustyWriter: the gallery of styles shows how they look as soon as a document is opened, and not after the first change.
- RustyWriter: "Keep source formatting" brings the background and the borders of the paragraphs, and what a style sheet says of what is inside something else, such as `table.t td`.
- RustyWriter: a cell aligned to the right by its paragraph, as in the web pages that RustyWriter exports, is opened so.
- RustyWriter: Find a Command knows more names, in the twelve languages: "save to PDF", "remove table", "join cells", "no borders", "autofit", "sum", "square root", "double space"…
- RustyWriter: a text box drawn higher than its text keeps its height when the DOCX is opened in LibreOffice, which shrank it.
- RustyWriter: More Borders, in the list of the borders, opens the dialog in its page.
- RustyWriter: File > Properties says the words and characters of a document that was just opened too.
- RustyWriter: the white text of a new filled shape, saved as ODT, is white in LibreOffice too, and not black.
- RustyWriter: coloured bullets and numbers keep their colour and size in LibreOffice, in ODT and RTF; and in RTF a rectangle with round corners no longer shrinks there until it cuts its text.
- RustyWriter: a hanging indent on a paragraph without indent went out of the margin. As in Word, it is counted from where the first line starts.
- RustyWriter: "Link to Previous Section" closed the footer if the section before had none, and what was put next went to the text. The button is now seen pressed while it is linked.
- RustyWriter: updating a document with a table of contents in each chapter reads it once and not once for each: with 200 of them and 5,000 paragraphs, a third of a second and not five.
- RustyWriter: closing the search with Esc leaves the cursor at the match in sight, and not where it was before.
- RustyWriter: the title of a bibliography is a heading, so the table of contents has it.
- RustyWriter: Tab with a picture of a cell chosen goes to the next cell.
- RustyWriter: a section break put before a heading or an item of a list leaves no empty heading or item behind, that took a number and a line of the table of contents.
- RustyWriter: F3 after the name of an AutoText puts it, as in Word and LibreOffice. It did nothing.
- RustyWriter: a document that records its changes shows the button pressed as soon as it is opened, not after the first key.
- RustyWriter and RustyImpress: a table pasted in the data of a new chart takes the place of the sample, names included, wherever the cursor is. Rows and series of the sample stayed below it.
- RustyWriter and RustyImpress paste what another program copied only as a web page, without its text beside it.
- RustyWriter: bringing up to date a table of contents of Word that keeps to a bookmark, has levels without page numbers or its own separator no longer undoes that, and all of them are brought up
  to date, not only the first.
- RustyWriter: a shape filled with a pattern of lines (diagonal, horizontal, vertical or a grid) shows it, also in PDF. Only its background was seen.
- RustyWriter: a double click on the header of a page edits that of its section, not that of the section of the cursor; and "Different First Page" is about the section in sight.
- RustyWriter: a text box or a shape anchored in the middle of a word no longer cuts it in two at the end of a line.
- RustyWriter: in a protected form that has just been opened, Tab goes to the first field and what is typed is written in it. It asked for a click first.
- RustyWriter: in a low window, the mail merge panel no longer goes over the status bar.

### Fixed: RustyCalc
- **RustyCalc: a column grows to show a whole number of up to 11 figures**, typed or pasted, if nobody has chosen its width: a phone number was read as 6.12E+08.
- **RustyCalc: the merged cells of a table of a web page or of Excel are still merged when it is pasted.**
- **RustyCalc: ticking "Total row" in Table Design adds up the last column**, as its button in the ribbon does; it was left empty. Accepting the dialog no longer takes "Total" away from its row.
- **RustyCalc: "Fill Series…" proposes the increment that the first cells have**, also between dates or if each is so many times the one before: with 3 and 5 it goes on with 7. It proposed 1 and changed the 5.
- **RustyCalc: a pivot chart kept in an ODS draws only the data when it is opened again.** The subtotals and the grand total came in as more bars.
- **RustyCalc: AutoSum with blank cells chosen beside the numbers adds each row**, as it did with a blank row under them; and if there is nothing to add, it says so.
- **RustyCalc: a column widens for what the program writes in it**: today's date, the totals of Subtotals, the computed column of a table… They were seen as `########`. A width given by hand stays as it is, as in Excel, and is known when
  the file is opened again, in XLSX and ODS.
- **RustyCalc:** copying a whole sheet that has a cell lost in its far corner no longer takes gigabytes of memory.
- **RustyCalc, XLSX to ODS:** notes keep their letters and their colour, headers their outline, their shadow and their theme colours, and *precision as displayed* and *open as read-only* go as LibreOffice says them. Overlapping conditional formats
  keep their order.
- **RustyCalc: a line break typed in a cell (Alt+Enter) is seen as two lines.** It was kept, but shown in one line until text wrapping was turned on by hand.
- RustyCalc: "1 234,50 €" with a hard space, "−12,5" with the minus sign of printers and dates with parts of a second are pasted as numbers and dates, and not as texts. A time can be typed with parts of a second too.
- RustyCalc: the total of a column of hours in a table goes beyond a day: 28:30 and not 4:30.
- RustyCalc: columns of an ODS saved by an earlier version also widen for the date or the amount that is typed, if nobody had resized them.
- RustyCalc: "Fill Series…" with times and decimals goes on exactly, as the fill handle does, and does not write again the cells that were filled in: the second one changed a little and was no longer equal to its time.
  Several columns with a different number of cells written go on each with its own.
- RustyCalc: what is filled in with decimals has no tail: 9.29999999999999 is now 9.3.
- RustyCalc: the standard deviation and the sum of a column of dates are numbers in the totals row, not days of 1900.
- RustyCalc: Find a Command knows "checkbox", "change case", "read only", "remove table" and "split first and last names", in the twelve languages.
- RustyCalc: "Grand Total" of Subtotals, and the names of its groups, are read whole beside their totals.
- RustyCalc: Find a Command knows more common names, in the twelve languages: "pie chart", "traffic lights", "vertical text", "VLOOKUP", "print on one page"…
- RustyCalc: the strip over a CSV in UTF-16 no longer says that it is in UTF-8.
- RustyCalc: Remove Hyperlink, in the menu of the cell and in its dialog, also takes away the blue and the underline, in all the cells chosen.
- RustyCalc: the buttons of a pivot chart can be read with the dark theme.
- RustyCalc: the total of a table has the number format of its column, with its decimals: a last amount without cents took them from the total. The column widens if the total does not fit, and so it does
  after anything else that leaves amounts, such as the rows that an advanced filter copies.
- RustyCalc: Fill Series goes on with the months and the days of the week, and month by month with a date that shows no day. "Fill Series…" and "Arrange" are no longer inside the Comment and More Tools buttons.
- RustyCalc: the colors of a number format are shown in the language of the rest of the code: `[Rojo]` in Spanish.
- RustyCalc: with the shortcuts of Microsoft Office, Ctrl+R fills to the right in Spanish too.

### Fixed: Charts
- **Charts: "Chart Title…" and "Axis Titles…" open with the keyboard in the title.** What was typed was lost. Sorting, removing duplicates, going to special cells and other dialogs of RustyCalc have it from the start in their first box.
- Charts: a click on the cell that is already chosen in the data, and a number typed, replaces what it says; it was added to it. A double click is for writing in the middle.

### Fixed: RustyImpress and RustyDraw
- **RustyImpress: a picture copied and pasted in a slide whose content is still empty takes its place**, as an inserted one. It was put over "Click to add text".
- **RustyImpress: a title or a content pasted in a slide where its own is still empty fills it**, as PowerPoint does. It was put over it, and the empty one was left behind.
- **RustyImpress and RustyDraw: a pasted table does not break words in two if there is room for them**, and keeps its merged cells.
  When there is not, it takes more of the page and breaks as few columns as it can, the longest ones: not every date and amount to spare an account number.
- **RustyImpress and RustyDraw: the texts of an SVG come in with its shapes**, as text boxes that can be written in, with their font, size, colors, bold, italics, alignment and turn. They were left out. An SVG larger than the page is shrunk with its lines and its letters.
- **RustyDraw: a hidden layer is not printed and does not go to the PDF**, whatever its *Printed* box says, as in LibreOffice.
- **RustyImpress: a text in two or more columns uses all of them.** The letters shrank as if there were only one, and the second was left empty. A box that grows is as high as its columns need.
- **ODP and ODS opened here and saved again** keep that nothing is animated, that the show stays on top, draws with the pointer or starts with its navigator, and that a sheet is not printed. Links of whole sheets, DDE, consolidation and
  automatic subtotals, which are lost, are said.
- **RustyImpress: with several slides picked, the layout, the background, the transition and its options are for all of them.** They changed only the one in view.
- **RustyImpress and RustyDraw: a new column no longer takes a table out of the slide.** The columns get narrower when there is no more room.
- RustyImpress: the longest column of a pasted table has the room beside the table before its text goes in many lines.
- RustyImpress and RustyDraw: a picture or a shape pasted while writing in a text goes in the slide. It was written as "[1 shape]".
- RustyImpress and RustyDraw: an object pasted where it was copied from is seen beside it the first time as well; it covered the other one exactly.
- RustyImpress and RustyDraw: a link put on a chosen object, and not on its text, begins with its address; it began with "None". One without an address, but with a text for it, is no longer closed without a word.
- RustyImpress: the header of a new table is bold in LibreOffice too.
- RustyImpress and RustyDraw: Find a Command finds "watermark" and "compress PDF", which are in Export to PDF, and "number pages".
- RustyImpress and RustyDraw: Find a Command knows more everyday names, as "page number", "column width", "presenter mode", "16:9" or "join shapes", in the 12 languages.
- RustyImpress and RustyDraw: fitting a column to its text no longer breaks words in a table with a split cell.
- RustyDraw: a comment in a PDF keeps its author apart from its text, and the list of comments has no colon before those without one.
- RustyDraw: the properties panel has all the paper sizes of the Page dialog; an A1 was called Custom there. A size chosen in it is for the page in view, whose shapes stay as they are.
- RustyDraw: Move Here, in Layers, no longer closes the dialog and drops the selection: the shapes move when it is accepted, with the rest of the changes.
- RustyImpress: the copy of a title or of a text placeholder on the same slide keeps its letters, its bullets and its margins, which it lost with Duplicate and with paste.
- RustyImpress and RustyDraw: the hyperlink dialog starts at the address, as in RustyWriter, and says so when there is a text and no address; it closed without a link.
- RustyImpress and RustyDraw: a hyperlink taken away from the text of an ODP or an ODG leaves it neither blue nor underlined.
- RustyImpress and RustyDraw: a page copied in Chrome with text and a table keeps its letters; and red letters in a table of Excel, or of another strong color, stay when it is pasted in a slide.
- RustyImpress and RustyDraw: the shadow of a picture with transparent parts, such as a logo without its background, follows its outline, on screen and in PDF. It was a gray box.
- RustyImpress and RustyDraw: Ctrl+click adds a shape to the selection or takes it out, as Shift+click does. Dragging with Ctrl still makes a copy.
- RustyImpress and RustyDraw: a connector glued to a shape of a group, and that is out of the group, follows it when the group is turned, flipped or resized.
- RustyImpress: Apply to All also takes the seconds after which a slide goes on by itself, and whether a click goes on, as PowerPoint does.
- RustyImpress: in a layout with a picture and a text, Ctrl+Enter goes from the title to the text, and the picture takes its own place. What was typed went to the place of the picture, and the picture to that of the text.
- RustyImpress: a picture cropped to a shape, or with round corners, is also seen so by LibreOffice when it is saved as ODP or ODG; it was a rectangle there. One that is also cropped, recoloured, turned or flipped still is, and it is said.
- RustyImpress: the lists of a comparison, saved as ODP, are no longer bold and without bullets as the headings over them.
- RustyImpress: a shape is drawn with the mouse in the slide master too; it was put in the middle.
- RustyDraw: the highlighter drawn along the lower edge of a line, as when underlining, highlights that line; between two lines it did nothing.
- RustyImpress and RustyDraw: a list in large letters, as in a poster, leaves more room for its bullets; the text was against them.
- RustyImpress: a presentation just opened says what goes in its empty placeholders; the slide was blank until something was clicked.
- RustyImpress: the sections of the properties panel are open as soon as a presentation is, without a click first (in files of up to 8 MB).
- RustyImpress: undoing a change of language with the cursor in a text leaves the cursor where it was, and not the whole paragraph chosen.
- RustyImpress: a new sheet, text or drawing put in a slide and what is first written in it are undone in one step.

### Fixed: The whole suite
- **What is typed after a link of a slide, a drawing or a shape of a spreadsheet is no longer in the link**, nor the paragraph begun with Enter at the end of it. In the middle it still is.
- **Find a Command knows some hundreds more names of Office and LibreOffice**, in the twelve languages: "Paste Special", "Increase Decimal", "Envelopes", "Update Field", "Clear Formatting", "Speaker Notes",
  "Shape Fill"… and what each one means comes first: "table" inserts one. It also finds the orders that only the ribbon has.
- **With the shortcuts of Microsoft Office, Ctrl+Shift+C copies the format and Ctrl+Shift+V gives it to what is selected**, in RustyWriter, RustyImpress and RustyDraw. Ctrl+Shift+C turned the
  recording of changes off. Paste Formatting is in the Format menu and under Paste in the ribbon too.
- **What is copied from Excel or from a web page whose look is in the rules of a style sheet comes with it** in the four programs: bold, colors, fills, borders, alignment, fonts and widths.
  A web page is opened with its letters, alignment and fills too. Saving it as a web page again leaves out its classes, borders and measures, and says so.
- **Find a Command: an order goes before the menu that it is in.** "Data table" opened a menu. The dialog is now called Data Table, and is found by Multiple Operations too.
- **A document that repeats thousands of times what only its original format says no longer grows without end**: past 32 MB of that the rest is left out, and it is said. Big effects of letters came back cut from an ODT.
- **Every option of the Print and PDF dialogs can be reached** in a low window or with a large interface: those that did not fit were left out. They scroll with the wheel and follow the keyboard.
- **A document that somebody has open in Word, Excel or PowerPoint says so** on opening it and before saving over it, as it already did with LibreOffice.
- **A text that does not say its language is checked in the one it is in**: a TXT, a CSV, a workbook or an old DOC in English was all red with the program in Spanish. It is told from the text for eleven languages; if it is not clear, it is the one of the preferences, as before. The file is not changed for that.
- A double click, and Ctrl+Shift with the arrows, choose the word alone, without the comma or the bracket next to it, in the texts, the slides, the shapes and the boxes to type in.
- What the bar says begins with a capital, such as "The document is protected".
- A web page made by Excel shows no code above its tables when it is opened, and the widths of its columns are still in the file when it is saved.
- An SVG that gives the font of its texts in one go (`font: bold 36px Georgia`) has them with their size, font and bold.
- Preferences: choosing the language of the interface shows at once the units that come with it, if nobody chose others.
- SVG pictures: a text of several lines, or with words of another color or font, is drawn as it is and not as a single line.
- Screen readers are told of the strip that offers the ribbon the first time, and of the one of the donations. The buttons that only show a sign, a color or a picture have a name: special characters, pieces of an equation, the colors of the dialogs, the areas of a pivot table and the crosses of the panels.
- The save dialog offers PDF in the four programs, not only in RustyDraw.
- A file whose main font has a `&` in its name is no longer saved with a broken theme when it goes from one format to another.
- Two kinds of diagram, and a box of Clear Part of the Content in RustyCalc, showed an internal name in Spanish.
- With those shortcuts, others that did something else, and could do harm, do what Office does or nothing: Ctrl+1, 2 and 5 are the line spacing, Shift+F7 the synonyms, Ctrl+Shift+A capitals,
  Ctrl+Shift+- in RustyCalc takes the borders off instead of deleting cells, and Ctrl+Q no longer leaves the program.
- Alt+Q opens Find a Command with the ribbon or with the shortcuts of Office. What was typed next went into the document.
- Opening or pasting a web page of more than 4 MB could close the program, depending on the letter that was there.
- Replace Colors: a click on the background of a picture makes it transparent; it was turned into white, which in most pictures it was already.
- In a protected document, a mark that is out of place in the format of a paragraph no longer opens another part of it once it is saved.
- One of something is said in the singular: "1 character", "1 slide", "1 row".
- With Page Down held in the print preview, the sheets gone by are no longer painted before the one that is seen.

### Added
- RustyWriter: the layout tab of the tables aligns the text of the cells: left, center and right, and top, middle and bottom.
- RustyWriter: "-->", "==>", "<--" and "<==" become arrows as they are typed. Undo gives them back, and it can be turned off in AutoCorrect.
- RustyWriter: the spaces are put right around a word that is cut, pasted or dragged, with its option in AutoCorrect.
- **RustyWriter: a picture is cropped with the mouse**, as in RustyImpress: its handles hide the sides and dragging inside moves the picture behind its frame. Crop by % asks for the numbers.
- RustyWriter: a cross-reference can point at a bookmark, by its text or its page.
- RustyWriter: Text Highlight Color, in Home, has its name and its sign, and Repeat Header Rows is in the layout tab of the tables.
- **RustyWriter: a web page is pasted with all of its look if "Keep source formatting" is chosen**: fonts, sizes, colors and alignment. Pasted as usual it keeps the emphasis and takes the letters of
  the document, as in Word.
- RustyWriter: Page Number, in the ribbon, has Top of Page, Bottom of Page and Current Position. Clicked from the text it goes to the footer; it was put in the middle of the text.
- RustyWriter: Format Page Numbers, next to Page Number: how they are written and where they start, as for a paper that counts from its third page. It was only in Page Format.
- **RustyWriter: what each entry of a table of contents is made of**, level by level: the number, the text, tabs, the page and any words between them, in any order. It is kept in ODT and DOCX;
  Word keeps what its field can say (levels without a page, and what goes before the page).
- **RustyWriter: several tables of contents in a document, also one for each chapter**, that lists only its headings. LibreOffice and Word bring them up to date the same way.
- **RustyWriter: a header and a footer of its own for each section.** "Link to Previous Section", in the ribbon while a header is written and in the fields menu, breaks the link or puts it back; the
  label of the header says its section, and whether it is that of the first page or of the even ones. Continuous, even page and odd page section breaks besides the usual one.
- RustyWriter, mail merge: Address Block and Greeting Line, made with the columns that look like it by their name, and Finish > Print.
- RustyWriter: the right button on a style of the ribbon modifies it or updates it from the selection. "Moderate" margins, and "Line spacing options" at the end of that list.
- RustyWriter: Split Cell asks for the columns and rows, and also splits a cell that was not merged.
- RustyWriter: Find a Command knows what Word and LibreOffice Writer call our orders.
- RustyCalc: a turned picture or shape over hidden columns keeps its size when an XLSX is saved as ODS. It was left as a line.
- RustyCalc: Lock Cell, beside Protect Sheet, says which cells can be written once the sheet is protected.
- **RustyCalc: Convert Text to Numbers** (Edit menu, and More Tools on the Data tab), for the amounts, dates and percentages that came as texts and that nothing adds up.
- **RustyCalc: Next Comment and Previous Comment**, through all the sheets, beside the order that shows, hides or deletes them all.
- **RustyCalc: the custom number format has the usual codes to start from**, not only those of the workbook.
- **RustyCalc: the cells that a formula names have colors while it is edited**, the same on the sheet and in the text, each with its own.
- **RustyCalc: text filters** (contains, begins with, ends with…) and those that ask for a number or a date, in the list of the filter button, which also clears the filter of
  that column by its name. Clear Filter and Reapply have their own buttons.
- **RustyCalc: more at hand on the Home tab**: Paste only the values, the formulas or the formats, transposed or as a link; Merge Across, Merge Without Centering and Unmerge;
  indents; text at an angle, vertical or turned; the comma style; scientific and fraction formats; left, right, thick and double borders; and Clear All, only the comments or
  only the hyperlinks. They are in the Edit and Format menus too.
- **RustyCalc: a web or e-mail address that is typed becomes a link.** Undo once and it is plain text.
- **Charts: trend lines, error bars, a secondary axis and the table of the data are in Add Chart Element**, for the series that is chosen; Change Chart Type and Select Data are
  the first buttons of their group.
- RustyImpress and RustyDraw can keep the look of the text of a web page as well, also when there is a table among it, whose rows become lines with tabs.
  Such a page was pasted without any format, and there was nothing to choose.
- **RustyImpress and RustyDraw: the columns and the rows of a table are resized by dragging their line**, and the others move without changing, as in PowerPoint. A double click fits a column to its text.
  The width and the height are also in the properties, in the ribbon and in a dialog, with numbers.
- **RustyImpress: the empty placeholders have their buttons**, as in PowerPoint: a table, a chart, a diagram, a picture or a video, which takes the place of the placeholder.
- **RustyImpress and RustyDraw: a pencil and a marker** (Insert > Draw by Hand). The marker highlights the letters of a text, also those of a PDF opened in RustyDraw, and takes the highlight
  off if it goes over them again; elsewhere it leaves a wide see-through stroke.
- **RustyImpress and RustyDraw: styles for shapes and for pictures**, drawn in small with the colors of the theme, in the ribbon; next to them, the border of a picture, and shadow and effects.
- **RustyImpress and RustyDraw: Format > Replace Font…** puts a font where another one is on every slide or page, and in their masters and the theme.
- RustyImpress and RustyDraw: several shapes are aligned and distributed with the slide or the page, or with each other, as chosen in the Align menu.
- RustyImpress: the layouts are seen in small in the menus of New Slide and Layout.
- **RustyImpress, in the ribbon: what the tabs of PowerPoint have at hand.** Transitions has the effect options, the duration, going on after some seconds and by a click; Animations has the
  effect options (direction, by paragraphs), when the effect starts, how long it lasts and waits, and moving it before or after the others, and marks the effect that the shape has; the slide
  show has its times, its narration, the loop and the presenter console as boxes to tick; Home has the line spacing, the vertical alignment, the columns and the highlight of the text, and turning
  it into a diagram; and the tables have their borders, the alignment of the cells and choosing a row, a column or the whole table.
- RustyImpress: Slide > Reset Slide puts the placeholders back where the layout says and with its look, with the ones that were deleted. What is written stays.
- **RustyImpress: 34 more animation effects**: 8 entrances with their exits (basic swivel, boomerang, pinwheel, drop, whip, center revolve, curve up and flip), 8 emphases (complementary color 2,
  contrasting color, color pulse, grow with color, brush color, bold flash, bold reveal and underline) and 18 motion paths, among them the polygons, stars, loop, spring and heartbeat. They play in the show and are kept in PPTX and ODP.
- **RustyImpress: View > Handout Master**: the pages with several slides may have a header, footer, date and number that are not those of the notes. They are read from PPTX and ODP and kept there;
  until now they were printed with those of the notes.
- The warnings of what a presentation or the shapes of a text lose are in the language of the interface; some were in Spanish.
- **A workbook named .xls that is a web page inside**, as many programs and banks give theirs, opens in RustyCalc with its numbers, colors, borders and widths; it is saved as another kind of file.
- **Diagrams: a timeline, a matrix, a Venn diagram and a funnel**, besides the five kinds there were, in the four programs.
- **Find a Command (Shift+Esc) understands what other programs call our orders**: "Freeze Panes", "Merge and Center", "AutoFit", "Print Titles", "Data Validation"… In the language of the
  interface and in English; the list says our name and the menu it is in. So it does with
  what the four programs share: "Options", "Rename", "Print Preview", "Compress Pictures", "Dark Mode"…
- **Print preview that can be read**: a whole sheet, as large as the window lets, with buttons to go to the next one; a click brings it near, and "Several at once" shows them small as before.
- The start window looks for a recent document while you type, and pins those that have to stay at the top.
- The menu of a tab opens the folder of the document, copies its path and closes the other ones.
- **The keyboard shortcuts of Microsoft Office, in every language** (Tools > Preferences > General): F12 saves with another name, Ctrl+F12 opens, Shift+F12 saves, Ctrl+F2 prints, F4 repeats, F5 goes to a page, Ctrl+9 and Ctrl+0 hide rows and columns… In Spanish, also its letters: Ctrl+G, A, U, B, L, E, N, K, S, T, Q. Whoever chooses the ribbon is offered them, once.
- **A DOCX, XLSX, PPTX, ODT, ODS, ODP or ODG that did not come whole is opened** with what can be read of it: the text up to where it is cut and the pictures and sheets that came. It says so, and the file is not written over: it is saved with another name.
- File > Recent Documents can be emptied; the pinned ones stay.

### Changed
- **RustyWriter: what a DOCX has and an ODT has no place for is kept in the ODT, and comes back when it is saved as a DOCX again.** Effects, animations and spacing to the grid of letters, mirrored indents, bar tabs, uncommon
  borders and numbers, cell diagonals, hidden rows, the look of tables, text direction of a section, paper tray, options of the document and where a frame may go. LibreOffice does not show them, and it is said; it drops them if it saves the file.
- RustyWriter: Enter in an empty item of a sublist goes up one level, as in Word and LibreOffice; at the first level it leaves the list, as before.
- RustyWriter: in a new header or footer, the Tab key goes to the middle and then to the right.
- RustyWriter: in a table, Formula proposes to add up what is on its left when there is nothing above, as Word does.
- **RustyCalc: what an XLSX has and an ODS has no place for is kept in the ODS as well**: patterns and gradients of cells, filters by icon, by dates or as *this month*, how a table is sorted, the workbook's own table styles, ranges with
  permission, icons chosen one by one, border and direction of data bars, which rules of a conditional format stop, theme colours of scales and tabs, cells typed as text, errors to ignore, consolidation, what is said of names and macros and the
  rest of the settings of sheets and workbook. What other programs do not show is said, and so are phonetic guides, which are lost.
- RustyCalc: what was called Sheet Printing is now Print Titles and Gridlines, which is what is looked for in it.
- **RustyImpress: what a PPTX has and an ODP has no place for is kept in the ODP too**: gradients, patterns and compound lines, effects (reflection, bevels, inner shadows), fonts of other scripts, distributed paragraphs and numbers of other
  countries, actions on hover and of macros, programs or custom shows, the sound of a click, locks, the pen of the show and the rest of its settings. What other programs do not show is said; a program is never run from an ODP.
- RustyImpress: an entrance or an exit given to a list of a slide comes paragraph by paragraph, as in PowerPoint. «As one object» is in its options.
- PDF, in the four programs: the title, the author, the subject and the keywords of the document go in the PDF by themselves, and the export dialog comes with them written. The author does not if personal data is taken out when saving.
- **Fields that ODF does not have go to an ODT as they were, with their result** (FILENAME with its path, ADVANCE, INCLUDETEXT, a formula that is not alone in its cell, fields with a format of their own…). They were only text. LibreOffice opens them as fields it does not know.
- **Company, manager and when it was printed go with DOCX, XLSX and PPTX to OpenDocument and back.**

## [0.11.0-alpha] - 2026-12-26

### Fixed first
- **RustyCalc: changing a pivot table made in Excel no longer loses what it had**: the names given to fields and items, the order given to the items, the subtotals with a
  function of their own, the formats of its parts and the name of its source. If something cannot be kept, it says so. A name is changed by typing over its cell.
- **RustyImpress and RustyDraw: exporting all the slides or pages as pictures asks before replacing** those that there were in the folder with the same names (`name-1.png`,
  `name-2.png`…): they were lost without a word. After giving up that export, the next one of a single slide is of that slide alone.
- **Exporting as a picture or as a book with a name without an extension writes that picture or book.** The document was saved with that name instead, and nothing was exported.
- **RustyWriter: a DOCX keeps in ODT, and on screen, what it lost without a word.** What is placed from the right, bottom, inside or outside margin of the page stays there; the
  patterns behind letters, paragraphs and cells go as the color that is seen; and the border of a picture comes back from an ODT with its dashes and its transparency. The
  dialog of the position has those margins too.
- **What DOCX to ODT and PPTX to ODP leave out is said, each thing with its words:** effects and animations of letters, text fitted to a
  width, bar tabs, mirrored indents, cell diagonals, hidden rows, paper tray, uncommon borders and numbers; click sounds, pen color,
  double lines, gradients of lines and letters, underline color. Links in simple fields and the sections without line numbers are kept.
- **RustyCalc: in a split window one writes in the pane that was clicked.** Typing, the arrows, selecting, filling and the scroll bars were always of the last pane, and a
  double click in another one scrolled the last one to that cell. F6 goes through the panes. Where each one is and which one is in use are read from XLSX and ODS and saved there.
- RustyCalc: Text to Columns keeps the zeros in front of a postal code and all the figures of a long number.
- **RustyImpress: a PPTX that starts with a custom show opens in LibreOffice after deleting or moving slides.** LibreOffice closed, or showed other slides: it looks for them by the number of their file, and now they are numbered in their order.

### Fixed: RustyWriter
- **ODT:** a link to a file beside the document is written as LibreOffice does; it did not find the file.
- **RustyWriter, with the changes tracked:** the bookmarks of a text that is turned into a table, moved, sorted, dragged elsewhere or given a link go with it when that is accepted; they were lost, and the
  references to them with them. So do the comments of a text given a link, and those that ended in a paragraph that goes. And a form field put in the middle of struck out text is no longer struck out too.
- **RustyWriter, with the changes tracked:** an index, a bibliography or a table of contents put in place of what is selected goes after what is struck out, and not before text
  that is joined to it or inside a field, a comment or a bookmark that ended there; and typing over goes on to the next letter instead of stopping at those already struck out.
- **RustyWriter: text pasted from one document into another is as it was**: the colour or gradient behind the paragraph, its borders, tabs and exact spacing, the
  language and the named style with all it says. Without a picture among the text, only what a web page can say came. What comes from other programs is as before.
- RustyWriter: a small DOCX with a style of thousands of properties, used by many tables, no longer blocks the program for many seconds.
- RustyWriter: with the changes tracked, text that is cut and pasted takes its bookmark along once the changes are accepted, also if it is pasted over itself. The bookmark was lost.
- RustyWriter: page borders only on the first page of a section, or on the others; picture bullets; moved text struck out where it was; and the dashes of the border of a picture.
- RustyWriter: a document with a reference to a note that is gone can be saved as ODT: the number stays as text, and it is said.
- RustyWriter: text of the automatic color is white over the same colors as in Word and LibreOffice, also over a gradient; over a medium blue or gray it was black.
- RustyWriter: the old drawings of Word (VML) are seen as they are: lines, polygons, curves and the preset shapes, with their fill, their line and their arrows, also in a group, and a box
  with text has the color and the thickness of its own border. Before there was nothing, or a rectangle with a black line. They go to ODT as shapes. Handwriting in ink shows the
  picture that the document brings of it, and is kept as it was; and the canvases of Word are seen.
- RustyWriter: the number of pages of the document, written in a table or a text box, was always 1.
- RustyWriter: with a picture chosen, the text cursor is no longer drawn beside it, as tall as the picture.
- RustyWriter: what the mail merge has to say is read whole, in as many lines as it needs.
- RustyWriter: a line with a picture or a box in it follows the grid of the page, and what a multiple line spacing adds to it is of its letters and not of the mark at the end
  of the paragraph. In a text made with LibreOffice, a multiple spacing on a grid adds what it adds there: some 5 points less in each line.
- RustyWriter: the tip of a link inside the document says which paragraph it goes to, and not `#_Toc100000003`.
- RustyWriter: going to the web view while writing a note stays at the note.
- RustyWriter: the stylistic sets and the other font features show an example of what is written in them.
- RustyWriter: an equation, or a picture in the line of the text, chosen with the keyboard and with nothing else, was not copied. Now it is, and the equation is pasted as one that can be edited in a slide, a drawing or a sheet.
  Several of them together too; and if what was copied has no place where it is pasted, it says so.
- RustyWriter: letters with transparency and no colour of their own are seen in LibreOffice too when saved as DOCX. They were there and nobody could see them.
- RustyWriter: with a single character selected, the status bar says so in the singular.

### Fixed: RustyCalc
- **RustyCalc: a workbook with a broken link to another file is saved as an ODS that opens.** What was kept of the other workbook was left without its end, and no program could read the file.
- **RustyCalc: columns can be inserted and deleted inside a list with a filter**, also in a table and with an advanced filter. Each condition follows its column; the one of a
  deleted column goes with it, and the rows that only it hid are seen again. It asked for the filter to be removed first.
- **RustyCalc: the average, the count and the sum of the status bar leave out the rows that are not seen**, filtered or hidden. With a filter on they were those of the whole list.
- **RustyCalc: the invoice and the quote made from the templates are printed as wide as the paper.** The column of the amounts, with the total, went to a page of its own.
- **RustyCalc: the filter of a custom view goes with its column when others are inserted or deleted before it.** It went on to another column, and showing the view could leave
  the sheet without a row.
- **RustyCalc: a workbook saved with a whole column or row selected opens at its first cell**, also in Excel and LibreOffice. It opened in row 1,048,576, or in column XFD.
- RustyCalc: a scrolled sheet that was not split opened at its first row in LibreOffice when it was saved as ODS from XLSX.
- RustyCalc: writing in a cell seen only in part, after scrolling to the right or down, shows the rest of it and no more. The sheet jumped back to its first column or row.
- RustyCalc: the wheel moves the tabs of the sheets when they do not fit.
- RustyCalc: the names of the fields and items of a pivot table are never translated in its dialog, in its design or in the slicers: a field called «Cantidad» was «Anzahl» in
  German.
- RustyCalc: the help of some functions in Dutch, Polish, Basque and Galician reads better, among them `GAUSS` in Polish, which said something else. That of `REGEXTEST` says in every language what it does: whether anything in the text matches.
- RustyCalc: a month or a day cut short that is alone in its cell, such as «Feb» over a column, is not underlined as a mistake.
- RustyCalc: duplicating a sheet of a damaged file does not take all the memory. The parts of a drawing that point at each other were copied again and again, and now once
  each, shared as in the original. What does not fit is said, and nothing changes.
- RustyCalc: the Standard Filter makes room for the buttons it puts on the titles, as the AutoFilter does. They covered the end of the names.
- RustyCalc: F4 changes the two ends of a range just pointed at, or all the references chosen in the formula. It changed only the last one: `B2:$C$4`.
- RustyCalc: in Data Validation, choosing a kind takes the keyboard to what has to be typed for it. The menu no longer has the dialog of the series twice.
- RustyCalc: the band that says how a CSV was read is over its sheet only, and not over the ones added beside it.
- RustyCalc: undoing Split Window left the first rows and columns out of view, and redoing it took the cursor to A1.
- RustyCalc: a chart whose file says no number format for its axes got one when the format of its cells was changed and undone.
- RustyCalc: asking for a pivot table with empty cells beyond the data chosen says what to choose,
  instead of opening a dialog without fields.

### Fixed: RustyImpress and RustyDraw
- RustyImpress: on Windows, the process that plays a video closed when the system had nothing more to give it.
- RustyImpress: on Windows, going back in a video that had ended could leave it without a picture.
- **RustyImpress and RustyDraw check the spelling of each text in its own language**, as RustyWriter does, in the slides and in their notes. All of it was checked in one, and a slide in English was underlined whole.
- **RustyImpress: the text is read on a dark background.** Choosing one for a slide, a layout or the master left the letters black on it; now text and background change places, as in the
  background styles of PowerPoint, and slides with a background of their own stay as they were.
- **RustyImpress: a video with subtitles, or one in WMV, AVI, MKV, OGG and other formats, can be pasted into another presentation**, with its group if it is in one. It
  could not be pasted, or was left out of what was. The subtitles go with the video, also out of the file when it is deleted, and the video is no longer pasted twice.
- RustyImpress and RustyDraw: words with the automatic color in a paragraph, or in a graphic style, that has another were read from ODP and ODG with that other one. And a fixed color that LibreOffice
  saves as one of the theme, because the style of its shape has one, is fixed.
- RustyImpress: numbers in a circle are seen in lists.
- RustyImpress: the wheel moves speaker notes that are longer than their box, and in the slide sorter Ctrl and the wheel change the size of the slides in it. They changed the slide, and the zoom of the view behind.
- RustyImpress: a sound that is cut, fades or is not at its loudest plays so in the show, as videos did; and the narration of an exported video is as loud as it says. It was played whole and loud.
- RustyImpress: a video that is still being read when one goes on with something else is put in the slide it was asked for, and nobody is moved from their slide, their document or
  the text being typed.
- ODP: a video or a sound that comes without its picture has a card in its place, plays, and is still there when it is saved. It was lost.
- RustyDraw: the list of the pages to export as a picture is called Pages. It said What.
- RustyImpress: a slide with animations fills a screen of 1366×768 in the show. It left a black column at the right.
- RustyImpress: a video hidden while it does not play leaves its poster in the animated GIF and in the pictures of a show. There was nothing in its place.
- RustyImpress: duplicating a slide, or pasting its shapes, copies each chart once even if a damaged file names it thousands of times.
- RustyImpress: the menu of the right button in the master view has no new slide, layout, transition or animation, which are of the slides and only gave a warning.
- ODP: the part of a video or a sound that plays, its fades, its bookmarks and its subtitles are kept when a PPTX is saved as ODP, and are there again in a PPTX. LibreOffice
  plays the whole of it, as it has nothing for them. They were lost.
- RustyImpress: the numbers of a numbered list are in the letters of its text. They took the font of the bullets, Arial in the usual design,
  also when an ODP was opened. And there is room for two figures: from the tenth on, the text was not under that of the others.
- RustyImpress: the layouts of a design from somebody else keep their names in other languages. Those that were also a word of the interface were translated, and the rest were not.
- RustyImpress and RustyDraw: the text cursor and the chosen text are seen over any colour. They were the same blue that shapes are filled with.
- RustyDraw: Enter after the name of a new layer adds it and stays in the dialog, for the next one or to set it.
- RustyImpress: Ctrl+M makes a new slide also while the notes are being written.
- RustyImpress: the background of a slide without one of its own says that the one seen is that of its master, instead of an empty panel.
- RustyImpress: a click on the empty place of a picture, a chart, a table or a video asks for it. That of a picture let one write in it, and the others were not seen.
- RustyImpress: an outline with titles pasted in the middle of a slide in the Outline view becomes slides after it, instead of more points in it.
- RustyImpress: the list of comments offers to write one when there are none.
- RustyImpress: in Compare with Another Presentation, the space bar and a double click mark a change to be brought.
- RustyDraw: the layers say which one the selected shapes are in, and offer to move them only to the others.
- RustyImpress: videos and sounds inside a group play in the show, in their place, turned and sized as the group shows them. They were only pictures.
- RustyImpress and RustyDraw: the paragraph after one that ends in a link does not start as part of the link.

### Fixed: The whole suite
- The background of a slide, a chart or a picture was called "Highlighting" in the panes and dialogs of most languages.
- **A touchpad moves things by as much as the fingers do**: a small gesture passes one slide and not several, the zoom with Ctrl goes little by little, and lists, sheets, panels and
  dialogs follow the fingers. Each tiny movement counted as a whole notch of a wheel. The wheel of a mouse does what it did, and turning one that is also pushed sideways no longer scrolls down.
- **Numbers with the separator of the thousands are understood in the limits of the axes and the data of a chart, in the rules of the conditional formatting and in the step of a series**: 10.000 was
  taken as 10 where the comma is the decimal one. Percentages are too, and in the rules also dates, which were compared as texts and never matched.
- **In other languages than Spanish, the names given by the user are no longer translated in the dialogs.** A column called «Fecha» or «Total», a layer called «Fondo» and any other name that is also a
  text of the interface was shown in German or in English when sorting, filtering, making subtotals, moving sheets and in the lists of layers, views, names and fields.
- **Undoing leaves the cursor, what was selected and what was seen as they were.** In a text, an order about the page, the section or the cover went to the beginning
  or lost the selection; in a sheet it went to the cells or the sheet that changed, and the chosen objects were let go; in slides and drawings the place
  was guessed from the text.
- **Speaker notes and the text fields of the dialogs have undo and redo while they are typed**, by steps, as in the rest of the program.
- "Remove personal data on saving" also takes out who says each comment with replies of an ODS, and when. LibreOffice 26.8 writes their names and accounts there.
- A cropped picture that fills a shape stays cropped in ODT and ODP. It was seen whole.
- What is marked as not to be checked is still so after saving in ODP, ODG or PPTX, and so is a language with a variant, as Valencian.
- The color of the grid of a chart that already had one is saved when it changes. It kept the old one in the file.
- The help of a button goes away when it is clicked or when something is typed; it stayed over the text.
- The styles in the ribbon have a name for screen readers.
- The line around a shape has its thickness in thumbnails, exported pictures and screens with a scale. It was as wide as at 100%, and covered small shapes.
- SVG files opened or inserted as shapes keep the round or square ends and corners of their lines.
- The spelling panel goes to another corner when it would cover the word it asks about.
- The presenter console, the thumbnails and the exported pictures have no light line at the edge of a dark slide.
- XLSX: a workbook with a large sheet, saved again after changing which sheet is in front, had two sheets selected or none. Excel takes two as a group, and what is typed
  in one goes to both.
- The list of the buttons of the toolbar stays in its place while they are chosen. Each click opened another list beside it, and Esc went back to the old one.
- The button of a dialog that has the keyboard keeps its whole frame with the mouse over it.
- Three damaged files that were saved badly or slowly: an ODF object with a part that nobody can read inside a PPTX no longer spoils the ODP or ODT that it is saved
  as, a list of content types inside itself no longer leaves in it parts that are gone, and changing a chart with hundreds of long series takes about half the memory and the time.
- The gradient behind the paragraphs of a style comes with it from another document.
- Enter in the dialogs with a list and a name (scenarios and names in RustyCalc, custom shows in RustyImpress, the replacements of AutoCorrect) keeps what was
  written and stays open. It closed them and what was written was lost.

### Changed
- **RustyWriter: typing in a table of thousands of rows is as quick as in a short one**: only the page of the cell is laid out again, and what follows if the row is taller.
- RustyWriter: opening a long document and typing in it take a fifth fewer processor instructions, and exporting it to PDF a tenth.
- RustyWriter: typing inside a very long table no longer costs more with the tab of its design in view.
- RustyWriter: the borders of a paragraph have a list in the ribbon, one side at a time; the page number goes to the header or the footer in one click; and the zoom to one
  page, to two or to the width of the page is in the View tab.
- RustyWriter: after inserting the caption of a picture, the cursor is at its end and what is typed goes there. The picture stayed chosen, and the first letter replaced it.
- RustyWriter: the tables of a header or a footer have their handle too, and the edges of their columns are dragged as in the text.
- **RustyWriter: the colour behind a paragraph can be a gradient**, across, down, along the diagonal or from the middle (Format > Paragraph), with its preview. Copy
  Formatting takes it, and it goes to HTML and EPUB; RTF, which has none, takes the colour of its middle.
- RustyWriter: the tables with text around them of a DOC and an RTF are read in their place, also on opposite sides of the page, and an RTF is saved with it. A web page
  has them at the left or the right, and one that is opened or pasted with its tables there brings them so.
- RustyWriter: cutting a whole table takes it away, as in Word; it left an empty one behind. The properties of a table inside a text box say whether the text goes round it.
- **RustyWriter: a table is moved by the handle at its corner**, and the text goes round it; the arrows move it once it is taken, 1 mm at a time, 10 with Shift. Table >
  Table Properties says whether the text goes round it, where it is from the page, the margins or the text, the space on each side and whether it may be over other
  tables. Back in the text it has the alignment and the indent it had. Copied, it goes to another document with its place.
- ODT: the rows of a table are as high in LibreOffice as here. Each cell was saved with a line of its own, and every row came out half a point higher.
- **RustyWriter: a table with text around it is seen where Word puts it** (against the text, the margin or the page), with the text round it, also what comes before it
  on the page. It goes on in the next page if it is taller than the room left. It was drawn in its place of the text, which moved the whole page. The tables of an ODT
  that LibreOffice saves inside a frame are read as such tables, and in Word they are tables again and not boxes.
- RustyWriter: the end of a paragraph after a column break has its line at the top of the next column, as in Word and LibreOffice. The text there began a line too high.
- ODT: a line glued to other shapes is saved as a connector that says to which ones, and at which point, and a DOCX keeps it when it comes back.
- ODT: a connector with an elbow or a curve bends where the file says. It always did halfway.
- RustyCalc: a group with many copies of the same chart is copied, duplicated and pasted in a third of the time, and its data goes once to the workbook where it is pasted.
- **RustyCalc: the ribbon has the rules of conditional formatting in view**, from Greater Than to the icon sets: each opens the dialog with its rule half made and the
  cursor where the value goes. The rules of the selection, or of the sheet, are cleared from there too. AutoSum has a list with the average, the count, the highest
  and the lowest, and Format Table makes a table, with its filters and its tab. New data bars are blue; they were red.
- RustyCalc: showing a custom view closes the dialog, that was over what it showed.
- RustyCalc: Text to Columns takes several spaces together as one when the texts are lined up with them.
- **RustyCalc: Data > Data Sources lists where the tables of web pages and XML files came from**: each one can be updated alone, taken from another file or address, or left as
  it is, with its data and without its path. In ODS the source is kept too, as a link to external data that LibreOffice also has.
- **RustyCalc: a CSV with more rows than a sheet goes on in other sheets**, or keeps only what fits, as is chosen over it. It is a new workbook, and the file is never written over
  with a part of it.
- RustyCalc: a table made with the whole sheet or whole columns selected takes only what has something. It said that it did not fit.
- **RustyCalc: the window no longer stops while many cells change.** Sorting, splitting into columns, removing duplicates, filling, pasting, replacing, inserting cells and the
  filters with criteria go on their own from 100,000 cells: if they take a while, a dialog says so and Cancel leaves the sheet as it was. It is still one step to undo.
  So do Ctrl+Enter over a selection, Delete, the formats, merging, removing rows and columns, subtotals and the tables pasted from another program.
- **RustyCalc: Text to Columns also splits texts of a fixed width**, with the cuts proposed where every line has a gap: a click puts one, dragging moves it and a double click
  takes it away, or the arrows, Shift and the space bar. Their places can be typed too.
- RustyCalc: a conditional format compared with a date shows the date when it is opened again, not its number.
- RustyCalc: hidden columns no longer count in the sums of the status bar, as in LibreOffice; hidden rows already did not.
- RustyCalc: the arguments of a function stay in sight while cells of another sheet are being pointed at.
- RustyCalc: screen readers call the box of the cell styles by its name; it was that of the paragraphs.
- **RustyCalc: the months and days of a pivot table go in their order**, and so do the texts of the lists of the user, as in Excel: January, February, March… and not by their
  letters. Also in its slicers, its filters, the recommended charts and those of tables. A file that has them in another order keeps it.
- **RustyCalc: the chart of a pivot table says all the names of each point**: with several fields, or with the values in the rows, the month, the zone and the value one under
  another, and the whole name of each series («North - Sum of Sales»). Its field buttons no longer cover the highest bars.
- RustyCalc: two clicks on a field of a pivot table put it in the rows or in the values, or take it away; the right button says where to, each box shows its number, and the
  dialog itself says what is missing to accept it.
- RustyCalc: Recommended Charts proposes lines only for dates, months and numbers in order: many names are bars, and a list of sales is added up first.
- RustyCalc: many charts chosen together are duplicated at once: 500 of them, half a second instead of 15.
- RustyCalc: a series can fill a column down to the last row of the sheet; it was refused beyond a million cells. It takes a quarter of what it did, and undoing it is
  immediate.
- RustyCalc: typing a value that a million formulas use takes a third of the time, and undoing it needs a fraction of the memory. A format given to whole columns, or to the
  whole sheet, no longer goes cell by cell.
- **RustyCalc: the sheets inserted from another file come with all they have**: pictures, shapes, charts, notes, validations, conditional formats, sparklines, what is
  printed and how, from XLSX, ODS and XLS, and with the colours they had. Only the cells and their formats came. A chart of a sheet that is not brought keeps the
  values it had. Tables and pivot tables come as cells.
- **RustyCalc: commands over whole columns of a million rows take tenths of a second**: formats, filling, pasting and clearing. Text to columns takes about one, and
  sorting ten columns a few. They go now over any number of cells, and undoing them is immediate. A million copied formulas are computed at once, in several threads: filling a column with them takes a fifth of what it did.
- RustyCalc: with some cells already frozen, Freeze First Row or First Column changes to that; it only unfroze them.
- RustyCalc: the values of a pivot table can go in the rows, at any place among the fields: they are one more field to drag in the panel. They went to the columns.
- RustyCalc: Insert > Recommended Charts proposes charts for what is selected, or for the pivot table under the cursor, each one seen before it is inserted. For a list that
  repeats its names, the first ones add it up, with their pivot table in a new sheet.
- RustyCalc: copying a sheet with many charts no longer takes the square of how many there are: 4,000 of them, 2 seconds instead of 29.
- **RustyCalc: inserting and deleting rows and columns in a sheet with a million rows is done at once**: 0.02 seconds a row and 0.1 a column, where it took 0.7, with a
  third of the memory. With two million formulas, a quarter of a second. Any number of rows can be deleted together, and as many inserted as fit: it was 100,000.
- RustyCalc: hiding the rows from one down to the end of the sheet hides them all, as in Excel, and the file does not grow; it was only some way below the data.
  Rows put in a sheet like that, one of Excel too, are seen: they came out hidden, and the ones that were shown again were one pixel tall.
- **RustyCalc: pivot tables in compact, outline and tabular form**, for the whole table or for each field, with their subtotals above or below the detail or without
  them, labels repeated in each row and a blank line after each item. They are read, changed and saved in XLSX and ODS (Data > Pivot Table > Pivot Table Design). A
  table in another form was made tabular as soon as it was changed.
- RustyCalc: the style of a pivot table is chosen among the 84 of Excel and those the workbook brings, or a new one is made from a colour, with banded rows and columns.
- RustyCalc: a chart of a pivot table no longer draws its subtotals, headings and empty rows as if they were more data.
- RustyCalc: replacing also changes the text inside a SmartArt, in what is drawn and in its data, so that Excel shows it too. It was only found.
- ODS: the link of a whole shape, picture or group is read and saved, as LibreOffice does with shapes and pictures. The link of a shape in a cell was taken as that
  of the cell.
- RustyImpress and RustyDraw: in the dialogs of the area, the line, the effects, the letters and the paragraph, what several shapes do not have in common is left blank, and only
  what is touched changes in them. They showed what the first one had, and some of it was given to all.
- **RustyImpress and RustyDraw: the masters have a tab in the ribbon while they are changed**, with a new one, its copy, its name, the designs, the colors, the background and the way out. The menu of a master opens where the pointer is, not at the foot of the window, and the list of New Slide duplicates the one in view.
- RustyDraw: Dimension Line in the Design tab takes the tool, with the options of the chosen one in its list; it only opened the options. The gallery is in view in the Insert tab.
- RustyImpress: exporting or printing a range that is not there says so of slides, and not of pages.
- RustyImpress and RustyDraw: a dimension line drawn along an edge of a shape goes on the side that is free. Its text came out over the shape.
- RustyImpress: the first letter typed in the notes of a slide, after those of another, is undone with the ones that follow it. It took one more step.
- **RustyImpress: the slides of another file are seen before importing them**, in small and as they come into view, with a click or the space to mark each one, and the
  arrows to go along them. There was only a list of titles.
- RustyImpress and RustyDraw: the bevel of a shape is seen, as a light and a dark edge. It was only kept.
- ODP: the line spacing that does not depend on the font (`style:font-independent-line-spacing`) is seen as in LibreOffice, and kept.
- **Preferences are in five tabs**: General, Appearance, Writing, New Documents and Spreadsheets. They were 27 rows, more than fit in a full HD screen; now each tab fits in a window of
  1024 × 600. The arrows and Ctrl+Page Up and Page Down go through them. The settings that were saved are the same.
- Screen readers no longer find, in some dialogs, one more control as large as the window and called as all its texts together.
- The question before opening the file of a link shows the whole path, in as many lines as it takes. A very long one was cut in the middle; if it does not fit now, it is not opened.
- With the personal data taken out on saving, it says that the paths of linked files stay, if there are any.
- The ribbon goes where the work is: what is inserted brings its own tab, and writing in a header or a footer has one, with the page number, the date, the jump from one
  to the other and the way out. The tab there was comes back afterwards. A chart put in a text stays chosen, as a picture does.
- **The styles of a table are in the ribbon, each one drawn**, with its header, its totals and its bands one click away, in the four programs. They were in a dialog.
- **More of the shortcuts that people bring from Microsoft Office**, only where a language leaves them free: Ctrl+Alt+1, 2 and 3 for headings, Ctrl+Alt+M for a comment,
  Ctrl+Shift+E to track changes, Ctrl+Shift+G to count words, Ctrl+Alt+V to paste without format, Shift+F2, Shift+F3 and Ctrl+9 in sheets, Ctrl+G to group in slides. F4
  does the last command again where it has nothing else to do.
- The sounds of a slide show are heard in the Flatpak: they were given to a player that it does not let out.
- The charts of pivot tables that LibreOffice writes in ODS are read with their names. They had numbers instead, and all their data as the name of the series.
- In a chart with groups of categories, names that do not fit stand up over those of their groups. They went through them.
- Replacing also changes the text inside a SmartArt, in what is drawn and in its data, so that Office shows it too. RustyCalc only found it; RustyWriter and
  RustyImpress did not see it.
- The gradient behind a paragraph of an ODT is seen, printed and saved again, also through a DOCX, where Word sees the colour of its middle. It was lost.
- A connector with an elbow between two shapes that are almost level is straight. It had a notch of one pixel.
- **PDF: a chart line with thousands of points is one stroke, and not one for each point.** The file is up to nine times smaller and is made and opened several
  times faster, with better corners. What falls on the same spot of the paper is not written again.

### Added
- **RustyWriter: a protected DOCX lets its parts for everyone be changed**, those that Word calls editable regions: they are seen with a soft background, and Tools > Go to Next
  Editable Region goes from one to the next. Outside of them nothing changes, whatever the order. What is for someone by name, or is not understood, stays closed. In ODT there is
  no such thing, and it is said.
- **RustyWriter: named sections can come from a file and be hidden by a condition** (Insert > Named Sections). The file is only read when it is asked for, after its whole path is shown, and never because the document names it. The condition, as `Kind EQ "draft"`, looks at the variables of the document each time they change or with F9. Both are kept in ODT and DOCX: the link was lost, and the condition could not be changed.
- RustyWriter: an AutoText can have a short name to type instead of the whole one, and the dialog of the borders of a table also has the room from the border to the text.
- **RustyWriter: pictures of a DOCX cut to a shape, with a shadow, a glow, soft edges, a reflection or in two tones look as in Word**, on screen, on paper and in PDF. They were seen as plain rectangles. In ODT they are saved as shapes filled with the picture, as LibreOffice has them; the reflection, that ODT does not have, is kept for this suite and told on saving.
- **RustyWriter: text goes close round the outline of a picture or a shape**, not round its box, with the tight and through wrapping of Word and the contour of LibreOffice.
  Choosing Tight takes the outline of the shape, or what is seen of a picture with something clear; the one that a file brings is kept. It was read as a square.
- **RustyWriter: protected documents.** A DOCX that is read only, or that takes only comments or tracked changes, says so and lets
  exactly that be done. Tools > Protect Document puts a protection, with a password if wanted, and lifts it, with its password if it
  has one. It goes to ODT and RTF, that say what other programs will not respect.
- **RustyWriter: what other programs leave embedded in a DOCX (web pages, RTF, text or another document) is seen** in its place, with its format. It was not there. It is saved as it
  came, and Insert > Object > Convert Content Embedded from Other Programs to Text makes it part of the document, in one step to undo. All of them
  together have a limit, also when the same one is there many times: past it they are said not to be seen, and stay as they came.
- **RustyWriter, RustyImpress and RustyCalc: linked pictures can be seen.** They are still never loaded by opening a document: Insert > Object > Load Linked Pictures shows the whole
  path of each one and asks first. Only pictures in files of this computer, never of the network, and only until the document is closed.
- RustyWriter: a border around some letters (Format > Character > Advanced), with its style, thickness and color, and underline only for the words. They are seen, printed and saved in
  DOCX, ODT and RTF.
- **RustyWriter: links to a heading, a bookmark or a file.** Insert > Hyperlink says where it leads: a page of the web or an address of mail, a heading or a bookmark of the document, chosen
  from a list, or a file. A file is never opened without asking.
- **RustyWriter:** two clicks on a picture open its properties.
- **RustyWriter: a shape is filled with a gradient, a pattern or a picture, its line has everything, and it has shadow, glow, soft edges, a reflection and transparency**, with
  the same dialogs as in RustyImpress. All of it is drawn, also in PDF, and kept in DOCX and ODT; a pattern was seen as a plain colour and the effects were not seen.
- **RustyWriter: what the hands expect while writing.** A list starts with the sign that is typed: `1)`, `a)`, `a.`, `i.` or `(1)`. A click in the left margin selects the
  line, two the paragraph and three everything, and dragging along it goes on; beside a table, its row. Shift+F5 goes back to the last changes, and Insert types over what is
  there, with a sign in the status bar.
- **RustyWriter: find and replace goes from one paragraph to the next**: `^p`, `^l` and `^t` as in Word, and with regular expressions `\n`, `$` and `^$` as in LibreOffice. It
  takes out the empty paragraphs and joins the lines pasted from a PDF. The first paragraph gives its format, and with the changes tracked each end is one of them.
- **RustyWriter: numbers are recognized as they are typed in a table**, if it is asked for in that table (Table > Recognize Numbers as You Type): on leaving the cell they go to
  the right and keep their value and format («3» is «3.00 €» in a cell that had euros). They go to ODT as numbers of the table. Dates are not recognized.
- **RustyWriter: emphasis marks**, a dot, a comma or a circle over each letter or a dot under it: they are drawn, go to PDF, HTML and EPUB, and are chosen in the character
  dialog. DOCX, ODT and RTF kept them without showing them.
- RustyWriter: the minimum and the desired space between the words of a justified paragraph (Format > Paragraph > Text Flow), read from ODT and used in the lines.
- **RustyWriter: Read Aloud** (View, the Review tab of the ribbon or Ctrl+Alt+Space) reads what is selected, or from the cursor on, with the voices of the system: speech-dispatcher on Linux, and those of
  Windows and macOS. The word being said is highlighted and the page follows it, and a small bar pauses, goes to the next paragraph or the one before, and changes the speed and
  the voice. Each paragraph is read in its language, tables go cell by cell, and a note is read after the sentence that cites it. The text does not leave the computer.
- **RustyWriter: phonetic guides** (ruby), the small letters over a text that say how it is read. Those of DOCX, ODT, DOC, RTF and web pages are seen and kept; only the text
  under them was, and saving a DOCX as ODT or RTF lost that one too. "Phonetic Guide…", next to the
  drop cap, puts them, changes them and takes them away: one for a word or one for each letter.
- RustyWriter: web view (View menu), the text without pages and as wide as the window. What is printed, exported or asks for a page number still goes by pages.
- RustyWriter: Alt+F9 shows the codes of all the fields in place of what they show, as Word does. The code of one field is changed with Shift+F9, which was Alt+F9.
- **RustyWriter: what a font can do when it is asked** (Format > Character > Advanced): ligatures, lining or old-style figures, proportional or tabular ones, its own small
  capitals, stylistic sets and any other feature by its name. They are read and written as Word has them, and as LibreOffice does, with the name of the font, in ODT and RTF.
- RustyWriter: lines on the grid of the page (Format > Page), which many documents from Asia have; their tables follow it when the document says so.
- RustyWriter: transparent letters, and letters turned 90 or 270 degrees, also in DOCX and ODT.
- RustyWriter: the last line of a justified paragraph can reach both margins too, or be centred, as in LibreOffice. It is kept in DOCX, ODT and RTF.
- RustyWriter: the window split in two views of the same document (View menu), one over the other, that scroll on their own; what is written in one is seen in the
  other. And a reading view: whole pages without bars, turned with the arrows, one or two at a time.
- **RustyCalc: Format > Colors and Fonts changes those of the whole workbook at once**, as in the texts and the presentations, from the same sets or by hand: the cells, the
  borders, the charts, the shapes, the styles, the conditional formats and the sparklines that are painted with a color of the theme follow it, and what has a color of its
  own stays. It is also in the Page Layout tab. The letters of a new workbook are those of its theme, as in Excel.
- **RustyCalc: subtotals with up to three groups, one inside of another**, each with its function and its columns.
- **RustyCalc: dates are filtered by year, month and day**, in a tree with a box for each one, and with the filters for today, this week, last month, this year and the like. Those
  are kept in the file as Excel does, and Reapply Filter brings them up to date. The status bar says how many of the rows are shown.
- **RustyCalc: checkboxes in the cells, as those of Excel 365** (Insert > Checkboxes in Cells): a click or the space bar ticks them, one or all the selected ones; for the formulas they
  are TRUE and FALSE. In ODS, which has none, those values are what stays, and it is said.
- **RustyCalc: the pictures that are the content of a cell are seen**, and go with it when it is copied, sorted or moved. They were a `#VALUE!`. In ODS they go over their cell. They also go to another workbook, copied or with their sheet, and are saved there as Excel does.
- **RustyCalc: patterns and gradients in the cells**: they are seen as they are, and the Fill page of Format Cells makes them. In ODS they are still one similar color.
- **RustyCalc: links to files**, typed or chosen, in cells and in the text of shapes. Only documents, pictures, sound and video of this computer are opened, and always after asking; a
  link to a program is not even made. The relative ones are right in ODS too.
- **RustyCalc: in Text to Columns each column can be text, a date with its parts in some order, or left out**, and the result can go to another place.
- **RustyCalc: editable ranges of a protected sheet** (Tools > Editable Ranges): made, changed and removed, with a password of their own or without it. Writing in one with a password asks
  for it.
- **RustyCalc: comments with replies, as in Excel.** Ctrl+Alt+C starts one or opens the conversation of the cell: replying, changing or deleting each thing that was said, and resolving
  it or opening it again. They go with their cells when these are copied, moved, sorted or taken to another workbook, and Excel opens them as its own. Programs without them see a note that
  says the same, always up to date. Before, they were only read. Notes are still there, with Shift+F2. In ODS they are saved and
  read as LibreOffice 26.8 does, who opens them with their replies; for older versions there is a note with everything that was said, by whom and when.
- **RustyCalc: function names in English and `R1C1` references**, each one if it is chosen in Preferences: they are shown and typed so, also in the dialogs, and files are the same. New workbooks can
  have several sheets.
- **RustyCalc: live pictures of some cells**, the camera of Excel (Insert > Picture Linked to Cells, and Linked Picture in Paste Special). They show the cells as they are now, with their
  formats, charts and what lies over them, and follow them when rows, columns or sheets are added, moved, renamed or removed. A double click goes to the cells. Those of XLSX files
  are read, also the ones of Excel 2007, and those that show a named range go on when the name is changed. They are saved with an up-to-date picture for programs that do not know them. In ODS they become plain pictures, and it says so.
- RustyCalc: the border and the background of a picture are seen, and changed in Format Picture.
- **RustyCalc: tables of a web page (HTML) and of XML files.** Data > From HTML or XML, from a file or from an `https` address, lists the tables of the page, or the elements that repeat in the XML, shows the
  first rows of each and brings the one chosen to the active cell or to a new sheet, with its numbers and dates; codes keep their leading zeros. Data > Update All reads
  the files again, in one step to undo, and asks before writing over other cells. Nothing is read when a workbook is opened, and it shows the whole path of each file
  and each address before reading it. Kept in XLSX as web queries of Excel.
- RustyCalc: Alt+F1 inserts a column chart of the table the cursor is in, as in Excel.
- RustyCalc: a Shift+click on another tab while a formula is written takes the same cells of all the sheets in between (`=SUM(Jan:Dec!C5)`). It took only the last one.
- RustyCalc: Text to Columns shows how the first cells will be split.
- **RustyCalc: page layout** (View menu): the sheet on the pages it is printed on, with their margins, headers and footers, and edited there. The cells keep their size and the paper follows the print scale.
  It is kept in the file, and in the custom views, as Excel does. A file that Excel left in that view opens in it.
- RustyCalc: custom views (View menu) keep with a name the hidden rows and columns, the filters, what is frozen, the zoom and the place. They are those of Excel in
  XLSX and are saved in ODS too, where LibreOffice does not see them.
- **RustyImpress and RustyDraw: styles for shapes.** The fill, the line, the effects and the letters of a shape are saved with a name, and given to others from the properties pane or Format > Object
  Style. Updating a style changes every shape that has it, and what a shape has of its own stays. In ODP and ODG they are the graphic styles of the file: those it brings are listed, and LibreOffice
  has ours. A PPTX has no such thing: other programs see the look of the shapes and not the style, and saving says so.
- **RustyImpress: masters get new empty layouts and placeholders**: in the master view, a layout takes one for text, pictures, tables or charts, and those that were deleted from a
  master or a layout come back to their place.
- **RustyImpress and RustyDraw: Paste Special** says what there is in the clipboard and pastes it as one of them: shapes, slides with their look or without it, a table, an embedded sheet,
  a picture, text with its format or plain.
- **RustyImpress: slides are exported as pictures with a dialog**, as the pages of a drawing were: PNG, JPG or SVG, with their size and resolution. One, or all of them.
- RustyImpress and RustyDraw: a link with nothing chosen asks for its text and its address and makes a box with it. It said that something had to be chosen.
- RustyImpress and RustyDraw: the borders of the cells of a table are chosen side by side, and with their kind of line: dots, dashes and the rest.
- RustyImpress: custom shows are made from two lists, that of the slides and that of the chosen ones, in any order. The numbers can still be typed.
- **RustyImpress and RustyDraw: a pane with the properties of what is chosen, beside the slide** (View > Properties Pane, Ctrl+F5): position and size, fill, line, effects,
  letters, paragraph, picture and table, and with nothing chosen, the layout, the background and the transition of the slide. Changes are seen at once and a run of clicks on
  an arrow is undone in one step. It is there from the start in wide windows, and it remembers whether it was closed and which sections were folded.
- RustyImpress: the sound of a transition can repeat until the next one, and a click on a shape can make a sound, with an action or without it. The sound of a click has no place in ODP, and
  it is said on saving.
- RustyImpress and RustyDraw: the guides are also placed by typing where they go.
- RustyDraw: the pages have margins, seen as a thin line. What an ODG had is shown and kept.
- **RustyImpress and RustyDraw: Language of Selected Text and Thesaurus (Ctrl+F7)**, as in RustyWriter: in Tools, in the Review tab of the ribbon and, the language, in Character too. They are for the texts of the slides and for the speaker notes.
- **RustyImpress: the conversations of the newer versions of PowerPoint can be answered**, changed, deleted, resolved and opened again, and slides that have them take new ones. They go with
  the slides that are duplicated or taken to another presentation. Before, they were only read. In ODP each answer is a comment of its own, with its author and its date, and it is said.
- **RustyImpress and RustyDraw: lines with a dash and a gap of their own**, in times the width of the line. Those that files bring are drawn as they are, not as the nearest usual one.
- **RustyImpress and RustyDraw: letters with outline, shadow, overline and transparency**, in the Character dialog. Transparent letters let through what is really behind them; they
  were mixed with the background of the slide.
- **RustyImpress: the part of a video or a sound that plays is chosen in its options** (Audio or Video Playback…): from when to when, and how long it takes to come and to go. It is saved in PPTX as
  PowerPoint does, and what comes after it waits for the part that is left. An ODP keeps it too, but LibreOffice plays all of it.
- **RustyImpress: a video that is inserted shows its first frame**, with its own proportions, where the system can play videos. It is asked of a separate process, with a limit of
  time and of size, and the window goes on meanwhile. Without it there is a card with a strip of film and its name.
- **RustyImpress: an animation effect is seen in the slide itself**, without starting the show: one from the Animation Pane, those of the chosen shapes from the ribbon and the
  menu, or all those of the slide one after another. A key or a click stops it. It makes no sound.
- **RustyImpress: a slide show is exported as a video** (File > Export as Video…): with its transitions, its animations, its times and the voice recorded, in the size and
  the frames per second that you choose. It is written by what the system brings (GStreamer, AVFoundation or Media Foundation), as MP4 or, on Linux, also as WebM;
  if something is missing, it says what. It goes on in the background, and can be cancelled. A video inside a slide shows its poster, and its sound is not in the file.
- **RustyImpress: a slide show is recorded with your voice** (Slide Show > Record): how long each slide lasts, when each click comes and what the microphone hears, with
  pause, one slide again, and a way to take away what was recorded. The microphone is open only while it records, and it is seen that it does. Without one, the times
  are recorded alone. It is saved in PPTX as PowerPoint does, and in ODP, and plays with the show; Slide Show Settings says whether the voice is heard.
  Up to two hours of voice, or what fits in the file, and it says when little is left. Closing the program halfway keeps what was recorded.
- **RustyDraw and RustyImpress: a gallery of drawings** (Insert > Gallery): 24 plain ones that go in as shapes to be changed, and the pictures and SVG files of the folders
  you add to it.
- **RustyImpress: the Morph transition.** What is on two slides in a row goes from one place to the other: position, size, turn, flips, colours, gradients, lines, crop and
  the points of its shape, by objects, by words or by letters (Transition > Morph, and its options). It is read and saved in PPTX, with a fade for the programs that do not
  know it; in ODP LibreOffice sees that fade. It is in the show, the preview and the animated GIF. It was shown as a fade.
- **RustyDraw and RustyImpress: Fragment** (Format > Combine Shapes) cuts shapes that overlap into the pieces they make, each one with the look it had there.
- **RustyDraw and RustyImpress: Cross-fading** (Format > Combine Shapes) puts as many shapes as wanted between two others, each one a step from the outline of the first to
  that of the second, and from its colour and line to those of the other.
- **RustyDraw and RustyImpress: Slant** (Format, and the Arrange menu) makes shapes and groups lean, by degrees or with the mouse: Ctrl and the handle in the middle of a side.
  Shift goes by 15 degrees. What is fragmented, faded or slanted is saved in PPTX, ODP and ODG as curves, which other programs show the same.
- **RustyImpress: an outline written somewhere else becomes slides.** Pasted in the Outline view, each line goes to its slide, with the levels its tabs, spaces, bullets or
  Markdown headings give it. Slide > Import Slides also takes a text file or a document. A paste went to a text box on the slide behind, where it was not seen.
- RustyImpress: in the Outline view text can be chosen, with the mouse, Shift or Ctrl+A, also through several slides, to copy, cut, delete, type over or change its
  level. Ctrl and the arrows move by words, and Page Up and Page Down by screens.
- **RustyImpress: present in a window** (Slide Show > In a Window), without taking the whole screen: the window can be resized and other programs used beside it, and F11
  changes to the full screen and back in the middle of the show. It can be the way a presentation is always shown (Slide Show Settings), kept in PPTX and ODP.
- **RustyImpress: export as an animated GIF, or as a picture of each step** (File > Export as GIF or Images): the slides, the size, the seconds of each one and the frames per
  second are chosen, with the animations and the transitions. The pictures, PNG or JPG, are one of each slide and one more after each click that changes it. It is made
  in the background and can be stopped.
- **RustyImpress: compare with another presentation** (File > Compare with Another Presentation): the slides that were added, removed, moved or changed, with what
  changed in each and how it looks in both. The ones that are chosen are brought here, in one step to undo; links, custom shows and sections go on with the new slide.
- RustyImpress and RustyDraw: a web or e-mail address typed in a text becomes a link, as in RustyWriter. Ctrl+Z takes only the link away.
- **What is pasted from another file keeps its look, takes that of where it goes, or is only text**, as is chosen in the Paste menu or, once it is pasted, in a small button
  next to it that goes away when typing goes on. With the look of the source, the colors and the letters of its theme stay as they were there, and in a text so do the styles
  that are called the same and are not. Choosing again is one step to undo.
- **The lighter copy of a presentation can also leave out** the masters and layouts that no slide uses, the hidden slides and the notes, and says what the whole file takes before and after.
- **Printing in black and white, without backgrounds**: black letters and lines, and white fills. Pictures stay grey.
- **A shape, a line or a text box can be the default for the next ones of the document**, with its fill, its line and its letters: Set as Default Shape in its menu and in the ribbon, in the four applications. It is kept where Office keeps it, and in OpenDocument the fill and the line of the shapes, where LibreOffice does.
- **The colors of the theme are on top where a color is chosen**, in the four programs, as in Microsoft Office: the ten of the document with five lighter or darker tones each. Letters,
  fills, lines, borders, shading, tables and charts painted with one keep it as a color of the theme, so they change with Colors and Fonts, and Word, Excel and PowerPoint see it that way too.
  The outline of a shape and the color of the page are chosen there as well, instead of from a short list.
- **Spelling:** the F7 panel changes a word in the whole text at once, and the menu of a word can have it corrected always from now on. In RustyWriter a word written twice in a row («the the») is
  underlined too, to take the second one away. Words in capitals and words with numbers can be checked: it is chosen in the preferences.
- **Preferences: a size for the interface**, from 75 to 250 %, besides that of the system; the folder where files are opened and saved; and Office or OpenDocument chosen apart for
  new texts, workbooks and presentations.
- **The up and down arrows, and the wheel over the field being written, change the number in a field of a dialog**, in steps that go with its unit and within its limits. The wheel never changes a field it only passes over.
- **One part of a chart can be chosen in the four programs**: a click chooses the chart and another one what is under the mouse, first a series and then one of its points, or an
  axis, the legend, a title, the data labels, a trendline or the background. It is outlined; the arrows go from one to another, Delete takes it away (a series too, with its
  cells as they were, and what cannot go says why), the right button says
  what can be done with it, and a double click opens the chart at the page where it is changed. The list of its parts is in the ribbon.
- **The styles and the colors of a chart are chosen in the ribbon**, each one drawn with the colors of the document, in the three applications: eight looks for its background, its
  grid and its letters, and eleven palettes for its series, slices or branches. Each one is one step to undo, and the data stay as they were.
- **A shortcut for any command, with the right button on it** (Keyboard Shortcut…), also for those that only the ribbon has. And the bars and the shortcuts go to a file, to
  have them in another computer (Export and Import in Tools > Customize Toolbars): what a file brings is seen in the dialog, and changes nothing until it is accepted.
- **The quick access bar has the commands you want** (Tools > Customize Toolbars, or the right button on a command of a menu, of the ribbon or of that bar): any
  command of the menus or the ribbon, in any order and with separators, for each program. With the menus it appears, beside the tabs of the documents, once something is put
  in it. The arrow at its end has the usual commands, those that do not fit, and the way back to how it was. Shift+F10 opens the menu of the button that has the keyboard.
- **The format bar and the ribbon as you want them**, in the same dialog: put any command in the format bar and its buttons in another order; in the ribbon,
  hide the tabs and groups you do not use and make your own, with the commands you choose. There is always some tab left, and one button puts it all back.
- **A ribbon instead of the menus, for those who want it** (View > Interface, or Preferences): tabs with groups of buttons in the four programs, laid out as people who
  come from Microsoft Office know them, with all the commands of the menus, tabs of their own for tables, pictures, shapes, charts, pivot tables, slicers and SmartArt,
  and the letters of the keyboard with Alt. Styles are shown with their own letters; designs, transitions and effects, with a drawing. It fits in narrow windows and folds with Ctrl+F1. The menus are still what there is by default; the program asks once.
- The toolbar shows the buttons that one chooses, with the right button over it or from the View menu. Each program has its own.

## [0.10.0-alpha] - 2026-12-25

### Fixed first
- **RustyCalc: a CSV with more rows or columns than a sheet takes lost the rest when it was edited and saved**, or converted, and only the notice on opening it said
  that it was cut. Now it is seen but not edited, as any other file that cannot be read whole, and converting it says why it is not done.
- **RustyWriter: after undoing a correction of AutoCorrect, what was typed next took the place of the word**: `1/2`, Ctrl+Z and going on lost the `1/2`, and so did
  the signs that start a list or a line. In slides it went before the space.
- RustyCalc: a validation of whole columns or of a whole sheet goes to ODS and comes back whole. It stopped 65,536 rows after the data, and with all the cells of a
  sheet the file grew to tens of megabytes and lost rows.
- **ODT and ODP: the charts of Office 2016 are kept when a DOCX or a PPTX is saved as OpenDocument**, and so are surface charts in the three kinds of file. The
  charts of those kinds that LibreOffice saves are read as such.
- **RustyCalc: a group that is turned or turned over is seen so**, as in Excel, also on paper and when it is saved as ODS. All it had was shown level.
- **A file that goes back and forth between RustyOffice and LibreOffice stays as it was**, however many times. In presentations and drawings (ODP, ODG), the next
  shape drawn in LibreOffice was not seen, as its default style had lost its fill and its line; a master no longer forgets that its text shrinks to fit, an empty
  title its box, nor a footer its letter. In a text, the note written about a tracked change is kept (not in a DOCX, where nobody would see it, nor when personal
  data is removed), and an index no longer adds a style and a tab with each save. In a sheet, merged cells keep the format of their column and shapes their font,
  and a picture that does not follow the cells does not shrink and move with each row put in.
- ODT: the gradient or the picture of a text frame is seen and kept, and its hatch is kept: they were lost. The gradient or the picture of a page is saved as
  such, and not as a drawing in a header that moved the text down. The spacing added to each line is exactly what the file says, whatever the size of the letters.
- **RustyCalc: rejecting changes over the titles of a table left `#REF!` in the formulas that name its columns**, as after a paste over the table. They
  have their column again, also when two titles changed places, and a row that a filter hid is hidden again when its value comes back later.
- RustyCalc: rejecting the changes gives back the format of the cells that were emptied and filled again, such as dates that came back as numbers.
- RustyCalc: a data validation whose help or error message is switched off keeps their texts when its dialog is accepted. They were lost.
- ODP: bold, the size and the rest of the look given to an empty placeholder before writing are saved, and a line with text in a turned group comes back as it was.
- RustyCalc: of the notes of a sheet, those after the first 100,000 were left out of an ODS without a word.
- **A cell note that is moved or resized in LibreOffice stays there** when an ODS or an XLSX is saved here, instead of going back beside its cell.
- **An ODS spreadsheet saved in the United States had its dates the other way round in LibreOffice**, day first, and its built-in currency was the euro. Short dates now
  follow the country where the file is opened, in both programs, as they do in Excel files.
- RustyWriter: changing the text of a shape and undoing it leaves the file as it was, with the copy of the shape that old programs read. It was lost for
  good. In a header that copy goes too when the text changes: it stayed with the old one.

### Fixed: RustyWriter
- **RustyWriter: accepting or rejecting with several changes selected decides on all of them**, as in Word: with a replaced word selected, only half of it was.
- **ODT: the distance between tabs is written**, so that LibreOffice does not put them at 2 cm and move what is lined up with them.
- **RustyWriter: charts, embedded objects, pictures and shapes that float in a footnote or a merged cell go where they are left.** In a note they
  went a whole margin further to the right, and in a cell they could end up in another one or lower down.
- RustyWriter: a paragraph with borders saved in ODT was moved to the side in LibreOffice by what its border and padding take. And one that LibreOffice had saved in
  ODT from a Word file was moved here.
- RustyWriter: the number of pages, or that of the page, in Roman numerals or letters (`NUMPAGES \* ROMAN`) is shown so and not in digits, in DOCX, ODT and RTF.
- RustyWriter: a text box after a page or column break of its paragraph is on the page of what follows it, as in Word and LibreOffice, and it can be drawn
  on a page still empty. What is typed after drawing one goes to it also when the cursor was on another page.
- RustyWriter: labels made from a document with its data chosen take them along; they had to be chosen again.
- RustyWriter: a click on the number of a list leaves the cursor at the start of its text, where it writes.
- RustyWriter: bold, italics or a size asked for before Enter go to the next line, and a reference to a sub-item carries the numbers above it: "2.b" and not "b".
- RustyWriter: the table of figures comes with a label that the document has, and that of the tables is called "List of tables".
- RustyWriter: the edge of a column that a merged cell covers is no longer dragged by mistake when choosing what is over it.
- RustyWriter: an object with the text above and below it stays where it is dropped. Dragged a little, it went back to its place or away from it.

### Fixed: RustyCalc
- **RustyCalc: a drop-down list that a formula gives works**: `INDIRECT` to depend on another cell, `OFFSET`, `UNIQUE`, `IF`. It was empty and refused every
  value. A range without dollars is now another one in each cell, as in Excel.
- RustyCalc: Descriptive Statistics and Consolidate with links write `STDEV.S`, `VAR.S` and the like with the name that Excel has for them in
  its files, `_xlfn.STDEV.S`.
- RustyCalc: `FORECAST.ETS` and its limits give a value when the first step of the season adds nothing to the trend, instead of `#NUM!`.
- RustyCalc: a formula copied or sorted to where one end of its range is out of the sheet says `#REF!`, as in Excel, and so do those that use it. It was left as
  `SUM(#REF!:B1)`, which was shown instead of a result; the files that have it are read right too. Turning cells on their side (Paste Special) moves both ends
  of a range of another sheet.
- ODS: a picture or a shape that begins in a hidden row or column is no longer some millimetres lower or further, here nor in LibreOffice.
- RustyCalc: sheets of hundreds of thousands of rows are saved, up to the 1,048,576 that fit, in XLSX and ODS, and those of other programs are opened. Before, those that took
  more than 512 MB inside the file were not. If a workbook has too many cells it is said on opening it, or when more are pasted, with what to do.
- RustyCalc: in a sheet from right to left, turned texts, as those of the axes of a chart, were higher than their place.
- RustyCalc: the source of a list of allowed values can be a range or a name without the `=`; it became the only value of the list.
- RustyCalc: completing what is typed stops at an empty row (the title over a table is not proposed), merging cells that say the same does not ask, dates of
  one year are grouped only by month, and the old text of a cell is not seen past the one being typed.
- RustyCalc and RustyImpress: with a search open and its result in a shape there were two cursors. Only the box that takes the keys has one.
- RustyCalc: a turned shape that is seen past the last row or column with something is no longer cut on paper.
- ODS: the size and the look that the end of a paragraph of a shape has for what is written after it are kept.
- RustyCalc: rows put in several sheets at once take along the formulas that add them up.
- RustyCalc: a click outside the goal seek, pivot table or subtotals panel no longer closes it with what was typed.
- RustyCalc: a chart that was cut is pasted as it was, also if another one has been inserted since. The new one was pasted.

### Fixed: Charts
- **Charts in a dark or coloured design are read**: their letters and their grid were always the greys of a white page. New charts, and those pasted with the
  usual colours, take the colours of the design by their name, so that they change with it, also in PowerPoint and LibreOffice.
- Charts: the last date or number of an axis is no longer cut at the edge of the chart.
- Charts with a second axis over dates say that both axes are of dates, and Excel puts what goes on the second one under its days.

### Fixed: RustyImpress and RustyDraw
- **RustyImpress: the videos and sounds that a show takes out of its presentation are removed when it ends**, or when the document or the program is closed, and not
  when another show starts. A show no longer removes those of another window. What a program that was cut short left behind goes with a later show, and a video
  that was opened in another program is kept for some hours.
- **RustyImpress: the charts of Office 2016 in a slide can be selected**, moved and deleted. They were seen and could not be reached.
- **RustyImpress and RustyDraw: the background of a slide or a page can be any colour, a gradient, a hatch or a pattern** (Background > More colours
  and gradients…). There were only a few colours.
- ODP, ODG and ODS: a connector joined to a point of a shape that is not the middle of a side (as those of an ellipse of LibreOffice) stays there, instead of going
  to the nearest side, and LibreOffice finds it where it was too.
- RustyImpress: in the designs with shapes at the edges, the date, the footer and the slide number are no longer over them.
- RustyDraw: dimension lines go to the layer chosen for new shapes; a layer whose name was typed is not lost when the dialog is accepted without pressing Add.
- RustyImpress: the prompt of an empty placeholder is behind what is put over it, and not on top of a pasted table.
- RustyImpress: what is changed in a title or a text of a master is seen in the slides that use it, and Esc no longer leaves the masters: what was
  typed next went on a slide. "Close" does it.
- ODP: LibreOffice shows the footer of each slide, and the colour and the sign of its bullets.
- ODP: a date or a footer that has just been added has its letter and its size at once. They were large and black until the file was opened again. A
  subtitle pasted in a slide with text stays as it was seen.
- RustyDraw: the selection is exported as PNG with nothing behind it, as in LibreOffice.
- RustyImpress and RustyDraw: with the proportion kept, the height is seen to change as the width is typed. New dimension lines are away from what they
  measure. Menus whose button does not fit in the bar open from the menus too, and the names of a photo album are larger.

### Fixed: The whole suite
- **Undo**: what was erased with Backspace or Delete comes back on its own in RustyWriter, RustyImpress
  and RustyDraw. Until now undoing it also took what had been typed just before.
- **Undo**: what is typed over a selection is undone at once in the four applications. Its first letter stayed.
- **Files with many or big charts open much sooner**, above all ODS, and with less memory. All the charts of a file are read, and not only the first 500: what counts is
  what they take. One that is too much, or of a kind that is not known, goes back to the ODS, ODT or ODP as it was when it is saved, and it is said.
- **The program can stay open all day**: pictures that are pasted and then deleted stop taking memory once undo no longer needs them, in texts, slides and sheets
  (300 of them took 1.3 GB), closing the last document gives back what was kept of it, and what a session cut off left without anything to recover leaves the disk.
- **Common abbreviations are not misspelled**, such as Mr., etc., Feb. or p., in the eleven languages, and the word after them does not get a capital.
- **CSV: amounts with their thousands grouped with a space or an apostrophe are numbers**, as French and Swiss files have them, and so are negative ones in
  brackets, with the sign behind or with the typographic minus. They were text and were not added up. The import dialog reads amounts as opening the file does.
- **Text pasted in a slide or a drawing keeps its bold, italics, links and lists**, from RustyWriter and from other programs, and text copied from a
  slide takes them there. Only the plain text went, with the bullets as letters.
- **Tables and charts are copied between RustyWriter, RustyCalc, RustyImpress and RustyDraw as tables and charts, with their look**, and not as pictures.
- AutoCorrect sees the last word of a line that ends with Enter in slides, drawings and the shapes of a sheet, as in RustyWriter: `--` before it stayed.
- Home, End, Page Up and Page Down work in the lists of the dialogs, such as the kinds of chart.
- A chart with thousands of bars as tall as those next to them makes a much smaller PDF.
- Connectors glued inside of a group are no longer far from it when an ODS is opened.
- In a presentation made here, the titles of a new slide added in LibreOffice had 18 points and not those of its design.
- Closing everything after a long session gives back more memory: what the system's font library keeps was scattered among it (90 to 57 MB after 5,000 changes in
  200 slides), and something of each font looked for was never let go.
- With a screen reader in use, the program woke up twice a second with nothing to do.
- Windows: shortcuts with Ctrl+Alt work on the keyboards that write another character with that letter and AltGr, which keeps writing it.
- Changing the data of a chart left its numbers noted as General for other programs, instead of with the format of its cells or of its other series.
- Reviewing the spelling without a dictionary of the language said that there was nothing left to review: it now says that it is missing and leads to where it is
  downloaded, and so does automatic hyphenation.
- Dates and times put in a text, also in its header and footer, are written as in its language, and not always as in Spanish. Some names in Spanish no longer reach files
  written in another language.
- Percentages, the buttons of the decimals and the samples of the dialogs are written as in each language, and in a narrow window the box of styles shows the level of
  a heading.
- The recent files that are no longer in their place are marked in the list, as in the launcher.
- The list of targets of a cross-reference shows the whole number of a paragraph (2.b, not b).
- In the lists of the dialogs, an option is found by typing its name also when it has spaces.
- Pasting in a slide or in a shape of a sheet, a line break is a line break and not a space.
- The text of a shape turned over sideways, such as a right triangle or a callout, goes on the other side with it, in the three programs. It was outside of the shape.
- Connectors go on joined to their shapes when they are pasted in a sheet, and a turned shape grows with its group.
- Pictures in SVG that are inserted keep their gradients: each one was a flat colour.

### Added
- RustyWriter: the code of a field is seen and changed (Alt+F9), and an item of a list can go without its number (Format > Lists).
- **RustyWriter: cover pages** (Insert > Cover Page): five designs with the colours of the document, shown while they are chosen, and written and removed like any other
  text. Also a blank page.
- **RustyWriter: the colours and the fonts of a whole document are changed at once** (Format > Colors and Fonts), as in the design of a presentation.
- RustyWriter: in French, no-break spaces before `: ; ! ?` and inside « » are put while typing (an option of AutoCorrect), and Polish, Swedish, Czech, Russian,
  Swiss and other quotes are those of each language.
- RustyWriter and RustyImpress: a paragraph that begins with an Arabic or a Hebrew letter runs from right to left without asking for it.
- **RustyWriter: a new text box grows with what is written in it**, as in LibreOffice, and any other one does it with "Fit height to text" in its size
  dialog, kept in DOCX and ODT. When something does not fit in one of a fixed height, a red corner and a note beside the menus say so: it just was not seen.
- RustyWriter: the paragraph dialog has the line spacing of OpenDocument that adds the same to each line.
- **RustyWriter: the header and footer dialog has a text for the first page and another for the even pages**, as in RustyCalc. With the same for all the
  sections, the first page is that of the document. The even pages start with what the others have, also a picture, instead of empty.
- RustyWriter: Shift and Alt do the same while a shape is drawn, Enter puts it at the cursor without a dialog, and those of More Shapes are drawn too.
- **RustyWriter and RustyImpress: the charts of Office 2016 (waterfall, funnel, histogram, Pareto, box and whisker, treemap and sunburst) are made and
  changed with the same dialog as in RustyCalc**, and pasted from one program to another as they are. Programs that do not know them see a usual chart with the same data.
- RustyWriter shortcuts, as in LibreOffice: F8 selects with the arrows, F3 puts the AutoText whose name was typed, Alt+PgUp and Alt+PgDn go to
  another page, Ctrl+PgUp and Ctrl+PgDn to the header and the footer, Ctrl+Shift+Del and Ctrl+Shift+Backspace delete up to the end or the start
  of the sentence, Alt+X changes a code for its character, Shift+F4 chooses the next object and F4 its size, and those of styles, fields, page
  format, narrow space and moving a paragraph with Alt+Shift+Up and Down.
- RustyWriter: a double click on the number of a footnote goes to its text, and back from there.
- **RustyWriter: a double click in a shape puts the cursor in its text, on the page**, also in one without text and in those of a group. Enter, F2 or just
  typing with the shape chosen do it too, Esc goes back to the shape, and a click outside leaves it. It was asked for in a dialog, which is still in the
  menu. A text box that has just been drawn is ready to be written in. In a shape without text, the text is made with its first letter, centred as in Word.
- RustyCalc: Ctrl+Z and Ctrl+Y undo and redo what is typed in a cell while it is still being typed, and so do their buttons. The button of undo threw all of it away.
- **RustyCalc: forecast sheet** (Data > Forecast Sheet): from dates and values, a new sheet with what comes next, its limits and a chart, with formulas that are worked
  out again when the data change.
- RustyCalc: Auto Outline groups the rows and columns that the formulas sum up, and each sheet says whether its zeros, charts, pictures and drawings are printed.
- **RustyCalc: equations in shapes and text boxes over the cells.** Those of Excel are read, drawn and changed as in RustyImpress, also in groups, and what is not
  touched is written as it came; what changes has a new picture for the programs that do not know them. Insert > Formula Object puts a new one in the text that is
  being written, or in a box at the current cell, and a double click opens it. Alt+= still adds up.
  The formulas of LibreOffice over the cells of an ODS are the same: they are equations here, and go back with what was typed for them, their size and
  their settings. Those among the words of a shape stay equations in the ODS for RustyCalc, and LibreOffice shows their letters.
- **RustyCalc: Flash Fill** (Sheet > Fill Cells, Ctrl+Alt+E): with one or two examples typed next to the data, the rest of the column is filled the same way. When
  the examples can be understood in more than one way it fills nothing, and goes to the cell that would settle it.
- RustyCalc: Edit > Go to Special Cells selects the empty ones, those with formulas, errors, comments, validation or conditional formatting, the visible ones, those not
  protected or the last one.
- RustyCalc: a formula can be evaluated step by step, and a panel with watched cells shows their value from any sheet, starting with those that Excel kept in the workbook; both are with the arrows that trace formulas.
- RustyCalc: Fourier analysis and its inverse, and "Duplicate Sheet" and "Align Bottom" in the menus.
- **RustyCalc: lines and connectors are glued to the shapes they join and follow them**, as in the slides: near a shape its sites are shown, the ends are dragged
  from one to another, and they move with it, turned, sized, in groups, copied and when the rows or columns under them change. There are elbow and
  curved connectors to draw. Kept in XLSX and ODS, and pasted in a text document they stay glued to what goes with them.
- **RustyCalc: links in the text of a shape** (Ctrl+Alt+K, or the right button): to a web page, a mail or a cell, followed with Ctrl+click and kept when they
  are copied, pasted from another program and saved in both formats. The link that a whole shape, picture or group has in an XLSX is followed in the same way.
- RustyCalc: misspelled words are underlined in all the shapes in view, and changed with the right button without going into them.
- RustyCalc: Find only in the selection (Alt+X) also looks in the shapes that are chosen, and the text of a SmartArt is found, although not replaced.
- RustyCalc understands the names that Excel gives to functions in each language, as well as those of LibreOffice, times with AM and PM, dates with their
  weekday and prices in another currency.
- RustyCalc: refreshing a pivot table with rows added under its data offers to include them, and the menu of borders leads to all of them.
- **RustyCalc: shapes, lines, text boxes and form controls are drawn with the mouse where they go**, as in the other programs, instead of falling over the
  data of the cell with a dialog. A click leaves one of the usual size and Enter puts it on the chosen cells; Shift makes it square, or a line straight, and
  Alt draws it from its centre. It is left chosen, and a text box ready to be written in. The dialog is still in Edit the Shape.
- **RustyCalc: groups are turned, and several shapes, pictures and lines together**, with the handle over them or with a number, in one step.
- **RustyCalc: writing in a shape has what a slide has**: misspelled words are underlined, with their suggestions on the right button, and F7 goes on from the
  cells to the shapes; bullets, numbers, levels with Tab and Shift+Tab, justified text and line spacing are in the bar, and Format > Paragraph opens the
  dialog of the slides. They also work with whole shapes chosen.
- **RustyCalc: find and replace look in the shapes too**, also in groups, in all the sheets and by format. The text found is shown chosen in its shape, and
  replacing all is one step with the cells.
- **RustyCalc: in the dialogs that ask for cells, they are pointed at with the mouse**, also in another sheet: goal seek, solver, consolidate, multiple
  operations, scenarios, names, validation, conditional formatting, charts, sparklines, print ranges, filters, the function wizard and the rest. Dialogs are moved by their title.
- **RustyCalc: the same over the cells of a sheet**: a double click, Enter, F2 or typing with a shape or a text box chosen put the cursor in its text, with
  selection, copy and paste with its look, undo, autocorrection and the format of the bar for what is chosen, also in groups and in turned shapes. It goes to
  the sheet as one step when it is left, as a cell does. Lines and bent WordArt keep the dialog.
- RustyCalc shortcuts: End and Shift+End, Ctrl+Backspace back to the cell, Shift+Backspace, F8, F11, F12 and Ctrl+F12 to group and ungroup, Alt+PgUp
  and Alt+PgDn sideways, Ctrl+' the formula of above, Ctrl+/ the array, and Ctrl+[ and Ctrl+] the cells that a formula uses and the formulas that
  use a cell (they changed the size of the letters).
- **Charts inside a group are seen, printed, changed and saved** in the three programs, in both formats. Excel, Word and PowerPoint put them there when a chart
  is grouped with its arrows or its texts: a sheet left them out, also when it was saved as ODS, and so did a text and a presentation in some places. In
  RustyCalc a double click on one of them opens its dialog, and a chart can now be grouped with shapes and pictures. The tables of a group of a slide too.
  Those groups are copied, cut, pasted and duplicated with their charts, also from one program to another: in the same workbook they go on reading its cells, and
  in another one their data goes to a new sheet.
- **RustyImpress: videos play inside their slide during a show**, with their crop, their turn and what is over them, instead of opening another program.
  A click pauses them and a bar has the position, the time and the volume, also in the presenter console. They follow what the file says: by themselves or with
  a click, again and again, over the next slides, and back to the beginning at the end. Each one is decoded apart by the libraries of the system (GStreamer on
  Linux, Media Foundation on Windows and AVFoundation on macOS): a broken file cannot stop the show, and without them the player of the system opens as before.
  One that takes long to open, or that stops, says so on the slide.
- **RustyImpress and RustyDraw: a selection pane** (Alt+F10) lists the objects of the slide, the one in front first, to choose, hide, show and order them, also
  those that are under others.
- RustyImpress and RustyDraw: change a shape for another one keeping its text and format, crop a picture to a shape, join several text boxes in one, turn objects into
  a picture, copy an animation to other objects, and an eyedropper that takes a colour from the slide.
- RustyImpress: rulers, zoom to what is selected, reverse the order of the objects, and four more layouts in new presentations (Comparison, Content with
  Caption, Picture with Caption and Four Objects).
- **RustyImpress and RustyDraw have equations**: those of PowerPoint are read, drawn with their size and their colour and written as they came, in a paragraph
  or on their own, and not as a picture. Insert > Formula Object, or Alt+=, puts a new one among the letters or in a box of its own, and a double click opens it in
  the same editor as in RustyWriter, which has Alt+= too. They are found by what they say, and screen readers say it.
  Those of LibreOffice, in ODP and ODG, are the same, also when a file goes from one format to the other, and they are copied between RustyWriter and the slides.
  Copied to other programs they go as Word writes them, with the letters they say for those that do not know them; those copied from Word are pasted as
  equations, and those of a web page that also draws them are pasted once.
- **RustyImpress: the path of a motion effect is seen over the slide** when its shape is chosen, with its start and its end, and the Animation menu makes the text
  of a box appear paragraph by paragraph or all at once. The animation pane says how each text begins, to tell the boxes apart.
- **RustyDraw and RustyImpress: the gallery of shapes works with the keyboard**: the arrows go through it, and Enter chooses a shape and, once more, puts it in the
  middle of the page. Screen readers say the name of each shape.
- RustyDraw: guides for a leaflet folded in three, the place of a guide while it is dragged, and the layer that new shapes go to, in the status bar.
- RustyImpress: the Slide menu also has importing slides, the photo album, the summary slide and expanding a slide.
- RustyImpress and RustyDraw: This Background on All Slides works with any background, also a picture or one with colours of the theme.
- RustyImpress and RustyDraw shortcuts: Alt+Shift+PgUp, PgDn, Home and End move the slide, Ctrl+Shift++ and Ctrl+Shift+- bring to front and send to back,
  F2 with nothing chosen draws a text box, and F12 and Shift+F12 make lists.
- **Diagrams in the four programs** (Insert > Diagram): a list, a process, a cycle, an org chart or a pyramid from a list of texts with levels, seen while it is typed. They
  are shapes in a group with the colours of the document and glued connectors, which other programs open too, and they open again as a list to be changed.
  In slides and drawings, "Convert to Diagram" makes one from the text of a box.
- The Flatpak package has permission to play sounds: those of a slide show were not heard.
- Pictures: nine effects (blur, sharpen, remove noise, sepia, negative, few colours, mosaic, pencil and relief) in the four programs, and "Replace Colors" in RustyWriter and RustyCalc too.
- **The title of a chart and those of its axes are written where they are**, in the four programs, with a double click on them. Elsewhere in the chart it opens its
  dialog, as before. A cell note that is always in view is written inside it too, and in a sheet from right to left it is by its cell. What is being written is undone by
  steps, and goes in the recovery copy.
- **On a system in a language that the interface does not have (Swedish, Danish, Czech, Greek, Russian, Turkish…)**, RustyCalc follows the numbers, dates and
  currency of the country with the names in English, instead of those of the United States. It can be chosen in Preferences as English (Europe).
- **Personal data removed when saving** (Tools > Preferences): the author, who saved it last, and the names and dates of comments and tracked
  changes, which become Author1, Author2… It also goes for versions, templates, copies for the mail, the drafts of a mail merge and documents inside others; if
  something cannot be cleaned or looked at, it is said. A Word, Excel or PowerPoint file that asks for it itself is saved so too. What the document
  says in its text, its pictures and its own properties is not touched.
- **A page of a text or of a sheet as a picture** (PNG, JPG or SVG): File > Export Page as Image, Save As with that extension, or `--convert`.
- **Where Enter goes in a sheet** is chosen in Tools > Preferences: down, right, up, left or nowhere; with Shift, the other way.
- Mail merge: the texts of a condition can have other fields inside, written «Name».
- **Text goes from one program to another with its look**: colours, highlighting, fonts, sizes, alignment and lists that somebody chose, from RustyWriter,
  RustyCalc or another office program to a slide, a shape of a sheet or a document, and back. Of a web page, only the colours that stand out: its grey would
  not be read over a dark slide.
- **Columns, bars, lines and areas in 3D are drawn with volume**, in the three programs, on paper and in PDF: with right-angle axes or in perspective, turned and
  tilted as the file says, grouped, stacked or one series behind another, and as cylinders, cones and pyramids. They were seen flat. All of it is changed in the
  dialog of the chart and kept in Office files and in ODF ones, where LibreOffice sees them from the same side.
- **Printing at a scale** in texts, slides and drawings, as in sheets: fitted to the paper, at its size or from 50 to 200 %.
- **Save As in every kind of file**: also templates (DOTX, OTT, XLTX, OTS, POTX, OTP, OTG), files with macros and presentations that open full screen, each one
  with the content that its extension says. A file with macros can be saved in a format without them, with a warning. A file that already had them stays as it was
  when it is saved again, and the sheets of macros of Excel 4 are kept and warned about. Asking for a format that is
  not written here (such as .doc) saves in the modern one and says so, and a name that gets its extension asks before replacing another file.
- **Your templates have a menu** (right button in New from Template): a new document from it, edit the template itself, or start the new ones with it.
- **Surface charts are drawn, made and changed**, in the three programs: as a sheet seen from the side, only its lines, or as a map seen from above, with the
  height in colours. They were left blank.
- Text copied from a web page or another program keeps its bold, italics, colours, fonts and sizes when it is pasted in a shape of a sheet.
- **Old and common shortcuts that did nothing**: Shift+Del, Ctrl+Ins and Shift+Ins cut, copy and paste, Ctrl+F4 closes and Alt+Backspace undoes, also in
  text fields, and so do the keys that some keyboards have for them. Ctrl+Shift+F repeats the last search with its box closed.
- **Status bar**: the page, the words and the language of the text can be clicked: to go to a page, to count, to change the language. In a sheet, the right
  button chooses what is computed from the selection (average, count, count of numbers, minimum, maximum and sum), lists the sheets, and
  a double click beside the tabs makes a new one.
- **Right button**: every text field has cut, copy, paste and select all. The cells have a menu to paste only the values, the formulas or the formats, or
  transposed, without a dialog; a sheet can be duplicated in one click; and there are more orders at hand for the text, the slides, their panel and
  the outline, which had no menu.

### Faster
- **RustyWriter: Ctrl+F with everything selected** took half a minute or more in a document of 5,000 pages, and is immediate. So is opening the dialog of captions
  in a long document, and bringing indexes and references up to date takes a third less.
- RustyCalc: writing in new cells of a sheet with a million rows takes 1 ms each instead of 40, and saving it in XLSX half the memory.
  A big CSV is saved, also by itself, without stopping whoever types, and deleting all the cells and undoing it takes a quarter of the memory.
- RustyCalc: counting the numbers over or under one (`=COUNTIF(A$1:A9,">"&A9)`) and the median, down a column, no longer walk through all the rows above for each formula.
- **RustyCalc: formulas that add or count down to their own row** (`COUNTIF(A$2:A9,A9)`, `MAX`, `COUNTA`, `SUBTOTAL`, `SUMIF`, `COUNTIFS`, or a sum of `OFFSET`)
  **and those that compare each row with the whole column** (`RANK`, `LARGE`, `SMALL`, `PERCENTRANK`, `MEDIAN`, `STDEV`) went over all of it again in each
  row. With 30,000 rows, changing a cell took from 2 to 43 seconds and the last 10,000 to 23,000 were left without a result, for being too much work. It takes
  about a tenth of a second and all have theirs. Sorting rows with running totals is six times faster.
- RustyCalc: a sheet with more than sixty charts in view is painted again without drawing them all each time.
- **RustyImpress and RustyDraw: with thousands of shapes on a page**, changing the look of all of them, duplicating or pasting them and marking them for
  redaction looked for each one among the rest: 5,000 in bold took from 1.4 to 5 seconds, and take 0.3.

## [0.9.0-alpha] - 2026-12-24

### Fixed first
- **RustyWriter: accepting a dialog as it is changes nothing.** Page format lost the page numbers of a kind that is not in its list (`- 1 -`, first, second…);
  Page borders replaced sides that differ, art and borders measured from the edge of the paper with four equal lines; the outline of a shape lost its
  dashes and its double line, and its fill lost a gradient, a picture or a pattern, shown as "no colour". Changing one thing now leaves the others too.
- **RustyWriter: several pictures chosen and cut came back as only one when pasted.** What is cut or copied, one thing or many, comes back as it was:
  pictures, text boxes, shapes, groups, charts and embedded objects keep their size, place, wrapping, name, description, link, crop, turn and effects,
  in the same document, in another one and in another window.
- **RustyWriter: with the changes tracked, a picture, a text box, a shape, a group, a chart or an embedded object that is clicked and deleted, cut or
  dragged elsewhere is a tracked change.** It went at once, and rejecting all the changes did not bring it back; it was only recorded when it was
  selected with the text around it. So are several chosen together, grouping and ungrouping, and equations deleted or changed. What is deleted has a
  cross over it until the change is accepted, and it stays in DOCX, ODT and RTF.
- **ODT: the space between the edge of a shape and its text was lost when a DOCX was saved as ODT**, and there the text touched the edge.
- **ODT: the tables that LibreOffice writes inside shapes were not read**, and were lost when the file was saved.
- **RustyWriter: in ODT, a paragraph end deleted with the changes tracked is no longer lost when the look of the paragraph is changed too**, also
  putting it in a list: the paragraphs were apart again. When both had a change of their own, the first one is kept, and it is said.
- **ODT and ODS: a custom property called "Category" was lost when the file was saved** after changing something in File > Properties, and in ODT after
  any change. Text is shown as the category; a number or a date stays among the custom ones as it is.
- **ODS: the text of a list inside a shape was lost**, and so were the strike, the kinds of underline, superscript, small capitals, spacing between
  letters, highlight, paragraph spacing and margins of the text of shapes, and the direction of vertical text. They are kept both ways with XLSX too.
- **RustyCalc: changing the text, the colour or the size of a shape lost the look of the rest of its text**: fonts, colours of other runs, underline,
  strike, spacing, bullets and the margins of the box. Only what is changed changes now.
- **RustyCalc: Data validation keeps what it shows with less detail**: a date with its time, an exact time and a list with semicolons in its values were cut
  just by accepting. Dates are shown in the order of the locale, as they are read. The line breaks of the messages from Excel are line breaks,
  not `_x000a_`, in ODS too. Without the error alert, anything can be typed in the cells: that box did nothing. And a formula seen or changed from
  a cell that is not the first of its rule is the one for that cell.
- **RustyCalc: a turned or mirrored picture is seen as it is, and an ODS keeps it so.** It was shown level, and saving as ODS, or opening one, lost
  the turn and the mirroring, and left the picture in another place and with another size. Cropping one leaves what is still seen where it was.
- **RustyCalc: when two charts of a workbook share the same data inside the file, changing one no longer changes the other**, nor leaves it out when saving.
- **RustyCalc: a CSV or a TSV is saved as it came.** One read with the import dialog, as one of a single column with decimals, came back with a
  separator at the end of each line and other line ends; a file with the line ends of old Macs was read as one cell; and a changed text keeps its
  quotes, and a last line without a break stays without it.
- **RustyImpress: saving a PPTX as ODP lost the animations of tables and charts, and the look and the place that a footer, a date or a number had of
  its own in a slide; and they were not seen at all if its design had no place for them.** It happened up to 0.8.0, without a warning. What was
  only saved in ODP cannot be recovered: if you still have the PPTX, save it again from there.
- **RustyImpress: a slide that a click does not leave forgot it.** Its box in PowerPoint, "On mouse click", was lost when the time of the slide was
  removed or changed, or just by accepting the transition dialog. The show respects it now: the keys go on and a click does not.
- **ODP and ODG: the outline of a shape became thinner when it was saved with only its colour, its transparency or its corners changed**, and the round and
  bevelled corners were lost. It keeps the width that its style gives it.
- **An ODT, ODP, ODG, DOCX or PPTX that is damaged and missing something says so, and is not written over**, as an ODS and an XLSX. If its contents
  closed before their end, it was opened as if that was all, and saving it lost the rest.
- **RustyCalc: deleting the column or the row where a picture, a chart or a shape that sizes with the cells begins no longer makes it disappear.** It
  begins now at the next one, as in Excel.

### Fixed: RustyWriter
- **RustyWriter: the text of a turned shape turns with it, as in Word**, on the screen and in the PDF, with its pictures, tables and links, also in groups
  that are turned or mirrored, which were shown level. That of a shape that is upside down is turned over. It stays level if the shape says so.
- **RustyWriter: letters of automatic colour are white over a dark cell, a dark shape or a dark page**, as in Word and LibreOffice. They were black, and
  could hardly be read. Only the shading of their own paragraph was looked at.
- **RustyWriter: a floating picture, shape or text box in a table cell, or in the header or footer being edited, can be chosen with the mouse**, dragged,
  sized and moved with the arrows. It was seen and could not be reached. What floats in a header, as a watermark, is not chosen from the page.
- **RustyWriter: a format of the text, with shapes or text boxes chosen, goes to their text.** Bold, a colour or an alignment did nothing that could be
  seen. If there is no text, it says so. The wrapping, the outline and the fill go to all the shapes that are chosen, and not only to the first.
- **RustyWriter: a turned picture in a line of text is seen whole in LibreOffice when saved as ODT.** It was cut by the box it had before turning, also in
  cells and headers.
- **RustyWriter: in ODT, a line break is as tall as its letters.** With letters smaller than those of the document, the lines of a paragraph broken by hand
  were further apart than in LibreOffice, and there too once the file was saved. The space added between lines depends on the size of the letters.
- **RTF: a group is opened as a group**, with the names of what it has inside, and not as loose shapes. One inside another
  is in its place in LibreOffice.
- **RustyWriter: more of the tracked changes stay in ODT and RTF.** In ODT, a row that somebody else inserted in a table that is then deleted, and the list
  that a paragraph was in. In both, tables of contents and indexes that are inserted. In RTF, links, index entries and form fields, which stayed
  empty in the text after rejecting them.
- **RustyWriter: text boxes, shapes and groups can be cut and copied.** Cutting them did nothing.
- **RustyWriter: merging and splitting cells, and splitting and joining tables, are tracked changes** that can be accepted and rejected: the rows that
  there were are struck out and the new ones inserted. They were done at once, without a way back but undoing.
- **RustyWriter: form fields, tables of contents, indexes, bibliographies and tables of figures that are inserted with the changes tracked can be rejected**,
  and what a table of contents lists does not have what is struck out.
- **RustyWriter: with the changes tracked, what is written, pasted or inserted right beside a check box, a list or a date of a form is recorded.** It
  stayed after rejecting it. And rejecting what was written in a form field gives it back its hint, as ticking a box or choosing from a list
  is taken back.
- **RustyWriter: Ctrl+A in a table chooses the text of the cell, then the table and then the whole document**, as in LibreOffice. It went straight to the
  document, and left the Table menu with nothing to do.
- RustyWriter: a turned shape is seen straight while the cursor is in its text, and goes back to its turn when it leaves.
- RustyWriter: what is drawn, sized or grouped in a cell stays where it is seen, and what is struck out waiting to be deleted is not moved nor resized.
- RustyWriter: a click on an empty part of the page puts the cursor in the text. It went into a text box or a shape nearby, and what was typed too.
- RustyWriter: a value of a dialog that is more than what can be typed in it, as a page border with art of 20 points or a line spacing of 20 lines, no
  longer keeps the rest from being changed, nor is it cut. And cropping one side of a picture leaves the other ones exactly as they were.
- RustyWriter: updating an alphabetical index keeps its columns and what else its field says, instead of leaving it in only one.
- RustyWriter: a click on text over an object that is behind it goes to the text, and not to the object.
- RustyWriter: in the paragraph dialog, the colour, line or width of the borders is changed without making the sides that differ all the same, and
  tab stops with raised dots, or with any other sign in ODT, keep them. A dashed line of a shape is seen with its own dashes.
- RustyWriter: the borders dialog of a table starts from the line that the cell has.
- RustyWriter: a line that goes straight across or down can be chosen with a click, and stays straight when it is made longer.
- RustyWriter: the arrows move the pictures, text boxes, shapes and groups that are chosen, 1 mm each time, 10 mm with Shift and one pixel with Alt.
- RTF: a text box in the same paragraph as a floating picture is in its place in LibreOffice. It went down one line.
- RustyWriter: in ODT, the marks that LibreOffice sets for the references are still that, and not bookmarks. RustyImpress: in ODP, a link keeps
  the colour of the text around it, and is not underlined if the file does not say so, as there.
- RustyWriter: with the changes tracked, the text of a shape changed in its dialog can be rejected, as an equation that somebody else had inserted and
  is changed. What is not recorded of pages, columns, sections, headers, watermarks and the numbers of the notes is said when it is done.
- RustyWriter: accepting or rejecting thousands of changes at once, or one that has thousands of pieces, takes a moment, as splitting very long tables with the changes
  tracked: it could take many seconds.
- RustyWriter: in ODT, the styles of the lists keep their names, as `Numbering 123`. RustyDraw: an ODG keeps the margins of its pages.
- RustyWriter: what is typed or inserted right beside an equation goes there, and not to the end of its paragraph.
- RustyWriter: a document with text of one author in a row of a table that another one had deleted can be saved as ODT. It said that it would lose text.
- RustyWriter: a picture just inserted is left chosen, so that it can be given its size or its format at once; typing goes on after it.

### Fixed: RustyCalc
- **RustyCalc: the text of shapes and text boxes is seen with all its look**: each run with its font, size, colour, underline, strike and height, and
  each paragraph with its alignment, spacing, margins and bullets. All of it was drawn as its first letters, on screen and in PDF.
- **RustyCalc: a picture or a shape turned at the top or the left edge of a sheet keeps its size when the file is saved and opened**, as XLSX and as ODS.
  It came back narrower. One that stands up over rows or columns put in later stays where it was, too. Lines in an ODS go on moving and sizing with the cells after saving it twice.
- **RustyCalc: editing a hyperlink lost its screen tip.** It is shown with the pointer over the link, and it can be written in the dialog. In ODS, a link
  to a place inside a web page keeps the place.
- **RustyCalc: the lines that go straight across or down are seen**, on the screen, on paper and in PDF, as arrows and connectors too. Only slanted ones
  were. They can be chosen with the mouse, and no longer slant a little when they are saved from XLSX to ODS.
- **RustyCalc: a row inserted just above the totals of a table is filtered with the others.** It was in the table but not in its filter, and the file
  was saved with both saying different things.
- **RustyCalc: rejecting tracked changes gives a table and a filtered list the size that they had.** A table that grew with what was typed next to it, or a
  filter that went on with it, stays larger no more; and the last rows and columns of a table can be deleted with the changes tracked, and are its own
  again when that is rejected. It said that this could not be done while tracking. The row that took the place of the titles of a filter is hidden
  again.
- **RustyCalc: `=Sheet1.A1`, as LibreOffice writes the cells of other sheets, works when typed** and is written `=Sheet1!A1`; so do `$Sheet1.A1:B3`
  and `'My sheet'.A1`. They gave `#NAME?`.
- ODS: a shape over hidden rows or columns has its size again when they are shown, after saving and opening the file. It was left as a sliver beside them.
- RustyCalc: cutting or copying whole columns or rows takes the look of the empty cells after the last one with something, as their borders. It was lost.
- RustyCalc: with a picture, a shape or a chart chosen, bold, a colour or a border no longer changes the cell behind it. It says what to do.
- RustyCalc: the frame and the handles of what is turned are turned with it, and it grows along its own sides. One that leans out of its box is still
  drawn when only that part is in view. In sheets from right to left, the handle that turns is over the shape.
- RustyCalc: a turned shape or picture is chosen where it is seen, and not where it would be without turning.
- RustyCalc: accepting the print dialog of a sheet as it is does not lose the scale that is there for when it does not fit pages.
- RustyCalc: a picture that is cut or copied alone keeps its size, name, description and crop.
- RustyCalc: the text of the shapes that LibreOffice puts in a sheet keeps its font, its size and the space around it: it became bigger and was
  broken into several lines.
- RustyCalc: Text to Columns asks before it writes over something, and only then.
- RustyCalc: after emptying the last row or the last column there is room to insert others, without saving and opening the file.
- RustyCalc: in ODS, the `A1` of `SUM('Jan:Feb'!A1)` no longer comes back as `A1:A1`, the widest columns do not shrink, what a merged cell
  covers does not take its alignment, and a table whose name is also that of a cell is kept.
- RustyCalc: after deleting the titles of a filtered list, the first row that is left takes their place and is seen, also if the filter hid it: it stayed
  hidden with the buttons on it, and `SUBTOTAL` counted it.
- RustyCalc: cells that read a dynamic array are computed again when adding subtotals leaves it without room.
- RustyCalc: conditional formats, validations and the conditions of an advanced filter do not take the text of a circular formula, which has no
  result, for something to compare with.

### Fixed: Charts
- **Charts in ODF: the marks of the series and the letters over bars and slices are saved as they are seen.** The automatic marks came back smaller and
  with other shapes, and white letters over a dark slice came back grey.
- **Charts with categories in several columns squeezed their data in a part of the chart**, with the names of all the columns in a row.
- Charts: a smooth line with points at uneven distances made loops.
- Charts: labels written by hand or taken from cells showed the value of the point.
- Charts: the names of an axis in the middle of the values are no longer covered by the bars that cross it.
- Chart dialog: in Spanish, "Textos" of an axis had its context before it.

### Fixed: RustyImpress and RustyDraw
- **ODP and ODG: what is marked as decorative is still so when the file is saved.** The mark was lost.
- **ODG and ODP: between two paragraphs there is the space that LibreOffice puts**, the greatest of what one asks for below and the other above. Both were
  added up, which is what PowerPoint does. A PPTX saved as ODP says that they are, and in LibreOffice its paragraphs are no longer closer together.
- **ODG and ODP: text of an automatic colour is black or white where it is in LibreOffice.** Over a colour that is seen through it was white over almost
  white, and some light greens had it white too.
- **ODP and ODG: a shape without text keeps the margins, place, direction, columns and wrapping chosen for its text**, which were lost when saving.
- **RustyDraw: Insert > Header and footer puts the date, the text and the number at the foot of the page**, and an ODG keeps them. They were added
  without a place: nobody saw them, and they were gone when the file was opened again.
- **ODG and ODP: lines with a least height, or with space added between them, are as in LibreOffice**, also with letters of several sizes in a
  paragraph. With a least height smaller than the letters the lines went one over another, and what was added was lost. Both are saved as they were,
  and in a PPTX the lines are not one over another either when the letters are made bigger.
- **ODG and ODP: a paragraph or a shape with a font of its own had that of its style** when LibreOffice had written the file: a paragraph or a whole
  shape changed to another font was seen, and saved, in the usual one. Words chosen inside a text did keep theirs.
- **ODG and ODP: a connector that goes round two shapes went further from them each time** that LibreOffice and this program saved the file in turns, once
  something of it had been moved. A curved one also keeps the curve that LibreOffice gives it.
- **RustyImpress: a presentation that goes from LibreOffice to RustyOffice and back looks the same.** The subtitles went up in their places, the
  tables without a design lost the colour of their cells, and the footer changed its font, and its size the second time. LibreOffice also knows
  again which layout each slide has.
- **ODP and ODG: a text wider than its shape stayed centered here and began at the left edge of the shape in LibreOffice** once saved. It is now in
  its place there too. And one that LibreOffice puts on another side than that of its paragraphs is seen here as there, and stays so when it is saved.
- **RustyDraw and RustyImpress: text that LibreOffice puts along the outline of a shape is drawn there** and kept when saving; it was drawn as
  the usual text of the shape, and saving forgot where it went. Its arches and circles of Fontwork are also as big as there, and letters of the
  same height are drawn so.
- **RustyImpress: cutting all the slides and pasting them back** pasted a picture of them in the slide that was left, if they had more than one layout.
- **RustyImpress: the slide show.** Going back on the first slide showed all its effects at once; those that start by themselves did not when the same slide
  came again, as with Home or in a show of one slide that repeats, and could not be left behind going back; from a hidden slide it began in
  another one; a second click on the shape that starts an effect went on to the next slide, and now plays it again; and that shape could be
  clicked without being seen.
- **RustyImpress: changing the footers of the slides keeps the look, the place and the animations** of those that they had.
- **RustyDraw and RustyImpress: a word wider than its cell or its box is broken** however short it is, instead of going over what is beside it.
- **RustyDraw and RustyImpress: the lines of text of an ODP or an ODG are as high as in LibreOffice**, where with some fonts they took a little more.
- RustyImpress and RustyDraw: at a decimal tab stop, numbers have their separator there. They ended there, as at a right one.
- ODP and ODG: a picture that is repeated and moved by more than its own size starts where it should.
- RustyImpress and RustyDraw: a long word in a paragraph with margins is broken where the line ends, and does not go over the margin. Without wrapping,
  the margin on the right counts as in LibreOffice.
- PPTX: dashed lines written with lengths of their own, as LibreOffice does when their ends are round or square, are seen dashed and not continuous. They
  were continuous in documents too.
- RustyImpress and RustyDraw: the colour of a page that is seen through is as light as it should be. It was painted whole.
- RustyImpress and RustyDraw: Esc in the middle of a resize or a turn did not cancel it, and what was chosen was let go.
- RustyImpress and RustyDraw: in ODP and ODG a pattern is still one when the file is opened again, and its two colours can be changed. It became a picture.
- RustyDraw: an ODG keeps the unit of the dimension lines also when it has none yet. In ODP and ODG a reflection comes back, and so do the gap between
  columns, «Keep proportions» of lines and groups, and the angle of a shadow that is very near.
- RustyImpress: «Keep proportions» works in tables and groups; the dialog of a table shows the fill and the vertical place that its cells have; and
  the seconds after which a slide goes on are only there when it does.
- ODG and ODP: the length of a dimension line has the size, the font and the colour that LibreOffice gave it, and keeps its unit automatic. They were
  always small letters in the colour of the line, also in what was saved.
- RustyDraw and RustyImpress: in ODP and ODG, the text of an automatic colour is still so when saving, and LibreOffice changes it with the background.
- RustyDraw: the pages added from the menus to an ODG that was opened are blank, instead of having the places of a title and a text.
- RustyDraw and RustyImpress: the length of a dimension line that is turned is written at once in the direction it has when the file is opened again.
- RustyDraw and RustyImpress: a box of turned text that grows with it does it in width when it is edited. Its height was changed, and its words broken.
- RustyDraw and RustyImpress: in ODP and ODG, a stretched text stays so when its shape loses its background.
- RustyDraw and RustyImpress: a dimension line is not converted to a curve, which was saved without its length; and the shadow just given to a line that
  has a color for its inside is seen at once, and not only when the file is opened again.
- RustyImpress: an ODP is not given another master page equal to the one it has when a slide is left without its text; and its
  master pages stay alone and with their names, whatever the slides have.
- RustyDraw and RustyImpress: the curved connectors of LibreOffice are drawn with its curves, and those with distances of their own go round their
  shapes as far as they say.
- RustyDraw and RustyImpress: in a table made with LibreOffice, the rows of a merged cell share its height, and turned text is placed, as there.
- RustyImpress: the clock, snake and spiral entrances of LibreOffice become the most similar ones of PowerPoint, and not shapes that just appear.
- RustyDraw and RustyImpress: a box of turned text that grows with it is seen whole in LibreOffice in an ODP or an ODG, where its words were broken.
- RustyDraw and RustyImpress: in ODP and ODG, superscripts have their size, a freehand shape keeps how its text wraps or turns, and the gradient of
  a turned shape is seen as it was. Charts and tables in a turned group stay straight there, and it says so.
- RustyDraw and RustyImpress: the texts of a group that is flipped are read as in PowerPoint, and its pictures are flipped with it.
- RustyDraw and RustyImpress: a connector pasted alone in another slide is not joined to a shape there that had nothing to do with it.
- RustyImpress: ungrouping, changing the layout or removing footers leaves no animations of what is gone.
- RustyImpress: the second and further levels of a subtitle are centred and without bullets, as the first.
- RustyDraw and RustyImpress: a table made with LibreOffice keeps its design, its shadow, its layer, and the double and dash-dot lines and the
  hatches of its cells, and they are drawn so.
- RustyDraw and RustyImpress: an elliptical gradient of LibreOffice is drawn as there, not round.

### Fixed: The whole suite
- **Every dialog can be used with the keyboard alone.** Tab reaches the buttons too, Accept and Cancel among them, and goes through pivot tables,
  subtotals, filters, printing, preferences, templates, equations, special characters and the lists of colours, where it is seen what has the keyboard.
- **Units after a number, as in «600 mm» or «0.15 €/kWh», are no longer marked as misspelt.**
- A picture alone pasted from a sheet or a slide in a text is written as a picture. It was under the name of a shape.
- Pictures from a file are put at the size that their resolution says, as in LibreOffice and as when they are pasted, and that is their original size.
- File > Properties: the category is also there in OpenDocument files, where LibreOffice shows it among the custom properties.
- What cannot be taken to the clipboard is not cut, and it is said.
- `--screenshot --script` says which step asks for a key, a button or an order that is not there, with the most similar name, and ends with an error
  once the image is written.
- After closing Find a Command with Esc, the arrows work in the lists of the next dialog.
- What a field says is not marked as misspelt, as the names of a mail merge, captions, references and tables of contents, nor the hints of the fields to
  fill in; nor the fields of a slide.
- The wheel moves the lists of the dialogs that have the keyboard; they went back to what was chosen. In the kinds of chart, the arrows do not stop at
  one that the data cannot have.
- In a dialog, the letters typed on a list choose the option that they spell in all of them, and those typed on the list before no longer count.
- Pasting something made with hundreds of elements one inside another no longer leaves a presentation that cannot be saved: it is refused, and said.

### Added
- **RustyWriter: copied shapes, text boxes and groups are shapes in a slide, a drawing and a sheet**, with their text as it is in the document. They came as a
  picture. One that has a table, a field or a WordArt still does.
- **RustyWriter: page format for the whole document or from the cursor on**, and not only for the section where it is. In the whole document only what is
  changed goes to every section, so those that lie on their side go on so.
- RustyWriter: the size of a picture in percent of its original, and the exact turn of any shape or picture, in the size dialog.
- RustyWriter: a table of contents may list other styles, each at the level that is said, and an index entry can be marked at once in every paragraph that has the
  selected text.
- RustyWriter: page borders side by side and measured from the text or from the edge of the paper; objects placed to the left, centred, to the right, at the top or
  at the bottom of the page, the margins or the text; dashes for the outline of shapes and pictures; raised dots before a tab stop, and 1.15
  line spacing in the paragraph dialog.
- **RustyWriter: End goes after an equation or a picture that ends the line.** It stayed before it, and so did what was typed next.
- **RustyWriter: turning the tracking of changes on or off is saved**, even if nothing else was changed.
- RustyWriter: an equation inserted or deleted with the changes tracked is still a change when an ODT is opened again, and a new note there has the
  size of the others.
- RustyWriter: accepting or rejecting all the changes leaves the cursor where it was, instead of at the start of the document.
- RustyWriter: a table can be inserted without borders (Table > Insert Custom Table), to put things side by side.
- **RustyCalc: bold, the font, the size, the colour, the alignment and the rest of the format of the letters go to the text of the shapes that are
  chosen**, one or several, also in groups, from the bar, the keys and the Character dialog. The bar shows how their text is.
- **RustyCalc: the paper and the margins of a sheet, in figures**, with those of the header and the footer (Format > Page Format).
- RustyCalc: font, size, bold, italic, underline and colour for each zone of the headers and footers.
- RustyCalc: paste special of everything except borders, or only of the column widths; and subtotals with each group on a new page.
- RustyCalc: a change of a data validation can go to all the cells that have it.
- **RustyCalc: the charts of Excel 2016**: waterfall, funnel, histogram, Pareto, box and whisker, treemap and sunburst. They were an empty frame; now they are drawn,
  inserted from the same menu, changed in the same dialog (totals, intervals, means and outliers) and kept in XLSX. The last column of
  a waterfall is a total if it is what the others add up to. In an ODS, which has none of them,
  LibreOffice sees the chart with the usual kinds, and RustyCalc opens it as it was. In RustyWriter and RustyImpress they are seen, not changed yet.
- **RustyCalc: a workbook opens at the cell and the place where it was left**, in each of the sheets that were saved. It opened at A1, and what was
  typed first replaced what was there.
- RustyCalc: sorting can leave each cell with the format that it has, moving only the contents, as in LibreOffice.
- **Charts: axes of dates**: categories that are dates go on their day, month or year, in order, with the days that have no data left empty,
  and the dialog chooses the unit, the limits and the interval, or takes them as texts.
- **Charts: pie of pie, bar of pie and pie in 3D**, drawn, chosen in the dialog and saved in both formats. The first two were drawn as a simple pie.
- **Charts: more of what those of Excel and LibreOffice have is drawn, chosen in the chart dialog and saved in both formats**: the table of
  data under the chart, labels with the text of some cells or written by hand for a point, numbers of an axis in thousands or millions, drop
  lines, high-low lines, up/down bars, lines in steps, the mean of a series, and labels in several lines. Drop and high-low lines and up/down
  bars are only understood by RustyOffice in ODF files, and steps and means only by RustyOffice in Office ones.
- **Charts: categories in two or more columns** (a year and its months) are drawn in levels, each group under its own.
- RustyImpress: "Go on with a click" in the options of the transition, for one slide or for all.
- RustyImpress and RustyDraw: a shape or picture can be marked as decorative in Name and description, so that screen readers skip it; and a picture that
  fills a shape in tiles has its own width and height, and is moved to the right and down.
- RustyImpress and RustyDraw: the paragraph dialog has the alignment, the right indent, the tab stops, and the colour and size of bullets and numbers.
- RustyImpress and RustyDraw: the size of a picture in % of the original, and a button to give it back its original size.
- **RustyImpress: in an ODP with only its title slide, Ctrl+M adds a slide with title and contents**, as in a new presentation, instead of another title.
- RustyDraw and RustyImpress: Ctrl+Shift+G groups the shapes chosen and Ctrl+Alt+Shift+G ungroups them, as in LibreOffice.
- **RustyDraw: the rulers of a drawing with a scale measure what is drawn**, in the unit of the scale, instead of the paper.
- File > Properties > Custom: properties of your own (text, number, date, yes or no) in the documents, sheets, presentations and drawings of Office and
  OpenDocument.
- Export as PDF: speaker notes as notes of the PDF, and the window of the reader without its menu or its toolbar, or with the name of the file instead of
  the title.
- Preferences: keep a backup copy (.bak) of the previous file when saving, and save new files as OpenDocument.
- **What is done with any object without thinking, in the four applications.** RustyWriter: Tab goes to the next picture, box or shape; Ctrl+D or the menu
  duplicates the chosen ones; dragging with Shift goes straight or keeps the proportion, with Ctrl leaves a copy and with Alt sizes from the centre;
  several are dragged together, also to another page; Alt+click takes the one behind, and Ctrl+click one that is behind the text. RustyCalc: shapes are
  turned by a handle or with a number (F4), Alt+click takes the one behind, and Alt sizes from the centre. In all of them the keys count when they are
  pressed with the mouse already down, and Esc leaves the object where it was.
- PDF forms: a field without a name takes the one of what is written beside it («Name», «Email»...) instead of «Campo», «Campo_2», which is what whoever
  fills it in reads.

### Faster
- RustyCalc: inserting rows, or moving and renaming sheets, no longer reads again the charts that stay as they are; an ODS with a big chart needs less memory to be converted.
- **RustyCalc: filling or pasting a whole row next to a table**, which gives it as many columns as a sheet has, took half a minute or more. Now it is
  immediate.
- **RustyCalc: saving a big XLSX** does not have the old and the new text of a sheet in memory at once: with 100,000 rows, about 15 to 50 MB less.
- **Saving photos in DOCX, XLSX and PPTX**: they are not compressed again, which made them only 1 % smaller. A presentation of 16 MB of photos goes from
  ODP to PPTX with 85 % less work.
- A file that shows the same chart in hundreds of frames is opened, drawn and converted at once: a small one could take a minute and gigabytes of memory.
- Pasting several big charts in a workbook no longer takes longer with each one.

## [0.8.0-alpha] - 2026-12-24

### Fixed first
- **RustyCalc: a workbook with groups of rows inside other groups could be saved as an ODS that did not open, or opened without what was below
  them.** It happened since 0.5.0, when two groups began in two rows in a row that were the same, such as empty ones. Those files have all their
  data inside: this version reads them whole, and saving them again mends them.
- **RustyCalc: `SUBTOTAL` gave wrong results with hidden rows.** Its functions 1 to 11 counted those hidden by the filter of a table or by an
  advanced filter, and did not count those hidden by hand, or in a folded group, where there were filter buttons but nothing filtered. And 101 to
  111, as `AGGREGATE`, kept their old result after hiding or showing rows by hand. To correct a workbook, open it, recalculate everything
  (Ctrl+Shift+F9) and save it; if an advanced filter hid the rows, apply it again before.
- **RustyImpress: giving a slide a transition and then its first animation saved a PPTX with those two in the wrong order.** Its format does not
  allow it, and PowerPoint may say that the file is damaged. Opening it here and saving it again puts it right.
- **PDF without what is redacted: the lines under, over and through a word that goes, and its highlight, go with it.** With a tall font, a long
  word or raised letters, a piece of them could be left out of the mark, and say how wide the word was.
- **RustyCalc: formulas that use a name gave a wrong result after deleting some cells with those below moving up**, when they were the last ones
  of what is named: they counted the cells that had taken their place. The result was right again when something else in the name changed, or
  when recalculating everything.
- **RustyWriter: with the changes tracked, deleting a table or a row left no trace**, and it could not be rejected. Now it stays, struck out,
  until somebody accepts it, as in Word and LibreOffice.

### Tracked changes in RustyCalc
- **What is typed, cleared or pasted, the rows, columns and sheets inserted or deleted and the cells moved are recorded** with their author and
  date (Edit > Track changes, Ctrl+Shift+C). They are seen with a frame of the colour of their author and, under the mouse, who, when and what
  there was before.
- **A side panel lists them**, filtered by author, kind and date, to accept or reject one, several or all, and each one can have a comment.
  Rejecting a deletion brings back the cells with their formats, sizes and formulas. What could not come back as it was, such as the last column
  of a table or one that a formula names, is not deleted while changes are recorded, and it says so.
- **ODS: the tracked changes of LibreOffice are read and written**, so they go from one program to the other. In XLSX only RustyCalc sees
  them, and saving says so: other programs open the cells as they are now.

### Tracked changes in RustyWriter
- **Columns inserted or deleted are recorded, and so are the looks of tables and cells**: shading, borders, margins, turned text, widths,
  heights and styles. Each can be accepted or rejected, also those in files of Word. Of a column with a merged cell across, only its text is.
- **So are** tables and rows inserted, cells pasted over others, paragraphs moved or sorted, rows sorted, text made into a table and a table into
  text, links put, changed or removed, captions, character styles and the space between paragraphs. Merging or splitting cells and tables is
  not, and says so the first time.
- **A field deleted, such as the author or the title, or a text whose format had been changed, stayed there when the deletion was accepted in
  LibreOffice.** The same with one in a paragraph moved or sorted, and when replacing with a format.
- Accepting or rejecting the changes of a document with thousands of paragraphs deleted, or inserted, in a row takes a moment instead of many
  seconds.
- A change of only the format of a paragraph, with no other change in the document, is in the list and is found going to the next one.
- A row inserted beside one that somebody else had inserted or deleted is no longer theirs too, and accepting that a row goes does not break the
  cells merged down from it.
- A link inserted right after text that is marked as inserted, with tracking off, is no longer saved inside it, where LibreOffice loses it when
  accepting. Accepting or rejecting there a paragraph moved to the end of a cell, or text made into a table, no longer leaves an empty one.
- Rejecting or accepting a caption numbers the others again.
- **The tracked changes go to RTF and come back.** Saved as RTF, the inserted or deleted ends of paragraphs, rows, notes and fields were not marked:
  joining two paragraphs, for example, could not be rejected any more. The text that one inserted and another deleted keeps both.
- **An ODT keeps more of them**: fields, empty rows and tables that were inserted, and the text that one inserted and another deleted, that came
  back when rejecting everything, or was lost on opening one of LibreOffice. The deleted capital of a drop cap is no longer there again as any
  other text.
- A deleted field of a document of Word keeps what it was, and rejecting it brings the field back.
- Accepting that some text goes takes its comments and bookmarks along, as deleting it does. They stayed there on nothing.
- **RustyWriter: tracked changes that lost text or put it elsewhere.** A column break inside what had just been typed was not inserted, copying or
  moving paragraphs joined with tracking took only a part of them, and sorting looked at the deleted text. What is typed in a row or column that
  one deleted before stays when accepting.
- **RustyWriter: accepting that somebody inserted a paragraph, a row or a column also accepted what another person had deleted in it**, without
  having it in the list. They are now two changes, and rejecting that an inserted row was deleted leaves it inserted.
- RustyWriter: a deleted line break, page break, note, date or page number is in the list of tracked changes and can be accepted or rejected alone;
  rejecting one by one the changes of a pasted table joins again the paragraph it was in; and accepting some of a list does not stop at a table
  that goes with its last row.
- **RustyWriter: deleting from after a text box to a table that follows it emptied the text box**, and from one cell to another with a text box in
  one of them nothing was deleted.
- RustyWriter: a drop cap in a paragraph that has a text box where its first letter is could close the program.
- RustyWriter: saving as RTF a document that begins with a line break inserted or deleted with tracking says that other programs may not read it.
- **With the changes tracked, what AutoCorrect changed left the cursor a letter back**, and the next word went before the space: «delta» and
  then «new words» gave «Deltanewwords ». It also looked at what is struck out, so typing over the first word of a paragraph left a letter of it.
- Saving in ODT or RTF says which tracked changes these formats have no place for, and cells are not merged across a column with its insertion or
  deletion to be decided.

### RustyWriter
- **After typing a web address and Enter, the next paragraph was blue and underlined, as a link.** And what was typed right after inserting a link
  lost the size or the bold there was before it.
- **The indexes of an ODT keep their name, their protection and what their entries are made of**, and those of the user, of objects and of tables
  without a caption stay as they are, with the entries marked for them, which go to a DOCX as `TC` fields.
- A table of contents lists the `TC` entries it asks for, and only the headings it asks for. The letters that head each part of an alphabetical
  index go to LibreOffice and come from it, and an index in columns is seen in them.
- The sections of an ODT keep their background, their margins, the numbering of their own notes, the filling of their columns and the condition
  that hides them.
- A DOCX with a formula in a table that LibreOffice does not have, as `IF`, can be saved as ODT: its result stays.
- A note with a mark of its own (`*`) keeps it between DOCX, ODT and RTF, where it was seen twice or as one more number, and lists numbered `001`,
  `0001` or `00001` are seen so and can be made.
- **Lists keep their numbers between DOCX and ODT**: one that goes on after another of its kind that began at its own number, the levels that one
  changes of its definition, one whose first item is of the second level, and those of an ODT that go on after another one of their style.
- The count of pages of a DOCX in Roman numerals or letters stays so when saving as ODT or RTF.
- The borders of a thick and a thin line of a DOCX take what they do in Word.
- An ODT whose first page is of a style that leads to another keeps both, each with its margins, and the colour behind a header or a footer is
  still that and not a rectangle.

### RustyCalc
- **`SUMIF` and `AVERAGEIF` with fewer cells to add than to compare were not computed again** when what changed was one of the cells that they add
  beyond those they are told.
- **Paste special with an operation put a copied formula in place of what there was**, instead of operating with it; with an array formula, the
  workbook could not be saved afterwards.
- **An ODS that is damaged and missing something says so, and is not written over**, as with an XLSX.
- **A pivot table was lost in ODS after changing a title of its source.** One that no longer fits its source says that it is saved as plain data.
- **Equal rows or cells of an ODS with the same link kept only the first one**, and the comments of cells under a merged one were lost. A cell that
  is emptied no longer keeps its link.
- The rows that an advanced filter hides are still filtered after saving, in XLSX and in ODS, and in LibreOffice for ODS.
- Cells cannot be moved over the titles of a table, that would no longer say the names of its columns, and a new column between others does not
  take the name of one of them.
- Rows grow for what is sorted, filled, moved or pasted from another sheet, as when typing it.
- A table added to an XLSX sheet that has form controls of Excel is written after the controls, as the format asks.
- In ODS, cells without a format in rows or columns that have one stay so, a sum of days that falls short of a whole one by the last bits is not
  the day before, and an error inside an array is not one more formula.
- **Opening a big CSV** takes a sixth less work: 100,000 rows of ten columns, a tenth less than ever before.
- **The icons of stars, triangles and boxes of the conditional formats are seen**, and so are those chosen one by one in Excel; they can also be
  chosen for a new rule.
- **`OFFSET`, `INDIRECT` and names made with them read a circular cell without a result as a text with its formula.** They have no result either,
  as with any other reference; and, after renaming a sheet, such a workbook could not be saved.
- **The errors of newer versions of Excel (`#PYTHON!`, `#BUSY!`, `#CONNECT!`...) keep their name** when they are typed over, saved or taken to
  ODS, where they became a broken formula.
- The headers and footers of a page printed smaller or larger take its scale, unless the file says otherwise.

### RustyImpress and RustyDraw
- **Marking a text everywhere to redact it also finds it in fontwork**, where it was left unmarked and nothing said so; and what a covered
  fontwork says does not stay in the title of the PDF or in the name offered for it.
- **A picture slanted in LibreOffice is drawn slanted**, and is still so when saving; one that fills a shape with its rows or columns out of step
  is drawn so too. A "Line Connector" has the bit it has there at each end, and a dimension line that goes below what it measures goes there.
- **The arrowheads of a drawing of LibreOffice are as big as there**, and keep their size when saving; a line stops inside its arrowhead. The line
  of a caption bends and leaves its box where it does there, and it is still a caption when saving.
- Text that LibreOffice stretches to its frame is drawn stretched, instead of small.
- **ODG and ODP: letters that are wider or narrower, in relief, with a line over them or raised without being smaller are seen so.** That, their
  emphasis marks, kerning, other weights, how they are struck through and their change of case are kept on saving: they were lost. Hollow
  letters are drawn hollow, in PPTX too.
- **ODG and ODP: where LibreOffice puts the text of a shape is kept**: held by a side, stretched to the shape, moving across it, and how small its
  box may get. What is typed there in a shape saved here without text goes in its middle, and not in a corner.
- **ODG and ODP: pictures with more or less red, green or blue, or another gamma, are seen so and keep it.** The line of a picture goes around it
  instead of covering its edges, and those that fill a turned shape stay upright.
- **ODG, ODP and PPTX: text with a glow is seen with it and keeps it.** If only some of its letters have it, it is not drawn.
- **ODG and ODP: hatches look as in LibreOffice**: thin lines, in the same place, that do not turn with the shape and stay below its outline.
- **ODP: polygons, polylines and curves stay as such**, so LibreOffice still lets their points be moved. They became custom shapes.
- ODG and ODP: LibreOffice kerns the letters of what is saved here, as it does in its own files: the text took a slightly different width.

### Everywhere
- **Charts: stacked lines with a value below zero pile up as in Excel and LibreOffice**, where that line fell to the axis. Marks that nobody chose
  are different in each series, and the 3D lines and stock charts of an XLSX made with LibreOffice have their colours and no lines too many.
- Pictures in greys or in black and white are as light as in LibreOffice.
- A broken ODT, ODP or ODG with an endless number in a style took minutes to open: it was read again for each paragraph or shape.

## [0.7.0-alpha] - 2026-12-24

### Fixed first
- **RustyWriter: with the changes tracked, what was typed right before a field of Word, such as the author or the title, was lost**, and right
  after it the first letter was.
- **RustyWriter: with the changes tracked, deleting or typing over a selection with a text box in it left a copy of the text of the box** in the
  document, as a deleted paragraph that rejecting brought back.
- **RustyWriter: typing over text that somebody else had deleted, with tracking off, put the first letter among what is deleted**, and it was
  gone when accepting.
- **RustyWriter: deleting the paragraph break that somebody else had inserted lost the mark of who inserted it**, and rejecting everything left
  two paragraphs where there was one. With tracking off, the joined paragraph was left as inserted, and rejecting joined it to the next one.
- RustyWriter: footnotes, dates and page numbers inserted with the changes tracked are marked as inserted, so rejecting takes them away. A
  paragraph that follows a deleted one keeps its own style when accepting, and the cursor stays where it would without tracking.

### Faster
- **Big files are saved, and copied for recovery, while you go on working.** The window no longer stops until the file is in the disk, which
  took from a tenth of a second to a whole one in documents of 1,000 pages, workbooks of 100,000 rows and presentations of 500 slides.
  What is typed meanwhile is still there, and unsaved, and closing waits for the file.
- **RustyWriter: typing in a header, a footer or a text box of a document of 1,000 pages** answers as fast as in the text. Each letter took up
  to ten times longer.
- **RustyWriter: Ctrl+End and Ctrl+Home right after a change** in a document of 1,000 pages go there at once.
- **Saving a big DOCX, ODT, ODP or ODG** needs less memory on top of what the open document takes: about half in presentations and drawings,
  and a third or less in documents.

### RustyWriter
- **A floating picture or shape stays where it is dropped.** With columns, or with text around it, it could jump up or to another column,
  because the paragraph it hung from had moved.
- **A list whose first item is of the second level, or that skips one, had other numbers after saving it as ODT**: 2 and 3 instead of 1 and 2.
- Links keep the tip that is read when pointing at them, and the window where they open, between ODT and DOCX.

### RustyCalc
- **ODS files keep the pages of LibreOffice**: the name of each page style, its background, border and shadow, how pages are numbered, scaled
  to a number of pages or mirrored, and the size and look of headers and footers, which came closer to the text. Pages are numbered as there,
  beginning again at one in each sheet with another page style.
- **ODS files keep the looks of cells that Excel does not have**, while nobody changes them: borders of any width, double lines and diagonals;
  shadows, padding, turned and stacked texts; hidden formulas and cells that are not printed; outlined, embossed and spaced letters, overlines
  and shadows, also in a piece of the text. Named styles are still based on the ones they were, and a rule of conditional formatting goes on
  with its style.
- **Number formats of an ODS keep their language and what Excel has no code for**: quarters and weeks, other calendars and digits, numbers in
  letters. A number with the format of true or false became 0.
- **More of what an ODS says is there when it is saved**: lists of validation that do not show their arrow (it came back), rules of conditional
  formatting for errors, for years and with smileys, comments that are always seen, what each name is offered for, rows hidden by the filter
  of a table (they stayed hidden without it), and the settings of the calculation, such as the precision as shown.
- **A cell that undoes something of its named style, such as its bold or its background, got it back in an ODS file.**
- **The names of days and months in the language that their format asks for** (`[$-407]mmmm`) also in French, German, Italian, Portuguese,
  Dutch, Polish, Catalan, Galician and Basque, and not only in Spanish and English.
- Dates before 1900 are seen as dates, as in LibreOffice, and not as `########`. A cell aligned to fill repeats what it has, and a distributed
  one wraps its text and spreads it from side to side. An ODS with the grid lines or the zeros hidden for the whole workbook is seen so.

### RustyImpress and RustyDraw
- **ODP: every transition of LibreOffice is the same after saving.** 38 of its 88 became another one, a fade most of them. In PPTX they are
  written as those of PowerPoint that look the same, and a transition whose direction is the usual one no longer changes it in ODP.
- **ODP: the effect of a shape is no longer taken as the transition of its slide.** A shape that faded in, or came in with any other wipe,
  gave its slide that same transition when the file was opened.
- **ODP: a shape that grows, and letters that do, grow as much in LibreOffice as in PowerPoint.** 150 % was read there as 250 %.
- **ODP and ODG: tables have the colours, the lines and the margins of their LibreOffice design.** They opened with none, and were saved
  without them. Where two cells differ, the wider line is the one that is seen.
- **ODG and ODP: gradients look as in LibreOffice.** Square and rectangular ones keep their angle, their centre and their border, long ones end
  in a line and not in a point, none turns or is mirrored with its shape, and the intensity of each colour counts. Saved, they keep their type:
  rectangular and elliptical ones were changed for others.
- **ODG and ODP: slanted rectangles, ellipses and shapes look slanted**, also inside a group. They opened straight. Hatches look as in LibreOffice:
  thin lines, in the same place, that do not turn with the shape and stay below its outline.
- **ODG and ODP: connectors go round the shapes where LibreOffice has them**, with the legs that were moved by hand in their place. Saved, they
  keep the curve, the distances to their shapes and the kind (one of lines became a straight one).
- **Some 25 preset shapes of PowerPoint and Word had another outline**: the explosions were a star, the cloud a flower, the tape a wave, the
  bar of the "no" symbol did not go from corner to corner, the "or" and the summing junction of flow charts had no cross, the striped arrow no
  stripes, and arrows with callouts, suns and divisions came apart with other values.
- ODG and ODP: the text of a line that is not level goes along it, as in LibreOffice. That of a connector stays level. The label of a horizontal
  line that is anchored above it was two millimetres too low.
- RustyImpress on Windows: a clip that two shows play for the first time at the same moment could fail to open in one of them.
- RustyImpress: the text beside an equation of PowerPoint is found. It is not replaced, because the box is seen as a picture.

### Charts in every app
- **Charts of ODS, ODT and ODP files keep all their LibreOffice looks while nobody changes them**: depth and lights, shapes of the bars, kinds of
  curves, subtitles, error bars, gradients, stock charts and where each thing is.
- **Charts of LibreOffice are seen more as there**: black texts of its usual font, titles of its size, and stock charts without lines that join
  their values. Lines and areas begin on the axis if the chart says so, also in those of Excel.

## [0.6.3-alpha] - 2026-12-24

### Fixed first
- **RustyWriter: with the changes tracked, replacing a word written in several runs, or typing over it, could put the new text at the end
  of the paragraph.** Word divides words like that all the time. It happened in every version until now.
- **RustyWriter: a table of an ODT with more than 8,192 rows was cut when opened**, with a warning, and the rest was lost when saving.
- **RustyWriter, mail merge: when the last line of the letter was a field without data, two copies were joined in one.** The preview no
  longer shows an empty line for a field without data, which the merged document does not have.
- **RustyCalc: ODS files keep the parts of a second.** A lap of 1:23.45 was saved as 1:23, and a date with a time lost what was below the
  second.
- **ODG and ODP: some arrows and other shapes of LibreOffice were painted huge**, out of the page. Crosses, octagons, bevels and scrolls that
  are not square have their corners as they are there, also after saving, and the values changed by hand in its shapes are kept.
- **RustyImpress: bold, size, color or a replacement in a slide with thousands of shapes, or a table with thousands of cells, could take
  all the memory.** The slide was kept once for each shape. Now once, and it takes less than a second.

### Faster
- **RustyWriter: what is done to thousands of things at once takes time in proportion to how many there are**, and not to its square: bold
  in a table of 4,000 rows (from minutes to 0.6 s), selecting everything found in it, replacing in a paragraph in thousands of pieces such
  as those of a converted PDF, pasting 4,000 footnotes (31 s to 0.2 s), the list of bookmarks and the tracked changes of a long paragraph.
  F9 with 4,000 formulas in tables takes well under a second. It took several.
- **RustyWriter: in a document of 1,000 pages, bold on everything, undoing it and searching** take less than half, and Page Down after a
  change no longer waits for the rest of the pages.
- **RustyCalc: changing the format of a sheet with thousands of different ones** took up to minutes: with 4,000, from 104 s to less than 1 s.
  Formatting or copying a whole big sheet takes about half, and books with thousands of defined names open and calculate sooner.
- **RustyCalc: copying hundreds of thousands of rows takes a fifth of the memory**, opening a big ODS takes about a tenth less, and F9 in a big
  workbook no longer goes through its formulas letter by letter.
- RustyImpress: the comments panel, duplicating many slides and pasting many pictures or links no longer slow down with how many there are.
- ODT files with a very long page layout used by thousands of pages, or with thousands of attributes in a frame, open without delay.

### RustyWriter
- **ODT files keep what LibreOffice has and Word does not**, while nobody changes it: weights, slants, underlines and strikes of other kinds,
  transparency, rotated or combined letters, shadows; the alignment of the last line, how lines are spaced and words broken, borders of
  several lines; whole-word drop caps; the sign of decimal tabs; margins, shadow and name of tables, and the numbers and formats of their
  cells; the place, wrap, border, transparency, protection, title and name of frames and pictures; and the layout of pages.
- **The fields only LibreOffice has are still fields in an ODT**: dates and page numbers some days or pages away, fixed dates and authors,
  variables, lists to choose from, input fields, hidden text, the chapter with its number, the details of the sender… They became plain
  text, or lost what they said; as DOCX they show their text. The number of the next page, or of one some pages away, is the one LibreOffice
  shows. What the fields of the sender have and is not seen, or a hidden text, is not written in a DOCX.
- **The background color of one page style of an ODT went to all the others when saving**, and if one had a header or a footer all got one.
- **Pictures of an ODT that are cropped, turned, flipped or with a border are saved as pictures.** LibreOffice took them for drawings: they
  lost their name and caption, and the ones flipped upside down stood up again. Those placed inside the right margin of the page are seen
  there, and text goes before a cropped or turned picture in the middle of the line, as with the rest.
- **A sheet inside a DOCX is seen whole in LibreOffice.** It hid its last row and column.
- **Searching finds a word whose first letter is a drop cap**, and replaces and copies it whole. With the changes hidden, a deleted drop cap was
  still painted, and replacing or deleting all the text of its paragraph left an empty box.
- In a protected form, the number and date fields of the old kind give their format to what is written when leaving them, as Word does, and keep
  it in DOCX, ODT and RTF.
- A line that goes on at the other side of a picture counted as two for widow and orphan control, so it could be left alone or cut between two
  pages.
- An ODT with a single paragraph that breaks its words broke those of all the others when saved.
- A numbered list pasted from a web page that begins at another number (`<ol start="3">`) keeps it. It began at 1.
- With word completion on, the words of each document stayed in memory after closing it, until the program ended.

### RustyCalc
- **Ctrl+Shift+L inside a table puts and takes away the filter buttons of the table.** It said that it could not be done.
- "Remove duplicates" and the other data tools know the header of a list that has a column without a title, and the columns are lined up in its
  dialog.
- After typing in a range or along a row and going to another cell, coming back to the cell where it stopped went on with the old range on Tab
  or Enter.
- Charts and pictures of an XLSX of LibreOffice were narrower there after inserting or deleting rows above them.

### RustyImpress and RustyDraw
- **The text of 70 of the shapes of Office (arrows, callouts, braces, stars, hexagons, waves…) went over their whole box**, and not where
  PowerPoint and LibreOffice put it, which follows the values of each shape. The terminator of a flowchart has its ends as there.
- **The text of a rectangle or an ellipse made in LibreOffice Draw does not wrap**, as there, and they are saved as they were: an ellipse stays
  an ellipse and not a custom shape. Cubes, cylinders, bevels and scrolls of LibreOffice have their lighter and darker faces.
- Shapes that LibreOffice only prints were shown on the screen, and those that are only for the screen were printed, and were no longer so when
  saved.
- Dimension lines say their length without zeros at the end ("10 cm", not "10.00 cm"), as LibreOffice, and their half goes up.
- Ungrouping with a shape that is not a group also selected ungroups the others, and leaves that one as it is.

### In every app
- The English menus had two ways of using capitals ("Slide Sorter" and "Notes page"); now all are as the first one. RustyDraw says "Master",
  and not "Slide Master".

## [0.6.2-alpha] - 2026-12-24

### Fixed first
- **Windows: the Enter that accepts the system's dialog to save could also reach the document**, and put a new line in place of what was
  selected, before it was saved. Keys that were already down when the window comes to the front are no longer typed, however long they
  are held, also with X11.
- **RustyCalc: a new row of a table got the formula of the first row as it was** (`=F2*0.05` in every one) if it used references to cells:
  wrong figures. Each row gets its own, and also in tables made here, and in rows inserted in the middle. The new rows have the formats,
  the conditional formats and the validation of the last one.
- **RustyCalc: a sheet with something in its last rows lost it when printing or exporting to PDF, without a word.** It is printed, and the
  empty pages on the way no longer take any time.
- **RustyCalc: a double click on the fill handle stopped at the first gap of the column beside** and left the rest of the rows without
  formula. It goes to the end of the block of data, and does not cover what is written after a gap.
- **RustyWriter: the total of a table was wrong with the thousands of Spanish, German and most languages**: `1.200 €` plus `450 €` made
  `451.2`. The number format Word writes there (`#.##0,00 €`) is read as it says too, also in ODT, where LibreOffice showed `810,500 €`.
- **RustyWriter: F9 updates the formulas of the tables too.** It said that nothing had changed, with the old total in sight.
- **RustyImpress and RustyDraw: Find and Replace look inside groups too, and in the speaker notes.** What was there stayed unchanged after
  Replace All, without a word.
- **RustyImpress: with the cursor in a cell of a table, the menu of another cell acted on the one with the cursor**, so Delete Row could take
  away another row. After inserting or deleting rows and columns, typing goes on in the same cell, and not in the first one.
- **RustyWriter: a word with a drop cap came out broken in two paragraphs in EPUB, HTML, Markdown and plain text** (`H` and `abía`). It is not
  underlined as a mistake nor counted as two words either.
- **RustyWriter: ODT files of LibreOffice lost the border of the text frames and the color of the table rows**, also when saved.
- **ODG and ODP: slices, segments and arcs of a circle made in LibreOffice had a tenth of their angle**, so almost nothing of them was
  seen.
- **A presentation without any slide did not open.** It opens with a blank one, of its own design.
- **Windows and macOS: a damaged font installed in the system no longer keeps documents from opening.** Only that font is missed.
- Windows: what was copied could be lost on closing the program, if another one had the clipboard open at that moment.

### Faster
- **RustyCalc**: opening and exporting to PDF big workbooks takes about a third less, and changing a cell that 100,000 formulas depend on,
  less than half.
- **RustyWriter: typing in a table**, above all in a long one or with tables inside others, and in the tables of a header or a footer.
  With each letter all the table was read and laid out again; now only the cell that changes.
- RustyImpress and RustyDraw: replacing something found thousands of times in a paragraph took very long, and left it in as many pieces.
- **Windows and macOS: what the fonts of the system are called is kept for the next time**, and the first document no longer waits for all of
  them to be read again after the computer starts. On test machines with Windows that took 1.5 to 3.4 seconds, and now about 0.02. The very
  first time it takes the same as before.

### RustyWriter
- **RustyWriter: the title of the table of contents of Word became a heading in ODT**, and the next update put it in the index.
- RustyWriter: lists numbered in words (First, Second; Primero, Segundo) show them, and not digits. In seven languages.
- RustyWriter: numbers and dates of a mail merge have the format their field asks for (`\#` and `\@`).
- RustyWriter: a picture anchored to a paragraph that does not fit at the end of a page or column goes with it to the next one.
- RustyWriter: Find begins with the text of the page, and not with its header or footer.
- RustyWriter: the numbers of a list (`ii.`, `iii.`) are not underlined as spelling mistakes.
- RustyWriter: a comment over several paragraphs whose only text is deleted is shown at once in the paragraph where it is now.
- RustyWriter: the first letter in an empty cell, or in any empty paragraph with more than twenty comments over it, was shown outside the
  comment that covers it until something else changed. The file was right.

### RustyCalc
- RustyCalc: sheets are moved by dragging their tabs, and copied with Ctrl. Ctrl+Enter with several cells selected fills all of them.
- RustyCalc: a formula typed in an empty column of a table fills the column (an undo leaves only the one typed), and Tab in the last cell of
  a table makes a new row.
- **RustyCalc: the table and pivot table styles a workbook has of its own are painted**, also in the PDF and saved as ODS. They were seen
  without any look.
- RustyCalc: a row or a column cut whole and pasted over a longer one of another sheet left the rest of the longer one. It takes its place
  whole, as in LibreOffice and Excel.
- RustyCalc: with dates and amounts selected, the status bar gives the sum and the average of the amounts, not a date of 1963.
- RustyCalc: `=IF(A1="","",EDATE(A1,1))` and the like are seen as a date, not as 46082.
- RustyCalc: the apostrophe typed in a cell is no longer changed (`O'Neill`): lookups did not find it in data from elsewhere.
- ODS: the same picture in several sheets is saved once, not once for each sheet, also as XLSX.

### RustyImpress and RustyDraw
- **RustyImpress and RustyDraw: End, and a click past the end of a line that goes on in the next one, leave the cursor in that line.** What was
  typed there went to the beginning of the next, and Home and End did nothing at the first letter of a line.
- **RustyDraw: the borders of tables and boxes of many PDFs came and went with the zoom.** They are drawn in the file as boxes thinner than a
  pixel.
- RustyDraw: tables have the row, column and cell commands in their context menu.
- RustyImpress: Tab at the start of a line of a title writes a tab. It made the line a second level, in small letters.
- RustyImpress: typing in a PowerPoint text box with an equation changed only the picture it keeps for other programs, and PowerPoint did not
  see it. The box can be moved, but not written in.
- ODG and ODP: shapes with a graphic style that has no parent and does not say whether it has a fill or a line are painted with both, as in
  LibreOffice. They were not seen.
- ODG and ODP: the length of a dimension line has a space before its unit in LibreOffice.
- RustyImpress: a font inside a presentation that says that it may not be embedded no longer goes into another one with the slides that are
  copied or inserted. It is said.

## [0.6.1-alpha] - 2026-12-23

### Fixed first
- **RustyWriter closed when adding a comment with the cursor before a word that begins with an accented letter** (Índice, Ñu), or with a
  letter of another alphabet, and nothing selected. It happened in every version until now.
- **RustyWriter: updating an index that is in a content control with other paragraphs before it** could take away the text just before the
  index. Only the last of them may be its title. And F9 no longer takes away the title of an alphabetical index.
- **RustyCalc: a row copied whole and pasted over another came out repeated to the end of the row** if the sheet used 1, 2, 4, 8… columns.
  It happened in every version until now. It goes once, and nothing is left of what the row had, also when it was longer.
- **RustyCalc: notes and links go with their row when sorting**, and away with the repeated rows that are removed. They stayed in the cell
  where they were, next to other data.
- **The recovery copy could be late, and the program woke up every two seconds for as long as the window was open**, if the time to make it
  came while something was being typed, or a menu or a question was open. The copy is made as soon as the typing stops, and then the
  program is still.
- **RustyWriter: a text box, a picture, an equation or a note put beside a list or date of a form went inside it** and spoiled it. Now it goes
  next to it, and text can be typed before one that starts its paragraph. Lists and dates say what to do: "Choose an option", "Choose a date".
- **Changing the chapters of a signed master document took away its signatures without saying so.** It asks first.
- **RustyImpress: cutting a whole paragraph changed the level and the look of the next one**, and pasting it back before another did too.
- **After 500 changes in RustyImpress and RustyDraw, what was one change was undone in several steps.** In RustyWriter, a change that failed
  halfway could stay half made if it was made of more than 500.

### In every app
- **Versions of a document** (File > Versions…) in OpenDocument files, as in LibreOffice: one is saved with a comment, opened as a new document
  or deleted. **Those a file brings are kept when it is saved**; until now they were lost.
- **The accessibility check is in RustyCalc, RustyImpress and RustyDraw too**, in the Tools menu and before exporting PDF/UA: pictures and charts
  without alternative text, merged cells, low contrast, links that only show their address, slides without a title and texts read in another
  order than they are seen. Each can be gone to and put right. The alternative text of a chart of a sheet is also in its menu.
- **Image maps** (Format > Image Map…, in RustyWriter, RustyImpress and RustyDraw): areas of a picture, drawn over it as rectangles, circles or
  polygons, that lead to a web page, an email, a bookmark or a slide. They work in the text, in the slide show, in PDF and in HTML, and go to
  LibreOffice and back; in the formats of Office only this suite sees them.
- **Signature lines** in RustyWriter and RustyCalc (Insert > Signature Line…), with the name, the job title, the email and the instructions of
  who has to sign, as Word, Excel and LibreOffice have them. Those of their files are seen, changed (double click) and kept, also between formats.
  One that is pasted has a number of its own, and changing one keeps the signing program it was made for.
- **A long day with a document open costs the same at the end as at the beginning**: typing in RustyWriter no longer reads again all the
  comments, styles and lists with each letter, saving a presentation where hundreds of pictures were put takes much less, a picture put in a
  document, sheet or slide takes half the memory, and what can be undone has a limit by its size too.
- **Text from right to left in dialogs, comments and speaker notes** is typed, chosen and clicked where it is seen, as in the page. The arrows
  and Home and End go by rows in the notes of a slide, and a double click selects a word there. Hebrew is no longer marked as misspelt.
- With a menu or the list of a field open, a shortcut with Ctrl did nothing. It closes it and does what it says.
- Fontwork: a circle was an oval; the gallery shows the text being typed, and the arrows choose the style from it.
- A document with macros says that they are kept when it is saved in its format, also in presentations, and a protected section, where to
  take its protection away.
- E-mail drafts: "Surname, Name <address>" is taken without quotes too, as Outlook copies it.
- New labels and business cards are with the other new documents of the File menu, also in RustyCalc, RustyImpress and RustyDraw.

### RustyWriter
- **Master documents are made and changed** (File > Create a Master Document…): the text is cut into chapters at its headings, each in
  its own file, and the chapters of a master, also of those from LibreOffice, are put in another order, added, taken out and opened.
- **Protected sections with a password** (Insert > Named Sections…), as in LibreOffice: it is asked for before the section is changed, and the
  passwords that an ODT brings, which were lost, are kept. Word has no place for it: in a DOCX only this suite asks for it, and it is said.
- Over a picture, a shape or a chart the mouse is an arrow, and over the handles of the chosen one it says how they stretch.
- **The headings of a document of LibreOffice came out as list items** in HTML, text, Markdown and the text of an e-mail, and in an EPUB each
  numbered one was number 1. They are headings, with their number.
- **The title of an alphabetical index is before its field**, not inside, where Word takes it away when it updates it; also in the index
  of an ODT, whose title was not known to be one. Accepting its dialog again no longer changes the title or the letters it had.
- Tables could be put one inside another until the last one was not seen and nothing could be typed. It is said before.
- The list of styles was empty in a document just opened until something was typed, and undoing the loading of styles from another file left
  them in the list.
- ODT: an envelope had an empty page after it when it was opened again, and saving says it when a change of format tracked inside deleted text
  is not kept, for which ODF has no place.

### RustyCalc
- **Inserting and removing rows and columns in a big sheet takes half the time**, and renaming one a third less, with a third less memory:
  the rows of the file are written only when it is saved. The first saving after that takes about a fifth more.
- **Formatting whole rows or the whole sheet made a thousand empty cells for each row** when the rows or the columns already had a format,
  and giving a height to all the rows of a sheet with something near its last row wrote a million of them. Only what is needed is written.
- **Saving a big sheet many times while working took more and more memory**: what is kept to undo has a limit that counts the copies of the
  sheet too. And formatting whole columns many times no longer makes each change and each saving slower.
- Empty cells of a column or a row with a format are pasted with it, as they are seen.
- **Sorting by the background or the letters of the cells**, each key with its colour first or last, and **a sorted copy in another place**
  that leaves the data as they were.
- **Insert > Fontwork**, as in the other applications. The WordArt of a workbook is seen bent and with the paint of its letters, instead of
  flat, and it goes to ODS and comes back.
- **Links go with the cells that are pasted**, also to another sheet, transposed, cut, dragged with Ctrl, and in the copies of the filters and
  of sorting. A cell pasted over a link takes it away. Only values, formats or formulas bring none.
- **A protected sheet follows what it allows**: sorting asks for its permission and for cells that are not locked, as Excel does, and so do
  pivot tables and scenarios, that did not ask; links, notes, pictures and charts can be changed if it lets them.
- **Text to Columns leaves what is in quotes in a single column**, with its commas, as LibreOffice and Excel do.
- **In a workbook with manual calculation, F9 did nothing after opening it** if its results were out of date.
- **Copying a filtered list takes the notes of the rows that are seen**, that were left out, and the copy of a filter over merged cells, that
  hid a part of it, asks for another place.
- With frozen rows or columns, a chart, a shape or a control that the scroll had left under them still took the clicks there.
- Saving an ODS as XLSX says it when the password of a sheet or of the workbook is of a kind that Excel does not understand.
- The wheel stopped at the end of the data, and in a new sheet it did nothing. It goes as far as the sheet does.
- What is pasted with the cell scrolled out of sight is brought into view, pictures too, and in a sheet seen from afar a double click in the
  middle of a cell edits it instead of jumping to the end of the data.
- The actions of a pivot table, its charts and its timelines are in the menus, next to the slicers. A timeline said "All Periods" when the
  table was filtered by another program: it says the period, or that there are several.
- Pasting many cells that bring conditional formats or validation takes about half as long.
- ODS: a group of rows or columns inside a folded one is no longer folded too when saving.
- Adding a sheet, a list or a number format to a file that already uses the highest number there is gave it a wrong one.

### RustyImpress and RustyDraw
- **Sections fold**, with the triangle of their heading, and a heading dragged takes its slides elsewhere. The slide sorter shows them too.
- **Colours of a picture replaced** (Format > Replace Colours…), up to four at once, taken from the picture with a click, each with its
  tolerance, by another colour or by nothing, seeing how it is left.
- **Printing or exporting the pages with notes cut the long ones** at the foot of the page. They go on in the next pages.
- **Right to left in slides:** justified text is justified, a line that starts with a bracket or a percentage has it on the right side, and the
  number of an item has its full stop on the left.

## [0.6.0-alpha] - 2026-12-23

Never released: its tag was put on the code of 0.5.2 by mistake. All of this came out in 0.6.1.

### Fixed first
- **RustyWriter: in 0.5.2, the first click after scrolling a document just opened went back to its first page**, with the cursor somewhere
  else. The click is where it was made now.
- **ODT: opening a file from LibreOffice lost, without a word, the tables, lists and sections deleted with tracked changes.** They are read,
  and saved back as they were. A note, a comment, a bookmark and the formatting of deleted text are deleted with it and come back with it.
- **DOCX: LibreOffice showed the text of a footnote in another one** when the later of the two had been added or pasted before it. Each
  one was right here and in Word.
- **ODS: a filter with conditions of several columns joined by OR, or with more than two on a column, hid other rows** or lost part of
  them when opened, and was saved like that.
- **ODS: a formula that cited a deleted cell of another sheet was saved without the formula**, only with its error. It is kept now.
- **RustyCalc: copying a filtered list with its total gave `#REF!` in the total** when many rows were hidden. The same with several ranges
  copied at once, and Paste Special > Link linked to rows that were not the copied ones.
- **RustyCalc: undoing a sort beside an array formula could leave a cell twice**, and the file would be saved like that.
- **RustyCalc: a filter could be put in a sheet over a table that has its own**, and Excel would not open the file.
- **ODT: rejecting in LibreOffice something inserted that had a note or a table left them there.** And an index deleted whole left empty
  paragraphs when it was accepted, and lost its styles when it was rejected.
- **ODT: centring a paragraph with other tracked changes brought its deleted text back in LibreOffice**, and a picture saved here was a
  drawing there, without caption or crop.
- **Signing a PDF form that was filled in here no longer warns of drawings of others**, when all its fields are seen as what they say.
  With any doubt (another program's drawing, a script, a text that does not fit) it still does.
- **ODS: a damaged filter with thousands of conditions took up to twenty seconds to open or save.** Now it is an instant, and one that has more branches than what is kept says so, where some of its conditions were left out without a word.
- An ODP or ODS made to hang the program with charts of thousands of ranges is opened at once.
- Broken files that repeat a cell, or with an array that has no result, can be saved after changing them, and a sheet whose name has
  characters that are not allowed can be copied: RustyCalc hung.

### In every app
- **While a file is edited, LibreOffice and RustyOffice in another computer say that it is open and by whom**, with the same
  file beside it that LibreOffice leaves. Only looking at it leaves nothing.
- **A chart can be saved as a picture**, from its menu, and in RustyCalc, RustyImpress and RustyDraw a picture as it was put in.
- An object of a sheet or of a slide (a text, a table…) is pasted in a document, a slide or a sheet as an object, that opens with a
  double click, and not as a picture.
- **A picture with a transparent colour, set in Office, is seen without that colour**, in the three programs, in PDF and when saved as
  ODF.
- **What is being written in a dialog when the program ends badly is not lost** (a comment, a note, a long formula, an equation, a form):
  it goes with the recovery copy, and is shown when it is recovered, to be copied. Closing asks before throwing it away. In very
  large workbooks the cell being typed is recovered this way too.
- **When the recovery copies cannot be written** (a full disk, a folder without permission) it is told, instead of nothing.
- **A file that was opened and then deleted, renamed or taken away can be edited and saved elsewhere** also on Windows and when it was
  in a memory stick or another disk that can be taken out, which is not kept busy: what is kept is a copy.
- What a format does not keep is asked about before writing the file, also when it is added later, once for each thing.
- **The emoji panel, dictation, the touch keyboard and programs that expand abbreviations write in the document** on Windows and macOS.
  They wrote nothing. On Windows, neither did the same accent pressed twice (`´´`, `^^`).
- **Windows: windows have the icon of their application** in the title bar, the taskbar and Alt+Tab.
- **Windows and macOS: a new window fits on the screen**: on a laptop at 150 %, its bottom was under the taskbar.
- **Shortcuts work with Greek, Cyrillic, Arabic and Hebrew keyboards**: Ctrl+S did nothing with them.
- **The donation notice is in the language of the interface**, and in RustyWriter the ruler no longer covers it.
- The lighter and darker versions of the colours of a theme are those of Office: those of tables and outlines were too pale or too dark.

### RustyWriter
- **RustyWriter shows a Word document with the fonts it carries inside**, also in PDF and on paper, as RustyImpress did. For a font
  that is neither there nor installed, it uses the one the document names in its place, or the usual one of its kind (with serifs,
  without them, of fixed width). The fonts inside go from DOCX to ODT and back, if they allow it.
- **RustyWriter turns pictures and shapes with the mouse**, by the handle over them (Shift, in steps of 15 degrees). What is turned is
  chosen, moved and sized by where it is seen, with a frame that is turned like it.
- **RustyWriter: the everyday keys leave the same as in other word processors.** The same gestures were done here and in LibreOffice,
  and what was different without a reason is now the same:
  - What Find selects in a text just opened stays selected when the box is closed; before, the cursor went to the start.
  - A selection that goes into a table, or comes out of it, takes the whole table: it is seen, copied, deleted and formatted
    with the text. Before, deleting only emptied some cells, and copying gave nothing.
  - Page numbers, dates and the other fields are deleted, replaced, copied and formatted with the text around them, and with
    Backspace.
  - Pasting whole lines no longer changes the format of the paragraph that follows, and a whole heading or item pasted on an empty
    line is still one.
  - The buttons for bold, italic, underline and lists turn on for all of a mixed selection, instead of turning it off.
  - Backspace at the start of an item takes its number and leaves the text where it is; then the indent, and then joins it.
  - Tab over several items changes their level, and before a heading made in LibreOffice it writes a tab.
  - A picture or a box that floats is no longer in the way of the arrows, Backspace, Delete and Enter, and the keys stay in the
    text of a box instead of going to the one behind.
  - Down goes from the last line of a column to the top of the next, and Shift with Up or Down on the first or last line selects the
    rest of it.
  - Copied text takes its comments along, with their answers, and part of a table of contents copied with the text around it keeps
    its styles and spaces.
  - Comments and bookmarks go with their text when it is deleted, and come along when it is cut and pasted.
- **With the changes tracked, what is pasted is marked as inserted and a change of format is recorded too**, and the cursor goes past
  what Delete strikes out: what is typed over a selection comes after it.
- **With the changes tracked, accepting them all leaves what the same edits leave untracked, and rejecting them all what there was**: a
  deleted table goes with its rows, the comments of what is struck out stay with it, and pasting, styles and Clear Formatting
  record how it was.
- **An RTF goes on being an RTF**: Ctrl+S writes the file that was opened, instead of always offering a DOCX. If something in it is
  not kept (custom properties, framed paragraphs, objects inside…), it says what before writing over it. Once it has been saved by
  hand, automatic saving saves it too, while it loses nothing new.
- **Words around the number of the notes, as in “Note 1:” or “1º”, are seen and kept** in ODT, and can be set where the signs were.
- Deleting a comment takes with it what Word says of it in other parts of the file, and its author if nothing else is theirs.
- **ODT: rows of a table inserted or deleted with tracked changes are read and saved as such**, and so is a page number.
- **ODT: the entries of an index made by LibreOffice** are no longer blue and underlined there after saving the file.
- What a shape asks for around it in a line of text, as for its shadow, is kept free, as LibreOffice does, and it is saved in ODT; so is the
  empty part of the box of a group.
- After inserting a caption the cursor is at its end: what was typed went before its label.
- A DOCX of some programs, with its last section in the last paragraph, can be saved as ODT: it was refused.
- An RTF of Word or LibreOffice saved as RTF had one more style each time, and the properties changed in one were not saved.
- The text that LibreOffice writes in the shapes of an RTF is read.

### RustyCalc
- **RustyCalc: the Standard Filter has up to eight conditions, on any of the columns, joined by AND and OR**, and can copy the rows
  to another place, without the repeated ones. It was of a single column. It works in tables too, and is read from ODS and saved
  in it as in LibreOffice. Excel has no words for conditions of several columns joined by OR: in XLSX it sees the same rows, and the
  conditions are kept for RustyCalc, which says so.
- **Inserting and removing rows and columns in big sheets is three to four times faster**, and renaming, moving and copying a sheet,
  five to eight, also with filters, tables, conditional formats, notes and charts.
- **RustyCalc: sorting a big sheet that comes from a file takes a sixth of the time** when it has formulas, and less than half when it
  does not. So does removing its repeated rows.
- **RustyCalc shows pivot tables with their style**, the 84 of Excel, on screen, on paper and in PDF: headers, groups, subtotals,
  totals, filters and stripes. In ODS other programs see it as the format of the cells.
- **RustyCalc: merging cells, or copying a sheet to another position, is undone at once.** It took two times.
- **RustyCalc: Replace goes into the formulas too**, and says in how many. It only changed what was written as a value unless asked for.
- RustyCalc: a sum over several sheets (`Jan:Dec!A1:A9`) is computed again when rows or columns come or go in one of them.
- **In a protected sheet, the ranges that Excel lets anyone edit can be written in**, as the box to search in some workbooks. Those
  with a password, or only for some users, stay closed.
- **Conditional formats and validations go with the cells** that are copied, filled, painted with the brush or put in after the last
  one. In the same sheet the rule takes in the new cells, instead of one more rule for each paste.
- **The fill handle goes on with more**: «Invoice 7» and «Invoice 8» with «Invoice 9» (it repeated them), «1.º» with «2.º», the first of
  January and of February with the first of March (it counted 31 days), «Jan-26» with «Feb-26» and 10:00 with 11:00.
- **The columns of an Excel workbook are as wide on paper as Excel prints them**, by the digits of its font: 5 to 7 % more than on
  screen with the usual ones. Pages end in the same column, and fitting to pages gives the same scale. A sheet with settings for its
  pages that do not say the paper is Letter, as in Excel.
- Enter pastes what is marked as copied, as in the other programs.
- **ODS from LibreOffice: a formula without a format of its own is seen as there**, with the money, percentage or date of the cells it reads.
- Formulas whose range grows or shrinks with the rows or columns that are inserted or removed, or that lose a cell, show their new
  result even if what came or went was blank: `INDEX`, or a sum with a cell that no longer exists, kept the old one.
- A cell without a format in a column or a row that has one stays without it, and such a sheet can be saved after sorting it.
- `SUMPRODUCT`, `INDEX`, `VLOOKUP`, `COUNTIF` and the like over several sheets (`Jan:Dec!A1:A9`) are an error, as in LibreOffice.
- Printing the whole workbook says that each sheet has its own scale instead of showing that of the first one.
- A workbook with characters that XML does not allow (U+FFFE and U+FFFF, of a damaged CSV) is saved as an ODS that other programs open.
- `--convert` and `--pdf` of a CSV that leaves doubts (its separator, its encoding) read it as it seems to be, and no longer crash.

### RustyImpress and RustyDraw
- **RustyImpress has sections** (Slide > Section, and the right button in the panel of slides): stretches of slides with a name, over the
  first slide of each. They are chosen, renamed, moved and deleted with their slides, and come from and go to PPTX and ODP, those of
  LibreOffice included.
- **Adding, moving or deleting slides keeps the sections of a PPTX right.** The list was left as it came, with slides that were gone and
  without the new ones.
- **RustyDraw and RustyImpress: the everyday gestures with shapes leave the same as in LibreOffice Draw.** Over 350 of them were done
  in both, and what was different without a reason is now the same:
  - A shape is chosen by what it draws. A click inside one without fill, or by the empty corner of an oval, takes what is seen there
    and not the shape; Alt+click takes the one behind.
  - A second click only starts writing on the letters. Elsewhere the shape stays chosen, for the arrows and Delete.
  - The arrows move 1 mm, with Shift 10 mm, with Alt one pixel of the screen (Ctrl, one point). It was 2.5 mm, and Shift did nothing.
  - Turned shapes grow along their own sides with the opposite one still, and align and distribute by the room they take up.
  - Shift on the handle of a side keeps the proportions, and a side taken past the opposite one mirrors the shape.
  - Shift+drag moves a chosen shape straight (it was left out instead), and a frame drawn with Shift adds to what is chosen.
  - Several shapes are mirrored and turned as one, and a turned shape leans to the other side in the mirror.
  - One place forward or back goes past the next shape that covers it, not past one that is somewhere else.
  - A text box left empty goes away without a step to undo, and dragging the first side of a polygon or a polyline draws it.
- **Slides made with PowerPoint's Designer are seen with their background**: the shape it puts over the whole slide, filled with the
  background, was painted with the colour of its style. The same when saving them as ODP.
- **RustyImpress: tables with one of the styles PowerPoint brings are seen with it.** The file only says which one it is, and all but a
  few were seen without colours or lines. Also in PDF, and when saved as ODP.
- **RustyImpress: in PowerPoint files, text in a font that is not installed takes the height it has there**, not that of the font shown in
  its place, often taller: it fills its boxes as it did, and they no longer grow when typing in them.
- **RustyImpress: text copied inside a slide keeps its format when pasted**: letters, levels, bullets and links. Ctrl+Shift+V pastes only
  the text.
- **RustyImpress: the frame of a table is as tall as its rows** when the file says something else, as those of LibreOffice do. Moving
  such a table, or one with rows taller than they say, also made its rows taller.
- **RustyImpress: the gradient of a mirrored shape is mirrored with it**, and one that does not turn with its shape stays still. Slides made
  with PowerPoint's Designer showed marked edges. In ODP, gradients of turned or mirrored shapes go and come back as they are seen.
- RustyImpress: wide shadows fade little by little, without steps; text fitted by PowerPoint only with less space between lines has it;
  text that does not fit in its box goes out by the side opposite to where it is anchored; and links have the colour of the theme for
  them, as in PowerPoint, unless they are given another one.
- RustyImpress: the number and the date of a slide keep the words written beside them ("Page 3") when saved as ODP, and an empty place for
  the number no longer shows one there.
- **RustyImpress: Tab at the start of a paragraph moves it in** also in shapes and in texts without bullets, where nothing was seen.
- **ODG and ODP: LibreOffice's own shapes** (its arrows, callouts and others) are saved as they were, with their handles. They came
  out as polygons.
- **ODG and ODP: text boxes that grow with their text no longer move aside in LibreOffice** when it does not have the font.
- ODP: the rows of a table fill its frame when it is taller than them, as in LibreOffice.
- Going between PPTX and ODP, the fonts inside whose owner does not let them be embedded stay behind, and a note says so; also when
  they are damaged, or compressed as PowerPoint does.

### PDF, HTML and other formats
- **Text saved as HTML or plain text has what is written in shapes and text boxes, and the equations.** HTML has the pictures inside
  (up to 10 MB each and 32 MB in all; from there on, and in plain text, their description), and pages that come with pictures inside
  are opened with them and keep them all. After saving, a note says what is left out. EPUB has the text of grouped shapes too.
- **PDF opened to correct it:** the text of an item of a list stays at its distance from the bullet and its lines are one text; justified
  paragraphs end at their margin, not 2 mm past it; and a click on the figures of a table takes them and not the line under them.
- In PDF import, superscripts and the marks of the notes stay at their height, justified paragraphs end where they did, and small
  letters at the side of a title are a text of their own.
- PDF: a font of which only spaces are used no longer makes some readers complain.
- PDF: gradients that fade out have no dots or lines across them.
- HTML pages with a tag of more than a million letters are no longer read as text from there on.
- The line of a shape of a DOCX or an XLSX that takes its width from the theme is as thick as in Office, and not always the thinnest.

## [0.5.2-alpha] - 2026-12-23

### Fixed
- **RustyCalc: a name given to a table, to one of its columns or to another name is computed well.** `SUM(Prices)`, with `Prices` being
  `Table1[Price]`, gave the value of one row and not the sum when it was computed again, without any warning, in all the versions
  until now. In workbooks with such names that were changed here, Ctrl+Shift+F9 computes everything again; then save them. That
  could not be done until now, nor saving what F9 computes in a workbook computed by hand: it said that nothing had changed. Names of a
  list of values (`{1,2,3}`) or of an operation with a range are computed too.
- **What is deleted here is no longer inside the saved file**: the texts of cells and sheets, and the pictures, charts, objects, notes,
  comments and headers taken out of a document stayed in it, out of sight, where whoever received it could find them. Undo still
  brings them back after saving. What an earlier version left in a file stays there, as does a tracked deletion until it is
  accepted. A PDF
  has only what is seen.
- **A workbook made by LibreOffice, saved as XLSX with another sheet in front, was damaged** by 0.5.0 and 0.5.1: LibreOffice showed
  that sheet empty, although nothing was lost. Opening one of those says so, and saving it repairs it.
- **RustyWriter: selecting everything in a document with a header, a footer or notes selects its text**, or that
  of the note, header or text box the cursor is in, and it can be deleted and replaced. Until now nothing was
  deleted, and what was typed went to the end. Copying a selection of several pages as plain text no longer brings
  their headers and footers, and a table that is whole inside a selection is deleted with it.
- A column hidden in an XLSX that LibreOffice saved stays hidden: it was shown again.
- An RTF or an old Office file that was opened is no longer written over, or tried to, by automatic saving.
- A text or a page with something that its format does not keep, such as a picture, no longer saves itself without it: there is a
  recovery copy, and it is saved when it is asked for.
- **A new document saved as text, Markdown, web page, RTF or CSV is that file from then on**: it was left as a copy, and each save
  asked again where. If the format does not keep all of it, it is said before. Numbers go in a CSV with all their
  decimals, also those that are not seen.
- **Word no longer opens new documents in compatibility mode**: blank ones, those of the built-in templates and what is converted from
  RTF, HTML, Markdown and plain text say that they are of the Word of now, as those converted from ODT already did. A DOC says the
  version it was made for. Justified lines may shrink their spaces a little in the new ones, as in Word and LibreOffice; documents
  already saved keep their lines and pages.
- **The coloured tables of new DOCX documents keep their colours when LibreOffice saves them**: they carry their theme.
- A PPT with speaker notes gives a PPTX with the master of the notes, that PowerPoint asks for.
- When another program has changed the file, Enter no longer saves over it: the first answer is Save As.
- A new document recovered after a crash keeps its name, instead of "Workbook 1 1". Choosing "Formula" in a new conditional
  formatting rule goes to its field, and a file that is opened again while it is open goes up in the recent ones.
- Shapes pasted from a damaged copy no longer leave a slide that names pictures it does not have.
- A damaged workbook that calls many sheets to the same large pivot table reads it once: 29 KB took seconds to open and to save.
- Two documents with the same name sent at once to other windows (an outline as slides, or back) no longer take each other away.
- A slide show with thousands of effects at once no longer hangs.
- Empty files (0 bytes) of the old formats open as new documents, and the others say that they are empty.
- Clicking outside the dialog to open a CSV no longer closes it without opening anything.

### In every app
- **A save that fails is asked about**, with the reason and the way out (another place, or trying again): it was only a line in the bar.
  Both go on with the password that was chosen, and trying again looks first at whether somebody else has saved the file.
- A file that LibreOffice has open is told on opening it, with who has it, and asked about before saving over it, also when it is
  another one chosen in Save As. It is not saved on its own meanwhile, and says so. A read-only file is told on opening it too.
- **A file that is deleted or renamed while it is seen can still be edited and saved** (Linux and macOS), such as the
  attachments that a mail program removes, also with a password. What is on a disk that can be taken out is not kept open, so that
  it can be ejected.
- **Embedded objects** are kept in ODT, ODP and ODG too, and from one format to another. Opening a document does not wait for the
  pictures of the objects of LibreOffice: each one is drawn when it is seen, and the original is kept. An object copied in a text is
  pasted as an object in another text or a slide.
- **Every dialog fits in a window of 420 pixels**: tabs, fields and buttons go on in another line, and long paths in messages too.
- **New documents, sheets and drawings are on Letter paper where the country uses it**: United States, Canada, Mexico, Colombia...
  It is the country of the regional settings, or that of the system if none is chosen. So are sheets that say no paper, notes and
  handouts.
- Dialogs show decimals with the sign of the regional settings, and take both; lengths are in inches for the United States unless
  another unit is chosen.
- Turned and stacked text is drawn with its underline and its strike, and accounting formats with their strike. Double borders
  written by LibreOffice are double here, and ours are no longer thin when it saves them as XLSX.
- Straight lines of dashes and dots are drawn as such, on screen and in the PDF: all of them looked like plain dashes.
- The sharp corners of triangles, stars and other shapes with a thick outline end in a point instead of cut, on the screen as in
  PDF, up to the limit that the file gives. DOCX shapes with round or bevelled corners have them.
- The program is 1 MB smaller.

### RustyWriter
- **A text just opened has its cursor at the start**: the bar says its style, font and size, and the arrows, Shift and the arrows, Page
  Down or Ctrl+End work from the first key. After scrolling away, the arrows go on from the first line in sight, and what is typed
  goes to the start, with the view. Opening takes the same: the editor is still made on that key. A document that can only be read
  goes on scrolling with them.
- **RustyWriter draws the pictures that are turned or mirrored** that way, with their border: until now it was only in the file. They
  and the turned shapes take in the line, and leave free in the text, the place they are seen in, and a click on them finds them. The
  space around that Word reads follows when their size changes. A group with something turned stays at its height from an ODT.
- Pictures and text boxes inside a line keep their height over it, up or down, also in DOCX and when saved.
- In a text saved by LibreOffice, a date that also is in the header keeps its format, and the line numbers are seen.
- The footer of our ODT files is at its height in LibreOffice, sparklines past the last value are printed, and a chart without a
  background keeps its frame.
- **The page format of RustyWriter is grouped by paper, margins, header and footer, and binding**, with a small picture of the page
  that follows what is typed. The dialogs that kept the old look (links, comments, bookmarks, pivot tables, subtotals, CSV, goal
  seek, equations...) are now like the rest.
- **Outline, shadow, relief and width of the letters** are shown on screen and in PDF, and can be chosen in the Character dialog.
- Footnotes: length, thickness, colour and place of the line above them, or none, and signs before and after their number.
- Paragraph borders: the gap to the text on each side, a line between paragraphs of the same box, and a shadow.
- Sort by up to eight columns, or parts of the paragraphs separated by tabs, semicolons, commas or spaces, with a heading. What would
  break a field, a comment or a bookmark is not sorted, and says so.
- Find similar words (Alt+P in the find bar, in every app), with a letter or two that are not the same.
- The number of a list can have a font of its own; pictures have a name; links of the pictures in headers, footers and cells can be opened.

### RustyCalc
- **RustyCalc: cells can be cut and pasted on another sheet with whatever uses them**: the formulas that cite them, the names, charts,
  merged cells, notes and validations follow. It was refused before.
- **RustyCalc can have objects inside too**: Insert > Object puts a text, a presentation, a drawing or another sheet over the cells,
  new or from a file, and they are kept in XLSX and ODS. Copied cells or a table are pasted in a text, a slide or a sheet as an
  embedded sheet (Edit > Paste as Embedded Sheet).
- A row or column put inside of what a VLOOKUP, INDEX or MATCH reads recalculates it at once.
- What is typed in a cell as `+A1*2`, `-B3+4` or `+sum(A1:A3)` is a formula; `25:00` is a time of more than a day, `1e3` a number and
  `0 1/2` or `3 1/4` a fraction.
- The first word typed in a cell is no longer given a capital letter: «kg» stays as it is.
- The sum of several dates, or of dates and amounts, is seen as a number and not as a date.
- **Removing a sheet takes away from the XLSX what only it had**: its notes, drawings, pictures and embedded objects stayed in the
  file, and a new sheet could get those of the old one. Undoing brings everything back.
- The space between the text and the border of a cell of Calc, where it is wide, is kept as an indent.
- Text to Columns begins with the separator that the texts have.
- Format Cells: more currencies, the least digits of the whole part (`00123`), the codes the workbook already uses, all the line
  styles of Excel for the borders (hairline, dash and dot, slanted…), and double and accounting underlines. Before, those lines
  were drawn as the nearest one, and an accounting format lost its underline.
- Find: only in the selected cells (Alt+X; by itself when several are selected), whole cells and in the formulas instead of their
  results (the `…` button of the bar).
- Standard filter: "is empty" and "is not empty".
- Sheet printing: the comments of the cells can be printed after each sheet, as files of Excel and LibreOffice ask for.
- Pivot tables: a double click on a value copies the rows it comes from to a new sheet.

### Charts in every app
- Colours of the background and the border of a chart and of its data (Elements > More options). Those a file had are drawn: it
  was always white. Any series can be left out of the legend; what a file leaves out is not shown either.

### RustyImpress and RustyDraw
- **RustyImpress: after an effect, the object can be dimmed with a colour, hidden, or hidden on the next click**, kept in PPTX and
  ODP.
- **The slide show settings choose the screen of the show and whether the presenter console appears**, for this computer.
- **Duplicate (Shift+F3) can make each copy larger or smaller, and go from one colour to another**; Position and Size can count
  from any corner, side or the centre, and turn the object around them.
- **Header and Footer has a page for the printed notes and handouts**: header, footer, date (fixed or today's, in any format) and
  page number. Handouts now show them too, and those of LibreOffice's ODP files are read and saved as it does.
- **Position and Size sets the middle leg of a connector**, or its distance from the shapes, with a number.
- Changing the notes master (the size, the letters or one text) no longer takes the format off its header and footer.

### PDF, HTML and other formats
- **PDF files keep the transitions and timings of the slides**, for viewers with a full-screen mode.
- **HTML, plain text and the messages of a mail merge show the automatic dates and the other fields**, that were left out, and the marks
  of the notes. In HTML, lists inside of others keep their level, one that goes on after a paragraph does not start again at 1, and
  capitals and small capitals are seen.
- **The cells of a table in a PDF open in RustyDraw as texts of their own**, instead of one with its letters spread out. The number of
  a heading stays with it.
- In PDF import, a picture of 16 bits with a colour that is not painted is transparent there.

## [0.5.1-alpha] - 2026-12-23

### Fixed
- **RustyWriter shows the comments made with nothing selected**, as LibreOffice leaves them: they were kept in the file but not seen.
- **LibreOffice calculates the table formulas of our ODT files, and renumbers their captions**: it showed the totals as a wrong
  expression, and the captions kept their numbers when one was added or removed. To repair a document, open it in this version, change something and save it. The plain text is also
  its default style, and not one more.
- **Sheets saved by LibreOffice keep the format `0.00`**, the most usual one for decimals: 1234.567 was seen as 1234.567 and not as
  1234.57, and lost the format when saved from here. A sheet already saved so has to be given its format again.
- The automatic date of a DOCX or RTF of LibreOffice was seen as `23\/12\/2026`.
- **A comment in a header, a footer or a note, or text with a note pasted in one of them**, left a DOCX that other programs do not
  open. Comments go only in the text now, and what is pasted there comes without the note. A document saved so is said on opening
  it, and saving it repairs it: the comments of a header go to the start of the text, and of a note that is nowhere else its words
  stay in the header. The same with an ODT that has notes in frames or comments in headers, when it is saved as DOCX; as ODT it
  keeps them.
- **ODT keeps the paragraph breaks deleted or inserted with tracking**: opening and saving was enough to lose them, and when the
  change was rejected the paragraphs came back joined in one. Each keeps its style, also when LibreOffice rejects the change.
- **A sheet keeps its paper whatever its size**: A6, B5, envelopes or 10 × 15 cm were taken for A4 when exported or saved.
- **Typing in the header of a long document no longer jumps to another page.**
- In RustyWriter: accepting or rejecting "this change" away from one goes to the next, instead of deciding on it unseen; F9 no
  longer moves the page numbers of an index made by LibreOffice; a new footnote looks like those the document has; the first header
  of a document of LibreOffice is not at the edge of the paper; going to the beginning shows the top of the page; and in German,
  Italian and Polish the text after "Sehr geehrte Frau Müller," stays in lower case.
- The headings of our ODT files are the "Heading 1" of LibreOffice, also when they come from Word in another language.
- **LibreOffice shows what we save as it is here**: numbered lists that begin again in RTF; the letters of new boxes of text in PPTX, of
  shapes in sheets and of new charts; turned shapes in XLSX and ODS; dates, times and vertical text in ODP; and the lines of
  justified text in ODT. The `_x000D_` of Excel is not seen in ODS, and scenarios are not printed.
- Charts with numbers close to the largest there is no longer close the program.
- The sides of a table no longer stick out a pixel below its last line.
- With several sheets grouped, the one in view stands out; the arrows of a list start at the choice there is.
- Text copied with a note takes its note along: before, both marks led to the same one. Pictures, shapes and form controls that are
  copied have a number of their own.

### In every app
- **Embedded objects**: a sheet, a text, a presentation or a drawing inside a text or a slide opens with a double click in its own
  program, and saving it there puts it back in the document, with its picture drawn again; it can be undone. Insert > Object makes a
  new one or takes it from a file. What is of other programs is never run: RustyOffice says what it is and saves a copy of it.
- **The built-in templates are in the twelve languages** and not only in Spanish. Paper, currency, dates and the sales tax are those
  of the regional setting; the Spanish income tax withholding is only on invoices made in Spain.
- Four more topics in the user guide: a caption for a picture, text into a table, a spreadsheet inside a text or a slide, and moving
  several objects of a sheet together. The dialogs with lists fit in narrower windows.
- New shapes, pictures, charts, tables, layouts and sheets get their name in the language of the interface, and so do the messages
  and lists that were still in Spanish.

### RustyWriter
- **Modify Style has everything** that the Paragraph and Character dialogs have: underlines, borders, tab stops, text flow, outline
  level and the rest, and not only fourteen fields.
- **Find and Replace** looks only in the selection (Alt+X; by itself when several paragraphs are selected) and can ignore accents
  (Alt+Q, in every app). **Select All** in the list of results selects them in the text or in the sheet, to format or delete them at once.
- Captions with a label of one's own, 1, a, A, i or I, any separator, and the number of the chapter («Figure 2-1»), starting again in
  each chapter; the next one is written as the last. Those of Word and LibreOffice are now renumbered too, and keep it in ODT.
- Table properties: several heading rows, width as a percentage, whole table on one page and table with the next paragraph. Tables
  that Word or LibreOffice keep together are now also laid out together.
- Next and previous comment, in Edit > Comments.
- **Facing pages**: inside and outside margins that swap on even pages, and a gutter for the binding, in the page dialog and on the
  rulers. Those of Word and LibreOffice files are now laid out and kept.
- Pictures and shapes: a link of their own (right-click > Hyperlink…) and the space to the text on each of the four sides.
- AutoCorrect: which quotes to use, abbreviations that do not end a sentence and words that keep their two capitals.
- Character: the language of the text. Custom list: bold, italics, colour and alignment of the number, and a tab, a space or nothing
  after it.
- Text to table with semicolons, commas or any other separator, and a heading row; table to text with a separator, or with a
  paragraph for each cell.
- No capital after the abbreviations of each language («usw.», «ecc.», «dpto.»), «EE. UU.» or, in German, Polish and Basque, an
  ordinal («am 3. Mai»); and «nº» is not underlined as a mistake. MHz, GWh, IPv6 or USt keep their capitals.

### Files of LibreOffice
- **A picture or text box anchored to the page is no longer lost** when the first page of an ODT has a header of its own.
- Letterheads: the height of the header and the footer, also when only the first page has them; text goes beside the logos of a
  header, a footer or a table cell; and the padding of a paragraph with a line on one side only.
- The picture, gradient or hatch behind the pages of an ODT, and behind its headers and footers. A picture that fills a shape of a
  document repeats itself, or takes only part of the shape, as the file says.
- Saved as DOCX: tables in a row are no longer joined into one by Word and LibreOffice, columns keep their breaks, and lines left
  alone at the end of a page are where the ODT has them.
- A heading goes to the next page with a paragraph that is not to be split; text boxes have the padding of their file; the border of
  a page is seen over its background; and a table from margin to margin does not leave the page when its paper changes.
- Sheets saved as XLSX say that they are on A4 when the ODS says no paper: Office and LibreOffice took them for letter. The borders
  of cells with turned text stay upright in ODS.
- Skewed lines and drawings of a presentation lean as they should, also in PPTX. In SVG pictures, strokes with a gradient have its
  colour, and lines their round, square or bevelled ends and corners.
- Slides: text of automatic colour is white over a dark fill, background or picture; text that shrinks to fit has the size and
  spacing LibreOffice gives it; circular gradients have their real radius; paragraphs outside a list have no hanging indent.

### RustyCalc
- **Formulas over several sheets, `=SUM(Jan:Dec!B5)`**, are calculated: they kept what the file said, and typed here they showed no
  result, nor did the cells that used them. A defined name can say it too. They follow sheets that are renamed, moved, copied or removed.
- **Pasting a page with several tables**: all of them go into the sheet, with their titles and the text around them. Only the first
  one was pasted.
- **A table copied from a text document that was just opened** lost its columns when pasted in a sheet, and its titles came once for
  each page. As plain text, the cells of a row have tabs between them.
- **ODS files of LibreOffice**: a table with borders or colours no longer goes on down to the last row, and the colours of conditional
  formats are not lost. The format of a whole column is now seen there too.
- **Charts leave out hidden rows and columns**, also those a filter hides, as Excel and LibreOffice do. An option of the chart
  includes them, and charts of .xls files that say so keep doing it.
- Conditional formatting: the limits of colour scales, data bars and icon sets can be chosen (lowest or highest value, number,
  percentage, percentile or formula). Data bars also have the colour of the negatives, the place and colour of the axis, a plain
  fill and an option to hide the value, and rules by the average can count standard deviations. Editing a rule loses none of it,
  nor the borders and the direction of the bars that Excel makes.
- Sort by up to eight columns.
- A6, B5 and the DL and C5 envelopes are in the list of papers.
- Sheets print their empty cells with borders or a background, as an empty form has them, not only those beside a value. Pages with
  nothing but a background are not printed.
- Errors in a formula are explained in the language of the interface, and not always in English.
- Several objects over the cells at once (pictures, shapes, charts, controls, slicers): choose, move, size, copy, align, distribute,
  order, group and fit them to the cell, and say whether they follow the cells. Groups are kept in ODS.
- Objects that an XLSX says do not change their size, or do not move, with the cells are left as they are when rows or columns change.
- Custom number formats are shown and typed as in each language: `dd/mm/aaaa`, `TT.MM.JJJJ`, `#.##0,00`; in `TEXT()` too.
- **Questions with the keyboard alone**: Tab and the arrows go from one button to the next, and Enter or the space bar press it.
- Alt+Down opens the list of a cell, F5 goes to the Name Box, and Ctrl++ and Ctrl+- insert and delete the chosen rows or columns.
  Ctrl+Page Up and Page Down change the sheet while a formula is being written, to point at cells of another one without the mouse.
- The formula bar shows the whole value of a cell: a date with the format «Fri 1» could not be read there. The status bar says the
  average of several dates as a date, and the summary of scenarios shows each value with the format of its cell.
- Pasted dates and amounts widen their column instead of being `####`, and payments (`PMT`, `PV`, `FV`…) are amounts.
- In a protected form, Enter after going along a row with Tab begins the next one. Going back to a cell of the first screen with the
  Name Box shows the titles; pivot tables of a CSV take the format of its amounts.

### Charts in every app
- Axes: where their texts go, where they cross the other axis, tick marks, minor interval and colour of the line. An axis that
  crosses in the middle is drawn there, with its texts beside it.
- Overlap of the bars, separator of the labels; name, colour, backward extension and intercept of trend lines; side, colour and
  caps of error bars, and those of X in scatter charts. Changing them keeps the cells the sizes come from.
- Changing the colour of the line of an axis keeps its width, dashes and arrows.

### RustyImpress and RustyDraw
- The Area dialog edits gradients of up to ten colours, each with its transparency and its place, straight, mirrored, radial or
  rectangular and from any centre; patterns of two colours; and pictures stretched, filling without distortion, tiled or once.
  Accepting it no longer reduces a gradient to its first and last colours.
- Format > Position, Size and Effects also puts glow, soft edges and a reflection on shapes, and turns or stacks their text.
- Slide Transition takes any time to go on by itself, and Header and Footer any of the thirteen formats of date and time.
- The Line dialog also has the size of each arrowhead, the corners (pointed, rounded or bevelled) and the ends (flat, round or
  square), drawn like that on screen, in PDF and in SVG; rounded lines of other programs were drawn with sharp corners.
- Dimension lines can be away from what they measure, with their text above, on or below the line, in their own unit or without
  it, and with up to six decimals. Those of LibreOffice drawings are now shown where LibreOffice shows them.
- Slide Show Settings: whether a click changes the slide, and whether the mouse pointer is seen always, never or while it moves.
- Slides can be printed with the name of each one, the date and the time in a strip below, without covering anything.
- What is left beside the page, or sticks out of it, is seen while editing.
- Curves are curves in PDF, and in the SVG that RustyDraw exports: circles, rounded corners, free shapes, pies and Fontwork are smooth
  however much they are enlarged. A drawing with 3,000 ellipses makes a PDF four times smaller.

### PDF
- The export dialog has a View tab: what is seen beside the pages, the page and the size it opens at, how the pages are arranged,
  full screen, and opening the PDF once it is made. A text can be written across every page as a watermark.
- The comments of slides and drawings can go as PDF notes.

### Performance
- Changing the format of everything in a long document (bold, alignment, spacing, lists), undoing it, replacing a word everywhere
  and cutting it all no longer take longer the longer the document: at 1,000 pages, over ten times less.
- Inserting and deleting rows and columns in sheets with formulas or tables takes about half as long. Numbers are written faster
  too: copying, searching and exporting big sheets.

## [0.5.0-alpha] - 2026-12-23

Highlights: a menu bar in the order of LibreOffice, a user guide with F1, several windows, table styles, redaction, PDF forms, form
controls and links to other workbooks in sheets, pivot tables by dates, slide designs, and recovery copies of what is being typed.
Everything the programs can put in a document is now saved in each of their formats and checked as strictly as other programs
read it. It is almost 1 MB smaller than 0.4.4.

### Fixed first
- **Charts just inserted, pasted or duplicated in RustyImpress** were saved in a way that PowerPoint could call damaged, and so was
  SmartArt copied again. 0.3.0 to 0.4.4 have this problem. To repair a presentation, open it, change something and save it.
- **What was typed could be lost** in RustyWriter: in a document just opened, without a click first; after replacing everything; and
  after a search. The arrow keys and Page Down also took the cursor from the last line of a page into its footer.
- **Recovery copies include what is being typed** in a text box, in the notes of a slide or in a cell. Half an hour of notes typed
  without leaving them had no copy. The copy of a CSV can be recovered.
- `--screenshot` and `--pdf` do not write over a file of another kind: with the document and the result the other way round, the
  document was lost.
- Undoing a page break in a table cell, a «Page X of Y» or a special character no longer takes what was typed before it.
- **Saving while typing in RustyImpress and RustyDraw** leaves the cursor where it was: what was typed next went to the end of the
  box.
- In the slides panel, Delete takes only what is seen chosen. After undoing a move it could take other slides; after moving to
  another one with the keys, all those chosen before; and after a click on the slide in view, a shape of it.
- What a merged range covers is no longer lost when opening an ODS.
- Endnotes that a document does not say how to number are i, ii, iii in LibreOffice too, not 1, 2, 3.
- A DOCX that a version before 0.4.4 left so that other programs do not open it is said on opening it: saving it repairs it.

### In every app
- **A menu bar** with File, Edit, View, Insert, Format, Tools and Help, and the menus of each app, in the order of LibreOffice and
  with their shortcuts. On macOS they are in the bar at the top of the screen. What does not fit in a toolbar goes to a "»" menu,
  and dialogs and long menus stay within small windows.
- **User guide** (F1), in the twelve languages and without internet: 66 short topics, found also by the names LibreOffice and Word
  use, with buttons that carry out their steps.
- **Several windows** (Window > New Window): a document can be moved to another one from that menu or from its tab. With many
  documents open the tabs scroll, and a button lists them all.
- Tools > Change Keyboard Shortcuts, with every command. It applies at once, also in menus and tooltips.
- Insert Table takes any number of rows and columns, and its grid works with the arrow keys.
- Pictures: crop, brightness, contrast, greys, transparency and alternative text (right-click > Format Picture), kept between
  formats. Photos taken with the phone on its side go in upright. A picture dropped on a document is inserted where it falls.
- A lighter copy to send (File menu): pictures with fewer dots per inch and without what is cropped, showing what they take.
- Posters: a page on several sheets of paper, with an overlap to glue them and crop marks.
- Charts: font, size and colour of every text, turned labels, and copying them as charts, with their data, between the four apps.
- SmartArt is drawn in RustyWriter and RustyCalc too, and saved in ODF as shapes. Shapes can be copied between the apps as shapes,
  also to a sheet.
- The macros of an OpenDocument file are kept when it is saved in the same format. They never run. Their signature is not kept.
- New documents can start with a template, words can be taken out of the dictionary (Tools > Language > Added Words), and measures
  are shown in the unit chosen in Preferences and typed in any other.
- Emoji are drawn in colours if the system has a font for them.
- Closing while a PDF is being exported, a mail merge is under way or a document is being signed asks first.
- What a format has no place for is said on saving, and by `--convert`.
- Less memory and work: windows take 2 to 5 MB less, and most files open and are typed in with 5 to 18 % less work. Large
  photos are drawn with 30 % less, and slides with many big shapes over each other five times faster.
- Many texts that were cut, covered or too faint in some languages, in dark mode or in small windows can be read whole.

### RustyWriter
- **The names of the styles are in the language of the interface**; they were in Spanish in all of them. Those of LibreOffice
  and Word are shown by their name (Body Text, not `BodyText`) and can be chosen if the document uses them. Files keep the names
  they had.
- **Table styles** (Table > Table Style): those of the document and 30 of Word's, in the colours of its theme, with header, total
  row and bands. Also cell margins, turned text in cells and any background colour.
- **Linked text boxes**: the text that does not fit in one goes on in the next (right-click > Link To…).
- **Mail merge to e-mail drafts**: an `.eml` for each record, with the document as its text or attached. RustyOffice sends nothing.
  Letters can have conditional text, and the `IF` fields of Word are followed.
- Master documents of LibreOffice (ODM) open with their chapters joined. The master is never written over.
- User fields and properties of the document, and today's date as fixed text or in another format (Insert > Fields).
- Citations and bibliography in ISO 690, MLA, Chicago and Harvard, besides APA and IEEE. Those of other styles stay as they are.
- F5 opens the navigator, which also moves chapters one level up or down and renumbers the references to them.
- Headers and footers in three zones of several lines, with fields, for every section. Indexes and references write page numbers as
  their section does (i, ii, iii…).
- Columns only for the selected text, captions from the menu of a picture, table or chart, overline, and shapes and text boxes drawn
  on the page by dragging.
- Frames of Word (the address of a letter or an envelope) are drawn where they say.
- Text pasted from a web page keeps merged cells, paragraphs inside cells and line breaks.
- Tracked changes and comments carry the name set in Preferences and the local time. ODT keeps which comments are replies and which
  are resolved, and tracked changes of format.
- DOCX, ODT and RTF keep much more of each other: numbers that come from styles, page styles, old forms, uncommon underlines, the
  data of the document, shapes and pictures that are turned, and cell margins.
- Typing in tables, footnotes and the end of a section takes about ten times less in long documents.

### RustyCalc
- **Form controls** over the cells (check boxes, options, lists, bars, buttons), seen, printed and used; they change their cell.
  Buttons run nothing. Kept in XLSX and ODS.
- **Links to other workbooks**: `='[prices.xlsx]Sheet1'!B2`. No other file is opened by itself: Edit > Links to Other Workbooks
  updates them. Workbooks of the network are not read.
- **Pivot tables**: groups by dates and by intervals, timelines, percentages of the total, the row or the column, the largest or
  smallest items, calculated fields, pivot charts and slicer styles. Tables that come from Excel or LibreOffice with them can be
  refreshed and changed. A date put in groups brings its years, so that months of different years do not mix.
- **CSV files** say how they were read (separator, dates, encoding), and Change… reads them again in another way. Texts of fixed
  width, a type for each column, and amounts as banks write them (`+1.250,00`). Those of DOS programs are read and saved with their
  accents. Large ones open in a third less time.
- Tables saved in ODS come back as tables, with their style and the formulas that name them. Renaming one reaches the formulas,
  charts, validations and formats that use its name.
- Comments are written in a field of several lines. Lists where several values can be chosen, and justified cells.
- Find and replace in all the sheets, lists of your own for filling and sorting, charts of columns that are not together, a picture
  in
  the header or footer, and a sheet fitted to the width of a page when printing.
- Subtotals sort the table first and can be taken out, AutoSum takes several columns at once, and rows put among others take their
  format. Merging cells with data asks what to keep.
- Between XLSX and ODS much more is kept: heights of rows, grouped rows, margins, headers and footers, conditional formats of the
  newer Excel kinds, number formats, alignment and the way the sheet is seen.
- Function names, their help, errors and labels in Galician, Basque, Dutch and Polish.
- Sheets with thousands of columns, or that repeat a row a million times, open and are edited in tenths of a second. XLSB workbooks
  with thousands of links open in about a second, not in minutes.

### RustyImpress
- **Connectors of other programs keep their sides** when a shape moves, and those of the shapes that did not move are left
  alone: moving one box of an organisation chart routed all of them again.
- In the slides panel and the sorter, Ctrl+A chooses all the slides, Shift with the arrows picks several and Ctrl+Shift with the
  arrows moves them. Undo shows the slide it changes.
- Ctrl+D while typing in a shape duplicates the shape, not the whole slide.
- In a drawing to scale, the object format dialog (F4) shows and takes the real position and size.
- The names of the layouts are in the language of the interface; they were in Spanish in all of them.
- **Slide designs**: eight to start from or to give to a presentation, or the one of another presentation; and the colours and fonts
  of the theme can be changed.
- Presenter console: clicks, clips and the laser pointer work over it, and the notes begin at their first line. The screen no longer
  goes off during a show, and on Windows sounds are heard with no other window.
- Videos and sounds can start by themselves, loop, go on over the next slides and stop when told.
- An outline goes from RustyWriter to a presentation and back (File menu).
- Position and size of an object can be protected (F4), connectors have labels and go round the shapes they join, and the shapes of
  a group can be animated on their own.
- The 57 preset shapes of PowerPoint that were drawn as rectangles have their own outline. Glow, soft edges, inner shadows,
  reflections and fills of groups are drawn, also in PDF and SVG.
- Kiosk mode (Slide Show > Slide Show Settings): only the timings and the links change the slide, and the show starts again when
  nobody uses it. The text under the pointer of a link can be written.
- PPTX and ODP keep much more of each other: gradients, dashes, sections, hidden shapes, bullets, tab stops, patterns, the language
  of the text and the format of dates. Old PPT presentations open with their links, comments, patterns and alternative texts.
- Right-to-left text: the cursor, the clicks and the selection go where the letters are. The two buttons for the direction show only
  where there is such text.
- Slides exported as SVG keep the bold and the italic of their text, and curves are finer.

### RustyDraw
- **Redaction** (Tools > Redact), for drawings and PDFs: areas marked by dragging or by looking for a text, and a new PDF where what
  was under them is not there, neither as text nor in the pictures, the fonts, the links or the metadata. A page where that is not
  certain goes as a picture, and it is told.
- **PDF forms** can be filled in (File > Fill In the PDF Form…) and saved in a copy or in the PDF itself. Their scripts are not run.
  PDFs open with what was written over their pages: form fields, marker pen, stamps and notes.
- PDFs can be joined: Page > Insert Pages from File….
- Correcting the text of a PDF with a letter that its embedded font lacks changes the line to a similar font, instead of mixing two
  in a word, and the words that go on to the next line keep theirs. JPEG 2000 pictures and letters that are only drawings are read,
  and titles with their letters spaced out are words.
- Drawing scale: dimension lines and the status bar give the real measures. Each page can have its own size, from A6 to A0.

### Security
- Limits on what small, damaged or malicious files can take in memory and time: PDF, ODS, XLSX, CSV, linked workbooks and master
  documents. A damaged file that says impossible sizes opens. Files with charts, shapes or macros from other programs are checked
  before they are written again.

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

[0.14.7-beta]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.14.7-beta
[0.14.6-beta]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.14.6-beta
[0.14.5-beta]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.14.5-beta
[0.14.4-beta]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.14.4-beta
[0.14.3-beta]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.14.3-beta
[0.14.2-beta]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.14.2-beta
[0.14.1-beta]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.14.1-beta
[0.14.0-beta]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.14.0-beta
[0.13.0-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.13.0-alpha
[0.12.1-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.12.1-alpha
[0.12.0-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.12.0-alpha
[0.11.0-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.11.0-alpha
[0.10.0-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.10.0-alpha
[0.9.0-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.9.0-alpha
[0.8.0-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.8.0-alpha
[0.7.0-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.7.0-alpha
[0.6.3-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.6.3-alpha
[0.6.2-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.6.2-alpha
[0.6.1-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.6.1-alpha
[0.6.0-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.6.0-alpha
[0.5.2-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.5.2-alpha
[0.5.1-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.5.1-alpha
[0.5.0-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.5.0-alpha
[0.4.4-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.4.4-alpha
[0.4.3-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.4.3-alpha
[0.4.2-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.4.2-alpha
[0.4.1-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.4.1-alpha
[0.4.0-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.4.0-alpha
[0.3.0-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.3.0-alpha
[0.2.0-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.2.0-alpha
[0.1.0-alpha]: https://github.com/mixtoko/rustyoffice/releases/tag/v0.1.0-alpha
