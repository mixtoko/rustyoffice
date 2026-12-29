//! Formulas: OpenFormula (what Calc stores) ↔ the Excel syntax that goes inside the XML.
//!
//! The two are almost the same except for references (`[$Hoja2.A1:.B3]` versus `Sheet2!A1:B3`),
//! separators (`;` versus `,`, and `|` versus `;` in arrays) and some function names.
use super::{col_letters, col_number};

/// Functions with different names: (OpenFormula, Excel).
const RENAMED: &[(&str, &str)] = &[
    ("FORMULA", "_xlfn.FORMULATEXT"),
    ("SKEWP", "_xlfn.SKEW.P"),
    ("LEGACY.CHIDIST", "CHIDIST"),
    ("LEGACY.CHIINV", "CHIINV"),
    ("LEGACY.CHITEST", "CHITEST"),
    ("LEGACY.FDIST", "FDIST"),
    ("LEGACY.FINV", "FINV"),
    ("LEGACY.NORMSDIST", "NORMSDIST"),
    ("LEGACY.NORMSINV", "NORMSINV"),
    ("LEGACY.TDIST", "TDIST"),
    ("COM.MICROSOFT.CEILING", "CEILING"),
    ("COM.MICROSOFT.FLOOR", "FLOOR"),
    ("COM.MICROSOFT.NETWORKDAYS.INTL", "NETWORKDAYS.INTL"),
    ("COM.MICROSOFT.WORKDAY.INTL", "WORKDAY.INTL"),
    ("COM.MICROSOFT.FILTER", "_xlfn._xlws.FILTER"),
    ("COM.MICROSOFT.SORT", "_xlfn._xlws.SORT"),
    // Calc's functions without a prefix: Excel has them under another name.
    ("CEILING", "_xlfn.CEILING.MATH"),
    ("FLOOR", "_xlfn.FLOOR.MATH"),
    ("FDIST", "_xlfn.F.DIST"),
    ("FINV", "_xlfn.F.INV"),
    ("COM.MICROSOFT.ISO.CEILING", "ISO.CEILING"),
    ("COM.MICROSOFT.BAHTTEXT", "BAHTTEXT"),
    ("EASTERSUNDAY", "_xlfn.ORG.OPENOFFICE.EASTERSUNDAY"),
    ("ORG.OPENOFFICE.ERRORTYPE", "_xlfn.ORG.OPENOFFICE.ERRORTYPE"),
    ("ORG.OPENOFFICE.WEEKS", "WEEKS"),
    ("ORG.OPENOFFICE.MONTHS", "MONTHS"),
    ("ORG.OPENOFFICE.YEARS", "YEARS"),
    ("ORG.OPENOFFICE.ISLEAPYEAR", "ISLEAPYEAR"),
    ("ORG.OPENOFFICE.DAYSINMONTH", "DAYSINMONTH"),
    ("ORG.OPENOFFICE.DAYSINYEAR", "DAYSINYEAR"),
    ("ORG.OPENOFFICE.WEEKSINYEAR", "WEEKSINYEAR"),
    ("ORG.OPENOFFICE.ROT13", "ROT13"),
];

/// Other names for the same: only to read.
const ALSO: &[(&str, &str)] = &[
    ("B", "_xlfn.BINOM.DIST.RANGE"),
    ("CHISQDIST", "_xlfn.CHISQ.DIST"),
    ("CHISQINV", "_xlfn.CHISQ.INV"),
    ("ORG.OPENOFFICE.CONVERT", "CONVERT"),
    ("COM.SUN.STAR.SHEET.ADDIN.DATEFUNCTIONS.GETROT13", "ROT13"),
];

/// Functions only LibreOffice has, which it writes the same in Excel's XML after `_xlfn.`.
const LIBREOFFICE: &[&str] = &[
    "COLOR", "FORECAST.ETS.MULT", "FORECAST.ETS.PI.MULT", "FORECAST.ETS.STAT.MULT", "FOURIER", "RAND.NV",
    "RANDBETWEEN.NV", "RAWSUBTRACT", "REGEX", "ROUNDSIG",
];
/// The Analysis add-in (old files name its functions by its service).
const ANALYSIS: &str = "COM.SUN.STAR.SHEET.ADDIN.ANALYSIS.GET";
const DATES: &str = "COM.SUN.STAR.SHEET.ADDIN.DATEFUNCTIONS.GET";

/// Functions OpenFormula names the same as Excel, but which carry `_xlfn.` in Excel's XML.
const NEW_FUNCS: &[&str] = &[
    "ACOT", "ACOTH", "ARABIC", "BASE", "BITAND", "BITLSHIFT", "BITOR", "BITRSHIFT", "BITXOR", "COMBINA", "COT", "COTH",
    "CSC", "CSCH", "DAYS", "DECIMAL", "GAMMA", "GAUSS", "IFNA", "IMCOSH", "IMCOT", "IMCSC", "IMCSCH", "IMSEC", "IMSECH",
    "IMSINH", "IMTAN", "ISFORMULA", "ISOWEEKNUM", "MUNIT", "NUMBERVALUE", "PDURATION", "PERMUTATIONA", "PHI", "RRI",
    "SEC", "SECH", "SHEET", "SHEETS", "UNICHAR", "UNICODE", "XOR", "BINOM.DIST.RANGE",
];

