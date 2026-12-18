# Gaps: spelling, hyphenation and synonyms on every system (December 18, 2026)

Area: every package (Linux, Windows, macOS) checks spelling out of the box, and the user can
get hyphenation and thesaurus data for a language without LibreOffice. Branch
`feature/spelling-everywhere`.

## Inventory (before this branch)
| | Linux | Windows | macOS |
|---|---|---|---|
| Spelling | Hunspell files in `/usr/share/hunspell`, `~/.local/share/hunspell` (if the distribution installed them) | only LibreOffice's `dict-*` extensions, if LibreOffice is installed | LibreOffice's extensions or `~/Library/Spelling` |
| Hyphenation (`hyph_*.dic`) | `/usr/share/hyphen` (rarely installed) | LibreOffice's, if any | LibreOffice's, if any |
| Thesaurus (MyThes) | `/usr/share/mythes` (rarely installed) | LibreOffice's, if any | LibreOffice's, if any |
| Getting more dictionaries | the package manager | none | none |

So the Windows and macOS packages had no spell checking at all on a machine without
LibreOffice, and hyphenation and synonyms were missing nearly everywhere.

## Prioritised list
1. **System checkers** (done): `ISpellCheckerFactory` on Windows 8+ (raw COM, its own thread)
   and `NSSpellChecker` on macOS (objc messaging, main thread, time-budgeted batches) behind
   the same `Dictionary`. Answers come later and never block a frame or a key press; pages with
   words still waiting are not kept as checked, so the next frame picks the answers up.
   The system's languages are listed with the installed dictionaries.
2. **User dictionaries folder** (done): `<data>/rustyoffice/dictionaries/<lang>/`
   (`$XDG_DATA_HOME` or `~/.local/share` on Linux, `%LOCALAPPDATA%` on Windows,
   `~/Library/Application Support` on macOS), looked up first by spelling, hyphenation and
   thesaurus. Precedence for spelling: the user's files, then the system checker, then other
   Hunspell files.
3. **Tools > Languages and Dictionaries** (done): per language, where spelling, hyphenation and
   synonyms come from; download of 34 language packages from the official LibreOffice
   dictionaries repository (GitHub mirror) pinned to one commit, with size and SHA-256 per file
   (`tools/dictionary_catalog.py` regenerates `crates/spellcheck/src/catalog.tsv`); size and
   licences shown before downloading; one job at a time with progress; removal; MyThes indexes
   built locally (the repository keeps only `.dat`). Download with the system `curl` (HTTPS
   only, also on redirects, size and time limits): no TLS stack of our own.
4. **Install from `.oxt`** (done): a LibreOffice dictionary extension the user already has;
   only dictionary data and licence texts with plain names are written, bounded sizes.
5. **Pending**:
   - The Windows and macOS bindings are compile-checked (`-Zbuild-std` against
     `x86_64-pc-windows-msvc`, `x86_64-apple-darwin`, `aarch64-apple-darwin`) and the CI jobs
     run the tests there, but they have not been exercised on a real Windows or Mac desktop.
   - Flatpak: the runtime may lack a `curl` binary; then the dialog says it cannot download
     (installing from `.oxt` still works).
   - The licence strings of the catalog summarise each folder's README; a few say "see README"
     (the full texts are installed next to the data).
   - Grammar checking (LanguageTool, Lightproof) is out of scope.
   - Updating installed dictionaries when the catalog moves to a newer commit: today the user
     downloads again.

## Licences
The dictionaries are not part of the repository or the packages: the user downloads them from
LibreOffice's repository when they ask, so RustyOffice's MPL-2.0 is unaffected. The dialog says
so. Most are GPL, LGPL or MPL (several tri-licensed); English spelling is SCOWL (BSD-style),
Dutch is BSD/CC BY, some thesauri are CC BY. Each package carries its README and licence files.
