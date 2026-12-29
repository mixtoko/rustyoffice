//! ODS ↔ XLSX.
//!
//! On open, the ODS is read as a stream (never as a tree of the whole `content.xml`) and a complete
//! XLSX is written that the `spreadsheet` engine reads and edits like any other. On save, the edited XLSX is
//! translated back. ODF repetitions (`number-rows-repeated`…) are not expanded blindly:
//! repeated empty rows and cells cost nothing.
use crate::ConvResult;

/// What a picture measures by itself, in points: `fo:clip` is said in that size.
pub(crate) fn natural(b: &[u8]) -> Option<(f64, f64)> {
    match crate::slides::dimensions(b) {
        Some((w, h, x, y)) => Some((w as f64 / x * 72., h as f64 / y * 72.)),
        None => render::metafile::size(b).map(|(w, h)| (w as f64 * 0.75, h as f64 * 0.75)),
    }
}

/// The same in EMU.
pub(crate) fn natural_emu(b: &[u8]) -> Option<(i64, i64)> {
    natural(b).map(|(w, h)| ((w * 12_700.).round() as i64, (h * 12_700.).round() as i64))
}

pub(crate) mod formulas;
mod books;
mod sources;
mod changes;
mod cell_kept;
mod excel_kept;
mod page_kept;
mod logos;
pub mod controls;
mod objects;
mod equations;
mod arrays;
mod outline;
mod reach;
mod read_ods;
mod write_ods;
pub(crate) use write_ods::style_id;
mod pivot;
mod protection;
mod print_options;
mod function_names;
mod header_footer;
mod color_filter;
mod date_filter;
mod shape_letters;
mod connectors;
mod notes;
mod threads;
mod shapes;
mod effects;
mod data_bars;
mod sparklines;
mod data_tables;
mod scenarios;
mod custom_views;
mod tables;
mod tables_kept;
pub(crate) mod long_validations;
pub(crate) mod numbers;
/// Said when a filter has more than what is read or written.
/// It was written wrong, and all of it could be read.
pub const MENDED: &str = "este archivo lo escribió una versión anterior y otros programas no lo abren: guárdalo para repararlo";
pub use crate::CUT;
const TOO_MANY_CONDITIONS: &str = "Algún filtro tiene demasiadas condiciones: se han quitado, y las filas se quedan como estaban.";
#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod regional_tests;
#[cfg(test)]
mod tests_calc_tools;
#[cfg(test)]
mod data_tools_tests;
#[cfg(test)]
mod tests_pivots;
#[cfg(test)]
mod tests_repeats;
#[cfg(test)]
mod tests_filters;
#[cfg(test)]
mod tests_books;
#[cfg(test)]
mod tests_sources;
#[cfg(test)]
mod tests_roundtrip;
#[cfg(test)]
mod tests_cells;
#[cfg(test)]
mod tests_pages;
#[cfg(test)]
mod tests_modern_charts;
#[cfg(test)]
mod tests_steady;

/// The parts of the format of a cell that a style may have: the attribute of its `xf`, and the word for it
/// in `ro:parts`.
const PARTS: [(&str, &str); 6] = [("applyNumberFormat", "number"), ("applyFont", "font"), ("applyFill", "fill"), ("applyBorder", "border"), ("applyAlignment", "alignment"), ("applyProtection", "protection")];

/// ODS, OTS or FODS (flat ODF) to XLSX, in memory.
pub fn to_xlsx(odf: &[u8]) -> ConvResult {
    read_ods::convert(odf, false)
}
/// The same to be read once and in memory: big sheets go without compressing. `packed_sheets` gives
/// what `to_xlsx` does.
pub fn to_xlsx_to_read(odf: &[u8]) -> ConvResult {
    read_ods::convert(odf, true)
}
/// Compresses the sheets that `to_xlsx_to_read` left as they were. `None` if there are none.
pub fn packed_sheets(xlsx: &[u8]) -> Option<Vec<u8>> {
    let mut a = ooxml::archive(xlsx).ok()?;
    let loose = |e: &zip::read::ZipFile<'_, _>| e.compression() == zip::CompressionMethod::Stored && e.name().is_ok_and(|n| n.starts_with("xl/worksheets/sheet"));
    if !(0..a.len()).any(|i| a.by_index_raw(i).is_ok_and(|e| loose(&e))) {
        return None;
    }
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::with_capacity(xlsx.len() / 3)));
    for i in 0..a.len() {
        let mut e = a.by_index_raw(i).ok()?;
        if loose(&e) {
            z.start_file(e.name().ok()?.to_string(), read_ods::fast()).ok()?;
            std::io::copy(&mut e, &mut z).ok()?;
        } else {
            z.raw_copy_file(e).ok()?;
        }
    }
    Some(z.finish().ok()?.into_inner())
}

/// Whether a warning says that there are cells missing: what is shown cannot take the place of the file.
pub fn is_short(warning: &str) -> bool {
    warning == CUT || read_ods::is_short(warning)
}
/// XLSX to ODS, in memory.
pub fn from_xlsx(ooxml: &[u8]) -> ConvResult {
    let work = crate::objects::Work::begin();
    let mut c = write_ods::convert(ooxml)?;
    c.warnings = work.with_lost(c.warnings);
    Ok(c)
}