/// Arguments OpenFormula lets one leave out and Excel does not: with how many there are, how many
/// more LibreOffice writes for it. Those of a longer call come with the function that takes them.
const LEFT_OUT: &[(&str, usize, &str)] = &[
    ("ACCRINTM", 3, ",1000"),
    ("CHISQ.DIST", 2, ",1"),
    ("EUROCONVERT", 3, ",0"),
    ("F.DIST", 3, ",1"),
    ("GAMMADIST", 3, ",1"),
    ("IF", 1, ",TRUE()"),
    ("LOGINV", 1, ",0,1"),
    ("LOGINV", 2, ",1"),
    ("LOGNORMDIST", 1, ",0,1"),
    ("LOGNORMDIST", 2, ",1"),
    ("NORMDIST", 3, ",1"),
    ("POISSON", 2, ",1"),
    ("ROUND", 1, ",0"),
    ("ROUNDDOWN", 1, ",0"),
    ("ROUNDUP", 1, ",0"),
];
const LONGER: &[(&str, usize, &str)] = &[("HYPGEOMDIST", 5, "_xlfn.HYPGEOM.DIST"), ("LOGNORMDIST", 4, "_xlfn.LOGNORM.DIST")];
/// A call of [`LEFT_OUT`] or [`LONGER`] being read: where its name is, how deep and with how many arguments.
struct Call {
    name: std::ops::Range<usize>,
    depth: usize,
    args: usize,
}
impl Call {
    fn end(self, o: &mut String) {
        if o[self.name.end..].trim_start().trim_start_matches('(').trim().is_empty() {
            return;
        }
        let n = o[self.name.clone()].trim_start_matches("_xlfn.");
        if let Some(r) = LEFT_OUT.iter().find(|r| r.0 == n && r.1 == self.args) {
            o.push_str(r.2);
        } else if let Some(r) = LONGER.iter().find(|r| r.0 == n && r.1 == self.args) {
            o.replace_range(self.name, r.2);
        }
    }
}

/// It has no counterpart in Excel's syntax.
fn only_libreoffice(n: &str) -> bool {
    let u = n.to_ascii_uppercase();
    match u.strip_prefix("ORG.LIBREOFFICE.") {
        Some(x) => !LIBREOFFICE.contains(&x),
        None => u.starts_with("ORG.OPENOFFICE.") && !RENAMED.iter().chain(ALSO).any(|r| r.0 == u),
    }
}
fn to_excel_name(n: &str) -> String {
    let mut u = n.to_ascii_uppercase();
    if let Some(x) = u.strip_prefix(ANALYSIS) {
        u = x.into();
    } else if let Some(x) = u.strip_prefix(DATES) {
        u = format!("ORG.OPENOFFICE.{}", x.strip_prefix("DIFF").unwrap_or(x));
    }
    if let Some(r) = RENAMED.iter().chain(ALSO).find(|r| r.0 == u) {
        return r.1.into();
    }
    // LibreOffice does not know IFERROR and others with a prefix, and writes them as it found them.
    if let Some(x) = ooxml::without_needless_prefix(&u) {
        return x.into();
    }
    if let Some(x) = u.strip_prefix("COM.MICROSOFT.") {
        return format!("_xlfn.{x}");
    }
    if u.starts_with("ORG.LIBREOFFICE.") {
        return format!("_xlfn.{u}");
    }
    // A function of Excel LibreOffice does not know: it writes the name as it found it.
    if let Some(x) = u.strip_prefix("_XLFN.") {
        return format!("_xlfn.{x}");
    }
    if NEW_FUNCS.contains(&u.as_str()) {
        return format!("_xlfn.{u}");
    }
    // Excel stores functions in upper case and recognises nothing else. One that nobody knows is
    // as it was written.
    if u.eq_ignore_ascii_case(n) && !super::function_names::is_known(&u) { n.into() } else { u }
}

fn to_odf_name(n: &str) -> String {
    let u = n.to_ascii_uppercase();
    // With or without `_xlfn.`: whoever saves the XLSX does not always add it.
    fn strip_xl_prefix(x: &str) -> &str {
        let mut x = x;
        // On bytes: the name may have any character after the sixth byte.
        while x.len() > 6 && (x.as_bytes()[..6].eq_ignore_ascii_case(b"_xlfn.") || x.as_bytes()[..6].eq_ignore_ascii_case(b"_xlws.")) {
            x = &x[6..];
        }
        x
    }
    let base = strip_xl_prefix(&u);
    let n = ooxml::without_needless_prefix(n).unwrap_or(n);
    // Excel's name without prefixes, and Calc's.
    static NAMES: std::sync::OnceLock<Vec<(&str, &str)>> = std::sync::OnceLock::new();
    let names = NAMES.get_or_init(|| RENAMED.iter().filter(|r| !r.0.starts_with("CEIL") && !r.0.starts_with("FLOOR")).map(|r| (strip_xl_prefix(r.1), r.0)).collect());
    if let Some(r) = names.iter().find(|r| r.0 == base) {
        return r.1.into();
    }
    if matches!(u.as_str(), "CEILING" | "FLOOR") {
        return format!("COM.MICROSOFT.{u}");
    }
    let mut x = u.as_str();
    let mut prefix = false;
    while let Some(r) = x.strip_prefix("_XLFN.").or_else(|| x.strip_prefix("_XLWS.")) {
        x = r;
        prefix = true;
    }
    if !prefix || x == n.to_ascii_uppercase() {
        return n.into();
    }
    if NEW_FUNCS.contains(&x) || x.starts_with("ORG.") {
        x.into()
    } else {
        format!("COM.MICROSOFT.{x}")
    }
}

/// Unquoted if it is a simple word; otherwise in single quotes.
fn excel_sheet(h: &str) -> String {
    let simple = !h.is_empty()
        && !h.starts_with(|c: char| c.is_ascii_digit())
        && h.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.')
        && !looks_like_ref(h);
    if simple { h.into() } else { format!("'{}'", h.replace('\'', "''")) }
}
/// From one sheet to another: the quotes go around both, `'Hoja 1:Hoja 3'!A1`.
fn excel_sheets(h: &str, h2: &str) -> String {
    let (a, b) = (excel_sheet(h), excel_sheet(h2));
    // As `spreadsheet` writes them: without quotes, those called as a column would be two columns.
    let column = |n: &str| Point::read(n).is_some();
    if a.starts_with('\'') || b.starts_with('\'') || column(h) || column(h2) { format!("'{}'", format!("{h}:{h2}").replace('\'', "''")) } else { format!("{a}:{b}") }
}
fn odf_sheet(h: &str) -> String {
    let simple = !h.is_empty() && !h.starts_with(|c: char| c.is_ascii_digit()) && h.chars().all(|c| c.is_alphanumeric() || c == '_');
    if simple { h.into() } else { format!("'{}'", h.replace('\'', "''")) }
}
/// Whether a name is that of a cell too: `Tab1`, `R1C1`.
pub(super) fn is_a_cell(n: &str) -> bool {
    Point::read(n).is_some_and(|p| p.is_cell()) || n.starts_with(['R', 'r', 'C', 'c']) && looks_like_ref(n)
}
/// `A1`, `R1C1`, `XFD3`... would confuse Excel if they were unquoted sheet names.
fn looks_like_ref(h: &str) -> bool {
    let l = h.bytes().take_while(|b| b.is_ascii_alphabetic()).count();
    let u = h.to_ascii_uppercase();
    (l > 0 && l <= 3 && l < h.len() && h[l..].bytes().all(|b| b.is_ascii_digit()))
        || u.starts_with('R') && u[1..].bytes().all(|b| b.is_ascii_digit() || b == b'C')
        || u == "R"
        || u == "C"
}

