//! CSV: numbers, amounts and dates are values shown as they were written, and the rest is text.
use ooxml::light_sort::LightSort as _;
use crate::csv_reading::{decoded, Reading};
use crate::csv_values::{decimal_clue, decimal_mark, plain_figure, value, Look};
use crate::styles::{Style, Styles};
use crate::{Cell, Axis, Error, Row, Sheet, Workbook, Kind, MAX_COLS, MAX_ROWS};
use std::borrow::Cow;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

const MAX: u64 = 512 << 20;
/// Windows-1252, positions 0x80 to 0x9F.
const W1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘',
    '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

pub(crate) fn decode_byte(b: u8) -> char {
    if (0x80..0xA0).contains(&b) { W1252[b as usize - 0x80] } else { b as char }
}
/// Windows-1252, if the character exists.
pub(crate) fn encode_char(c: char) -> Option<u8> {
    match c as u32 {
        n @ (0..=0x7F | 0xA0..=0xFF) => Some(n as u8),
        _ => W1252.iter().position(|x| *x == c).map(|i| i as u8 + 0x80),
    }
}

/// The text with its lines ended as those of the other files, if they only had the mark of the old
/// Macs, and whether they had it.
pub(crate) fn with_breaks(s: String) -> (String, bool) {
    if s.contains('\n') || !s.contains('\r') { (s, false) } else { (s.replace('\r', "\n"), true) }
}
pub fn decode(b: Vec<u8>) -> String {
    with_breaks(as_it_is(b)).0
}
/// The file with the mark of UTF-16, if it is and does not say so: every other byte of a Western text is zero,
/// and a text in another encoding has none. Some banks and old programs give them like that.
pub(crate) fn marked(b: Vec<u8>) -> Vec<u8> {
    const NEAR: usize = 1024;
    let head = &b[..b.len().min(NEAR) & !1];
    let zeros = |odd: usize| head.iter().skip(odd).step_by(2).filter(|x| **x == 0).count();
    let (first, second, half) = (zeros(0), zeros(1), head.len() / 2);
    let mark: &[u8] = match () {
        _ if b.len() < 4 || b.len() % 2 == 1 || Code::of(&b).is_some() => return b,
        _ if first == 0 && second * 10 >= half * 7 => &[0xFF, 0xFE],
        _ if second == 0 && first * 10 >= half * 7 => &[0xFE, 0xFF],
        _ => return b,
    };
    [mark, &b].concat()
}
fn as_it_is(b: Vec<u8>) -> String {
    let b = marked(b);
    if b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]) {
        let le = b[0] == 0xFF;
        let u: Vec<u16> = b[2..]
            .chunks_exact(2)
            .map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) })
            .collect();
        return String::from_utf16_lossy(&u);
    }
    match String::from_utf8(b) {
        Ok(s) => match s.strip_prefix('\u{feff}') {
            Some(r) => r.to_string(),
            None => s,
        },
        Err(e) => {
            let b = e.into_bytes();
            letters(&b, not_utf8(&b))
        }
    }
}
/// The encoding of a file that is not in UTF-8.
pub(crate) fn not_utf8(b: &[u8]) -> Encoding {
    if ooxml::dos::is_cp850(b, decode_byte) { Encoding::Cp850 } else { Encoding::Windows1252 }
}

/// Signs that may separate the fields. On a line with a single field nothing says which one does, so a
/// field with any of them goes between quotes: it would be read as several.
pub(crate) const SEPARATORS: [char; 4] = [';', '\t', ',', '|'];

/// The separator that repeats most, consistently, in the first lines.
fn separator(s: &str, tabs: bool) -> u8 {
    if tabs && !s.starts_with("sep=") && s.contains('\t') { b'\t' } else { separator_and_doubt(s).0 }
}
/// Files whose name says that tabs separate their values.
pub fn prefers_tabs(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("tsv") || e.eq_ignore_ascii_case("tab"))
}
/// The separator, and whether the guess is doubtful: some lines have it and others do not.
fn separator_and_doubt(s: &str) -> (u8, bool) {
    if let Some(x) = s.lines().next().and_then(|l| l.strip_prefix("sep=")) {
        return (x.bytes().next().unwrap_or(b','), false);
    }
    let count = |c: u8| {
        let mut q = false;
        let (mut v, mut n, mut len) = (vec![], 0usize, 0);
        for b in s.bytes().take(64 * 1024) {
            len += !matches!(b, b'\n' | b'\r') as usize;
            match b {
                b'"' => q = !q,
                b'\n' if !q => {
                    if len > 0 {
                        v.push(n);
                    }
                    (n, len) = (0, 0);
                    // Only these lines tell it.
                    if v.len() == 20 {
                        break;
                    }
                }
                x if x == c && !q => n += 1,
                _ => {}
            }
        }
        if v.is_empty() || len > 0 && s.len() <= 64 * 1024 {
            v.push(n);
        }
        v.truncate(20);
        let min = *v.iter().min().unwrap_or(&0);
        (min, v.iter().sum::<usize>(), v.iter().all(|x| *x == min))
    };
    // With a decimal comma there are as many commas as digits: a consistent `;` wins.
    if matches!(count(b';'), (1.., _, true)) {
        return (b';', false);
    }
    let sep = *[b';', b'\t', b',', b'|'].iter().max_by_key(|c| {
        let (m, t, _) = count(**c);
        (m, t, **c == b';')
    }).unwrap_or(&b',');
    let (min, _, same) = count(sep);
    if min == 0 && !same && sep == b',' && only_in_values(s) {
        // The first that no line has: with none, nothing is separated.
        if let Some(x) = [b';', b'\t', b'|'].into_iter().find(|c| count(*c).1 == 0) {
            return (x, false);
        }
    }
    (sep, min == 0 && !same)
}
/// Whether the commas of a file, which not all its lines have, are those of its only column: of its
/// decimals, where they are written so, or of its sentences.
fn only_in_values(s: &str) -> bool {
    let mut end = s.len().min(64 * 1024);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    let lines = || s[..end].lines().filter(|l| !l.is_empty()).take(200);
    let bare = |l: &str| !l.contains('"');
    let mut with = lines().filter(|l| l.contains(',')).peekable();
    if with.peek().is_none() || !lines().all(bare) {
        return false;
    }
    if ooxml::regional::current().decimal == ',' && with.clone().all(|l| l.matches(',').count() == 1 && value(l, b',').is_some()) {
        return true;
    }
    // Under a title, all the lines of a list have as many.
    let mut rest = lines().skip_while(|l| !l.contains(',')).map(|l| l.matches(',').count());
    let first = rest.next();
    with.all(|l| l.split(',').skip(1).all(|x| x.is_empty() || x.starts_with(' '))) && rest.any(|n| Some(n) != first)
}