/// Zero-based column to letters: 0 gives `A`.
pub(crate) fn col_letters(c: u32) -> String {
    let mut o = String::new();
    push_letters(&mut o, c);
    o
}
fn push_letters(o: &mut String, mut c: u32) {
    let mut v = [0u8; 4];
    let mut n = 0;
    loop {
        v[n] = b'A' + (c % 26) as u8;
        n += 1;
        if c < 26 || n == 4 {
            break;
        }
        c = c / 26 - 1;
    }
    o.extend(v[..n].iter().rev().map(|b| *b as char));
}

/// Letters to zero-based column; `None` if they are not letters or exceed 16,384.
pub(crate) fn col_number(s: &str) -> Option<u32> {
    if s.is_empty() || s.len() > 3 {
        return None;
    }
    let mut c = 0u32;
    for b in s.bytes() {
        if !b.is_ascii_alphabetic() {
            return None;
        }
        c = c * 26 + (b.to_ascii_uppercase() - b'A') as u32 + 1;
    }
    (c <= 16_384).then(|| c - 1)
}

/// Writes `A1`.
pub(crate) fn cell(o: &mut String, f: u32, c: u32) {
    push_letters(o, c);
    push_num(o, f + 1);
}

pub(crate) fn push_num(o: &mut String, n: u32) {
    let mut b = [0u8; 10];
    let mut i = b.len();
    let mut n = n;
    loop {
        i -= 1;
        b[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    o.push_str(std::str::from_utf8(&b[i..]).unwrap_or("0"));
}

/// Appends `s` escaped for XML (also valid inside attributes).
pub(crate) fn xml_escape(o: &mut String, s: &str) {
    // U+FFFE and U+FFFF, which XML does not allow, start with 0xEF.
    if !s.bytes().any(|b| matches!(b, b'&' | b'<' | b'>' | b'"' | b'\n' | b'\r' | b'\t' | 0xEF) || b < 32) {
        o.push_str(s);
        return;
    }
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\n' => o.push_str("&#10;"),
            '\r' => o.push_str("&#13;"),
            '\t' => o.push_str("&#9;"),
            c if (c as u32) < 32 || matches!(c as u32, 0xFFFE | 0xFFFF) => {}
            c => o.push(c),
        }
    }
}
pub(crate) fn escaped(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    xml_escape(&mut o, s);
    o
}

/// ODF measurement (`2.5cm`, `10pt`, `0.4in`, `3mm`, `12px`) in points.
pub(crate) fn points(s: &str) -> Option<f64> {
    let s = s.trim();
    let end = s.find(|c: char| c.is_ascii_alphabetic() || c == '%').unwrap_or(s.len());
    let v: f64 = s[..end].trim().parse().ok()?;
    let k = match &s[end..] {
        "pt" | "" => 1.,
        "cm" => 72. / 2.54,
        "mm" => 72. / 25.4,
        "in" | "inch" => 72.,
        "pc" => 12.,
        "px" => 0.75,
        _ => return None,
    };
    let p = v * k;
    p.is_finite().then_some(p)
}

/// Short number for the XML: without extra zeros.
pub(crate) fn short(v: f64) -> String {
    let s = format!("{:.4}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// `#RRGGBB` (or `RRGGBB`) to upper-case `RRGGBB`.
/// The attributes of a colour of a workbook: by its name if it is one of the theme.
pub(crate) fn color_said(s: &str) -> Option<String> {
    let c = crate::theme_color::parse(s).filter(|c| *c >> 24 > 0);
    c.map(ooxml::theme::picked::sml_text).filter(|x| !x.is_empty()).or_else(|| color_hex(s).map(|c| format!(" rgb=\"FF{c}\"")))
}
pub(crate) fn color_hex(s: &str) -> Option<String> {
    let s = s.trim().trim_start_matches('#');
    let s = s.split_once('@').map_or(s, |s| s.0);
    (s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit())).then(|| s.to_ascii_uppercase())
}

/// Civil days since 1970-01-01 (Howard Hinnant's algorithm).
pub(crate) fn days(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Civil date from days since 1970-01-01.
pub(crate) fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod common {
    use super::*;
    #[test]
    fn columns_and_measures() {
        for (c, l) in [(0, "A"), (25, "Z"), (26, "AA"), (701, "ZZ"), (702, "AAA"), (16_383, "XFD")] {
            assert_eq!(col_letters(c), l);
            assert_eq!(col_number(l), Some(c));
        }
        assert_eq!(col_number("XFE"), None);
        assert_eq!(points("2.54cm"), Some(72.));
        assert_eq!(points("10pt"), Some(10.));
        assert_eq!(short(12.80000001), "12.8");
        assert_eq!(days(1970, 1, 1), 0);
        assert_eq!(civil(days(2024, 2, 29)), (2024, 2, 29));
        let mut s = String::new();
        cell(&mut s, 9, 27);
        assert_eq!(s, "AB10");
    }
    /// Also in a text with nothing else to escape.
    #[test]
    fn characters_that_xml_does_not_allow() {
        assert_eq!(escaped("a\u{FFFF}b\u{FFFE}ñ\u{FFFD}"), "abñ\u{FFFD}");
        assert_eq!(escaped("<\u{FFFF}\u{1}>"), "&lt;&gt;");
    }
}