/// A cell, a column or a row inside a reference.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    /// Zero-based column and whether it is absolute; `None` for a whole row.
    pub col: Option<(u32, bool)>,
    pub row: Option<(u32, bool)>,
}
impl Point {
    fn is_cell(&self) -> bool {
        self.col.is_some() && self.row.is_some()
    }
    pub(super) fn read(s: &str) -> Option<Point> {
        let b = s.as_bytes();
        let mut i = 0;
        let abs_col = b.first() == Some(&b'$');
        if abs_col {
            i += 1;
        }
        let l = b[i..].iter().take_while(|c| c.is_ascii_alphabetic()).count();
        let col = if l > 0 { Some((col_number(&s[i..i + l])?, abs_col)) } else { None };
        i += l;
        let mut abs_row = false;
        if b.get(i) == Some(&b'$') {
            abs_row = true;
            i += 1;
        } else if col.is_none() {
            abs_row = abs_col;
        }
        let d = &s[i..];
        let row = if d.is_empty() {
            None
        } else {
            let n: u32 = d.parse().ok().filter(|n| (1..=1_048_576).contains(n))?;
            Some((n - 1, abs_row))
        };
        if col.is_none() && row.is_none() || col.is_some_and(|c| c.0 >= 16_384) {
            return None;
        }
        Some(Point { col, row })
    }
    fn move_to(&self, df: i64, dc: i64) -> Option<Point> {
        let m = |x: Option<(u32, bool)>, d: i64, max: i64| -> Option<Option<(u32, bool)>> {
            match x {
                Some((v, false)) => {
                    let n = v as i64 + d;
                    (0..max).contains(&n).then_some(Some((n as u32, false)))
                }
                o => Some(o),
            }
        };
        Some(Point { col: m(self.col, dc, 16_384)?, row: m(self.row, df, 1_048_576)? })
    }
    fn write(&self, o: &mut String) {
        if let Some((c, f)) = self.col {
            if f {
                o.push('$');
            }
            o.push_str(&col_letters(c));
        }
        if let Some((n, f)) = self.row {
            if f {
                o.push('$');
            }
            o.push_str(&(n + 1).to_string());
        }
    }
}

/// Reference already split: sheets (the second only in 3D) and ends.
#[derive(Clone, Debug, PartialEq)]
pub struct Ref {
    pub sheet: Option<String>,
    pub sheet2: Option<String>,
    pub a: Point,
    pub b: Option<Point>,
}
impl Ref {
    /// In Excel syntax, without `=`.
    pub fn excel(&self) -> String {
        let mut o = String::new();
        if let Some(h) = &self.sheet {
            match &self.sheet2 {
                Some(h2) if h2 != h => o.push_str(&excel_sheets(h, h2)),
                _ => o.push_str(&excel_sheet(h)),
            }
            o.push('!');
        }
        self.a.write(&mut o);
        // The second end of a cell of several sheets is only there to say the last sheet.
        let several = self.sheet2.is_some() && self.sheet2 != self.sheet;
        if let Some(b) = self.b.as_ref().filter(|b| !(several && **b == self.a && self.a.is_cell())) {
            o.push(':');
            b.write(&mut o);
        }
        o
    }
    /// The same inside a formula, where a cell from a sheet to that sheet is what `odf` writes of `Feb:Feb!A1`.
    fn excel_in_formula(&self) -> String {
        match (&self.sheet, &self.sheet2) {
            (Some(h), Some(h2)) if h == h2 && self.b == Some(self.a) && self.a.is_cell() => {
                let mut o = excel_sheets(h, h2) + "!";
                self.a.write(&mut o);
                o
            }
            _ => self.excel(),
        }
    }
    /// In OpenFormula, without brackets: `$Hoja1.A1:.B2`.
    pub fn odf(&self) -> String {
        let mut o = String::new();
        match &self.sheet {
            Some(h) => {
                o.push('$');
                o.push_str(&odf_sheet(h));
            }
            None => {}
        }
        o.push('.');
        self.a.write(&mut o);
        // In 3D the second end is needed even if it is the same cell.
        if let Some(b) = self.b.as_ref().or(self.sheet2.is_some().then_some(&self.a)) {
            o.push(':');
            if let Some(h2) = &self.sheet2 {
                o.push('$');
                o.push_str(&odf_sheet(h2));
            }
            o.push('.');
            b.write(&mut o);
        }
        o
    }
}

/// Where `Sheet!#REF!` ends, if that is what there is at `i`.
fn lost_ref(s: &str, i: usize) -> Option<usize> {
    let b = s.as_bytes();
    let name = match b[i] {
        b'\'' => {
            // Two quotes are one of the name.
            let mut j = i + 1;
            while j < b.len() && (b[j] != b'\'' || b.get(j + 1) == Some(&b'\'')) {
                j += if b[j] == b'\'' { 2 } else { 1 };
            }
            j + 1
        }
        c if c.is_ascii_alphabetic() || c == b'_' || c >= 0x80 => name_end(b, i),
        _ => return None,
    };
    s.get(name..)?.starts_with("!#REF!").then_some(name + 6)
}

/// Splits an OpenFormula reference without brackets: `$'Hoja 1'.A1:.B2`, `.A:.A`, `Sheet1.A1`.
pub fn read_ref_odf(s: &str) -> Result<Ref, String> {
    if s.contains('#') && (s.contains("#REF") || s.contains("#ref")) {
        return Err("#REF!".into());
    }
    if s.starts_with('\'') && s.contains("'#") || s.starts_with("'file:") || s.starts_with("'http") {
        return Err("referencias a otros archivos".into());
    }
    let parts = split_unquoted(s, b':');
    if parts.len() > 2 || parts.is_empty() {
        return Err("referencia rara".into());
    }
    let mut sheets = vec![];
    let mut points = vec![];
    for p in &parts {
        let (h, c) = sheet_and_cell(p)?;
        sheets.push(h);
        points.push(Point::read(c).ok_or_else(|| format!("referencia rara: {c}"))?);
    }
    // A lone column or row is only valid in ranges.
    if points.len() == 1 && (points[0].col.is_none() || points[0].row.is_none()) {
        return Err("referencia rara".into());
    }
    let sheet = sheets[0].clone();
    let sheet2 = sheets.get(1).cloned().flatten();
    Ok(Ref { sheet, sheet2, a: points[0], b: points.get(1).copied() })
}

