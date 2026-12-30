# Contributing to RustyOffice

Thanks for your interest! Issues and pull requests are welcome in English or Spanish.

## Ground rules
1. **Never lose user data.** Saving edits the original file and copies anything RustyOffice does not understand byte for byte. A change that can drop content on save will not be merged.
2. **Performance is a feature.** Measure before and after (`tools/measure.sh`, the timings printed by `--screenshot`). Only draw what is visible; nothing proportional to the document size may run on every frame or keystroke; heavy work goes to another thread or is done lazily. New dependencies must be small, pure Rust where possible, with `default-features = false`.
3. **Files are untrusted input.** Limit sizes and depth, never panic on broken input, no network access.
4. **Tests for everything new**, and `cargo test --workspace` must pass with no new warnings.

## Branches (git flow)
- `main` holds released versions only; every release is tagged `vX.Y.Z`.
- `develop` is where finished work comes together. **Open pull requests against `develop`.**
- `feature/<name>` branches start from `develop` and go back into it with a merge commit.
- `release/<version>` branches prepare a release and are merged into `main` and `develop`.
- `hotfix/<version>` branches fix a released version from `main` and are merged into both.

Commit messages are in English, in the imperative mood, with a short first line.

## Code style
Code and comments are in English; interface strings are written in Spanish and translated in `crates/app/i18n/<lang>.tsv` (English, French, German, Italian, Portuguese with an overlay for Brazil, Dutch, Polish, Catalan, Galician and Basque); `tools/i18n_extract.py` must report `0 missing` for every language, and `--lang fr` lists what a table lacks. The help of the spreadsheet functions is in `crates/spreadsheet/src/help/<lang>.txt` (`ENGLISH|arguments|help`; the Spanish one in `catalog.rs`): a new function needs a line in each, which the tests check. Keep comments short and about *why*. Run `rustfmt` only on files you write; do not reformat unrelated code.

## Testing the UI without a window
`rustyoffice --screenshot FILE out.png --script 'c:x,y|t:text|k:^z'` renders the window to an image and simulates clicks (`c:`), double clicks (`d:`), right clicks (`r:`), typing (`t:`), the wheel (`z:dy`) and keys (`k:`, `^` = Ctrl, `+` = Shift). A step that asks for a key, a button (`n:`) or an order (`o:`) that is not there says so, with the most similar name, and the program ends with an error once the image is written. Test files are created in code or generated small; never commit real documents.

## Reporting bugs
If a file opens wrongly, the most useful report includes a small file that reproduces the problem. Please remove anything private from it first.