pub fn read(s: String, name: String) -> Workbook {
    read_with(s, name, false)
}
/// Where the first of two bytes is, looking at eight at a time.
// In the loop that reads a file, whatever else changes in the program.
#[inline(always)]
fn either(b: &[u8], x: u8, y: u8) -> Option<usize> {
    const LOW: u64 = u64::MAX / 255;
    let (words, rest) = b.as_chunks::<8>();
    for (i, w) in words.iter().enumerate() {
        let w = u64::from_le_bytes(*w);
        // The high bit of the bytes that are equal; there may be others, but only after the first one.
        let same = |x: u8| {
            let v = w ^ (LOW * x as u64);
            v.wrapping_sub(LOW) & !v & (LOW << 7)
        };
        let found = same(x) | same(y);
        if found != 0 {
            return Some(i * 8 + found.trailing_zeros() as usize / 8);
        }
    }
    rest.iter().position(|z| *z == x || *z == y).map(|k| words.len() * 8 + k)
}
/// Keeps the letters of the longest text of a column, for its width.
fn longest(long: &mut Vec<usize>, c: u32, letters: usize) {
    if long.len() <= c as usize {
        long.resize(c as usize + 1, 0);
    }
    long[c as usize] = long[c as usize].max(letters);
}
/// The style of a look: its position in `looks` plus one, or none if it is plain.
#[inline]
fn look_style(looks: &mut Vec<Look>, look: Look) -> u16 {
    if look.is_plain() {
        return 0;
    }
    let i = looks.iter().rposition(|x| *x == look).unwrap_or_else(|| {
        looks.push(look);
        looks.len() - 1
    });
    i as u16 + 1
}
/// With `tabs`, tabs separate the values if there is any.
pub fn read_with(s: String, name: String, tabs: bool) -> Workbook {
    read_noting(s, name, tabs).0
}
/// The same, with the separator, the decimal mark and the looks that were found.
fn read_noting(s: String, name: String, tabs: bool) -> (Workbook, u8, u8, Vec<Look>) {
    let sep = separator(&s, tabs);
    let mut h = Sheet { name, loaded: true, ..Default::default() };
    let b = s.as_bytes();
    let mut i = if s.starts_with("sep=") { s.find('\n').map_or(b.len(), |x| x + 1) } else { 0 };
    let (mut f, mut c) = (0u32, 0u32);
    let mut long: Vec<usize> = vec![];
    let mut cut = false;
    let mark = decimal_mark(&s[i..], sep);
    // The looks found: the position of each one is that of its style, less one.
    let mut looks: Vec<Look> = vec![];
    // Here until the end: in the sheet, each of them would look every time at whether it is shared.
    let (mut rows, mut cells, mut texts) = (vec![Row::new(0, 0, None)], Vec::<Cell>::new(), String::new());
    // It has no more cells than columns.
    let end = |rows: &mut Vec<Row>, n: usize| {
        if let Some(r) = rows.last_mut() {
            *r = r.sized(n - r.begin as usize);
        }
    };
    while i < b.len() {
        // Most figures of a file are only digits with some decimals: read where they are.
        if let Some((v, look, len)) = plain_figure(&b[i..], mark, sep).filter(|_| c < MAX_COLS && cells.len() < MOST_CELLS) {
            if f < 1000 {
                longest(&mut long, c, len);
            }
            let style = look_style(&mut looks, look);
            cells.push(Cell { datum: v.to_bits(), col: c as u16, style, kind: Kind::Num, formula: false });
            i += len;
            // Kept apart from the figure: `plain_figure` only stops at a carriage return that ends the line.
            i += (b.get(i) == Some(&b'\r')) as usize;
        } else {
            let begin = texts.len();
            if b[i] == b'"' {
                i += 1;
                loop {
                    let k = b[i..].iter().position(|x| *x == b'"').map_or(b.len(), |k| i + k);
                    texts.push_str(&s[i..k]);
                    i = (k + 1).min(b.len());
                    if b.get(i) == Some(&b'"') {
                        texts.push('"');
                        i += 1;
                    } else {
                        break;
                    }
                }
            }
            let k = either(&b[i..], sep, b'\n').map_or(b.len(), |k| i + k);
            texts.push_str(if k > i && b[k - 1] == b'\r' { s[i..k].trim_end_matches('\r') } else { &s[i..k] });
            i = k;
            let n = texts.len() - begin;
            if c >= MAX_COLS || n >= 1 << 24 || cells.len() >= MOST_CELLS {
                texts.truncate(begin);
                cut = true;
            } else if n > 0 {
                let t = &texts[begin..];
                // Whatever starts with a letter is text: told here, most of it costs nothing more.
                let number = if t.as_bytes()[0].is_ascii_alphabetic() { None } else { value(t, mark) };
                if f < 1000 {
                    let l = t.lines().map(|l| l.chars().take(60).count()).max().unwrap_or(0);
                    longest(&mut long, c, l);
                }
                let (kind, datum, style) = match number {
                    Some((v, look)) => {
                        let style = look_style(&mut looks, look);
                        texts.truncate(begin);
                        (Kind::Num, v.to_bits(), style)
                    }
                    None => (Kind::Inline, (begin as u64) << 24 | n as u64, 0),
                };
                cells.push(Cell { datum, col: c as u16, style, kind, formula: false });
            }
        }
        match b.get(i) {
            Some(b'\n') => {
                f += 1;
                c = 0;
                i += 1;
                end(&mut rows, cells.len());
                if f >= MAX_ROWS {
                    cut |= i < b.len();
                    break;
                }
                rows.push(Row::new(f, cells.len() as u32, None));
            }
            Some(_) => {
                c += 1;
                i += 1;
            }
            None => {}
        }
    }
    end(&mut rows, cells.len());
    cells.shrink_to_fit();
    rows.shrink_to_fit();
    texts.shrink_to_fit();
    // The cells of a row are in order.
    for r in rows.iter().filter(|r| r.len() > 0) {
        h.used = (r.num + 1, h.used.1.max(cells[r.range()].last().map_or(0, |c| c.col as u32 + 1)));
    }
    (h.rows, h.cells, h.texts) = (rows.into(), cells.into(), texts.into());
    h.share();
    let widths = crate::reader::column_widths(&h, &long).into_iter().enumerate().map(|(i, w)| (i as u32, i as u32 + 1, w));
    h.width = Axis::new(64., widths.collect());
    if cut {
        h.cut();
    }
    let mut e = Styles::basic(Default::default());
    let format = e.add_format("General");
    e.add(Style { format, ..Default::default() });
    for (i, x) in looks.iter().enumerate() {
        // Where the large amounts have their thousands grouped, the small ones are of the same
        // format: what is worked out from them is shown as the rest.
        let twin = x.grouped().filter(|g| g != x && looks.contains(g));
        let small = |c: &Cell| c.style as usize != i + 1 || c.kind != Kind::Num || f64::from_bits(c.datum).abs() < 1000.;
        let x = twin.filter(|_| h.cells.iter().all(small)).unwrap_or(*x);
        let format = e.add_format(&x.code().unwrap_or_default());
        e.add(Style { format, ..Default::default() });
    }
    (Workbook { sheets: vec![Arc::new(h)], styles: Arc::new(e), csv: true, ..Default::default() }, sep, mark, looks)
}

/// Where the field that starts at `i` ends, without the separator or the line break.
fn field_end(b: &[u8], mut i: usize, sep: u8) -> usize {
    if b.get(i) == Some(&b'"') {
        i += 1;
        loop {
            i = b[i..].iter().position(|x| *x == b'"').map_or(b.len(), |k| i + k + 1);
            if b.get(i) != Some(&b'"') {
                break;
            }
            i += 1;
        }
    }
    b[i..].iter().position(|x| *x == sep || *x == b'\n').map_or(b.len(), |k| i + k)
}
/// Rows of pasted text, without quotes or separators.
pub(crate) fn table(s: &str, sep: u8) -> Vec<Vec<String>> {
    let b = s.as_bytes();
    let (mut v, mut i) = (vec![vec![]], 0);
    while i < b.len() {
        let z = field_end(b, i, sep);
        let t = s[i..z].trim_end_matches('\r');
        // A stray quote at the start is normal text.
        let t = match t.strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
            Some(d) if d.contains(['\n', '\t', '"']) || sep != b'\t' => d.replace("\"\"", "\""),
            _ => t.to_string(),
        };
        if let Some(f) = v.last_mut() {
            f.push(t);
        }
        if b.get(z) == Some(&b'\n') && z + 1 < b.len() {
            v.push(vec![]);
        }
        i = z + 1;
    }
    v
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Code {
    Utf8(bool),
    Utf16(bool),
    /// One byte for each letter.
    Bytes(Encoding),
}
impl Code {
    /// The one its first bytes say.
    fn of(b: &[u8]) -> Option<Code> {
        match b {
            [0xFF, 0xFE, ..] => Some(Code::Utf16(true)),
            [0xFE, 0xFF, ..] => Some(Code::Utf16(false)),
            [0xEF, 0xBB, 0xBF, ..] => Some(Code::Utf8(true)),
            _ => None,
        }
    }
}
fn brk(s: &str) -> &'static str {
    if s.contains("\r\n") { "\r\n" } else { "\n" }
}
/// The original file, to change only the lines that need it.
#[derive(Clone)]
pub struct Origin {
    pub(crate) s: String,
    pub(crate) code: Code,
    pub(crate) sep: u8,
    pub(crate) mark: u8,
    pub(crate) brk: &'static str,
    /// Its lines end as those of the old Macs: `s` has the others in their place.
    pub(crate) old_mac: bool,
}
/// What a field says, without its quotes.
pub(crate) fn unquoted(t: &str) -> std::borrow::Cow<'_, str> {
    let b = t.as_bytes();
    if b.first() != Some(&b'"') {
        return t.into();
    }
    let (mut o, mut i) = (String::with_capacity(t.len()), 1);
    loop {
        let k = b[i..].iter().position(|x| *x == b'"').map_or(b.len(), |k| i + k);
        o.push_str(&t[i..k]);
        i = (k + 1).min(b.len());
        if b.get(i) != Some(&b'"') {
            break;
        }
        o.push('"');
        i += 1;
    }
    o.push_str(&t[i..]);
    o.into()
}
impl Origin {
    pub fn new(b: Vec<u8>, tabs: bool) -> Origin {
        let b = marked(b);
        let code = Code::of(&b).unwrap_or_else(|| if std::str::from_utf8(&b).is_ok() { Code::Utf8(false) } else { Code::Bytes(not_utf8(&b)) });
        let (s, old_mac) = with_breaks(as_it_is(b));
        let sep = separator(&s, tabs);
        let mut o = Origin { mark: b'.', sep, code, brk: brk(&s), s, old_mac };
        o.mark = decimal_mark(&o.s[o.begin()..], sep);
        o
    }
    /// The one of a file read with these options, whose text is `s`; none if its lines are not those
    /// of the sheet.
    fn read_with(s: String, code: Code, old_mac: bool, o: &Options) -> Option<Origin> {
        let named = s.starts_with("sep=");
        // The file is written with the separator it names.
        let same = !named || separator(&s, false) == o.sep;
        if !same || o.from != named as u32 || o.join || o.quotes != Some(b'"') || o.cuts.is_some() || o.kinds.contains(&ColumnKind::Hide) {
            return None;
        }
        Some(Origin { mark: if o.point { b'.' } else { b',' }, sep: o.sep, code, brk: brk(&s), s, old_mac })
    }
    /// Whether tabs separate its values.
    pub(crate) fn has_tabs(&self) -> bool {
        self.sep == b'\t'
    }
    /// Where the values start, after the line that names the separator.
    pub(crate) fn begin(&self) -> usize {
        if self.s.starts_with("sep=") { self.s.find('\n').map_or(self.s.len(), |x| x + 1) } else { 0 }
    }
    /// Puts in `v` the fields of the line that starts at `i`. Returns where it ends.
    pub(crate) fn line<'a>(&'a self, mut i: usize, v: &mut Vec<&'a str>) -> usize {
        let b = self.s.as_bytes();
        v.clear();
        loop {
            let z = field_end(b, i, self.sep);
            v.push(self.s[i..z].trim_end_matches('\r'));
            i = z;
            if b.get(i) != Some(&self.sep) {
                return i;
            }
            i += 1;
        }
    }
}

