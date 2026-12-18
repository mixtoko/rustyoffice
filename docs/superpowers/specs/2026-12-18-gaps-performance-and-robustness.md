# Gaps: performance and robustness (wave 6, 18-dic-2026)

After five waves of features a full `tools/bench.sh --against` of develop (`c0d0e02`) against
a build from earlier in the day (`8a72896`) showed: small files +1 to +2 MB PSS, capture peak
RSS +1.5 to 2 MB, `first_draw_ms` of small docx and csv +45 %, `grande.pptx`
`window_done_ms` 48 → 64 ms and the binary 21.9 → 23.5 MB. Several agents blamed "binary page
layout" without proof. This branch (`feature/performance-and-robustness`) looked for the real
causes, won the memory back and more, and cleaned up the tests.

## What the numbers really were

1. **The PSS and peak RSS growth was a measurement artifact.** PSS counts the mapped pages of
   the binary, and since Linux maps whole large folios on a fault (not just the 64 KB
   fault-around), that depends on how the file got into the page cache. A freshly linked
   binary sits in big folios; one paged in by exec faults sits in smaller ones. Two
   **byte-identical** builds measured 19.6 and 21.8 MB PSS; read with `cat` first, 26 MB.
   The bench always measured a just-built binary against an old, already cached one.
   `tools/bench.py` now drops both binaries from the page cache (`fsync` +
   `POSIX_FADV_DONTNEED`) and warms them up with an uncounted run.
2. **Measured fairly, develop was within noise of the earlier build**: PSS +0.1 to +0.35 MB
   (code pages of the new features), anonymous memory identical (6.7 MB), first draw
   +0.1-0.2 ms on a busy machine (3.2 vs 3.4 ms), `grande.pptx` window 51-88 ms for both.
   The bisect over the 21 first-parent merges found no step worth reverting.
3. **The window-time "regressions" in the first fair bench were outliers**: the bench took the
   median of three single window starts, and one start in a busy second is twice as slow. It
   now does as many rounds as `--runs`. Window times are also quantised by the compositor's
   repaint: `grande.pptx` 48 → 64 ms is exactly one frame of weston's 60 Hz clock, and the same
   binary measures 49 or 65 ms from one bench to the next.
4. **The binary did grow 1.6 MB** (`.text` 16.2 → 17.6 MB): RustCrypto for password-protected
   files, the draw tools, the function wizard, typography. That is the cost of the features;
   see "Tried and rejected" for what the compiler settings can do about it. Wave 6 added
   4.2 MB more (23.5 → 27.7 MB): the AT-SPI accessibility stack alone (zbus, zvariant,
   accesskit_unix, accesskit_consumer, async-io) is 1.6 MB, plus TIFF and WebP images, the
   translations and the dictionary installer.

## The real cause of most of the PSS: startup code spread over the binary

A component needs about 2.5 MB of its 17 MB of code to open a window and a small file, but that
code was scattered across the whole `.text`, and every page that runs brings its large folio
along: 7.5 MB of code (of ~10 MB of binary pages, of 20 MB PSS) ended up mapped.

**Done:** `tools/startup_order.py` builds the release binary with symbols, opens each component
(with and without a file, and the launcher) in an invisible weston with
`tools/startup_order/pagetrace.c` preloaded, which records the first function to run on every
code page (the code is `PROT_NONE` until it runs; Rust's stack-overflow handler stays out
because std only installs it where there is none), and writes those functions to
`crates/app/startup.ld`. `crates/app/build.rs` passes that INSERT script to the linker for
release builds on ELF targets, so GNU ld and lld put them in `.text.startup_order` before
`.text`. Patterns have no crate hashes (`Cs*_`, `B*_`), so the script survives compiler and
dependency updates; a function it no longer names just goes back to its usual place.
Functions shared by every component come first, then the rest in the order they first ran.
Cold functions (`#[cold]`, such as `OnceLock` initialisation) are in `.text.unlikely.*` and are
matched too. `RUSTYOFFICE_NO_STARTUP_ORDER=1` turns it off.

| Small file, PSS (MB, median of 3, page cache dropped) | 8a72896 | develop c0d0e02 | this branch |
|---|---|---|---|
| pequeno.xlsx | 20.0 | 20.4 | 16.3 |
| pequeno.csv | 19.4 | 19.2 | 16.1 |
| pequeno.docx | 20.2 | 20.2 | 16.8 |
| pequeno.pptx | 20.2 | 20.4 | 16.7 |

