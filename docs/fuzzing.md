# Fuzzing

`crates/fuzz` is a bounded randomized fuzzer for the parsers of untrusted files. It runs on
stable Rust: no nightly toolchain, no `cargo-fuzz`, no new dependencies. It is not
coverage-guided; instead it starts from valid files made in code with the suite's own writers
and mutates them with knowledge of the formats.

## Running it

```sh
cargo run --profile fuzz -p fuzz --bin fuzz -j8 -- TARGET --seconds 600 --work DIR
```

The `fuzz` profile (root `Cargo.toml`) is release with overflow checks and debug assertions, so
that arithmetic overflows and broken invariants show up as panics. Options:

| Option | Default | Meaning |
|---|---|---|
| `--seconds N` | 60 | How long to run. |
| `--seed S` | from the clock | Seed of the PRNG; printed at the start. The same seed and binary give the same inputs. |
| `--iterations N` | none | Stop after N inputs (to reproduce `seed` + `iteration`). |
| `--work DIR` | `target/fuzz` | Where crashing inputs and the run's small state files go. Keep it out of `/tmp`. |
| `--hang S` | 5 (30 for `encryption` and `signatures`, 15 for `convert`) | An input that takes longer is reported as a hang: seconds of processor, so that a busy machine does not matter, or six times as many on the clock. Encrypted files may ask for ten million key-derivation rounds, the limit of [MS-OFFCRYPTO] and the cap of the ODF reader, which takes several seconds by design; a .p12 file has the same cap. |
| `--mem-mb MB` | 2048 | Heap one input may allocate; beyond it allocations fail (and abort). |
| `--heavy-mb MB` | 256 | Heap beyond which an input is reported as `HEAVY` and saved. |

Other modes:

- `fuzz TARGET --replay FILE...` feeds saved inputs to the target once and prints whether they
  were read, how long they took and the peak heap, or where they panicked (with the frames of
  the workspace that led there).
- `fuzz TARGET --check-seeds` shows that every seed is read as a valid file.

Run at most a few targets at a time; each one is a single thread (the ODF decryption uses up
to eight while it derives keys).

## Targets