fn split_unquoted(s: &str, sep: u8) -> Vec<&str> {
    let mut v = vec![];
    let (mut q, mut begin) = (false, 0);
    for (i, c) in s.bytes().enumerate() {
        if c == b'\'' {
            q = !q;
        } else if c == sep && !q {
            v.push(&s[begin..i]);
            begin = i + 1;
        }
    }
    v.push(&s[begin..]);
    v
}

/// `$'Hoja 1'.A1` gives (Some("Hoja 1"), "A1"); `.A1` gives (None, "A1").
fn sheet_and_cell(p: &str) -> Result<(Option<String>, &str), String> {
    let p = p.strip_prefix('$').unwrap_or(p);
    if let Some(r) = p.strip_prefix('\'') {
        let mut name = String::new();
        let mut it = r.char_indices().peekable();
        while let Some((i, c)) = it.next() {
            if c == '\'' {
                if it.peek().map(|x| x.1) == Some('\'') {
                    it.next();
                    name.push('\'');
                    continue;
                }
                let rest = &r[i + 1..];
                let cell = rest.strip_prefix('.').ok_or("referencia rara")?;
                return Ok((Some(name), cell));
            }
            name.push(c);
        }
        return Err("referencia rara".into());
    }
    match p.rfind('.') {
        Some(0) => Ok((None, &p[1..])),
        Some(i) => Ok((Some(p[..i].to_string()), &p[i + 1..])),
        None => Ok((None, p)),
    }
}

/// OpenFormula to Excel. Accepts `of:=…`, `oooc:=…`, `msoxl:=…` or just `=…`; returns it without the `=`.
pub fn to_excel(f: &str) -> Result<String, String> {
    to_excel_with(f, &mut |_| None)
}
/// [`to_excel`] where `far` knows the references to other workbooks.
pub fn to_excel_with(f: &str, far: &mut dyn FnMut(&str) -> Option<Result<Ref, String>>) -> Result<String, String> {
    let f = f.trim_start();
    if let Some(r) = f.strip_prefix("msoxl:=") {
        return Ok(r.into());
    }
    let body = f
        .strip_prefix("of:=")
        .or_else(|| f.strip_prefix("oooc:="))
        .or_else(|| f.strip_prefix('='))
        .or_else(|| f.split_once(":=").map(|x| x.1))
        .ok_or("fórmula sin signo igual")?;
    let s = body;
    let b = s.as_bytes();
    let mut o = String::with_capacity(s.len());
    let mut i = 0;
    let (mut depth, mut calls) = (0usize, Vec::<Call>::new());
    while i < b.len() {
        let c = b[i];
        match c {
            b'"' => {
                let end = string_end(b, i);
                o.push_str(&s[i..end]);
                i = end;
            }
            b'[' => {
                // Up to the closing bracket, ignoring those inside quotes.
                let mut j = i + 1;
                let mut q = false;
                while j < b.len() && (q || b[j] != b']') {
                    if b[j] == b'\'' {
                        q = !q;
                    }
                    j += 1;
                }
                if j >= b.len() {
                    return Err("falta cerrar un corchete".into());
                }
                let inside = &s[i + 1..j];
                match far(inside).unwrap_or_else(|| read_ref_odf(inside)) {
                    Ok(r) => o.push_str(&r.excel_in_formula()),
                    Err(e) if e == "#REF!" => o.push_str("#REF!"),
                    Err(e) => return Err(e),
                }
                i = j + 1;
            }
            // An array counts as deeper: its semicolons are not between arguments.
            b'(' | b'{' => {
                depth += 1;
                o.push(c as char);
                i += 1;
            }
            b')' | b'}' => {
                if calls.last().is_some_and(|x| x.depth == depth) {
                    calls.pop().unwrap().end(&mut o);
                }
                depth = depth.saturating_sub(1);
                o.push(c as char);
                i += 1;
            }
            b';' => {
                if let Some(x) = calls.last_mut().filter(|x| x.depth == depth) {
                    x.args += 1;
                }
                o.push(',');
                i += 1;
            }
            b'|' => {
                o.push(';');
                i += 1;
            }
            b'!' => {
                o.push(' ');
                i += 1;
            }
            b'~' => {
                o.push(',');
                i += 1;
            }
            b'#' => {
                let end = end_error(b, i);
                o.push_str(&s[i..end].to_ascii_uppercase());
                i = end;
            }
            c if c.is_ascii_alphabetic() || c == b'_' || c >= 0x80 => {
                let end = name_end(b, i);
                let n = &s[i..end];
                let mut k = end;
                while k < b.len() && b[k] == b' ' {
                    k += 1;
                }
                if b.get(k) == Some(&b'(') {
                    if only_libreoffice(n) {
                        return Err(format!("la función {} solo existe en LibreOffice", n.rsplit('.').next().unwrap_or(n)));
                    }
                    // The ones of a data table were read before.
                    if n.eq_ignore_ascii_case("MULTIPLE.OPERATIONS") {
                        return Err("operaciones múltiples de LibreOffice".into());
                    }
                    let name = to_excel_name(n);
                    let bare = name.trim_start_matches("_xlfn.");
                    if LEFT_OUT.iter().chain(LONGER).any(|r| r.0 == bare) {
                        calls.push(Call { name: o.len()..o.len() + name.len(), depth: depth + 1, args: 1 });
                    }
                    o.push_str(&name);
                } else {
                    o.push_str(n);
                }
                i = end;
            }
            b'0'..=b'9' | b'.' => {
                let end = number_end(b, i);
                o.push_str(&s[i..end]);
                i = end;
            }
            b'\n' | b'\r' | b'\t' => {
                o.push(' ');
                i += 1;
            }
            _ => {
                let end = i + utf8_len(c);
                o.push_str(&s[i..end.min(b.len())]);
                i = end;
            }
        }
    }
    Ok(o)
}

