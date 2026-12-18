# More languages: gaps against LibreOffice (2026-12-18)

Before this branch the interface was Spanish (the source keys) or English
(`crates/app/i18n/en.tsv`), and RustyCalc knew es-ES, en-US and en-GB.
LibreOffice ships the interface in about 120 languages, takes the UI language from
the system, and has a locale setting that decides separators, dates, currency and
(with the UI language) function names.

## Prioritised list

1. [done] Interface tables for French, German, Italian, European Portuguese with a
   Brazilian overlay (`pt-BR.tsv`, only the lines that differ) and Catalan (also for
   Valencian users), every entry of en.tsv, with LibreOffice's terminology in each
   language (checked against its own translation files: menu names, commands, key names).
2. [done] Language choice: `RUSTYOFFICE_LANG`, the `idioma_interfaz` preference (now
   also in Tools > Preferences), then the first system language RustyOffice has
   (LANGUAGE list, LC_ALL, LC_MESSAGES, LANG; Windows UI languages; macOS
   AppleLanguages), English otherwise. Changing it in Preferences applies at once.
3. [done] Cost: tables packed at build time (translations only, aligned with en.tsv,
   deflated, about 15 KB per language); only the active one is inflated, on the first
   string drawn. Missing keys fall back to English, then to the Spanish key.
4. [done] `tools/i18n_extract.py` checks every table: missing and extra keys,
   duplicates, placeholders, edge spaces; `--lang CODE` lists what one lacks.
5. [done] RustyCalc locales fr-FR, de-DE, it-IT, pt-PT, pt-BR, ca-ES, es-MX, en-AU,
   en-CA, en-IN: separators, date order and separator (`31.12.2026` in German), long and
   short month and day names, booleans, error names, currency and the locale-dependent
   built-in formats; function names from LibreOffice 26.8's translations
   (`crates/spreadsheet/src/names/`), English names always accepted.
6. [done] Labels written into documents (pivot, subtotals, new sheets) per language.
7. [done] Alt+letter menu keys and the B/I/U button letters per language, as
   LibreOffice; German key names (Strg) in menu shortcuts.
8. [done] Quick formats and Format Cells date lists per locale; the spell checker's
   default follows the chosen locale.
9. [todo] Function help and argument names only exist in Spanish and English: the
   other languages show the English help (LibreOffice has them in `sc.mo`, but its
   wording differs from ours; a per-language catalogue file would be the place).
10. [todo] Engine error messages ("there is no function called X") are Spanish or
    English only.
11. [todo] Format Cells offers €, $, £ and none: R$ and ₹ only come from typing them
    or from the locale's built-ins.
12. [todo] Indian lakh grouping (12,34,567) for en-IN; fr-CH/de-CH apostrophe groups
    and other regional variants fall back to the language's main locale.
13. [todo] More interface languages (Galician, Basque, Dutch…): one more `.tsv` and a
    `Lang` variant; the extractor and the tests pick new files up.
14. [todo] Other branches add Spanish strings after this one: they fall back to
    English until `tools/i18n_extract.py --lang CODE` lines are translated.