/// The list separator of CSV files in the locale: `;` where the decimal is a comma.
pub fn locale_separator() -> u8 {
    if ooxml::regional::current().decimal == ',' { b';' } else { b',' }
}
/// A sheet as CSV, with what is shown in each cell.
pub fn export(l: &Workbook, i: usize) -> Vec<u8> {
    export_with(l, i, &Output::default())
}

// ---------- Import with options, like the dialog of Calc ----------

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Encoding {
    Utf8,
    Windows1252,
    Iso885915,
    /// That of DOS and the console of Windows in western Europe.
    Cp850,
    Cp437,
}
pub const ENCODINGS: [(Encoding, &str); 5] = [(Encoding::Utf8, "UTF-8"), (Encoding::Windows1252, "Windows-1252"), (Encoding::Iso885915, "ISO-8859-15"), (Encoding::Cp850, "DOS (CP850)"), (Encoding::Cp437, "DOS (CP437)")];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ColumnKind {
    Standard,
    Text,
    /// Always a number if it can be one: with leading zeros, a sign behind, a currency or thousands.
    Number,
    /// Order of the parts: 0 day-month-year, 1 month-day-year, 2 year-month-day.
    Date(u8),
    /// The column is left out.
    Hide,
}
impl ColumnKind {
    pub const ALL: [ColumnKind; 7] = [ColumnKind::Standard, ColumnKind::Text, ColumnKind::Number, ColumnKind::Date(0), ColumnKind::Date(1), ColumnKind::Date(2), ColumnKind::Hide];
    pub fn name(self) -> &'static str {
        match self {
            ColumnKind::Standard => "Estándar",
            ColumnKind::Text => "Texto",
            ColumnKind::Number => "Número",
            ColumnKind::Date(0) => "Fecha (DMA)",
            ColumnKind::Date(1) => "Fecha (MDA)",
            ColumnKind::Date(_) => "Fecha (AMD)",
            ColumnKind::Hide => "Ocultar",
        }
    }
    pub fn next(self) -> ColumnKind {
        let i = Self::ALL.iter().position(|x| *x == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Options {
    pub sep: u8,
    /// Quote character; none means quotes are plain text.
    pub quotes: Option<u8>,
    pub code: Encoding,
    /// First line to read, from zero.
    pub from: u32,
    /// Numbers come with a decimal point, as in English.
    pub point: bool,
    /// Several separators in a row count as one.
    pub join: bool,
    /// Type of each column; the missing ones are standard.
    pub kinds: Vec<ColumnKind>,
    /// Fixed width instead of separators: the letters of a line where each column starts, but the first.
    pub cuts: Option<Vec<u32>>,
}

/// ISO-8859-15 differs from Latin-1 in eight places.
fn iso15(b: u8) -> char {
    match b {
        0xA4 => '€',
        0xA6 => 'Š',
        0xA8 => 'š',
        0xB4 => 'Ž',
        0xB8 => 'ž',
        0xBC => 'Œ',
        0xBD => 'œ',
        0xBE => 'Ÿ',
        _ => b as char,
    }
}
/// The byte of a character in an encoding of one byte for each, if it has it.
pub(crate) fn encode(c: char, code: Encoding) -> Option<u8> {
    match code {
        Encoding::Utf8 => c.is_ascii().then_some(c as u8),
        Encoding::Windows1252 => encode_char(c),
        Encoding::Iso885915 => match c {
            '€' => Some(0xA4),
            'Š' => Some(0xA6),
            'š' => Some(0xA8),
            'Ž' => Some(0xB4),
            'ž' => Some(0xB8),
            'Œ' => Some(0xBC),
            'œ' => Some(0xBD),
            'Ÿ' => Some(0xBE),
            '\u{A4}' | '\u{A6}' | '\u{A8}' | '\u{B4}' | '\u{B8}' | '\u{BC}'..='\u{BE}' => None,
            c => (c as u32 <= 0xFF && !(0x80..0xA0).contains(&(c as u32))).then_some(c as u8),
        },
        Encoding::Cp850 => ooxml::dos::encode(&ooxml::dos::CP850, c),
        Encoding::Cp437 => ooxml::dos::encode(&ooxml::dos::CP437, c),
    }
}
/// The text of the file in the chosen encoding. A byte order mark wins over the choice.
pub fn decode_with(b: &[u8], c: Encoding) -> String {
    // Only with a zero at the start may it be UTF-16 without its mark.
    if b.iter().take(2).any(|x| *x == 0) {
        let b = marked(b.to_vec());
        if Code::of(&b).is_some() {
            return decode(b);
        }
    }
    if b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]) || b.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return decode(b.to_vec());
    }
    with_breaks(letters(b, c)).0
}
/// The same without looking for that mark.
fn letters(b: &[u8], c: Encoding) -> String {
    match c {
        Encoding::Utf8 => String::from_utf8_lossy(b).into_owned(),
        Encoding::Windows1252 => b.iter().map(|x| decode_byte(*x)).collect(),
        Encoding::Iso885915 => b.iter().map(|x| iso15(*x)).collect(),
        Encoding::Cp850 => b.iter().map(|x| ooxml::dos::decode(&ooxml::dos::CP850, *x)).collect(),
        Encoding::Cp437 => b.iter().map(|x| ooxml::dos::decode(&ooxml::dos::CP437, *x)).collect(),
    }
}
/// Guesses the options from the start of the file. True if the guess is doubtful.
pub fn detect(b: &[u8]) -> (Options, bool) {
    let sample = &marked(b[..b.len().min(64 * 1024)].to_vec())[..];
    // A cut in the middle of a letter is not a wrong encoding.
    // Windows-1252 is the usual alternative, so a non UTF-8 file is not a doubt by itself.
    let utf8 = match std::str::from_utf8(sample) {
        Ok(_) => true,
        Err(e) => e.error_len().is_none(),
    };
    let code = if utf8 { Encoding::Utf8 } else { not_utf8(sample) };
    let s = decode_with(sample, code);
    let (sep, doubt) = separator_and_doubt(&s);
    let from = s.starts_with("sep=") as u32;
    // The figures say it; without them, with a `;` the decimals are commas (European files) and
    // otherwise English ones use points.
    let point = decimal_clue(&s, sep).map_or(ooxml::regional::current().decimal == '.' && sep != b';', |m| m == b'.');
    (Options { sep, quotes: Some(b'"'), code, from, point, join: false, kinds: vec![], cuts: None }, doubt)
}
type Fields<'a> = Vec<Cow<'a, str>>;
/// Fields that are read of a line: more do not fit in a sheet, whatever the line says.
const MOST_FIELDS: usize = MAX_COLS as usize;
const MOST_CELLS: usize = ooxml::MAX_CELLS as usize;

