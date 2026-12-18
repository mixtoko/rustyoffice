# RustyCalc locale: gaps against LibreOffice (2026-12-18)

The interface already switched between Spanish and English, but the spreadsheet
engine always used es-ES conventions. With an English interface that made
RustyCalc unusable: `=SUMA(A1;B1)`, decimal commas, day-first dates, "Suma de".

## What LibreOffice does

- One locale setting (Tools > Options > Language Settings > Locale setting),
  "Default" following the system. It decides decimal and thousands separators,
  date acceptance patterns, the currency and the formats that depend on the
  locale (the "system" short date, currency).
- Function names follow the interface language; the function separator follows
  the decimal separator (`;` with a decimal comma, `,` otherwise). `;` is always
  accepted as a separator.
- Files keep the canonical form: OOXML formulas in English with `,`, ODF
  formulas in OpenFormula with `;`; numbers with `.`.
- Built-in formats that depend on the locale are drawn as the current locale
  writes them; explicit codes are kept, but drawn with the locale's separators.
- Labels the program writes into the document (pivot "Sum of", "Grand Total",
  subtotals, new sheet names) are in the locale's language and stay there.

## Prioritised list

1. [done] Engine locale (es-ES, en-US, en-GB) in `ooxml::regional`, chosen once
   (preference, interface language, system), one atomic read per use.
2. [done] Formulas shown and typed in the locale: names, separators, decimals,
   booleans, errors, inline arrays; error messages in its language.
3. [done] Function completion and syntax help: names and separator from the
   locale, arguments and help in the interface language (English table added).
4. [done] Data entry: numbers, thousands, percentages, currency ($, £, €),
   dates (M/D/Y or D/M/Y, month names, ISO), times with AM/PM.
5. [done] Display: General, separators in every code, month and day names,
   locale-dependent built-ins (short date, currency, accounting).
6. [done] Document labels: pivot tables, subtotals, new sheets and books.
7. [done] Preferences: Tools > Preferences > Locale, applied at once.
8. [done] Calc UI that writes numbers or formulas: AutoSum, Ctrl+;, currency
   button and quick formats, Format Cells dates, validity lists, conditional
   formatting values, goal seek, DOLLAR, CSV separator, decimals and dates.
9. [done] Tests in both locales, including typing, saving XLSX and ODS and
   reopening in the other locale with the same formula bytes.
10. [todo] Function Wizard (Ctrl+F2): RustyCalc has no such dialog yet.
11. [todo] More locales (de-DE, fr-FR, pt-BR…): only tables to add, but function
    names would stay English for them.
12. [todo] Interface numbers outside Calc (font sizes, line spacing) still use a
    decimal comma in English.
13. [todo] ODS number styles without a language are not treated as
    locale-dependent (they are read as explicit codes).