fn utf8_len(c: u8) -> usize {
    match c {
        0xF0..=0xFF => 4,
        0xE0..=0xEF => 3,
        0xC0..=0xDF => 2,
        _ => 1,
    }
}
fn string_end(b: &[u8], i: usize) -> usize {
    let mut j = i + 1;
    while j < b.len() {
        if b[j] == b'"' {
            if b.get(j + 1) == Some(&b'"') {
                j += 2;
                continue;
            }
            return j + 1;
        }
        j += 1;
    }
    b.len()
}
fn name_end(b: &[u8], i: usize) -> usize {
    let mut j = i;
    while j < b.len() && (b[j].is_ascii_alphanumeric() || matches!(b[j], b'_' | b'.' | b'\\' | b'?') || b[j] >= 0x80) {
        j += 1;
    }
    j
}
fn number_end(b: &[u8], i: usize) -> usize {
    let mut j = i;
    while j < b.len() {
        match b[j] {
            b'0'..=b'9' | b'.' => j += 1,
            b'e' | b'E' if j > i && matches!(b.get(j + 1), Some(b'+' | b'-' | b'0'..=b'9')) => j += 2,
            _ => break,
        }
    }
    j
}
const ERRORS: [&str; 10] = ["#NULL!", "#DIV/0!", "#VALUE!", "#REF!", "#NAME?", "#NUM!", "#N/A", "#SPILL!", "#CALC!", "#GETTING_DATA"];
fn end_error(b: &[u8], i: usize) -> usize {
    for e in ERRORS {
        if b.len() >= i + e.len() && b[i..i + e.len()].eq_ignore_ascii_case(e.as_bytes()) {
            return i + e.len();
        }
    }
    // `#BUSY!`, `#PYTHON!` and those to come.
    let n = b[i + 1..].iter().take(40).take_while(|c| c.is_ascii_uppercase() || **c == b'_').count();
    if n > 1 && b.get(i + 1 + n) == Some(&b'!') { i + n + 2 } else { i + 1 }
}
/// An error of those that no formula gives, and nothing else.
pub(super) fn is_other_error(s: &str) -> bool {
    s.starts_with('#') && !ERRORS[..9].contains(&s) && end_error(s.as_bytes(), 0) == s.len()
}

/// Excel to OpenFormula, with `of:=` in front. `df` and `dc` shift the relative references
/// (for Excel's shared formulas, which are written once for many cells).
pub fn to_odf(f: &str, df: i64, dc: i64) -> Result<String, String> {
    to_odf_with(f, df, dc, &|_| None)
}
/// [`to_odf`] where `far` writes the references to other workbooks (their sheet is `[1]Hoja1`).
pub fn to_odf_with(f: &str, df: i64, dc: i64, far: &dyn Fn(&Ref) -> Option<String>) -> Result<String, String> {
    let s = f.trim_start_matches('=');
    let b = s.as_bytes();
    let mut o = String::with_capacity(s.len() + 16);
    o.push_str("of:=");
    let mut i = 0;
    let mut braces = 0;
    // The last thing written was a right-hand operand (a reference or a closing parenthesis).
    let mut operand = false;
    while i < b.len() {
        let c = b[i];
        match c {
            b'"' => {
                let end = string_end(b, i);
                o.push_str(&s[i..end]);
                i = end;
                operand = false;
            }
            b'{' => {
                braces += 1;
                o.push('{');
                i += 1;
            }
            b'}' => {
                braces -= 1;
                o.push('}');
                i += 1;
            }
            b',' => {
                o.push(';');
                i += 1;
                operand = false;
            }
            b';' if braces > 0 => {
                o.push('|');
                i += 1;
            }
            b' ' => {
                // A space between two references is the intersection.
                let mut k = i;
                while k < b.len() && b[k] == b' ' {
                    k += 1;
                }
                let continues = b.get(k).is_some_and(|x| x.is_ascii_alphabetic() || matches!(x, b'$' | b'\'' | b'('));
                if operand && continues {
                    o.push('!');
                } else {
                    o.push_str(&s[i..k]);
                }
                i = k;
            }
            b'#' => {
                let end = end_error(b, i);
                o.push_str(&s[i..end]);
                // Of a sheet that is gone, `#REF!A1`: the cell says nothing.
                let gone = if &s[i..end] == "#REF!" { read_ref_excel(s, end).ok().flatten().map(|r| r.1) } else { None };
                i = gone.unwrap_or(end);
                operand = false;
            }
            b')' => {
                o.push(')');
                i += 1;
                operand = true;
            }
            _ => {
                // A cell that is gone from a sheet that is not, `Sheet!#REF!`.
                if let Some(end) = lost_ref(s, i) {
                    o.push_str("#REF!");
                    i = end;
                    operand = true;
                    continue;
                }
                if let Some((r, end)) = read_ref_excel(s, i)? {
                    let r = move_to(r, df, dc);
                    match r {
                        Some(r) => {
                            o.push('[');
                            if r.sheet.as_ref().is_some_and(|h| h.contains('[')) {
                                o.push_str(&far(&r).ok_or("referencias a otros libros")?);
                            } else {
                                o.push_str(&r.odf());
                            }
                            o.push(']');
                        }
                        None => o.push_str("#REF!"),
                    }
                    i = end;
                    operand = true;
                    continue;
                }
                if c == b'[' {
                    return Err("referencias a otros libros".into());
                }
                operand = false;
                if c.is_ascii_alphabetic() || c == b'_' || c == b'\\' || c >= 0x80 {
                    let end = name_end(b, i);
                    let n = &s[i..end];
                    if b.get(end) == Some(&b'[') {
                        return Err("referencias a tablas de Excel".into());
                    }
                    if b.get(end) == Some(&b'(') {
                        o.push_str(&to_odf_name(n));
                    } else if n.eq_ignore_ascii_case("TRUE") || n.eq_ignore_ascii_case("FALSE") {
                        o.push_str(&n.to_ascii_uppercase());
                        o.push_str("()");
                    } else {
                        o.push_str(n);
                        operand = true;
                    }
                    i = end;
                } else if c.is_ascii_digit() || c == b'.' {
                    let end = number_end(b, i);
                    o.push_str(&s[i..end]);
                    i = end;
                } else {
                    let end = (i + utf8_len(c)).min(b.len());
                    o.push_str(&s[i..end]);
                    i = end;
                }
            }
        }
    }
    Ok(o)
}

