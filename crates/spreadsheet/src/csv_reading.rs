//! How a CSV has been read, to say it and to read it in another way: separator, order of the dates
//! and encoding, and whether something in its first rows says that they are others.
use crate::csv::{decode_with, not_utf8, dmy_date, suggest_cuts, ColumnKind, Encoding, Options, ENCODINGS};
use crate::csv_values::{Look, Order};
use crate::{Kind, Sheet, Workbook};
use std::collections::BTreeSet;

/// Rows that are looked at. A doubt has to show where it is seen, and looking costs time.
const ROWS: u32 = 200;
/// Letters looked at after the first one that is not UTF-8.
const NEAR: usize = 64 * 1024;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Doubt {
    /// There are dates that only exist with the day and the month the other way round: the order is this.
    Dates(u8),
    /// Everything is in one column, and something else could separate it.
    OneColumn,
    /// Read as Windows-1252, and it has letters in UTF-8.
    Letters,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Reading {
    /// As it was read.
    pub options: Options,
    /// To try next: those above, but for what is in doubt.
    pub suggested: Options,
    pub doubt: Option<Doubt>,
    /// Of the dates it has, as in `ColumnKind::Date`.
    pub order: Option<u8>,
    pub encoding: &'static str,
}

/// The text of a file, the encoding it was in and whether it is mixed with UTF-8.
pub(crate) fn decoded(b: Vec<u8>) -> (String, Encoding, bool) {
    if b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]) {
        return (crate::csv::decode(b), Encoding::Utf8, false);
    }
    match String::from_utf8(b) {
        Ok(s) => {
            // It is known to be UTF-8: a big file is not looked at twice.
            let s = if s.starts_with('\u{feff}') { crate::csv::decode(s.into_bytes()) } else { crate::csv::with_breaks(s).0 };
            (s, Encoding::Utf8, false)
        }
        Err(e) => {
            let (good, b) = (e.utf8_error().valid_up_to(), e.into_bytes());
            let near = &b[good..b.len().min(good + NEAR)];
            let mixed = !b[..good].is_ascii() || near.utf8_chunks().any(|c| !c.valid().is_ascii());
            let code = not_utf8(&b);
            (decode_with(&b, code), code, mixed)
        }
    }
}
/// The dates of a column that is only text because its day and month are the other way round.
fn turned_dates(l: &Workbook, h: &Sheet, order: u8) -> BTreeSet<u32> {
    let turned = |t: &str| t.trim().split(['/', '-', '.']).count() == 3 && dmy_date(t, order).is_some();
    let mut v = BTreeSet::new();
    let rows = h.used.0.min(ROWS);
    for f in 0..rows {
        for c in h.row(f).iter().filter(|c| c.kind == Kind::Inline) {
            let t = l.raw(h, c);
            // A date starts with a figure: the rest of the texts are told by it.
            if t.len() <= 40 && t.trim_start().starts_with(|c: char| c.is_ascii_digit()) && !v.contains(&(c.col as u32)) && turned(t) {
                v.insert(c.col as u32);
            }
        }
    }
    // Another of its dates only exists as it was read: the order is not the other one either.
    v.retain(|c| {
        (0..rows).all(|f| match h.cell(f, *c) {
            Some(x) if x.kind == Kind::Num && x.style > 0 => {
                let t = l.visible(h, f, *c);
                t.split(['/', '-', '.']).count() != 3 || turned(&t)
            }
            _ => true,
        })
    });
    v
}
/// What else may separate the only column there is.
fn another_separator(l: &Workbook, h: &Sheet) -> Option<Result<u8, Vec<u32>>> {
    let v: Vec<&str> = (0..h.used.0.min(ROWS)).filter_map(|f| h.row(f).first()).filter(|c| c.kind == Kind::Inline).map(|c| l.raw(h, c)).collect();
    if h.used.1 != 1 || v.len() < 3 || v.len() < h.used.0.min(ROWS) as usize / 2 {
        return None;
    }
    for c in [':', '^', '~', '#'] {
        // Those of an address separate nothing.
        let count = |t: &str| if t.contains("://") { 0 } else { t.matches(c).count() };
        let n = count(v[0]);
        if n > 0 && v.iter().all(|t| count(t) == n) {
            return Some(Ok(c as u8));
        }
    }
    if v.iter().all(|t| t.trim().contains("  ")) {
        let cuts = suggest_cuts(&v.join("\n"), 0);
        return (!cuts.is_empty()).then_some(Err(cuts));
    }
    None
}
impl Reading {
    pub(crate) fn of(l: &Workbook, (sep, mark, named): (u8, u8, bool), looks: &[Look], code: Encoding, mixed: bool) -> Reading {
        let options = Options { sep, quotes: Some(b'"'), code, from: named as u32, point: mark == b'.', join: false, kinds: vec![], cuts: None };
        let mut r = Reading { suggested: options.clone(), options, doubt: None, order: None, encoding: name(code) };
        let first = ooxml::regional::current().day_first;
        for x in looks {
            r.order = match x {
                Look::Date(d) if d.order == Order::Ymd => r.order.or(Some(2)),
                Look::Date(_) => Some(!first as u8),
                _ => r.order,
            };
        }
        let Some(h) = l.sheets.first() else { return r };
        if mixed {
            r.doubt = Some(Doubt::Letters);
            r.suggested.code = Encoding::Utf8;
        }
        let other = first as u8;
        let turned = turned_dates(l, h, other);
        if let Some(most) = turned.last() {
            r.doubt = r.doubt.or(Some(Doubt::Dates(other)));
            r.order = r.order.or(Some(!first as u8));
            r.suggested.kinds = (0..=*most).map(|c| if turned.contains(&c) { ColumnKind::Date(other) } else { ColumnKind::Standard }).collect();
        }
        if let Some(x) = another_separator(l, h) {
            r.doubt = r.doubt.or(Some(Doubt::OneColumn));
            match x {
                Ok(c) => r.suggested.sep = c,
                Err(cuts) => r.suggested.cuts = Some(cuts),
            }
        }
        r
    }
    /// With the options that were chosen, which leave no doubt.
    pub fn chosen(o: &Options) -> Reading {
        let order = o.kinds.iter().find_map(|k| if let ColumnKind::Date(x) = k { Some(*x) } else { None });
        Reading { options: o.clone(), suggested: o.clone(), doubt: None, order, encoding: name(o.code) }
    }
}
fn name(c: Encoding) -> &'static str {
    ENCODINGS.iter().find(|e| e.0 == c).map_or("UTF-8", |e| e.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::csv::{import, open_reading};

    fn read(name: &str, b: &[u8]) -> (Workbook, Reading) {
        let p = testdir::shared_file(name);
        std::fs::write(&p, b).unwrap();
        let r = open_reading(&p).unwrap();
        std::fs::remove_file(p).unwrap();
        r
    }
    fn shown(l: &Workbook, f: u32, c: u32) -> String {
        l.visible(&l.sheets[0], f, c)
    }

    #[test]
    fn nothing_to_doubt() {
        let (_, r) = read("reading-1.csv", "a;b\n1,5;31/12/2026\nx: y;01/02/2026\n".as_bytes());
        assert_eq!((r.options.sep, r.options.point, r.doubt, r.order, r.encoding), (b';', false, None, Some(0), "UTF-8"));
        assert_eq!(r.options, r.suggested);
        for t in ["", "a\n", "hola\nadios\nhasta luego\n", "https://a.es/1\nhttps://b.es/2\nhttps://c.es/3\n", "1.2.2026.4,1/2/3\n", "2026-12-31,1\n"] {
            assert_eq!(read("reading-2.csv", t.as_bytes()).1.doubt, None, "{t}");
        }
        // From an old program: with its own letters, that go on when it is changed.
        let (l, r) = read("reading-10.csv", b"a\xA4o;ESPA\xA5A;caf\x82\n");
        assert_eq!((r.doubt, r.encoding, r.options.code), (None, "DOS (CP850)", Encoding::Cp850));
        assert_eq!([0, 1, 2].map(|c| shown(&l, 0, c)), ["año", "ESPAÑA", "café"]);
        // With two bytes for each letter.
        for (mark, bytes) in [([0xFF, 0xFE], u16::to_le_bytes as fn(u16) -> [u8; 2]), ([0xFE, 0xFF], u16::to_be_bytes)] {
            let b: Vec<u8> = mark.into_iter().chain("año;2\n".encode_utf16().flat_map(bytes)).collect();
            let (l, r) = read("reading-11.csv", &b);
            assert_eq!((r.doubt, r.encoding, shown(&l, 0, 0).as_str()), (None, "UTF-16", "año"));
        }
        // And without saying it, as some programs do. Zeros here and there are something else.
        for bytes in [u16::to_le_bytes as fn(u16) -> [u8; 2], u16::to_be_bytes] {
            let b: Vec<u8> = "año;2\nñu;3\n".encode_utf16().flat_map(bytes).collect();
            let (l, r) = read("reading-12.csv", &b);
            assert_eq!((r.doubt, r.options.sep, shown(&l, 1, 0), shown(&l, 1, 1)), (None, b';', "ñu".into(), "3".into()));
        }
        assert_eq!(crate::csv::marked(b"a\0b,2\n".to_vec()), b"a\0b,2\n");
        // Windows-1252 is what it is.
        let (_, r) = read("reading-3.csv", b"a\xf1o,1\n");
        assert_eq!((r.doubt, r.encoding), (None, "Windows-1252"));
    }
    #[test]
    fn dates_the_other_way_round() {
        let b = b"n,day\n1,03/04/2026\n2,12/31/2026\n";
        let (l, r) = read("reading-4.csv", b);
        assert_eq!((r.doubt, r.order), (Some(Doubt::Dates(1)), Some(0)));
        assert_eq!(r.suggested.kinds, [ColumnKind::Standard, ColumnKind::Date(1)]);
        assert_eq!(shown(&l, 2, 1), "12/31/2026");
        let (l, _) = import(b, &r.suggested, "a").unwrap();
        assert_eq!((shown(&l, 1, 1), shown(&l, 2, 1)), ("04/03/2026".into(), "31/12/2026".into()));
        // In a column with both, neither order is that of all.
        assert_eq!(read("reading-5.csv", b"1,31/12/2026\n2,12/31/2026\n").1.doubt, None);
    }
    #[test]
    fn as_many_columns_as_fit() {
        let b = vec!["12/31/2026"; 16_384].join(",") + "\n";
        let t = testdir::CpuTimer::start();
        let r = read("reading-9.csv", b.repeat(200).as_bytes()).1;
        assert_eq!(r.suggested.kinds.len(), 16_384);
        assert!(t.elapsed().as_secs() < 20);
    }
    #[test]
    fn a_single_column() {
        let (_, r) = read("reading-6.csv", b"ana:1:x\nluis:2:y\neva:3:z\n");
        assert_eq!((r.doubt, r.suggested.sep), (Some(Doubt::OneColumn), b':'));
        let (_, r) = read("reading-7.csv", b"ana     1\nluisa  22\neva   333\n");
        assert_eq!(r.doubt, Some(Doubt::OneColumn));
        assert!(r.suggested.cuts.is_some_and(|c| !c.is_empty()));
    }
    #[test]
    fn letters_of_two_encodings() {
        let b = [&b"a\xf1o,1\n"[..], "España,2\n".as_bytes()].concat();
        let (_, r) = read("reading-8.csv", &b);
        assert_eq!((r.doubt, r.suggested.code, r.options.code), (Some(Doubt::Letters), Encoding::Utf8, Encoding::Windows1252));
    }
}