/// Hands over the lines cut always at the same letters, without the spaces around the fields.
fn each_fixed<'a>(s: &'a str, from: u32, cuts: &[u32], each: &mut dyn FnMut(&mut Fields<'a>) -> bool) {
    let mut cuts: Vec<usize> = cuts.iter().filter(|c| **c > 0).map(|c| *c as usize).collect();
    cuts.light_sort();
    cuts.dedup();
    cuts.truncate(MOST_FIELDS - 1);
    let mut v = vec![];
    for l in s.lines().skip(from as usize) {
        let (mut begin, mut next) = (0, cuts.iter().peekable());
        for (n, (i, _)) in l.char_indices().enumerate() {
            if next.next_if(|c| **c == n).is_some() {
                v.push(l[begin..i].trim().into());
                begin = i;
            }
            if next.peek().is_none() {
                break;
            }
        }
        v.push(l[begin..].trim().into());
        if !each(&mut v) {
            return;
        }
        v.clear();
    }
}
/// Where the columns of a text of fixed width seem to start: after the spaces that all its first lines have.
pub fn suggest_cuts(s: &str, from: u32) -> Vec<u32> {
    const WIDEST: usize = 2000;
    let mut used = vec![false; WIDEST];
    for l in s.lines().skip(from as usize).filter(|l| !l.trim().is_empty()).take(100) {
        for (u, c) in used.iter_mut().zip(l.chars()) {
            *u |= !c.is_whitespace();
        }
    }
    let first = used.iter().position(|u| *u).unwrap_or(0);
    (first + 1..WIDEST).filter(|i| used[*i] && !used[*i - 1]).map(|i| i as u32).collect()
}
/// Lines of fields, from `o.from`, at most `max`.
pub fn fields(s: &str, o: &Options, max: usize) -> Vec<Vec<String>> {
    let mut v = vec![];
    if max > 0 {
        each_line(s, o, &mut |f| {
            v.push(f.iter().map(|t| t.to_string()).collect());
            v.len() < max
        });
    }
    v
}
/// Hands over the lines of fields from `o.from`, one by one, until it says no more.
fn each_line<'a>(s: &'a str, o: &Options, each: &mut dyn FnMut(&mut Fields<'a>) -> bool) {
    if let Some(cuts) = &o.cuts {
        return each_fixed(s, o.from, cuts, each);
    }
    let b = s.as_bytes();
    let (mut row, mut i, mut n) = (Fields::new(), 0, 0u32);
    while i < b.len() {
        let mut t: Cow<str> = "".into();
        let mut quoted = false;
        if o.quotes == Some(b[i]) {
            let q = b[i];
            quoted = true;
            i += 1;
            loop {
                let k = b[i..].iter().position(|x| *x == q).map_or(b.len(), |k| i + k);
                t += &s[i..k];
                i = (k + 1).min(b.len());
                if b.get(i) == Some(&q) {
                    t.to_mut().push(q as char);
                    i += 1;
                } else {
                    break;
                }
            }
        }
        let k = b[i..].iter().position(|x| *x == o.sep || *x == b'\n').map_or(b.len(), |k| i + k);
        t += s[i..k].trim_end_matches('\r');
        i = k;
        if row.len() <= MOST_FIELDS && !(o.join && t.is_empty() && !quoted && b.get(i) == Some(&o.sep)) {
            row.push(t);
        }
        if b.get(i) != Some(&o.sep) {
            if n >= o.from && !each(&mut row) {
                return;
            }
            row.clear();
            n += 1;
        }
        i += 1;
    }
    // The file ends in a separator, without a line break.
    if !row.is_empty() && n >= o.from {
        each(&mut row);
    }
}
/// A date written in the given order, as the day/month/year that the sheet understands, and the time
/// that comes with it. It may have no separators, as in 20261231.
pub(crate) fn dmy_date(t: &str, order: u8) -> Option<String> {
    let t = t.trim();
    let (day, time) = match t.split_once([' ', 'T']) {
        Some((d, h)) => {
            let h = h.trim_start();
            let end = h.find(|c: char| !c.is_ascii_digit() && c != ':').unwrap_or(h.len());
            // Neither the thousandths nor the mark of universal time are of a cell.
            let rest = h[end..].trim_end_matches('Z');
            if !h[..end].contains(':') || !(rest.is_empty() || rest.starts_with('.') && rest[1..].bytes().all(|b| b.is_ascii_digit())) {
                return None;
            }
            (d, Some(&h[..end]))
        }
        None => (t, None),
    };
    let p: Vec<&str> = if day.bytes().all(|b| b.is_ascii_digit()) {
        match (day.len(), order) {
            (8, 0 | 1) => vec![&day[..2], &day[2..4], &day[4..]],
            (8, _) => vec![&day[..4], &day[4..6], &day[6..]],
            (6, _) => vec![&day[..2], &day[2..4], &day[4..]],
            _ => return None,
        }
    } else {
        day.split(['/', '-', '.']).collect()
    };
    let [a, b, c] = p[..] else { return None };
    let (d, m, y) = match order {
        // A year in front leaves no doubt.
        _ if a.len() == 4 => (c, b, a),
        0 => (a, b, c),
        1 => (b, a, c),
        _ => (c, b, a),
    };
    let part = |t: &str, most: u32| t.len() <= 2 && t.bytes().all(|b| b.is_ascii_digit()) && t.parse().is_ok_and(|n: u32| (1..=most).contains(&n));
    if !part(d, 31) || !part(m, 12) || !matches!(y.len(), 2 | 4) || !y.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // As the locale types it.
    let day = if ooxml::regional::current().day_first { format!("{d}/{m}/{y}") } else { format!("{m}/{d}/{y}") };
    Some(match time {
        Some(h) => format!("{day} {h}"),
        None => day,
    })
}
/// A field that has to be a number, as the locale types it.
fn forced_number(t: &str, point: bool) -> Option<String> {
    let mut s = t.trim();
    s = crate::input::currency_code(s, true).map_or(s, |x| x.0);
    let mut minus = false;
    // Between brackets, as accountants write what is owed.
    if let Some(x) = s.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
        (s, minus) = (x, true);
    }
    // The sign and the currency, in any order and on any side.
    for _ in 0..2 {
        s = s.trim_matches(|c: char| c.is_whitespace() || matches!(c, '€' | '$' | '£' | '¥'));
        if let Some(x) = s.strip_prefix(['-', '\u{2212}']).or_else(|| s.strip_suffix('-')) {
            if minus {
                return None;
            }
            (s, minus) = (x, true);
        }
        s = s.strip_prefix('+').unwrap_or(s);
    }
    let (s, percent) = match s.strip_suffix('%') {
        Some(x) => (x.trim_end(), "%"),
        None => (s, ""),
    };
    let (mark, group) = if point { ('.', ',') } else { (',', '.') };
    if percent.is_empty() && crate::csv_values::scientific(s, mark as u8).is_some() {
        let s = s.replace(mark, ooxml::regional::current().decimal.encode_utf8(&mut [0; 4]));
        return Some(format!("{}{s}", if minus { "-" } else { "" }));
    }
    let (int, dec) = s.split_once(mark).unwrap_or((s, ""));
    let digits = |t: &str| t.bytes().all(|b| b.is_ascii_digit());
    let parts: Vec<&str> = int.split(|c: char| c == group || c.is_whitespace() || matches!(c, '\'' | '’')).collect();
    let grouped = parts.len() == 1 || (1..=3).contains(&parts[0].len()) && parts[1..].iter().all(|p| p.len() == 3);
    if !grouped || !parts.iter().all(|p| digits(p)) || !digits(dec) || int.is_empty() && dec.is_empty() {
        return None;
    }
    let int = parts.concat();
    let int = int.trim_start_matches('0');
    let mut o = format!("{}{}", if minus { "-" } else { "" }, if int.is_empty() { "0" } else { int });
    if !dec.is_empty() {
        o.push(ooxml::regional::current().decimal);
        o += dec;
    }
    Some(o + percent)
}
/// The text to write in a cell for a field of the given type.
pub(crate) fn input(t: &str, kind: ColumnKind, point: bool) -> String {
    match kind {
        ColumnKind::Text => format!("'{t}"),
        ColumnKind::Date(o) => dmy_date(t, o).unwrap_or_else(|| format!("'{t}")),
        ColumnKind::Number => forced_number(t, point).unwrap_or_else(|| format!("'{t}")),
        _ => {
            // A field is never taken as a formula: a CSV is data.
            if t.starts_with('=') {
                return format!("'{t}");
            }
            let s = t.trim();
            let number = |s: &str| {
                let s = s.strip_prefix(['-', '+']).unwrap_or(s);
                !s.is_empty() && s.as_bytes()[0].is_ascii_digit() && s.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'.' | b','))
            };
            // Codes, phones and card numbers, as a CSV opened without asking: they would lose digits.
            let own = s.strip_prefix(['-', '+']).unwrap_or(s).as_bytes();
            if number(s) && (own[0] == b'0' && own.get(1).is_some_and(u8::is_ascii_digit) || own.iter().filter(|b| b.is_ascii_digit()).count() > 15) {
                return format!("'{s}");
            }
            // From the file's decimal separator to the locale's, which is what typing takes.
            let decimal = ooxml::regional::current().decimal;
            if point && number(s) {
                return s.replace(',', "").replace('.', decimal.encode_utf8(&mut [0; 4]));
            }
            if !point && decimal == '.' && number(s) {
                return s.replace('.', "").replace(',', ".");
            }
            t.to_string()
        }
    }
}
/// All of the file, whose encoding was guessed by its start, with the one it has and whether its
/// lines end as those of the old Macs.
fn decode_whole(b: Vec<u8>, c: Encoding) -> (String, Code, bool) {
    let b = marked(b);
    let marked = Code::of(&b);
    let own = |c| marked.unwrap_or(if c == Encoding::Utf8 { Code::Utf8(false) } else { Code::Bytes(c) });
    let (s, code) = match String::from_utf8(b) {
        Ok(s) if c == Encoding::Utf8 && marked.is_none() => (s, own(c)),
        Ok(s) if marked.is_some() => (as_it_is(s.into_bytes()), own(c)),
        Ok(s) => (letters(s.as_bytes(), c), own(c)),
        Err(e) => {
            let b = e.into_bytes();
            // The first accent comes later, and nothing in it is UTF-8: it is the usual alternative.
            let other = c == Encoding::Utf8 && b.utf8_chunks().all(|x| x.valid().is_ascii());
            let c = if other { not_utf8(&b) } else { c };
            (if marked.is_some() { as_it_is(b) } else { letters(&b, c) }, own(c))
        }
    };
    let (s, old_mac) = with_breaks(s);
    (s, code, old_mac)
}
/// A workbook with the CSV read with these options, ready to edit.
pub fn import(b: &[u8], o: &Options, name: &str) -> Result<(Workbook, crate::edit::Editor), String> {
    import_until(b.to_vec(), o, name, &AtomicBool::new(false))
}
/// What is done with the rows that do not fit in a sheet.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fit {
    /// The sheet is only to be seen: what is missing is said.
    Seen,
    /// Another workbook with those that fit, or with all of them in as many sheets as they need.
    Keep,
    Sheets,
}
/// Sheets that a file can take.
const MOST_SHEETS: usize = 100;
/// Rows that a sheet takes: in the tests, a few.
#[cfg(not(test))]
fn rows_of_a_sheet() -> u32 {
    MAX_ROWS
}
#[cfg(test)]
thread_local! { static FEW: std::cell::Cell<u32> = const { std::cell::Cell::new(MAX_ROWS) }; }
#[cfg(test)]
fn rows_of_a_sheet() -> u32 {
    FEW.get()
}
/// The same, leaving it as soon as `stop` is true.
pub fn import_until(b: Vec<u8>, o: &Options, name: &str, stop: &AtomicBool) -> Result<(Workbook, crate::edit::Editor), String> {
    import_fitting(b, o, name, Fit::Seen, stop)
}
/// The same, choosing what is done with what does not fit in a sheet.
pub fn import_fitting(b: Vec<u8>, o: &Options, name: &str, fit: Fit, stop: &AtomicBool) -> Result<(Workbook, crate::edit::Editor), String> {
    if b.len() as u64 > MAX {
        return Err("El archivo es demasiado grande".into());
    }
    let (s, code, old_mac) = decode_whole(b, o.code);
    let mut q = crate::blank::template(name);
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).map_err(|e| e.to_string())?;
    let mut e = crate::edit::Editor::from_package(q).map_err(|e| e.to_string())?;
    let kind = |c: usize| o.kinds.get(c).copied().unwrap_or(ColumnKind::Standard);
    // The sheet is made here, as reading a file does: written cell by cell it would remember each of them.
    let mut h = Sheet::default();
    let mut long: Vec<usize> = vec![];
    // The style of each format that comes with a value.
    let mut looks: Vec<(Cow<str>, u16)> = vec![];
    let mut tall: Vec<u32> = vec![];
    let (mut f, mut cut, mut result) = (0u32, false, Ok(()));
    // The sheets that are already full, and the cells they have.
    let (most_rows, mut full, mut before) = (rows_of_a_sheet(), vec![], 0);
    each_line(&s, o, &mut |v| {
        if f >= most_rows {
            if fit != Fit::Sheets || full.len() + 1 >= MOST_SHEETS || before + h.cells.len() >= MOST_CELLS {
                cut = true;
                return false;
            }
            before += h.cells.len();
            full.push((std::mem::take(&mut h), long.clone(), std::mem::take(&mut tall)));
            f = 0;
        }
        cut |= v.len() > MOST_FIELDS;
        h.rows.push(Row::new(f, h.cells.len() as u32, None));
        let mut col = 0u32;
        for (c, t) in v.drain(..).enumerate().take(MOST_FIELDS) {
            let k = kind(c);
            if k == ColumnKind::Hide {
                continue;
            }
            if !t.is_empty() {
                if f < 1000 {
                    longest(&mut long, col, t.chars().take(60).count());
                }
                if before + h.cells.len() >= MOST_CELLS {
                    cut = true;
                    break;
                }
                let raw = matches!(k, ColumnKind::Date(_)).then_some(&*t);
                // Amounts are what they are when the file is opened without asking, with their format.
                let amount = if k == ColumnKind::Standard { value(&t, if o.point { b'.' } else { b',' }).filter(|x| matches!(x.1, Look::Number { .. })) } else { None };
                let done = match amount {
                    Some((v, look)) => look_of(&mut e, &mut l, &mut looks, look.code().map(Cow::from)).map(|style| {
                        h.cells.push(Cell { datum: v.to_bits(), col: col as u16, style, kind: Kind::Num, formula: false });
                        h.used = (f + 1, h.used.1.max(col + 1));
                    }),
                    None => put(&mut e, &mut l, &mut h, &mut looks, (f, col), &input(&t, k, o.point), raw),
                };
                match done {
                    Ok(()) => {}
                    Err(x) => {
                        result = Err(x);
                        break;
                    }
                }
                if t.contains('\n') && tall.last() != Some(&f) {
                    tall.push(f);
                }
            }
            col += 1;
        }
        h.end_row();
        f += 1;
        result.is_ok() && !stop.load(Relaxed)
    });
    result?;
    if stop.load(Relaxed) {
        return Err(String::new());
    }
    full.push((h, long, tall));
    // First all of them empty: each one that is added writes those that there are.
    for i in 1..full.len() {
        let name: String = name.chars().take(24).collect();
        e.unrecorded(|e| e.add_named_sheet(&mut l, i - 1, Some(format!("{name} ({})", i + 1))))?;
    }
    for (i, (mut h, long, tall)) in full.into_iter().enumerate() {
        {
            let to = Arc::make_mut(&mut l.sheets[i]);
            h.cells.shrink_to_fit();
            h.rows.shrink_to_fit();
            h.texts.shrink_to_fit();
            (to.cells, to.rows, to.texts, to.used) = (h.cells, h.rows, h.texts, h.used);
        }
        e.made_anew(i);
        e.unrecorded(|e| e.grow_rows(&mut l, i, tall));
        let widths = crate::reader::column_widths(&l.sheets[i], &long);
        for (c, w) in widths.into_iter().enumerate() {
            if w > l.sheets[i].width.size(c as u32) as f32 {
                e.unrecorded(|e| e.width(&mut l, i, c as u32, c as u32, w))?;
            }
        }
    }
    if cut {
        let h = Arc::make_mut(&mut l.sheets[0]);
        if fit == Fit::Seen { h.cut() } else { h.warnings.push(LESS.into()) }
    }
    l.active = 0;
    // Saved again as a CSV, it goes on as it was. If it is not all of it, or not only it, it is another thing.
    if fit == Fit::Seen {
        e.read_from(Origin::read_with(s, code, old_mac, o));
    }
    Ok((l, e))
}
/// The style of a format, made the first time.
fn look_of(e: &mut crate::edit::Editor, l: &mut Workbook, looks: &mut Vec<(Cow<'static, str>, u16)>, format: Option<Cow<'static, str>>) -> Result<u16, String> {
    let Some(k) = format else { return Ok(0) };
    if let Some(x) = looks.iter().find(|x| x.0 == k) {
        return Ok(x.1);
    }
    let n = e.derive(l, 0, &crate::stylize::Restyle::Format(k.to_string()))?;
    looks.push((k, n));
    Ok(n)
}
/// Puts in the sheet being made what would be there if that was typed. `raw` is what stays if it is
/// only a text: a date that does not exist, as the file has it.
fn put(e: &mut crate::edit::Editor, l: &mut Workbook, h: &mut Sheet, looks: &mut Vec<(Cow<'static, str>, u16)>, (f, c): (u32, u32), t: &str, raw: Option<&str>) -> Result<(), String> {
    use crate::eval::Value;
    let (mut x, format) = e.read(l, 0, f, c, t)?;
    if let (Value::Txt(_), Some(raw)) = (&x.value, raw) {
        x = e.read(l, 0, f, c, &format!("'{raw}"))?.0;
    }
    let style = look_of(e, l, looks, format)?;
    let (kind, datum) = match x.value {
        Value::Num(n) => (Kind::Num, n.to_bits()),
        Value::Log(b) => (Kind::Bool, b as u64),
        Value::Error(n) => (Kind::Error, n as u64),
        Value::Txt(t) => {
            let begin = h.texts.len();
            h.texts.push_str(&t);
            (Kind::Inline, (begin as u64) << 24 | t.len() as u64)
        }
        _ => return Ok(()),
    };
    h.cells.push(Cell { datum, col: c as u16, style, kind, formula: false });
    h.used = (f + 1, h.used.1.max(c + 1));
    Ok(())
}
const CUT: &str = "el CSV supera el tamaño de una hoja y se muestra cortado: para tenerlo entero, divídelo en varios archivos";
const LESS: &str = "faltan datos del CSV que no caben en una hoja: el archivo sigue como estaba";
impl Sheet {
    /// What did not fit is only in the file: saving over it what was read would lose it.
    fn cut(&mut self) {
        self.warnings.push(CUT.into());
        self.truncated = true;
    }
}

/// Options to write a sheet as CSV.
#[derive(Clone, PartialEq, Debug)]
pub struct Output {
    pub sep: u8,
    pub code: Encoding,
    /// Quote every text field, not only those that need it.
    pub always_quote: bool,
}
impl Default for Output {
    fn default() -> Self {
        Output { sep: locale_separator(), code: Encoding::Utf8, always_quote: false }
    }
}
/// A sheet as CSV with the given options, with what each cell shows.
pub fn export_with(l: &Workbook, i: usize, o: &Output) -> Vec<u8> {
    let h = &l.sheets[i];
    let sep = o.sep as char;
    let mut s = String::new();
    let last = |f: u32| h.row(f).iter().filter(|c| c.kind != Kind::Blank).map(|c| c.col as u32 + 1).max().unwrap_or(0);
    let (mut rows, mut wide) = (0, 0);
    for f in 0..h.used.0 {
        let n = last(f);
        if n > 0 {
            (rows, wide) = (f + 1, wide.max(n));
        }
    }
    // Every line has the fields of the widest one, as other programs write them: many readers ask for it.
    let even = rows as usize * wide as usize <= crate::csv_save::MAX_FIELDS;
    for f in 0..rows {
        let full = last(f);
        let n = if even { wide } else { full };
        for c in 0..n {
            if c > 0 {
                s.push(sep);
            }
            if c >= full {
                continue;
            }
            let t = l.visible(h, f, c);
            let text = h.cell(f, c).is_some_and(|x| x.kind != Kind::Num);
            // Only the spaces that a format puts around a number go.
            let t = if text { &*t } else { t.trim() };
            if t.starts_with(' ') || t.ends_with(' ') || t.contains([sep, '"', '\n', '\r']) || n == 1 && t.contains(SEPARATORS) || o.always_quote && text && !t.is_empty() {
                s += &format!("\"{}\"", t.replace('"', "\"\""));
            } else {
                s += t;
            }
        }
        s += "\r\n";
    }
    match o.code {
        Encoding::Utf8 => [&[0xEF, 0xBB, 0xBF][..], s.as_bytes()].concat(),
        // Letters that do not exist in the encoding become a question mark.
        code => s.chars().map(|c| encode(c, code).unwrap_or(b'?')).collect(),
    }
}

pub fn open(p: &Path) -> Result<Workbook, Error> {
    open_reading(p).map(|x| x.0)
}
/// The same, with how it has been read.
pub fn open_reading(p: &Path) -> Result<(Workbook, Reading), Error> {
    let io = |e: std::io::Error| Error::Io(e.to_string());
    if std::fs::metadata(p).map_err(io)?.len() > MAX {
        return Err(Error::Large);
    }
    let n = p.file_stem().map_or("Datos".into(), |n| n.to_string_lossy().into_owned());
    let b = marked(std::fs::read(p).map_err(io)?);
    let wide = b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]);
    let (s, code, mixed) = decoded(b);
    let named = s.starts_with("sep=");
    let (l, sep, mark, looks) = read_noting(s, n, prefers_tabs(p));
    let mut r = Reading::of(&l, (sep, mark, named), &looks, code, mixed);
    if wide {
        r.encoding = "UTF-16";
    }
    Ok((l, r))
}