fn move_to(r: Ref, df: i64, dc: i64) -> Option<Ref> {
    if df == 0 && dc == 0 {
        return Some(r);
    }
    let a = r.a.move_to(df, dc)?;
    let b = match r.b {
        Some(b) => Some(b.move_to(df, dc)?),
        None => None,
    };
    Some(Ref { a, b, ..r })
}

/// Tries to read an Excel reference starting at `i`: `A1`, `$A$1:B2`, `Sheet!A:A`, `'H 1'!1:3`,
/// `H1:H3!A1`. Returns the reference and where it ends, or `None` if what is there is not a reference.
fn read_ref_excel(s: &str, i: usize) -> Result<Option<(Ref, usize)>, String> {
    let b = s.as_bytes();
    let (mut sheet, mut sheet2, mut j) = (None, None, i);
    if i >= b.len() {
        return Ok(None);
    }
    // Sheet name in quotes, or a word followed by `!`.
    if b[i] == b'\'' {
        let mut k = i + 1;
        let mut n = String::new();
        loop {
            match b.get(k) {
                None => return Err("faltan comillas".into()),
                Some(b'\'') if b.get(k + 1) == Some(&b'\'') => {
                    n.push('\'');
                    k += 2;
                }
                Some(b'\'') => break,
                Some(_) => {
                    let l = utf8_len(b[k]);
                    n.push_str(&s[k..k + l]);
                    k += l;
                }
            }
        }
        if b.get(k + 1) != Some(&b'!') {
            return Ok(None);
        }
        // 'Hoja 1:Hoja 3'!A1
        match n.split_once(':') {
            Some((x, y)) if !x.is_empty() && !y.is_empty() => {
                sheet = Some(x.to_string());
                sheet2 = Some(y.to_string());
            }
            _ => sheet = Some(n),
        }
        j = k + 2;
    } else if b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] >= 0x80 || b[i] == b'[' {
        // `[1]Hoja1!`: of another workbook.
        let book = if b[i] == b'[' { b[i..].iter().position(|c| *c == b']').map_or(b.len(), |k| i + k + 1) } else { i };
        let end = name_end(b, book);
        if b.get(end) == Some(&b'!') {
            sheet = Some(s[i..end].to_string());
            j = end + 1;
        } else if b.get(end) == Some(&b':') {
            let end2 = name_end(b, end + 1);
            if end2 > end + 1 && b.get(end2) == Some(&b'!') {
                sheet = Some(s[i..end].to_string());
                sheet2 = Some(s[end + 1..end2].to_string());
                j = end2 + 1;
            }
        }
    }
    let point = |k: usize| -> Option<(Point, usize)> {
        let mut e = k;
        while e < b.len() && (b[e].is_ascii_alphanumeric() || b[e] == b'$') {
            e += 1;
        }
        // A name or a function is not a reference: `LOG10(`, `A1B`, `Table1[`.
        if e == k || matches!(b.get(e), Some(b'(' | b'[' | b'_' | b'.' | b'\\' | b'?')) || b.get(e).is_some_and(|x| *x >= 0x80) {
            return None;
        }
        Some((Point::read(&s[k..e])?, e))
    };
    let Some((a, e)) = point(j) else {
        if sheet.is_some() {
            // `Sheet1!Name`: a name scoped to a sheet.
            return Err("nombres de una hoja concreta".into());
        }
        return Ok(None);
    };
    let (bp, end) = match (b.get(e), point(e + 1)) {
        (Some(b':'), Some((p, f))) => (Some(p), f),
        _ => (None, e),
    };
    // A lone column or row (`A` or `3`) is not a reference.
    let full = |p: &Point| p.col.is_some() && p.row.is_some();
    match bp {
        None if !full(&a) => return Ok(None),
        Some(p) if full(&a) != full(&p) || a.col.is_some() != p.col.is_some() => return Ok(None),
        _ => {}
    }
    Ok(Some((Ref { sheet, sheet2, a, b: bp }, end)))
}

/// ODF cell or range address without brackets (`$Hoja1.$A$1:.$B$2`) in Excel form.
pub fn address_to_excel(s: &str) -> Result<String, String> {
    read_ref_odf(s.trim()).map(|r| r.excel())
}

/// A list of ODF addresses separated by spaces, as `cell-range-address` has them; sheet
/// names in quotes may have spaces too.
pub fn addresses(s: &str) -> Vec<&str> {
    let (mut v, mut begin, mut quotes) = (vec![], 0, false);
    for (i, c) in s.char_indices() {
        match c {
            '\'' => quotes = !quotes,
            c if c.is_whitespace() && !quotes => {
                if i > begin {
                    v.push(&s[begin..i]);
                }
                begin = i + c.len_utf8();
            }
            _ => {}
        }
    }
    if begin < s.len() {
        v.push(&s[begin..]);
    }
    v
}