Code pages mapped after opening pequeno.docx: 7.0 MB → 3.5 MB (2.3 of the 2.7 MB startup
section, 1.2 MB of the rest).

After merging wave 6 (accessibility, clipboard, eight languages, dictionary installer) the
startup code grew to 1648 functions (3.3 MB section). Same build with and without the script:

| Small file, PSS (MB, median of 3) | develop ef58ebb, plain | this branch |
|---|---|---|
| pequeno.xlsx | 25.9 | 17.5 |
| pequeno.csv | 25.1 | 16.9 |
| pequeno.docx | 25.5 | 17.7 |
| pequeno.pptx | 25.9 | 18.0 |

Code mapped for pequeno.docx: 11.8 MB of `.text` → 2.9 MB of the startup section plus 2.5 MB
of the rest. `tools/startup_order.py --continue` adds passes on top of the current script;
once all aliases of a traced function are listed, opening a document touches only about ten
code pages outside the section.

## Tried and rejected

| Change | Binary | Speed | Verdict |
|---|---|---|---|
| `opt-level="s"` | -24 % (17.8 MB) | captures +60-90 % (PNG, layout), PSS +1.6 MB | no |
| `opt-level=2` | -5 % | CPU of captures +10-25 % | no |
| `opt-level="s"` only for cold crates (winit, wayland-client, x11, rfd, equations, webp, tiff, gif) | -1.1 % | not measured | not worth it |
| `panic="abort"` | smaller | breaks the `catch_unwind` that keeps a broken file from closing the app | no |
| RELR relocations (`-z pack-relative-relocs`) | -400 KB of `.rela.dyn` | none | needs glibc 2.36, the baseline is 2.35 |
| Avoiding libX11 at start (tiny-xlib's constructor loads it even on Wayland) | - | 70 KB PSS | needs a fork of softbuffer's dependency |

## Robustness

- **Temporary files of the tests**: every test uses `crates/testdir` (`TempDir` removed on
  drop, `shared()` removed at exit); a full `cargo test --workspace` with `TMPDIR` pointed at
  an empty folder leaves it empty. LibreOffice's own `lu*.tmp` folders of the macro test are
  kept inside the test's folder.
- Printing to a printer left an empty folder per job in `~/.cache/rustyoffice/pdf` (tests with
  the fake `lp` added two per run).
- `recent::tests::several_at_once` lost writes when eight threads synced to a busy disk for
  longer than the 0.5 s lock wait; tests now wait longer (the app keeps 0.5 s).
- The app tests also wrote outside the temporary folder: an empty `copy-*` folder per test
  process in `~/.cache/rustyoffice/pdf` (447 there by the end of the day, from every agent)
  and clips in `$XDG_RUNTIME_DIR/rustyoffice-media`. Under `cfg(test)` both go to testdir's
  shared folder. The app removes the old ones itself after a day.
- Fuzzing of the newest readers of untrusted input (`crates/fuzz`, `docs/fuzzing.md`): six
  targets, 20 to 60 minutes each, 23 bugs fixed with a regression test each (overflows on
  absurd ids, coordinates and dates; ZIP and `.doc` sizes that allocated hundreds of MB from a
  1 KB file; huge names and texts that took seconds to minutes in fontconfig, the number
  format parser and the header layout). Left as they are: encryption work factors up to the
  spec's limit (seconds per password by design), headers drawn again on each of 20,000 pages
  (15 s, 3.6 GB; needs cached headers) and 650 MB peak for a 4 MB SVG.

## Remaining gaps

1. `.rodata` (3 MB mapped, mostly the bundled Carlito faces) is not ordered. The AT-SPI
   adapter connects to D-Bus at startup on Linux (its thread and code are mapped even when no
   screen reader runs).
2. The first keystroke and the first click still fault scattered pages; a scenario with
   `--script` in the startup trace would cover typing too.
3. `startup.ld` has to be refreshed after big changes to startup (`tools/startup_order.py`,
   about 5 minutes a pass); nothing breaks when it is stale, it just helps less.
4. The baseline in `tools/baseline.txt` (11:26, before waves 5 and 6) was not rewritten: memory
   is 2 to 4 MB lower than it, times are equal within a frame, but the binary is 32 % larger
   because of the features since then.
