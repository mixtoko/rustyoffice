//! CSV: numbers, amounts and dates are values shown as they were written, and the rest is text.
use crate::csv_values::{decimal_mark, plain_figure, same, shown, value, Look};
use crate::styles::{Style, Styles};
use crate::{Cell, Axis, Error, Row, Sheet, Workbook, Kind, MAX_COLS, MAX_ROWS};
use std::path::Path;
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

pub fn decode(b: Vec<u8>) -> String {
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
        Err(e) => e
            .into_bytes()
            .into_iter()
            .map(decode_byte)
            .collect(),
    }
}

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
    (sep, min == 0 && !same)
}

pub fn read(s: String, name: String) -> Workbook {
    read_with(s, name, false)
}
/// Keeps the letters of the longest text of a column, for its width.
fn longest(long: &mut Vec<usize>, c: u32, letters: usize) {
    if long.len() <= c as usize {
        long.resize(c as usize + 1, 0);
    }
    long[c as usize] = long[c as usize].max(letters);
}
/// The style of a look: its position in `looks` plus one, or none if it is plain.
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
    h.rows.push(Row::new(0, 0, None));
    while i < b.len() {
        if f >= MAX_ROWS {
            cut = true;
            break;
        }
        // Most figures of a file are only digits with some decimals: read where they are.
        if let Some((v, look, len)) = plain_figure(&b[i..], mark, sep).filter(|_| c < MAX_COLS && h.cells.len() < u32::MAX as usize) {
            if f < 1000 {
                longest(&mut long, c, len);
            }
            let style = look_style(&mut looks, look);
            h.cells.push(Cell { datum: v.to_bits(), col: c as u16, style, kind: Kind::Num, formula: false });
            h.used = (f + 1, h.used.1.max(c + 1));
            i += len;
            // Kept apart from the figure: `plain_figure` only stops at a carriage return that ends the line.
            i += (b.get(i) == Some(&b'\r')) as usize;
        } else {
            let begin = h.texts.len();
            if b[i] == b'"' {
                i += 1;
                loop {
                    let k = b[i..].iter().position(|x| *x == b'"').map_or(b.len(), |k| i + k);
                    h.texts.push_str(&s[i..k]);
                    i = (k + 1).min(b.len());
                    if b.get(i) == Some(&b'"') {
                        h.texts.push('"');
                        i += 1;
                    } else {
                        break;
                    }
                }
            }
            let k = b[i..].iter().position(|x| *x == sep || *x == b'\n').map_or(b.len(), |k| i + k);
            h.texts.push_str(s[i..k].trim_end_matches('\r'));
            i = k;
            let n = h.texts.len() - begin;
            if c >= MAX_COLS || n >= 1 << 24 || h.cells.len() >= u32::MAX as usize {
                h.texts.truncate(begin);
                cut = true;
            } else if n > 0 {
                let t = &h.texts[begin..];
                let number = value(t, mark);
                if f < 1000 {
                    let l = t.lines().map(|l| l.chars().take(60).count()).max().unwrap_or(0);
                    longest(&mut long, c, l);
                }
                let (kind, datum, style) = match number {
                    Some((v, look)) => {
                        let style = look_style(&mut looks, look);
                        h.texts.truncate(begin);
                        (Kind::Num, v.to_bits(), style)
                    }
                    None => (Kind::Inline, (begin as u64) << 24 | n as u64, 0),
                };
                h.cells.push(Cell { datum, col: c as u16, style, kind, formula: false });
                h.used = (f + 1, h.used.1.max(c + 1));
            }
        }
        match b.get(i) {
            Some(b'\n') => {
                f += 1;
                c = 0;
                i += 1;
                h.end_row();
                h.rows.push(Row::new(f, h.cells.len() as u32, None));
            }
            Some(_) => {
                c += 1;
                i += 1;
            }
            None => {}
        }
    }
    h.end_row();
    h.cells.shrink_to_fit();
    h.rows.shrink_to_fit();
    h.texts.shrink_to_fit();
    let widths = long.iter().enumerate().map(|(i, n)| (i as u32, i as u32 + 1, (*n as f32 * 7. + 12.).clamp(40., 420.)));
    h.width = Axis::new(64., widths.collect());
    if cut {
        h.warnings.push("el CSV supera el tamaño de una hoja y se muestra cortado".into());
    }
    let mut e = Styles::basic(Default::default());
    let format = e.add_format("General");
    e.add(Style { format, ..Default::default() });
    for x in looks {
        let format = e.add_format(&x.code().unwrap_or_default());
        e.add(Style { format, ..Default::default() });
    }
    Workbook { sheets: vec![Arc::new(h)], styles: Arc::new(e), csv: true, ..Default::default() }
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
enum Code {
    Utf8(bool),
    Utf16(bool),
    Windows,
}
/// The original file, to change only the lines that need it.
pub struct Origin {
    s: String,
    code: Code,
    sep: u8,
    mark: u8,
    brk: &'static str,
}
/// What a field says, without its quotes.
fn unquoted(t: &str) -> std::borrow::Cow<'_, str> {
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
        let code = match &b[..] {
            [0xFF, 0xFE, ..] => Code::Utf16(true),
            [0xFE, 0xFF, ..] => Code::Utf16(false),
            [0xEF, 0xBB, 0xBF, ..] => Code::Utf8(true),
            _ if std::str::from_utf8(&b).is_ok() => Code::Utf8(false),
            _ => Code::Windows,
        };
        let s = decode(b);
        let brk = if s.contains("\r\n") { "\r\n" } else { "\n" };
        let sep = separator(&s, tabs);
        let begin = if s.starts_with("sep=") { s.find('\n').map_or(s.len(), |x| x + 1) } else { 0 };
        Origin { mark: decimal_mark(&s[begin..], sep), sep, s, code, brk }
    }
    /// The fields of the line that starts at `i`, and where it ends.
    fn line(&self, mut i: usize) -> (Vec<&str>, usize) {
        let b = self.s.as_bytes();
        let mut v = vec![];
        loop {
            let z = field_end(b, i, self.sep);
            v.push(self.s[i..z].trim_end_matches('\r'));
            i = z;
            if b.get(i) != Some(&self.sep) {
                return (v, i);
            }
            i += 1;
        }
    }
    /// The file with sheet `n` as it is now: what has not changed keeps its own letters.
    pub fn write(&self, l: &Workbook, n: usize) -> Vec<u8> {
        let (s, b, h) = (&self.s, self.s.as_bytes(), &l.sheets[n]);
        let mut o = String::with_capacity(s.len() + 1024);
        let begin = if s.starts_with("sep=") { s.find('\n').map_or(b.len(), |x| x + 1) } else { 0 };
        o.push_str(&s[..begin]);
        let sep = self.sep as char;
        let row = |f: u32, old: &[&str], cut: usize, o: &mut String| {
            let last = h.row(f).iter().filter(|c| c.kind != Kind::Blank).map(|c| c.col as usize + 1).max().unwrap_or(0);
            for c in 0..old.len().saturating_sub(cut).max(last) {
                if c > 0 {
                    o.push(sep);
                }
                if let Some(t) = old.get(c).filter(|t| same(l, h, f, h.cell(f, c as u32), &unquoted(t), self.mark)) {
                    o.push_str(t);
                    continue;
                }
                let t = if h.cell(f, c as u32).is_some() { shown(l, h, f, c as u32, self.mark) } else { String::new() };
                if t.contains([sep, '"', '\n', '\r']) || t.starts_with(' ') || t.ends_with(' ') {
                    *o += &format!("\"{}\"", t.replace('"', "\"\""));
                } else {
                    o.push_str(&t);
                }
            }
        };
        // Columns deleted since then leave no empty fields behind.
        let (mut i, mut wide) = (begin, 0);
        while i < b.len() {
            let (v, end) = self.line(i);
            wide = wide.max(v.iter().rposition(|t| !t.is_empty()).map_or(0, |c| c + 1));
            i = end + 1;
        }
        let (mut rows, mut cols) = (0, 0);
        for f in 0..h.used.0 {
            if let Some(c) = h.row(f).iter().rfind(|c| c.kind != Kind::Blank) {
                (rows, cols) = (f + 1, cols.max(c.col as usize + 1));
            }
        }
        let cut = wide.saturating_sub(cols);
        let (mut i, mut f) = (begin, 0);
        while i < b.len() {
            let (v, end) = self.line(i);
            // Rows deleted from the end, neither.
            if f < rows || v.iter().all(|t| t.is_empty()) {
                row(f, &v, cut, &mut o);
                o.push_str(if s[..end].ends_with('\r') { "\r" } else { "" });
                o.push_str(if end < b.len() { "\n" } else { "" });
            }
            i = end + 1;
            f += 1;
        }
        // New rows, below what was there.
        for n in f..rows {
            let mut t = String::new();
            row(n, &[], 0, &mut t);
            if t.is_empty() {
                continue;
            }
            if !o.is_empty() && !o.ends_with('\n') {
                o.push_str(self.brk);
            }
            while f < n {
                o.push_str(self.brk);
                f += 1;
            }
            o.push_str(&t);
            o.push_str(self.brk);
            f = n + 1;
        }
        match self.code {
            Code::Windows => {
                if let Some(v) = o.chars().map(encode_char).collect::<Option<Vec<u8>>>() {
                    return v;
                }
                // There are letters that do not fit in the previous encoding.
                [&[0xEF, 0xBB, 0xBF], o.as_bytes()].concat()
            }
            Code::Utf8(mark) => [if mark { &[0xEF, 0xBB, 0xBF][..] } else { &[] }, o.as_bytes()].concat(),
            Code::Utf16(le) => {
                let u = |x: u16| if le { x.to_le_bytes() } else { x.to_be_bytes() };
                std::iter::once(0xFEFF).chain(o.encode_utf16()).flat_map(u).collect()
            }
        }
    }
}