/// The sheet and the cells, in order, of an address with both.
pub fn sheet_and_range(s: &str) -> Option<(String, (u32, u32, u32, u32))> {
    let (r, end) = read_ref_excel(s.trim(), 0).ok()??;
    let b = r.b.unwrap_or(r.a);
    let ((c0, _), (f0, _), (c1, _), (f1, _)) = (r.a.col?, r.a.row?, b.col?, b.row?);
    let sheet = r.sheet.filter(|h| end == s.trim().len() && !h.contains('['))?;
    Some((sheet, (f0.min(f1), c0.min(c1), f0.max(f1), c0.max(c1))))
}
/// Excel reference with a sheet (`Sheet1!$A$1:$B$2`) to an ODF address (`$Hoja1.$A$1:.$B$2`).
pub fn address_to_odf(s: &str) -> Option<String> {
    match read_ref_excel(s.trim(), 0) {
        Ok(Some((r, end))) if end == s.trim().len() && !r.sheet.as_ref().is_some_and(|h| h.contains('[')) => Some(r.odf()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Found by the fuzzer: an empty address (a defined name or print area with no text)
    /// indexed past the end.
    #[test]
    fn empty_address_is_not_one() {
        for a in ["", " ", "\t", "'", "Hoja!", "A1:"] {
            assert_eq!(address_to_odf(a), None, "{a:?}");
        }
        assert_eq!(address_to_odf("Hoja1!$A$1").as_deref(), Some("$Hoja1.$A$1"));
    }
    /// Found by the fuzzer: a function name with a multibyte character across its sixth byte
    /// was cut there to look for the `_xlfn.` prefix.
    #[test]
    fn function_name_cut_inside_a_character() {
        for f in ["ABCD\u{fffd}X(1)", "_xlfn\u{e9}(1)", "_XLFN._xlws.\u{20ac}(1)"] {
            assert!(to_odf(f, 0, 0).is_ok(), "{f}");
        }
        assert_eq!(to_odf("_xlfn._xlws.SORT(A1:A2)", 0, 0).unwrap(), "of:=COM.MICROSOFT.SORT([.A1:.A2])");
    }
    #[test]
    fn arguments_that_excel_wants() {
        let t = |f: &str| to_excel(f).unwrap();
        assert_eq!(t("of:=ROUND([.A1])+ROUND ( [.A1] ;2)"), "ROUND(A1,0)+ROUND ( A1 ,2)");
        assert_eq!(t("of:=ROUNDUP(SUM({1;2;3};4))*ROUNDDOWN(ROUND(MAX(1;2)))"), "ROUNDUP(SUM({1,2,3},4),0)*ROUNDDOWN(ROUND(MAX(1,2),0),0)");
        assert_eq!(t("of:=IF([.A1]>0)&IF(1;2)&\"IF(1)\""), "IF(A1>0,TRUE())&IF(1,2)&\"IF(1)\"");
        assert_eq!(t("of:=NORMDIST(1;0;1)+NORMDIST(1;0;1;0)+POISSON(1;2)+GAMMADIST(1;2;3)"), "NORMDIST(1,0,1,1)+NORMDIST(1,0,1,0)+POISSON(1,2,1)+GAMMADIST(1,2,3,1)");
        assert_eq!(t("of:=FDIST(1;2;3)+CHISQDIST(1;2)"), "_xlfn.F.DIST(1,2,3,1)+_xlfn.CHISQ.DIST(1,2,1)");
        assert_eq!(t("of:=LOGNORMDIST(2)+LOGNORMDIST(2;1)+LOGNORMDIST(2;1;2)+LOGNORMDIST(2;1;2;0)"), "LOGNORMDIST(2,0,1)+LOGNORMDIST(2,1,1)+LOGNORMDIST(2,1,2)+_xlfn.LOGNORM.DIST(2,1,2,0)");
        assert_eq!(t("of:=HYPGEOMDIST(1;2;3;6)+HYPGEOMDIST(1;2;3;6;1)"), "HYPGEOMDIST(1,2,3,6)+_xlfn.HYPGEOM.DIST(1,2,3,6,1)");
        // Half written: as it is.
        assert_eq!(t("of:=ROUND()"), "ROUND()");
        assert_eq!(t("of:=)ROUND(1"), ")ROUND(1");
    }
    #[test]
    fn odf_to_excel() {
        let t = |f: &str| to_excel(f).unwrap();
        assert_eq!(t("of:=SUM([.A1:.B2])"), "SUM(A1:B2)");
        assert_eq!(t("of:=SUM([$'H 1'.A2:.B3];[$B.C:.C];[.1:.2])"), "SUM('H 1'!A2:B3,B!C:C,1:2)");
        assert_eq!(t("of:=[$B.$A$1]+[.$B2]"), "B!$A$1+$B2");
        assert_eq!(t("of:=SUM({1;2|3;4})"), "SUM({1,2;3,4})");
        assert_eq!(t("of:=IF(ISERROR(1/0);TRUE();FALSE())"), "IF(ISERROR(1/0),TRUE(),FALSE())");
        assert_eq!(t("of:=COM.MICROSOFT.IFS([.A1]>1;\"a;b\";TRUE();\"b\")"), "_xlfn.IFS(A1>1,\"a;b\",TRUE(),\"b\")");
        assert_eq!(t("of:=COM.MICROSOFT.SORT([.B1:.B3])"), "_xlfn._xlws.SORT(B1:B3)");
        assert_eq!(t("of:=LEGACY.CHIDIST(1;2)+FORMULA([.B1])+IFNA(1;2)"), "CHIDIST(1,2)+_xlfn.FORMULATEXT(B1)+_xlfn.IFNA(1,2)");
        assert_eq!(t("of:=[.B1]![.B2]"), "B1 B2");
        assert_eq!(t("of:=[$Hoja1.A1:$Hoja3.B2]"), "Hoja1:Hoja3!A1:B2");
        assert_eq!(t("of:=[.#REF!]+1"), "#REF!+1");
        assert_eq!(t("of:=Total*2"), "Total*2");
        assert_eq!(t("of:=[$'It''s'.A1]&\"x\"\"y\""), "'It''s'!A1&\"x\"\"y\"");
        assert_eq!(t("of:=COM.MICROSOFT.CEILING([.B1];2)+CEILING([.B1])"), "CEILING(B1,2)+_xlfn.CEILING.MATH(B1)");
        assert_eq!(t("msoxl:=SUM(A1,B1)"), "SUM(A1,B1)");
        assert_eq!(t("oooc:=SUM([.A1];[.A2])"), "SUM(A1,A2)");
        assert_eq!(t("of:=[$A1.B2]"), "'A1'!B2");
        assert_eq!(t("of:=ORG.OPENOFFICE.WEEKS(1;2;0)"), "WEEKS(1,2,0)");
        assert_eq!(t("of:=ORG.LIBREOFFICE.REGEX([.A1];\"a\")"), "_xlfn.ORG.LIBREOFFICE.REGEX(A1,\"a\")");
        assert_eq!(t("of:=com.sun.star.sheet.addin.Analysis.getBesselj(1;2)"), "BESSELJ(1,2)");
        assert_eq!(t("of:=com.sun.star.sheet.addin.DateFunctions.getDiffWeeks(1;2;0)"), "WEEKS(1,2,0)");
        assert!(to_excel("of:=ORG.OPENOFFICE.STYLE(\"x\")").is_err());
        assert_eq!(super::addresses(" $'Hoja dos'.$A$1:.$A$2  $B.C1 "), ["$'Hoja dos'.$A$1:.$A$2", "$B.C1"]);
        assert!(to_excel("of:=['file:///x.ods'#$Hoja1.A1]").is_err());
        assert!(to_excel("of:=SUM([.A1").is_err());
    }
    #[test]
    fn excel_to_odf() {
        let t = |f: &str| to_odf(f, 0, 0).unwrap();
        assert_eq!(t("SUM(A1:B2)"), "of:=SUM([.A1:.B2])");
        assert_eq!(t("SUM('H 1'!A2:B3,B!C:C,1:2)"), "of:=SUM([$'H 1'.A2:.B3];[$B.C:.C];[.1:.2])");
        assert_eq!(t("B!$A$1+$B2"), "of:=[$B.$A$1]+[.$B2]");
        assert_eq!(t("SUM({1,2;3,4})"), "of:=SUM({1;2|3;4})");
        assert_eq!(t("IF(TRUE,FALSE(),1)"), "of:=IF(TRUE();FALSE();1)");
        assert_eq!(t("_xlfn.IFS(A1>1,\"a,b\",1,2)"), "of:=COM.MICROSOFT.IFS([.A1]>1;\"a,b\";1;2)");
        assert_eq!(t("_xlfn._xlws.SORT(B1:B3)+_xlfn.IFNA(1,2)+CHIDIST(1,2)"), "of:=COM.MICROSOFT.SORT([.B1:.B3])+IFNA(1;2)+LEGACY.CHIDIST(1;2)");
        assert_eq!(t("CEILING(B1,2)+_xlfn.CEILING.MATH(B1)"), "of:=COM.MICROSOFT.CEILING([.B1];2)+COM.MICROSOFT.CEILING.MATH([.B1])");
        assert_eq!(t("B1 B2"), "of:=[.B1]![.B2]");
        assert_eq!(t("SUM(Hoja1:Hoja3!A1)"), "of:=SUM([$Hoja1.A1:$Hoja3.A1])");
        assert_eq!(t("LOG10(A1)+Total+$1:$1"), "of:=LOG10([.A1])+Total+[.$1:.$1]");
        assert_eq!(t("_xlfn.FORMULATEXT(B1)&FORMULATEXT(B1)&_xlfn.SKEW.P(B1:B4)"), "of:=FORMULA([.B1])&FORMULA([.B1])&SKEWP([.B1:.B4])");
        assert_eq!(t("#REF!+1"), "of:=#REF!+1");
        // Of a sheet that is there, and of one that is not.
        assert_eq!(t("SUM(Datos!#REF!,A1)*2"), "of:=SUM(#REF!;[.A1])*2");
        assert_eq!(t("'Año ''26'!#REF!&\"x!#REF!\""), "of:=#REF!&\"x!#REF!\"");
        assert_eq!(t("SUM(#REF!A1:B2)+#REF!$C$3"), "of:=SUM(#REF!)+#REF!");
        assert_eq!(t("Datos!A1&\"é\""), "of:=[$Datos.A1]&\"é\"");
        // Long, and made to be looked at again from every letter.
        for s in ["'", "a", "é", "a'", "_!", "'!"] {
            let _ = to_odf(&s.repeat(200_000 / s.len()), 0, 0);
        }
        assert_eq!(t("'It''s'!A1"), "of:=[$'It''s'.A1]");
        assert!(to_odf("Tabla1[Col]", 0, 0).is_err());
        assert!(to_odf("[1]Hoja1!A1", 0, 0).is_err());
        // Shared: the relative parts are shifted.
        assert_eq!(to_odf("A1+$B$1+B$1+Hoja2!$A2", 2, 1).unwrap(), "of:=[.B3]+[.$B$1]+[.C$1]+[$Hoja2.$A4]");
        assert_eq!(to_odf("A1", -1, 0).unwrap(), "of:=#REF!");
    }
    #[test]
    fn round_trip() {
        for f in ["SUM(A1:B2,'Hoja 2'!$C$3)", "IF(A1<>\"\",VLOOKUP(A1,Datos!A:C,3,FALSE()),\"-\")", "_xlfn.XLOOKUP(1,B:B,C:C)", "SUM(1:3)*-2%^2"] {
            assert_eq!(to_excel(&to_odf(f, 0, 0).unwrap()).unwrap(), f);
        }
    }
    #[test]
    fn round_trip_of_every_function() {
        for f in spreadsheet::catalog::every() {
            // OpenFormula's, that Excel has under another name.
            if ["CHISQDIST", "CHISQINV"].contains(&&*f.english) {
                continue;
            }
            // As many arguments that none is missing.
            let x = format!("{}{}(1,2,3,4,5,6)", f.prefix, f.english);
            let odf = to_odf(&x, 0, 0).unwrap();
            // Three have two names in Excel and one in LibreOffice, or the other way round.
            assert_eq!(to_excel(&odf).unwrap(), x, "{odf}");
        }
    }
    #[test]
    fn needless_prefixes() {
        for f in ["IFERROR", "SUMIFS", "COUNTIFS", "AVERAGEIF", "NETWORKDAYS.INTL", "ISO.CEILING"] {
            let odf = to_odf(&format!("{f}(1)"), 0, 0).unwrap();
            assert_eq!(to_odf(&format!("_xlfn.{f}(1)"), 0, 0).unwrap(), odf);
            assert_eq!(to_excel(&odf).unwrap(), format!("{f}(1)"));
            assert!(spreadsheet::catalog::by_en_name(f).unwrap().prefix.is_empty());
            assert_eq!(to_excel(&format!("of:=_xlfn.{}(1)", f.to_lowercase())).unwrap(), format!("{f}(1)"));
        }
    }
    #[test]
    fn addresses() {
        assert_eq!(address_to_excel("$Datos.$A$1:.$B$2").unwrap(), "Datos!$A$1:$B$2");
        assert_eq!(address_to_odf("Datos!$A$1:$B$2").unwrap(), "$Datos.$A$1:.$B$2");
        assert_eq!(address_to_odf("'Mis datos'!$A$1").unwrap(), "$'Mis datos'.$A$1");
        assert!(address_to_odf("SUM(A1)").is_none());
    }
}