| Target | Entry points (as the app uses them) | Seeds |
|---|---|---|
| `svg` | `odf::slides::svg_import::import`, then `to_pptx` and the editor draws the page | `crates/fuzz/seeds/*.svg` and SVG in code |
| `plain` | `document::plain::to_docx` as text, Markdown and web page, and `from_document` back; the same bytes pasted as a web page, in a text and in a sheet, and opened and written as CSV; its tables, as a page or an XML, brought to a sheet that is saved and read again | Texts in code |
| `encryption` | `encryption::office::decrypt_checked` / `decrypt`, `encryption::odf::decrypt`, with the right password and a wrong one; `encryption::modify`: read, check, change and remove the password to modify | Agile OOXML, ODF per entry and whole package, all with low work factors (`encrypt_with_spin`, `encrypt_with_cost`); the Standard-encrypted LibreOffice test file; files with a password to modify |
| `slides` | ODP through `odf::slides::to_pptx`; `presentation::read`; the first slide taken to another file; the editor's animation list, effects and pane edits; `odf::slides::from_pptx` | A deck with every animation effect and transitions, Fontwork bends (as PPTX and ODP), the `odf` test files |
| `sheets` | ODS through `odf::sheets::to_xlsx`; `spreadsheet::Workbook::from_package`; saving with `spreadsheet::edit::Editor`, also with another sheet in front, switching the totals and buttons of tables, inserting and removing rows and columns, copying, moving and renaming sheets, clicking and removing slicers, changing the form, the values, the names and the groups of pivot tables, and arranging, copying and grouping the objects; `odf::sheets::from_xlsx` | Named cell styles, split and frozen panes, tables with structured references, totals and filters (as XLSX and ODS), a table and a pivot table with slicers, spilled formulas, workbooks with repeated names and sheets, one of LibreOffice, the `binary` test file |
| `docx` | `document::Document::read`, `layout::layout`, `odf::text::from_docx`, and `document::plain::from_document` as a web page, Markdown and text; what may be changed of a protected one is changed, and it is still there | Fields of every kind, drop caps, line numbering, named sections, WordArt; the `binary` test file |
| `odf` | `odf::sheets`, `odf::text` and `odf::slides` in both directions, twice; the versions a file keeps carried, added and taken away; `ooxml::chart::read` | A sheet with a chart of each kind, a pivot chart, a text and a slide with one, in ODF and in Office |
| `metafile` | `render::metafile`: size, commands, painted whole and cropped, and expanded for a PDF | An EMF with EMF+ records, and an EMF and a WMF with a record of each kind |
| `picture` | `render::image_read` and `render::orientation`: size, EXIF orientation, the picture turned upright (JPEG by its blocks), decoded and with some colours replaced | JPEG in each orientation, in grey, with halved colour and restart marks, and PNG with EXIF data |
| `clipboard` | Shapes and charts copied by another window: `presentation::edit::Editor::paste_bytes` and `clip_as_drawing`, `ClippedChart` and the chart in a sheet; what is pasted is saved and read again | A chart of each kind with its workbook, and shapes with a picture |
| `redact` | `pdf::redact::redact` and the PDF of what is left, for two pages that only differ under the redacted areas: both have to be the same file, byte for byte | Not files: the numbers a page with text, shapes, gradients, pictures and areas is made from |
| `signatures` | `signatures::verify` with a trusted root, and `signatures::strip`, on packages; `signatures::pkcs12::open` with the right password and an empty one, then `signatures::sign` and a check that the result verifies | ODT, ODT signed twice (RSA and ECDSA) and DOCX signed with the test keys, a signature laid out by LibreOffice, and the test .p12 files (AES/PBKDF2, RC2-40 with 3DES, 3DES with RC2-128, PBMAC1, EC); a package whose directory declares a signature of 350 MB |
| `binary` | `binary::kind`, `doc::to_docx`, `xls::to_xlsx`, `xlsb::to_xlsx`, `ppt::to_pptx`, and the engines on their output | The `binary` test files (.doc, .xls, .xlsb, .ppt, .rtf) |
| `pdf` | `pdf_import::Document::open` (with no password and with the seeds' one), `pdf_import::convert`, then `odf::slides::to_pptx`, the first page is taken to another drawing and the editor draws it; the form is filled in (`pdf_import::forms::fill`), and nothing else may change | A PDF written by hand without compression (fonts, forms, images, shadings, inline images), the LibreOffice PDFs of the import tests, one of them encrypted, and `pdf_import::hostile` (files that once took gigabytes or minutes: long `ToUnicode`, streams without `endstream`, object streams, nested forms, huge images, numbers at the end of the integers; embedded fonts, tangled clipping paths, patterns inside themselves, fax and JBIG2 images...), a filled-in form with the marks of a reviewer, fields that lead to themselves, and that form encrypted in each way there is |
| `typing` | A person typing in the app without a window (`crates/app/src/ui/typing.rs`): a new document of each kind, or a file with something in it (CSV and TSV too); text, keys, shortcuts, clicks and drags over what was typed, the wheel, zoom, and the buttons that insert, remove, sort, merge and add up cells. At the end everything is undone, which must leave what there was, and redone; then it is saved, opened again and compared | Scripts in code (`crates/fuzz/src/typing.rs`) |
| `convert` | Files of every kind through the whole app without a window, as `rustyoffice --convert` and `--pdf`: written as a PDF (with the transitions of its slides) and in two other formats, among them web pages, Markdown and EPUB; the PDF and the documents written are opened again. XLSX workbooks are also saved with each of the first sheets in front | Those of `docx`, `sheets`, `slides`, `odf`, `embedded` and `binary`, a few of `pdf`, slides with every transition, and a web page, Markdown and CSV in code |
| `mcp` | Messages, one a line, to the server for agents (`rustyoffice --mcp --read-only`) with a folder of documents: the protocol, the arguments, the paths and what is told of each kind of document. Every answer has to be valid JSON in one line. The documents are opened in the same process | A greeting in each version, the list of tools and a call to each of them with a text, a workbook and slides |

`typing`, `convert` and `mcp` need the whole app, so they are only there when the fuzzer is built with it:

```sh
cargo run --profile fuzz -p fuzz --features typing --bin fuzz -j8 -- typing --seconds 600
```

The inputs of `typing` are text, one step a line, and most are made from scratch instead of by mutation: one
that fails can be read, cut by hand and given to `--replay`. Both have a home folder of their own (in
`/dev/shm`, removed at the end), no window, a clipboard in memory, no D-Bus (file pickers would open
in the desktop through it) and an empty `PATH`, so they cannot open a browser, print or download. A panic in any thread
counts, also one the app would live through. The interface language is part of the script.

### A whole day

```sh
cargo run --profile fuzz -p fuzz --features typing --bin day -- docx --seed 1 --steps 20000
```

`day` is not a target: it lives a day with the program open (`crates/app/src/ui/typing/day.rs`), in
the same way as `typing`. Somebody works on a document (docx, odt, xlsx, ods, pptx, odp or odg)
that does not grow beyond a size, and meanwhile opens, changes and closes others, searches, prints
to PDF, saves. Every so many steps it says the heap, the memory of the process, its threads and open
files, and the instructions of each kind of step (`!`: half as many again as the first time, Linux
only), so that whatever gets slower or bigger along the day shows. It panics if something is left
painting or waking up by itself, if undoing everything and doing it again changes the document, or
if what is saved is not what was seen. `--where` tells which code holds the memory and `--profile`
where the time goes, as addresses for `addr2line`; `--only type,undo` leaves only those steps.

## Mutators

- Bytes: bit flips, random and interesting bytes, little-endian integers with extreme values,
  inserts, deletes, repeated blocks, splices from another input, truncation.
- XML (on bytes, so broken encodings are fine): attribute values replaced by extremes (`-1`,
  `0`, `4294967295`, `1e308`, `NaN`, huge strings...) or by values the format knows, elements
  dropped, duplicated up to a thousand times, nested into themselves up to 50,000 levels, moved,
  their end tag lost; DOCTYPEs, entities and stray tokens inserted; the text cut.
- ZIP: unzip, mutate one part (as XML when it is), drop, swap, truncate or rename parts, and
  zip again (`mimetype` stored first, as ODF requires); sometimes the sizes and checksums of
  the central directory are forged.
- Compound files (OLE2/CFB): the root streams taken out, one mutated by kind (BIFF records of
  `Workbook`, PowerPoint records, the FIB of `WordDocument`, the XML descriptor of
  `EncryptionInfo`) and the file written again; or the container broken in place: header
  fields, DIFAT, FAT chains (loops, out of range, early ends) and directory entries (links,
  start sectors, sizes).

Inputs that are read as valid files are kept in a small pool and mutated further.

## What a run reports

The binary runs a supervised child. In the child, each input runs under `catch_unwind`; a
watchdog thread reports an input over `--hang` seconds of processor with the stack of the working thread
(from `eu-stack`, part of elfutils, if installed); a counting global allocator makes
allocations beyond `--mem-mb` fail, and `RLIMIT_AS` is a backstop. What the child cannot
survive (an abort, a stack overflow) is caught by the supervisor, which saves the last input
and starts another child with a new seed until the time is up.

Files in the work directory:

- `TARGET-panic-HASH.bin`: the smallest input seen for each place in the code that panicked.
- `TARGET-hang-SEED-ITERATION.bin`: an input that took too long.
- `TARGET-signalN-SEED-ITERATION.bin`: an input that killed the child.
- `TARGET-heavy.bin`: the input that took the most heap so far, once one goes beyond `--heavy-mb`
  (printed as `HEAVY`). Not an error by itself, but worth a look: a small file should not make
  the reader allocate what it declares.
- `TARGET.current`, `TARGET.stats`: state of the running child (removed at the end).

The last line (`SUMMARY`) counts the panics, hangs and crashes; with any of them the exit code is 1.

For each finding: minimise it if easy, fix the parser (a graceful error or a clamped value,
never a panic), and add a regression `#[test]` to the crate that owns the parser, building the
bad input in code. Then run the target again.

## In `cargo test`

`crates/fuzz` has a quick deterministic test per target (a fixed seed, a few hundred inputs, a
couple of seconds in the dev profile), so `cargo test --workspace` keeps feeding broken files to
the parsers. The tests write nothing to disk.