#[cfg(test)]
#[path = "csv_fit_tests.rs"]
mod fit_tests;
#[cfg(test)]
mod tests {
    use super::*;
    /// Looking at eight bytes at a time finds what looking at each one does.
    #[test]
    fn the_first_of_two_bytes() {
        let mut n = 7u32;
        let mut chance = |of: usize| {
            n = n.wrapping_mul(1664525).wrapping_add(1013904223);
            (n >> 16) as usize % of
        };
        // Those next to the ones looked for, and those with the high bit, are what may confuse it.
        let near = [b',' + 1, b'\n' - 1, b',' | 128, b'\n' | 128, 0, 255, b'a', 1, b'+', 0x0b, b',', b'\n'];
        for len in 0..40 {
            for _ in 0..200 {
                // One in twenty is one of them.
                let b: Vec<u8> = (0..len).map(|_| if chance(20) == 0 { near[10 + chance(2)] } else { near[chance(10)] }).collect();
                assert_eq!(either(&b, b',', b'\n'), b.iter().position(|x| *x == b',' || *x == b'\n'), "{b:?}");
            }
        }
        assert_eq!(either(b"aaaaaaaaaaaaaaaaaaa\n,", b',', b'\n'), Some(19));
        assert_eq!(either("áéíóúñü€".as_bytes(), b',', b'\n'), None);
    }
    fn v(l: &Workbook, f: u32, c: u32) -> String {
        l.visible(&l.sheets[0], f, c)
    }
    #[test]
    fn decimal_comma() {
        assert_eq!(separator("1,5;2,5;3,5\n4,5;5,5;6,5\n", false), b';');
        assert_eq!(separator("1,5;2,5;3,5", false), b';');
        assert_eq!(separator("a,b,c\n\"x;y\",2,3\n", false), b',');
        assert_eq!(separator("a;b\n\n1;2\n", false), b';');
        assert_eq!(separator(&"1,25;2,25;3\n".repeat(20_000), false), b';');
        assert_eq!(separator("a\tb\n1,2\t3\n", false), b'\t');
    }
    #[test]
    fn separators_and_quotes() {
        let l = read("a;b\n1,5;\"x;\"\"y\"\"\nz\"\r\n".into(), "n".into());
        assert_eq!((v(&l, 1, 0), v(&l, 1, 1)), ("1,5".into(), "x;\"y\"\nz".into()));
        assert_eq!(l.sheets[0].used, (2, 2));
        assert_eq!(v(&read("a,b\n1,2".into(), "".into()), 1, 1), "2");
        assert_eq!(v(&read("a\tb".into(), "".into()), 0, 1), "b");
        assert_eq!(l.sheets[0].cell(1, 0).unwrap().kind, Kind::Num);
    }
    #[test]
    fn tabs_win_when_the_name_says_so() {
        let s = "a;b;c\tx\n1;2;3\ty\n";
        assert_eq!(v(&read(s.into(), "".into()), 0, 0), "a");
        assert_eq!(v(&read_with(s.into(), "".into(), true), 1, 1), "y");
        assert_eq!(v(&read_with("a;b\n".into(), "".into(), true), 0, 1), "b");
        assert!(prefers_tabs(Path::new("/x/a.TAB")) && !prefers_tabs(Path::new("/x/a.csv")));
    }
    #[test]
    fn encodings() {
        assert_eq!(decode(b"a\xf1o 5\x80".to_vec()), "año 5€");
        assert_eq!(decode("\u{feff}año".as_bytes().to_vec()), "año");
    }
    #[test]
    fn import_with_options() {
        let b = b"titulo\nfecha|nombre|importe|nota\n03/04/2024|'a|b'|1,234.5|x\n12/31/2023|O\xd1A|-2.5|=1+1\n";
        let (o, doubt) = detect(b);
        assert!(doubt);
        assert_eq!(o.code, Encoding::Windows1252);
        let o = Options { sep: b'|', quotes: Some(b'\''), from: 1, point: true, kinds: vec![ColumnKind::Date(1), ColumnKind::Standard, ColumnKind::Standard, ColumnKind::Hide], ..o };
        let s = decode_with(b, o.code);
        assert_eq!(fields(&s, &o, 10)[1], vec!["03/04/2024", "a|b", "1,234.5", "x"]);
        let (l, mut e) = import(b, &o, "datos").unwrap();
        let ve = |a: &str| {
            let p = crate::cell_ref(a).unwrap();
            l.visible(&l.sheets[0], p.0, p.1)
        };
        assert_eq!((ve("A2"), ve("B2"), ve("A3"), ve("B3"), ve("D2")), ("04/03/2024".into(), "a|b".into(), "31/12/2023".into(), "OÑA".into(), "".into()));
        assert_eq!(l.sheets[0].cell(1, 2).unwrap().kind, Kind::Num);
        assert_eq!(ve("C3"), "-2,5");
        // It saves as a normal workbook.
        assert!(e.bytes(&l).is_ok());
        let o2 = Options { sep: b' ', join: true, quotes: None, from: 0, ..o };
        assert_eq!(fields("a   b \"c\n", &o2, 5), vec![vec!["a", "b", "\"c"]]);
        assert_eq!(decode_with(b"\xa4", Encoding::Iso885915), "€");
        // With the mark of UTF-8 and a letter that is not of it.
        for (c, _) in ENCODINGS {
            // UTF-16 without its mark, whatever is chosen.
            for bytes in [u16::to_le_bytes as fn(u16) -> [u8; 2], u16::to_be_bytes] {
                let b: Vec<u8> = "uno;año\n".encode_utf16().flat_map(bytes).collect();
                assert_eq!(decode_with(&b, c), "uno;año\n");
                assert_eq!((detect(&b).0.sep, detect(&b).1), (b';', false));
            }
            assert!(decode_with(b"\xef\xbb\xbfuno;a\xf1o", c).ends_with("uno;año"), "{c:?}");
        }
    }
    /// Changing how the dates are read does not change what the amounts are.
    #[test]
    fn amounts_are_the_same_with_the_dialog() {
        let s = "d,a\n12/31/2026,\"2,150.00\"\n1/2/2026,\"(1,200.00)\"\n1/3/2026,\"$1,725.43\"\n1/4/2026,-38.40\n1/5/2026,7\n1/6/2026,007\n1/7/2026,5%\n";
        let o = Options { kinds: vec![ColumnKind::Date(1), ColumnKind::Standard], ..detect(s.as_bytes()).0 };
        assert!(o.point && !detect(b"a;b\n1,5;2\n").0.point);
        let (l, plain) = (import(s.as_bytes(), &o, "n").unwrap().0, read(s.into(), "n".into()));
        let see = |l: &Workbook| (1..8).map(|f| (v(l, f, 1), l.sheets[0].cell(f, 1).unwrap().kind)).collect::<Vec<_>>();
        assert_eq!(see(&l), see(&plain));
        assert_eq!((v(&l, 2, 1), v(&l, 1, 0)), ("-1.200,00".into(), "31/12/2026".into()));
    }
    #[test]
    fn export_options() {
        let l = read("a;1,5\n\"x\ty\";€\n".into(), "n".into());
        let o = Output { sep: b'\t', code: Encoding::Iso885915, always_quote: true };
        assert_eq!(export_with(&l, 0, &o), b"\"a\"\t1,5\r\n\"x\ty\"\t\"\xa4\"\r\n".to_vec());
    }
    #[test]
    fn columns_that_are_numbers() {
        let n = |t: &str| input(t, ColumnKind::Number, false);
        for (t, r) in [("007", "7"), ("1.234,50-", "-1234,50"), ("(1 234,5)", "-1234,5"), ("€ -5", "-5"), ("-5 €", "-5"), ("+34600", "34600"), ("0,50", "0,50"), (",5", "0,5"), ("1'234'567", "1234567"), ("12,5 %", "12,5%"), ("000", "0")] {
            assert_eq!(n(t), r, "{t}");
        }
        // What is not one stays as it came.
        for t in ["", "-", "1.23", "1,2,3", "12.34.567", "--5", "(-5)", "=1+1", "5 kg", "1.2345", "€", "٣"] {
            assert_eq!(n(t), format!("'{t}"), "{t}");
        }
        assert_eq!(input("1,234.5", ColumnKind::Number, true), "1234,5");
    }
    /// Accepting the dialog as it comes does not take the zeros of the codes.
    #[test]
    fn codes_keep_their_zeros() {
        for t in ["007", "0034600", "1234567890123456"] {
            assert_eq!(input(t, ColumnKind::Standard, false), format!("'{t}"));
        }
        for (t, r) in [("0", "0"), ("0,5", "0,5"), ("12", "12"), ("-3,25", "-3,25")] {
            assert_eq!(input(t, ColumnKind::Standard, false), r);
        }
        let (o, _) = detect(b"cod;n\n007;5\n");
        let (l, _) = import(b"cod;n\n007;5\n", &o, "n").unwrap();
        assert_eq!((v(&l, 1, 0), v(&l, 1, 1)), ("007".into(), "5".into()));
    }
    #[test]
    fn dates_with_time_and_without_separators() {
        let d = |t: &str, o| input(t, ColumnKind::Date(o), false);
        for (t, o, r) in [("20261231", 2, "31/12/2026"), ("31122026", 0, "31/12/2026"), ("123126", 1, "31/12/26"), ("2026-12-31T10:30:15.250Z", 0, "31/12/2026 10:30:15"), ("12/31/2026 9:05", 1, "31/12/2026 9:05")] {
            assert_eq!(d(t, o), r, "{t}");
        }
        for t in ["31/13/2026", "00/01/2026", "1/2", "2026", "1/2/026", "31/12/2026 pronto", "31/12/2026 10:30 h", "1/2/3/4", "", "ñ/1/2026"] {
            assert_eq!(d(t, 0), format!("'{t}"), "{t}");
        }
        let o = Options { kinds: vec![ColumnKind::Date(2), ColumnKind::Number, ColumnKind::Hide, ColumnKind::Text], ..detect(b"a;b\n").0 };
        let (l, _) = import("20261231;007;x;007\n2026-01-05 10:30;(3,5);x;1\n".as_bytes(), &o, "n").unwrap();
        let k = |f, c| l.sheets[0].cell(f, c).unwrap().kind;
        assert_eq!([v(&l, 0, 0), v(&l, 0, 1), v(&l, 0, 2), v(&l, 1, 0), v(&l, 1, 1)], ["31/12/2026", "7", "007", "05/01/2026 10:30", "-3,5"]);
        assert!(k(0, 0) == Kind::Num && k(0, 1) == Kind::Num && k(1, 0) == Kind::Num && k(0, 2) != Kind::Num);
        // Days and times that do not exist stay as they came.
        let (l, _) = import("2026-02-31;1\n2026-01-05 77:80;1\n".as_bytes(), &o, "n").unwrap();
        assert_eq!([v(&l, 0, 0), v(&l, 1, 0)], ["2026-02-31", "2026-01-05 77:80"]);
        // With the line breaks of any other text, or it could not be saved.
        let (l, mut e) = import(b"\"2026-02-31\r\";1\n\"a\rb\";1\n", &o, "n").unwrap();
        assert_eq!([v(&l, 0, 0), v(&l, 1, 0)], ["2026-02-31\n", "a\nb"]);
        assert!(e.bytes(&l).is_ok());
    }
    /// The encoding is guessed by the start of the file, that may have no accents.
    #[test]
    fn accents_after_the_start() {
        let start = "uno;dos\n".repeat(9000);
        let file = |end: &[u8]| [start.as_bytes(), end].concat();
        let last = |b: &[u8]| {
            let (o, _) = detect(b);
            assert_eq!(o.code, Encoding::Utf8);
            let (l, _) = import(b, &o, "n").unwrap();
            v(&l, 9000, 0)
        };
        assert_eq!(last(&file(b"a\xF1o \x80;x")), "año €");
        assert_eq!(last(&file("año €;x".as_bytes())), "año €");
        // Mostly UTF-8: only what is broken is lost.
        assert_eq!(last(&file(b"a\xC3\xB1o \xF1;x")), "año \u{fffd}");
    }
    #[test]
    fn fixed_width() {
        let s = "Código  Año  Importe\r\n0001 ñu 2026   12,50\r\n0002    2025 1.000,00\r\n\r\n12\r\n";
        assert_eq!(suggest_cuts(s, 0), vec![8, 13]);
        assert_eq!(suggest_cuts("  a  b\n  c  d", 0), vec![5]);
        assert!(suggest_cuts("", 0).is_empty() && suggest_cuts("abc", 9).is_empty());
        let o = Options { cuts: Some(vec![13, 8, 8, 0]), from: 1, kinds: vec![ColumnKind::Text], ..detect(s.as_bytes()).0 };
        assert_eq!(fields(s, &o, 9), vec![vec!["0001 ñu", "2026", "12,50"], vec!["0002", "2025", "1.000,00"], vec![""], vec!["12"]]);
        let (l, mut e) = import(s.as_bytes(), &o, "n").unwrap();
        assert_eq!([v(&l, 0, 0), v(&l, 1, 2), v(&l, 3, 0)], ["0001 ñu", "1.000,00", "12"]);
        assert!(e.bytes(&l).is_ok());
        // Without cuts it is a single column, and with many more than fit nothing is lost.
        assert_eq!(fields("a b;c", &Options { cuts: Some(vec![]), ..o.clone() }, 9), Vec::<Vec<String>>::new());
        assert_eq!(fields("a b;c", &Options { cuts: Some(vec![]), from: 0, ..o.clone() }, 9), vec![vec!["a b;c"]]);
        let long = "x".repeat(20_000);
        let many = fields(&long, &Options { cuts: Some((0..u32::MAX).step_by(1).take(40_000).collect()), from: 0, ..o }, 1).remove(0);
        assert_eq!((many.len(), many.concat().len()), (MAX_COLS as usize, 20_000));
    }
    /// CSV=/path/file.csv cargo test --release -p spreadsheet time_import -- --ignored --nocapture
    #[test]
    #[ignore]
    fn time_import() {
        let b = std::fs::read(std::env::var("CSV").unwrap()).unwrap();
        let t = std::time::Instant::now();
        let (o, _) = detect(&b);
        // CUT=12 reads it with fixed width, a column every so many letters.
        let cuts = std::env::var("CUT").ok().and_then(|c| c.parse().ok()).map(|c: u32| (1..9).map(|k| k * c).collect());
        // KINDS=1302 are the types of the columns, by their number.
        let kinds = std::env::var("KINDS").unwrap_or_default().bytes().map(|k| ColumnKind::ALL[(k - b'0') as usize]).collect();
        let (l, mut e) = import(&b, &Options { cuts, kinds, ..o }, "x").unwrap();
        eprintln!("importar {} filas: {:?}", l.sheets[0].used.0, t.elapsed());
        if let Ok(p) = std::env::var("OUT") {
            std::fs::write(p, e.bytes(&l).unwrap()).unwrap();
        }
    }
    /// What is imported is as if it had been typed: it is changed, undone, saved and opened again.
    #[test]
    fn imported_and_then_changed() {
        let b = "Fecha;Vale;Nota;Error\n2026-01-05;VERDADERO;\"dos\nlíneas\";#N/A\n5 €;12,50%;=1+1;1.234,50\n\n;;último\n";
        let (mut l, mut e) = import(b.as_bytes(), &detect(b.as_bytes()).0, "n").unwrap();
        // The same as typing it cell by cell.
        let (mut m, mut t) = crate::pivot::tests::workbook(&[""]);
        let o = detect(b.as_bytes()).0;
        t.write(&mut m, 0, fields(b, &o, 99).into_iter().enumerate().flat_map(|(f, r)| r.into_iter().enumerate().map(move |(c, x)| (f as u32, c as u32, input(&x, ColumnKind::Standard, false)))).collect()).unwrap();
        let all = |l: &Workbook| (0..5).flat_map(|f| (0..4).map(move |c| (f, c))).map(|(f, c)| (v(l, f, c), l.sheets[0].cell(f, c).map(|x| x.kind))).collect::<Vec<_>>();
        let was = all(&l);
        assert_eq!(was, all(&m));
        assert_eq!(l.sheets[0].used, (5, 4));
        assert!(e.undo(&mut l, false).is_none());
        e.write(&mut l, 0, vec![(0, 0, "Otra".into()), (3, 1, "7".into())]).unwrap();
        e.undo(&mut l, false).unwrap();
        assert_eq!(all(&l), was);
        e.write(&mut l, 0, vec![(3, 1, "7".into())]).unwrap();
        let saved = e.bytes(&l).unwrap();
        testdir::package::check("an imported CSV", &saved);
        let r = Workbook::from_package(&mut ooxml::Package::from_bytes(saved).unwrap(), &mut |_| {}).unwrap();
        assert_eq!(v(&r, 3, 1), "7");
        assert_eq!(all(&r).iter().map(|x| x.0.clone()).collect::<Vec<_>>(), all(&l).iter().map(|x| x.0.clone()).collect::<Vec<_>>());
    }
    /// Characters that XML does not allow are saved too, imported or typed.
    #[test]
    fn characters_that_xml_does_not_allow() {
        let t = "a\u{FFFF}b\u{FFFE}\u{1}c_x0041_";
        let (mut l, mut e) = import(t.as_bytes(), &detect(t.as_bytes()).0, "n").unwrap();
        e.write(&mut l, 0, vec![(1, 0, t.into())]).unwrap();
        let saved = e.bytes(&l).unwrap();
        testdir::package::check("odd characters", &saved);
        let r = Workbook::from_package(&mut ooxml::Package::from_bytes(saved).unwrap(), &mut |_| {}).unwrap();
        assert_eq!([r.sheets[0].cell(0, 0), r.sheets[0].cell(1, 0)].map(|c| r.raw(&r.sheets[0], c.unwrap()).to_string()), [t, t]);
    }
    /// Capitals are wider than the digits a width is counted in.
    #[test]
    fn a_column_of_capitals_is_seen_whole() {
        let l = read("Concepto;Importe\nMERCADONA 4412;-84,12\n1234567890;2\n".into(), "n".into());
        assert!(l.sheets[0].width.size(0) > 120., "{}", l.sheets[0].width.size(0));
    }
    /// A line without an end, of separators or of letters, and a sheet that is longer than one can be.
    #[test]
    fn lines_without_end() {
        let o = detect(b"a;b").0;
        assert_eq!(fields("a;b\n1;2;", &o, 9), vec![vec!["a", "b"], vec!["1", "2"]]);
        let t = testdir::CpuTimer::start();
        let many = "1;".repeat(3_000_000);
        assert_eq!(fields(&many, &o, 1)[0].len(), MOST_FIELDS + 1);
        let (l, _) = import(many.as_bytes(), &o, "n").unwrap();
        assert_eq!((l.sheets[0].used, l.sheets[0].warnings.len()), ((1, MAX_COLS), 1));
        let (l, _) = import(";".repeat(MAX_COLS as usize - 1).as_bytes(), &o, "n").unwrap();
        assert!(l.sheets[0].warnings.is_empty());
        // Longer than a cell can hold: it is said, and nothing is made.
        let letters = "x".repeat(3_000_000);
        assert!(import(letters.as_bytes(), &o, "n").is_err_and(|e| e.contains("32.767")));
        assert!(suggest_cuts(&letters, 0).is_empty());
        let (l, _) = import("1\n".repeat(MAX_ROWS as usize + 5).as_bytes(), &o, "n").unwrap();
        assert_eq!((l.sheets[0].used.0, l.sheets[0].warnings.len()), (MAX_ROWS, 1));
        assert!(t.elapsed().as_secs() < 30, "{:?}", t.elapsed());
        assert_eq!(import_until(b"1;2".to_vec(), &o, "n", &AtomicBool::new(true)).err().as_deref(), Some(""));
    }
    #[test]
    fn garbage() {
        for s in ["", "\"", "\"\"\"", "\n\n", "sep=", "sep=;", ";;;", "\"a"] {
            read(s.into(), "".into());
        }
    }
}
