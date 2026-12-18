# Contributing to RustyOffice

Thanks for your interest! Issues and pull requests are welcome in English or Spanish.

## Ground rules
1. **Never lose user data.** Saving edits the original file and copies anything RustyOffice does not understand byte for byte. A change that can drop content on save will not be merged.
2. **Performance is a feature.** Measure before and after (`herramientas/medir.sh`, the timings printed by `--captura`). Only draw what is visible; nothing proportional to the document size may run on every frame or keystroke; heavy work goes to another thread or is done lazily. New dependencies must be small, pure Rust where possible, with `default-features = false`.
3. **Files are untrusted input.** Limit sizes and depth, never panic on broken input, no network access.
4. **Tests for everything new**, and `cargo test --workspace` must pass with no new warnings.

## Code style
Identifiers, comments and commit messages are in Spanish, following the existing code. Keep comments short and about *why*. Run `rustfmt` only on files you write; do not reformat unrelated code.

## Testing the UI without a window
`rustyoffice --captura FILE out.png --guion 'c:x,y|t:text|k:^z'` renders the window to an image and simulates clicks (`c:`), double clicks (`d:`), right clicks (`r:`), typing (`t:`) and keys (`k:`, `^` = Ctrl, `+` = Shift). Test files are created in code or generated small; never commit real documents.

## Reporting bugs
If a file opens wrongly, the most useful report includes a small file that reproduces the problem. Please remove anything private from it first.
