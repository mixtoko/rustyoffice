# Coming from Microsoft Office or LibreOffice

What is the same, what has another name, what happens to your files and what there is not. *[En español](coming-from-office.es.md)*

[In five minutes](#in-five-minutes) · [Your files](#your-files) · [What there is not](#what-there-is-not) · [Where everything is](#where-everything-is): [RustyWriter](#rustywriter), [RustyCalc](#rustycalc), [RustyImpress](#rustyimpress), [RustyDraw](#rustydraw)

| If you used | Use |
|---|---|
| Word, Writer | **RustyWriter** |
| Excel, Calc | **RustyCalc** |
| PowerPoint, Impress | **RustyImpress** |
| Visio, Draw (and to change, fill in or join PDFs) | **RustyDraw** |

## In five minutes

1. **Install it beside what you have.** It does not remove or change any other program, nor which one opens your files with a double click. [Packages for each system](../README.md#download).
2. **Choose menus or a ribbon.** It starts with menus and a toolbar, in the order of LibreOffice, and a bar offers the ribbon the first time. If you come from Microsoft Office, choose **View > Interface > Ribbon**: tabs called Home, Insert, Layout, Review… with the orders in groups. You can go back whenever you want, and both have the same orders.
3. **Choose the shortcuts.** They start as those of LibreOffice. For those of Microsoft Office: **Tools > Preferences…**, tab *General*, *Keyboard Shortcuts*. The common ones (Ctrl+C, Ctrl+Z, Ctrl+B, Ctrl+S) are the same in both; others change, such as F12 for Save As. **Help > Keyboard Shortcuts** lists the ones that work.
4. **When you do not find something, write its name.** Press Shift+Esc (**Help > Find a Command…**) and write it as you know it: "Freeze Panes", "Merge and Center". It knows the names of Microsoft Office and LibreOffice.
5. **When you do not know how to do something, press F1.** It is a [guide by tasks](guide.md), with buttons that do the steps.
6. **Try it with copies first.** RustyOffice is an alpha. Open a few of your own files, look at them, change something, save with another name and open the result in the program you had.

## Your files

**Word, Excel and PowerPoint files are the native format.** They are not imported: changes are written into the original file, and the parts that RustyOffice does not understand are copied as they were. New documents are `.docx`, `.xlsx` and `.pptx`. To use OpenDocument instead: **Tools > Preferences…**, tab *New Documents*.

| Format | Opens | Saves |
|---|:---:|:---:|
| `.docx` `.dotx` `.docm` `.dotm`, `.xlsx` `.xltx` `.xlsm` `.xltm`, `.pptx` `.potx` `.ppsx` `.pptm` `.potm` `.ppsm` | ✓ | ✓ |
| `.odt` `.ott`, `.ods` `.ots`, `.odp` `.otp`, `.odg` `.otg` | ✓ | ✓ |
| `.fodt`, `.fods`, `.fodp`, `.fodg` (OpenDocument in one XML file) | ✓ | as the others of OpenDocument |
| `.doc` `.dot`, `.xls` `.xlt`, `.ppt` `.pps` `.pot`, `.xlsb` | ✓ | as `.docx`, `.xlsx` or `.pptx` |
| `.rtf` | ✓ | ✓, after saying what would be lost |
| `.csv` `.tsv` `.tab`, `.txt`, `.md`, `.html` | ✓ | ✓, only what the format can hold |
| `.pdf` | ✓, in RustyDraw | a new PDF, never over the one you opened |
| `.epub` | | ✓, from RustyWriter |

What to know before relying on it:

- **It has not been tested with Microsoft Office itself.** What it writes is checked with LibreOffice. If a file you made here looks wrong in Word, Excel or PowerPoint, please [tell us](https://github.com/mixtoko/rustyoffice/issues).
- **Fonts.** Calibri and Cambria are drawn with Carlito and Caladea, which take the same room, if you do not have them. With other fonts that your computer does not have, lines and pages may break elsewhere: that happens in any program.
- **From Office to OpenDocument and back.** What OpenDocument has no place for is kept inside the file and comes back when it is saved as an Office file again, unless another program saves it in between. It is said when saving.
- **Macros** are kept in the file and never run (see below). From `.xlsb` and the old formats they are not kept, nor when changing from Office to OpenDocument.
- **Passwords.** Files with a password to open are read and saved, in both families.
- **Documents that others have open.** It tells you when LibreOffice or Microsoft Office has the file open.

## What there is not

| You miss | What to do |
|---|---|
| **Macros** (VBA, LibreOffice Basic) and add-ins | They are kept, not run. Workbooks that depend on them need the program they were made for |
| **Databases** (Access, Base) | Not opened. Export the table or the query as CSV and open it in RustyCalc |
| **Power Query and connections to databases** | **Data > From a Web Address…** and **Data > From HTML or XML…** bring tables, and **Data > Update All** reads them again. The rest is not refreshed |
| **The cloud, and several people writing at once** (OneDrive, SharePoint, Google Drive) | Work in the folder that your cloud program keeps on your computer, one person at a time. To join what several have written: track changes, comments, **File > Compare Document…** and **File > Merge Document…** (in RustyWriter) |
| **Mail, calendar, notes** (Outlook, OneNote) | Not part of the suite. **File > Send by Email…** opens your mail program with the document attached |
| **Phone, tablet and browser versions** | Only Windows, macOS and Linux |
| **Translate, dictate, assistants** (Copilot) | There is no AI inside, and RustyOffice sends no document anywhere. You can connect the agent that you already use, to the folders you choose: **Help > Connect an AI Agent…** ([how, and what to watch](mcp.md)) |
| **Map charts, 3D models, pictures searched online** | Not made here. Insert the picture from a file |
| **Chart sheets** (a chart that is a whole sheet) and a picture behind the cells | Put the chart in a normal sheet |
| **Quick Analysis** in RustyCalc | **Insert > Recommended Charts…**, **Format > Conditional Formatting** and the sum of what is selected in the status bar |
| **Calculated items** in pivot tables | Calculated fields there are: **Data > Pivot Table > Calculated Field…** |

If you need one of these every day, keep the other program too: they live together without trouble, and **File > View with LibreOffice** shows the document as LibreOffice draws it, only to look at it, if you have it. The [known limits](../README.md#status-and-roadmap) of what there is are in the README.

## Where everything is

The name you know, the order here, and its keys: those that RustyOffice starts with and those of Microsoft Office, if you choose them. In the ribbon, the tab goes first and then the group; those of the menu *File* are in the same menu.

| You look for | In the menus | In the ribbon | Keys | Keys of Office |
|---|---|---|---|---|
| New | **File > New** | File | Ctrl+N | Ctrl+N |
| Open | **File > Open** | File | Ctrl+O | Ctrl+O |
| Save with another name or format | **File > Save As** | File | Ctrl+Shift+S | F12 |
| Start from a template | **File > New from Template** | File |  |  |
| Save as PDF | **File > Export as PDF** | File |  |  |
| Print, with its preview | **File > Print** | File | Ctrl+P | Ctrl+P |
| Put a password on the file (Protect, in Info) | **File > Save with Password** | Review > Protect |  |  |
| Properties, author | **File > Properties** | File |  |  |
| Find | **Edit > Find** | Home > Editing | Ctrl+F | Ctrl+F |
| Replace | **Edit > Replace** | Home > Editing | Ctrl+H | Ctrl+H |
| Spelling | **Tools > Spelling** | Review > Proofing | F7 | F7 |
| Options | **Tools > Preferences** | Help > Customize | Alt+F12 | Alt+F12 |
| “Tell me”, to look for an order | **Help > Find a Command** | Help > Help | Shift+Esc | Alt+Q |

Undo and redo are Ctrl+Z and Ctrl+Y, and with the ribbon they are above, beside the documents.

## RustyWriter

| You look for | In the menus | In the ribbon | Keys | Keys of Office |
|---|---|---|---|---|
| Paste, keep text only | **Edit > Paste Unformatted Text** | Home > Clipboard | Ctrl+Shift+V | Ctrl+Shift+Alt+V |
| Font dialog | **Format > Character** | Home > Font |  | Ctrl+D |
| Format Painter | **Format > Copy Formatting** | Home > Clipboard |  |  |
| Clear all formatting | **Format > Clear Direct Formatting** | Home > Font | Ctrl+M | Ctrl+Space |
| Styles pane | **View > Styles** | Home > Styles | F11 | F11 |
| Line and paragraph spacing | **Format > Line Spacing** | Home > Paragraph |  |  |
| Bullets | **Format > Lists > Bulleted List** | Home > Paragraph | Shift+F12 | Ctrl+Shift+L |
| Numbering | **Format > Lists > Numbered List** | Home > Paragraph | F12 |  |
| Show ¶ marks | **View > Formatting Marks** | Home > Paragraph | Ctrl+F10 | Ctrl+Shift+8 |
| Margins, size and orientation | **Format > Page Style** | Layout > Page Setup | Shift+Alt+P | Shift+Alt+P |
| Columns | **Format > Columns** | Layout > Page Setup |  |  |
| Page break | **Insert > Page Break** | Insert > Pages | Ctrl+Enter | Ctrl+Enter |
| Section break | **Insert > Section Break** | Layout > Page Setup |  |  |
| Header | **Insert > Header** | Insert > Header and footer |  |  |
| Page number | **Insert > Footer and Page Number** | Header and footer > Header and footer |  |  |
| Picture | **Insert > Image** | Insert > Illustrations |  |  |
| SmartArt | **Insert > Diagram** | Insert > Illustrations |  |  |
| Table | **Table > Insert Table** | Insert > Tables |  |  |
| Footnote | **Insert > Footnote** | References > Footnotes | Ctrl+Alt+F | Ctrl+Alt+F |
| Caption | **Insert > Caption** | References > Captions and References |  |  |
| Track changes | **Edit > Track Changes > Record Changes** | Review > Tracking | Ctrl+Shift+C | Ctrl+Shift+E |
| New comment | **Insert > Comment** | Review > Comments | Ctrl+Alt+C | Ctrl+Alt+C |
| Compare two versions | **File > Compare Document** | Review > Compare |  |  |
| Mail merge | **Tools > Mail Merge** | Mailings > Start Mail Merge |  |  |
| Navigation pane | **View > Navigator** | View > Show | F5 |  |
| Word count | **Tools > Word Count** | Review > Proofing | Ctrl+Shift+G | Ctrl+Shift+G |
| Quick Parts, AutoText | **Tools > AutoText** | Insert > Text | Ctrl+F3 | Ctrl+F3 |
| Restrict editing | **Tools > Protect Document** | Review > Protect |  |  |

What works in another way:

- The margins, the size of the paper and the header belong to the **page style**, as in LibreOffice. For a part with other margins or a sideways page, insert a section break first, as in Word. [How](guide.md#turn-one-page-sideways).
- The table of contents, the index and the citations are in **Insert > Indexes, References and Citations…**, or in the tab *References* of the ribbon.
- Double-click the header or the footer to write in it, as in Word.

## RustyCalc

| You look for | In the menus | In the ribbon | Keys | Keys of Office |
|---|---|---|---|---|
| Paste special | **Edit > Paste Special** | Home > Clipboard | Ctrl+Shift+V | Ctrl+Shift+Alt+V |
| Format Cells | **Format > Format Cells** | Home > Font | Ctrl+1 | Ctrl+1 |
| Conditional formatting | **Format > Conditional Formatting** | Home > Styles |  |  |
| Merge and center | **Format > Merge Cells > Merge or Unmerge Cells** | Home > Alignment |  |  |
| Format as table | **Insert > Table** | Home > Styles | Ctrl+T | Ctrl+T |
| Insert function (fx) | **Insert > Function Wizard** | Formulas > Function Library | Shift+F3 | Shift+F3 |
| AutoSum | **Insert > AutoSum** | Formulas > Function Library | Alt+= | Alt+= |
| Name manager | **Insert > Names > Manage Names** | Formulas > Defined Names | Ctrl+F3 | Ctrl+F3 |
| Chart | **Insert > Chart** | Insert > Charts |  |  |
| Pivot table | **Insert > Pivot Table** | Insert > Tables |  |  |
| Slicer | **Insert > Slicer** | Insert > Filters |  |  |
| Sort | **Data > Sort** | Data > Sort and Filter |  |  |
| Filter | **Data > AutoFilter** | Data > Sort and Filter | Ctrl+Shift+L | Ctrl+Shift+L |
| Data validation, drop-down list | **Data > Validity** | Data > Data Tools |  |  |
| Remove duplicates | **Data > Remove Duplicates** | Data > Data Tools |  |  |
| Text to columns | **Data > Text to Columns** | Data > Data Tools |  |  |
| Flash Fill | **Sheet > Fill Cells > Flash Fill** | Home > Editing | Ctrl+Alt+E | Ctrl+E |
| Goal seek | **Tools > Goal Seek** | Data > Analysis |  |  |
| Freeze panes | **View > Freeze Rows and Columns** | View > Freeze |  |  |
| Show formulas | **View > Show Formulas** | Formulas > Formula Auditing | Ctrl+` | Ctrl+` |
| Trace precedents | **Tools > Trace Formulas** | Formulas > Formula Auditing |  |  |
| Page break preview | **View > Show Page Breaks** | View > Workbook Views |  |  |
| Print area | **Format > Define Print Range** | Page Layout > Page Setup |  |  |
| Protect sheet | **Tools > Protect Sheet** | Review > Protect |  |  |
| Refresh all | **Data > Update All** | Data > Get Data | Ctrl+Alt+F5 | Ctrl+Alt+F5 |

What works in another way:

- The names of the functions, the decimal separator and that of the arguments are those of your language, and are changed in **Tools > Preferences…** (*Locale*). The file is the same for everybody.
- F4 puts the `$` while a formula is written, as in Excel, with any of the shortcuts.
- A CSV file is opened with the separator and the dates that it seems to have, and a bar over the sheet says which and lets you change them.

## RustyImpress

| You look for | In the menus | In the ribbon | Keys | Keys of Office |
|---|---|---|---|---|
| New slide | **Slide > New Slide** | Home > Slides | Ctrl+M | Ctrl+M |
| Layout | **Slide > Layout of This Slide** | Home > Slides |  |  |
| Themes, Designer | **Slide > Slide Designs** | Design > Themes |  |  |
| Format background | **Slide > Background** | Design > Customize |  |  |
| Slide master | **View > Slide Master** | View > Master Views |  |  |
| Slide sorter | **View > Slide Sorter** | View > Presentation Views |  |  |
| Reuse slides | **Slide > Import Slides** | Insert > Slides |  |  |
| Section | **Slide > Section** | Home > Slides |  |  |
| Transitions | **Slide > Transition** | Transitions > Transition to This Slide |  |  |
| Animations | **Slide > Animation** | Animations > Animation |  |  |
| Video or audio | **Insert > Audio or Video** | Insert > Media |  |  |
| Shapes | **Insert > Shape > More Shapes** | Insert > Illustrations |  |  |
| Selection pane | **View > Selection Pane** | View > Show | Alt+F10 | Alt+F10 |
| Start from the beginning | **Slide Show > From Beginning** | Slide Show > Start Slide Show | F5 | F5 |
| Start from this slide | **Slide Show > From Current Slide** | Slide Show > Start Slide Show | Shift+F5 | Shift+F5 |
| Rehearse timings | **Slide Show > Rehearse Timings** | Slide Show > Set Up |  |  |
| Set up slide show | **Slide Show > Slide Show Settings** | Slide Show > Set Up |  |  |

What works in another way:

- With two screens, the show goes with a presenter console: notes, clock and next slide. With one screen, press C during the show.

## RustyDraw

| You look for | In the menus | In the ribbon | Keys | Keys of Office |
|---|---|---|---|---|
| Shapes | **Insert > Shape > More Shapes** | Home > Tools |  |  |
| Connector | **Insert > Connector > Connector** | Home > Tools |  |  |
| Group | **Format > Group > Group** | Home > Arrange | Ctrl+Shift+G | Ctrl+G |
| Align and distribute | **Format > Align and Distribute** | Home > Arrange |  |  |
| New page | **Page > New Page** | Insert > Pages | Ctrl+M | Ctrl+M |
| Page size | **Page > Page** | Insert > Pages |  |  |
| Layers | **Page > Layers** | Design > Layers |  |  |
| Fill in a PDF form | **File > Fill In the PDF Form** | File |  |  |
| Take pages out of a PDF | **Page > Extract Pages** | Insert > Pages |  |  |
| Hide data for good | **Tools > Redact > Mark Areas by Dragging** | Review > Protect |  |  |

RustyDraw saves drawings as `.odg`, the format of LibreOffice Draw. It does not open Visio files (`.vsdx`): export them there as SVG or PDF.