/// The list separator of CSV files in the locale: `;` where the decimal is a comma.
pub fn locale_separator() -> u8 {
    if ooxml::regional::current().decimal == ',' { b';' } else { b',' }
}
/// A sheet as CSV, with what is shown in each cell.
pub fn export(l: &Workbook, i: usize) -> Vec<u8> {
    let h = &l.sheets[i];
    let sep = locale_separator() as char;
    let mut s = String::from("\u{feff}");
    for f in 0..h.used.0 {
        let row = h.row(f);
        let n = row.iter().filter(|c| c.kind != Kind::Blank).map(|c| c.col as u32 + 1).max().unwrap_or(0);
        for c in 0..n {
            if c > 0 {
                s.push(sep);
            }
            let t = l.visible(h, f, c);
            let t = t.trim();
            if t.contains([sep, '"', '\n', '\r']) {
                s += &format!("\"{}\"", t.replace('"', "\"\""));
            } else {
                s += t;
            }
        }
        s += "\r\n";
    }
    s.into_bytes()
}

// ---------- Import with options, like the dialog of Calc ----------

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Encoding {
    Utf8,
    Windows1252,
    Iso885915,
}
pub const ENCODINGS: [(Encoding, &str); 3] = [(Encoding::Utf8, "UTF-8"), (Encoding::Windows1252, "Windows-1252"), (Encoding::Iso885915, "ISO-8859-15")];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ColumnKind {
    Standard,
    Text,
    /// Order of the parts: 0 day-month-year, 1 month-day-year, 2 year-month-day.
    Date(u8),
    /// The column is left out.
    Hide,
}
impl ColumnKind {
    pub const ALL: [ColumnKind; 6] = [ColumnKind::Standard, ColumnKind::Text, ColumnKind::Date(0), ColumnKind::Date(1), ColumnKind::Date(2), ColumnKind::Hide];
    pub fn name(self) -> &'static str {
        match self {
            ColumnKind::Standard => "Estándar",
            ColumnKind::Text => "Texto",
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
/// The text of the file in the chosen encoding. A byte order mark wins over the choice.
pub fn decode_with(b: &[u8], c: Encoding) -> String {
    if b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]) || b.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return decode(b.to_vec());
    }
    match c {
        Encoding::Utf8 => String::from_utf8_lossy(b).into_owned(),
        Encoding::Windows1252 => b.iter().map(|x| decode_byte(*x)).collect(),
        Encoding::Iso885915 => b.iter().map(|x| iso15(*x)).collect(),
    }
}
/// Guesses the options from the start of the file. True if the guess is doubtful.
pub fn detect(b: &[u8]) -> (Options, bool) {
    let sample = &b[..b.len().min(64 * 1024)];
    // A cut in the middle of a letter is not a wrong encoding.
    // Windows-1252 is the usual alternative, so a non UTF-8 file is not a doubt by itself.
    let utf8 = match std::str::from_utf8(sample) {
        Ok(_) => true,
        Err(e) => e.error_len().is_none(),
    };
    let code = if utf8 { Encoding::Utf8 } else { Encoding::Windows1252 };
    let s = decode_with(sample, code);
    let (sep, doubt) = separator_and_doubt(&s);
    let from = s.starts_with("sep=") as u32;
    // With a `;` the decimals are commas (European files); otherwise English ones use points.
    let point = ooxml::regional::current().decimal == '.' && sep != b';';
    (Options { sep, quotes: Some(b'"'), code, from, point, join: false, kinds: vec![] }, doubt)
}
/// Lines of fields, from `o.from`, at most `max`.
pub fn fields(s: &str, o: &Options, max: usize) -> Vec<Vec<String>> {
    let b = s.as_bytes();
    let (mut v, mut row, mut i, mut n) = (vec![], vec![], 0, 0u32);
    let mut t = String::new();
    while i < b.len() && v.len() < max {
        t.clear();
        let mut quoted = false;
        if o.quotes == Some(b[i]) {
            let q = b[i];
            quoted = true;
            i += 1;
            loop {
                let k = b[i..].iter().position(|x| *x == q).map_or(b.len(), |k| i + k);
                t.push_str(&s[i..k]);
                i = (k + 1).min(b.len());
                if b.get(i) == Some(&q) {
                    t.push(q as char);
                    i += 1;
                } else {
                    break;
                }
            }
        }
        let k = b[i..].iter().position(|x| *x == o.sep || *x == b'\n').map_or(b.len(), |k| i + k);
        t.push_str(s[i..k].trim_end_matches('\r'));
        i = k;
        if !(o.join && t.is_empty() && !quoted && b.get(i) == Some(&o.sep)) {
            row.push(t.clone());
        }
        if b.get(i) != Some(&o.sep) {
            if n >= o.from {
                v.push(std::mem::take(&mut row));
            }
            row.clear();
            n += 1;
        }
        i += 1;
    }
    v
}
/// A date written in the given order, as the day/month/year that the sheet understands.
fn dmy_date(t: &str, order: u8) -> Option<String> {
    let p: Vec<&str> = t.trim().split(['/', '-', '.']).collect();
    let [a, b, c] = p[..] else { return None };
    if [a, b, c].iter().any(|x| x.is_empty() || x.len() > 4 || !x.bytes().all(|y| y.is_ascii_digit())) {
        return None;
    }
    let (d, m, y) = match order {
        0 => (a, b, c),
        1 => (b, a, c),
        _ => (c, b, a),
    };
    // As the locale types it.
    Some(if ooxml::regional::current().day_first { format!("{d}/{m}/{y}") } else { format!("{m}/{d}/{y}") })
}
/// The text to write in a cell for a field of the given type.
pub(crate) fn input(t: &str, kind: ColumnKind, point: bool) -> String {
    match kind {
        ColumnKind::Text => format!("'{t}"),
        ColumnKind::Date(o) => dmy_date(t, o).unwrap_or_else(|| format!("'{t}")),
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
/// A workbook with the CSV read with these options, ready to edit.
pub fn import(b: &[u8], o: &Options, name: &str) -> Result<(Workbook, crate::edit::Editor), String> {
    if b.len() as u64 > MAX {
        return Err("El archivo es demasiado grande".into());
    }
    let s = decode_with(b, o.code);
    let rows = fields(&s, o, MAX_ROWS as usize);
    drop(s);
    let mut q = crate::blank::template(name);
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).map_err(|e| e.to_string())?;
    let mut e = crate::edit::Editor::from_package(q).map_err(|e| e.to_string())?;
    let kind = |c: usize| o.kinds.get(c).copied().unwrap_or(ColumnKind::Standard);
    let mut batch: Vec<(u32, u32, String)> = vec![];
    let mut long: Vec<usize> = vec![];
    for (f, v) in rows.into_iter().enumerate() {
        let mut col = 0u32;
        for (c, t) in v.into_iter().enumerate() {
            let k = kind(c);
            if k == ColumnKind::Hide {
                continue;
            }
            if col >= MAX_COLS {
                break;
            }
            if !t.is_empty() {
                if f < 1000 {
                    if long.len() <= col as usize {
                        long.resize(col as usize + 1, 0);
                    }
                    long[col as usize] = long[col as usize].max(t.chars().take(60).count());
                }
                batch.push((f as u32, col, input(&t, k, o.point)));
            }
            col += 1;
        }
        if batch.len() >= 500_000 {
            e.unrecorded(|e| e.write(&mut l, 0, std::mem::take(&mut batch)))?;
        }
    }
    e.unrecorded(|e| e.write(&mut l, 0, batch))?;
    for (c, n) in long.into_iter().enumerate() {
        let w = (n as f32 * 7. + 12.).clamp(40., 420.);
        if w > l.sheets[0].width.size(c as u32) as f32 {
            e.unrecorded(|e| e.width(&mut l, 0, c as u32, c as u32, w))?;
        }
    }
    Ok((l, e))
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
    for f in 0..h.used.0 {
        let row = h.row(f);
        let n = row.iter().filter(|c| c.kind != Kind::Blank).map(|c| c.col as u32 + 1).max().unwrap_or(0);
        for c in 0..n {
            if c > 0 {
                s.push(sep);
            }
            let t = l.visible(h, f, c);
            let t = t.trim();
            let text = h.cell(f, c).is_some_and(|x| x.kind != Kind::Num);
            if t.contains([sep, '"', '\n', '\r']) || o.always_quote && text && !t.is_empty() {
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
        Encoding::Windows1252 => s.chars().map(|c| encode_char(c).unwrap_or(b'?')).collect(),
        Encoding::Iso885915 => s
            .chars()
            .map(|c| match c {
                '€' => 0xA4,
                'Š' => 0xA6,
                'š' => 0xA8,
                'Ž' => 0xB4,
                'ž' => 0xB8,
                'Œ' => 0xBC,
                'œ' => 0xBD,
                'Ÿ' => 0xBE,
                '\u{A4}' | '\u{A6}' | '\u{A8}' | '\u{B4}' | '\u{B8}' | '\u{BC}'..='\u{BE}' => b'?',
                c if (c as u32) < 0x100 && !(0x80..0xA0).contains(&(c as u32)) => c as u8,
                _ => b'?',
            })
            .collect(),
    }
}

pub fn open(p: &Path) -> Result<Workbook, Error> {
    let io = |e: std::io::Error| Error::Io(e.to_string());
    if std::fs::metadata(p).map_err(io)?.len() > MAX {
        return Err(Error::Large);
    }
    let n = p.file_stem().map_or("Datos".into(), |n| n.to_string_lossy().into_owned());
    Ok(read_with(decode(std::fs::read(p).map_err(io)?), n, prefers_tabs(p)))
}

#[cfg(test)]
mod tests {
    use super::*;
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
    }
    #[test]
    fn export_options() {
        let l = read("a;1,5\n\"x\ty\";€\n".into(), "n".into());
        let o = Output { sep: b'\t', code: Encoding::Iso885915, always_quote: true };
        assert_eq!(export_with(&l, 0, &o), b"\"a\"\t1,5\r\n\"x\ty\"\t\"\xa4\"\r\n".to_vec());
    }
    /// CSV=/path/file.csv cargo test --release -p spreadsheet time_import -- --ignored --nocapture
    #[test]
    #[ignore]
    fn time_import() {
        let b = std::fs::read(std::env::var("CSV").unwrap()).unwrap();
        let t = std::time::Instant::now();
        let (o, _) = detect(&b);
        let (l, _) = import(&b, &o, "x").unwrap();
        eprintln!("importar {} filas: {:?}", l.sheets[0].used.0, t.elapsed());
    }
    #[test]
    fn garbage() {
        for s in ["", "\"", "\"\"\"", "\n\n", "sep=", "sep=;", ";;;", "\"a"] {
            read(s.into(), "".into());
        }
    }
}
