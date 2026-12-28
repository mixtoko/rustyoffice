//! The format of a formula typed in a cell with none: amounts added up are still amounts, and a
//! date plus some days is a date.
use crate::parse::{parse, CellRef, Expr};
use crate::{Kind, Workbook};
use ooxml::format::Format;

/// Rows looked at to find the first number of a range, below its title.
const ROWS: u32 = 8;
const DEPTH: usize = 32;
/// What finding a value of a pivot table can cost, to take its format.
const PIVOT_COST: u64 = 50_000;

#[derive(Clone, Copy, PartialEq)]
enum Sort {
    Date,
    Time,
    Percent,
    Money,
    Figure,
}
/// With the code of a currency: `#,##0 "EUR"`.
fn has_code(f: &Format) -> bool {
    crate::input::CODES.iter().any(|c| f.code().contains(c))
}
fn sort(f: &Format) -> Sort {
    if f.is_date() {
        // Hours without a day add up and are taken away as amounts are.
        if f.code().to_lowercase().contains(['d', 'y']) { Sort::Date } else { Sort::Time }
    } else if f.is_percent() {
        Sort::Percent
    } else if f.code().contains(['€', '$', '£', '¥']) || has_code(f) {
        Sort::Money
    } else {
        Sort::Figure
    }
}
/// Whether it shows days, and not only hours.
pub(crate) fn is_day_format(f: &Format) -> bool {
    sort(f) == Sort::Date
}

/// Whether a format says what something is, and it is not what the other one says.
pub(crate) fn says_more(f: &Format, other: &Format) -> bool {
    sort(f) != Sort::Figure && sort(f) != sort(other)
}

/// A formula of a cell with the references to tables as those of cells, if it has any.
pub(crate) fn without_tables(l: &Workbook, i: usize, at: (u32, u32), formula: &str) -> Option<String> {
    if l.sheets.iter().all(|h| h.tables.is_empty()) {
        return None;
    }
    crate::tables::all_to_a1(formula.strip_prefix('=').unwrap_or(formula), at, &|n| {
        let (h, k) = l.table_named(n)?;
        Some((&l.sheets[h].tables[k], (h != i).then_some(l.sheets[h].name.as_str())))
    })
}
/// Format code that a formula (in English, with or without its `=`) takes from the cells it uses.
pub(crate) fn code(l: &Workbook, i: usize, formula: &str) -> Option<String> {
    let e = parse(formula.strip_prefix('=').unwrap_or(formula))?;
    let Some(f) = of(l, i, &e, 0) else {
        if let Some(x) = made(&e, 0) {
            return Some(x.into());
        }
        // With the cents and in red if it is to be paid, as in Excel and LibreOffice.
        let r = ooxml::regional::current().regional;
        return is_payment(&e).then(|| ooxml::regional::local_builtin(8, r).or(ooxml::format::builtin(8))).flatten().map(String::from);
    };
    Some(match sort(f) {
        // The total of whole amounts and others with cents shows the cents.
        Sort::Money => with_cents_if_whole(f),
        Sort::Time if is_total(&e) => beyond_a_day(f.code()),
        // From 8:30 AM to 5:15 PM there are 8:45, and not 8:45 AM.
        Sort::Time if is_span(l, i, &e, 0) => without_half(f.code()).unwrap_or_else(|| f.code().into()),
        _ => f.code().to_string(),
    })
}
/// The format of a date or a time that a function inside the formula makes: `IF(A1="","",EDATE(A1,1))`.
fn made(e: &Expr, depth: usize) -> Option<&'static str> {
    let Expr::F(n, v) = e else { return None };
    let go = |k: usize| v.get(k).filter(|_| depth < DEPTH).and_then(|x| made(x, depth + 1));
    match n.as_str() {
        "IF" => go(1).or_else(|| go(2).filter(|_| matches!(v[1], Expr::V(crate::eval::Value::Txt(_))))),
        "IFERROR" | "IFNA" | "MIN" | "MAX" => go(0),
        n => crate::functions::date_code(n),
    }
}
fn is_payment(e: &Expr) -> bool {
    match e {
        Expr::F(n, _) if matches!(n.as_str(), "PMT" | "IPMT" | "PPMT" | "PV" | "FV" | "NPV" | "CUMIPMT" | "CUMPRINC") => true,
        Expr::F(n, v) if matches!(n.as_str(), "ROUND" | "ABS" | "IFERROR") => v.first().is_some_and(is_payment),
        Expr::Neg(e) => is_payment(e),
        _ => false,
    }
}
/// The code for what cells with that one add up to.
pub(crate) fn sum_code(code: &str) -> String {
    if sort(&Format::parse(code)) == Sort::Time { beyond_a_day(code) } else { code.into() }
}
fn is_total(e: &Expr) -> bool {
    match e {
        Expr::F(n, v) => match n.as_str() {
            "SUM" | "SUMIF" | "SUMIFS" | "SUMPRODUCT" | "SUBTOTAL" => true,
            "IFERROR" | "IFNA" | "ROUND" | "MROUND" => v.first().is_some_and(is_total),
            "IF" => v.iter().skip(1).take(2).any(is_total),
            _ => false,
        },
        Expr::Bin("+" | "-", a, b) => is_total(a) || is_total(b),
        _ => false,
    }
}
/// Hours that add up to more than a day are all counted: `h:mm` becomes `[h]:mm`, and `h:mm AM/PM` too.
fn beyond_a_day(code: &str) -> String {
    let Some(plain) = without_half(code) else { return code.into() };
    match plain.to_ascii_lowercase().find('h') {
        Some(i) => {
            let n = plain[i..].bytes().take_while(|b| b.eq_ignore_ascii_case(&b'h')).count();
            format!("{}[{}]{}", &plain[..i], &plain[i..i + n], &plain[i + n..])
        }
        None => code.into(),
    }
}
/// A code of hours without its AM and PM, nor the language that Excel says before it. `None` if it has something else.
fn without_half(code: &str) -> Option<String> {
    let bare = code.strip_prefix("[$-").and_then(|s| Some(s.split_once(']')?.1)).unwrap_or(code);
    let bare = bare.strip_suffix(";@").unwrap_or(bare);
    let lower = bare.to_ascii_lowercase();
    if lower.contains(['[', '"', ';']) {
        return None;
    }
    let Some((i, n)) = ["am/pm", "a/p"].iter().find_map(|x| Some((lower.find(x)?, x.len()))) else { return Some(bare.into()) };
    let after = &bare[i + n..];
    let before = bare[..i].trim_end_matches([' ', '\\']);
    Some(if before.is_empty() { after.trim_start_matches([' ', '\\']).into() } else { format!("{before}{after}") })
}
/// Whether it is what goes from one time of the day to another, both with AM or PM: `C2-B2`, `MOD(C2-B2,1)`.
fn is_span(l: &Workbook, i: usize, e: &Expr, depth: usize) -> bool {
    if depth > DEPTH {
        return false;
    }
    let go = |e: &Expr| is_span(l, i, e, depth + 1);
    let moment = |e: &Expr| matches!(e, Expr::R(_)) && of(l, i, e, depth + 1).is_some_and(|f| sort(f) == Sort::Time && f.code().to_ascii_lowercase().contains("am/pm"));
    match e {
        Expr::Bin("-", a, b) => moment(a) && moment(b) || go(a),
        Expr::Bin("+", a, b) => go(a) && !moment(b) || go(b) && !moment(a),
        Expr::F(n, v) if matches!(n.as_str(), "MOD" | "ABS" | "ROUND" | "MROUND" | "CEILING" | "FLOOR" | "IFERROR" | "MAX" | "MIN") => v.first().is_some_and(go),
        Expr::F(n, v) if n == "IF" => v.iter().skip(1).take(2).any(go),
        _ => false,
    }
}
impl Workbook {
    /// The format of cells like this one, if they are dates.
    pub fn date_format(&self, style: u16) -> Option<&Format> {
        Some(self.styles.format(style)).filter(|f| sort(f) == Sort::Date)
    }
    /// The format for the total of cells like this one, if they are amounts, percentages or hours.
    pub fn total_format(&self, style: u16) -> Option<Format> {
        let f = self.styles.format(style);
        match sort(f) {
            Sort::Money => Some(Format::parse(&with_cents_if_whole(f))),
            Sort::Percent => Some(Format::parse(f.code())),
            Sort::Time => Some(Format::parse(&beyond_a_day(f.code()))),
            _ => None,
        }
    }
}
fn with_cents_if_whole(f: &Format) -> String {
    if f.code().contains(['.', '¥', '?']) || f.code().contains('E') && !has_code(f) { f.code().to_string() } else { with_cents(f.code()) }
}
/// Days between two dates, or until today: a number, though it is made of dates.
pub(crate) fn is_days(l: &Workbook, i: usize, formula: &str) -> bool {
    matches!(parse(formula.strip_prefix('=').unwrap_or(formula)), Some(Expr::Bin("-", _, b)) if is_day(l, i, &b, 0))
}
fn is_day(l: &Workbook, i: usize, e: &Expr, depth: usize) -> bool {
    match e {
        Expr::F(n, _) if matches!(n.as_str(), "TODAY" | "NOW" | "DATE" | "EDATE" | "EOMONTH" | "WORKDAY" | "DATEVALUE") => true,
        _ => of(l, i, e, depth + 1).map_or_else(|| made(e, depth).is_some_and(|x| x.contains('y')), |f| sort(f) == Sort::Date),
    }
}
/// The same format code with two decimals after each number.
fn with_cents(code: &str) -> String {
    let mut o = String::with_capacity(code.len() + 6);
    let (mut quote, mut bracket, mut literal) = (false, false, false);
    let mut it = code.chars().peekable();
    while let Some(c) = it.next() {
        o.push(c);
        if std::mem::take(&mut literal) {
            continue;
        }
        match c {
            '"' => quote = !quote,
            _ if quote => {}
            '[' => bracket = true,
            ']' => bracket = false,
            '\\' | '_' | '*' => literal = true,
            '0' if !bracket && !matches!(it.peek(), Some('0' | '#' | ',')) => o.push_str(".00"),
            _ => {}
        }
    }
    o
}
fn of<'a>(l: &'a Workbook, i: usize, e: &Expr, depth: usize) -> Option<&'a Format> {
    if depth > DEPTH {
        return None;
    }
    let go = |e: &Expr| of(l, i, e, depth + 1);
    match e {
        Expr::R(r) => cells(l, i, r, None, false),
        Expr::Neg(e) => go(e),
        Expr::Bin("-", _, b) if is_day(l, i, b, depth) => None,
        Expr::Bin("+" | "-", a, b) => sum(go(a), go(b)),
        Expr::Bin("*", a, b) => product(go(a), go(b)),
        // An empty divisor may turn out to be the total of the amounts.
        Expr::Bin("/", _, b) if matches!(&**b, Expr::R(r) if empty(l, i, r)) => None,
        Expr::Bin("/", a, b) => match (go(a)?, go(b).map(sort)) {
            (f, None | Some(Sort::Figure | Sort::Percent)) if sort(f) == Sort::Money => Some(f),
            _ => None,
        },
        Expr::F(n, v) => match n.as_str() {
            // Dates are not added up: with more of them, or with amounts, the total is a number.
            "SUM" if v.iter().any(|x| matches!(x, Expr::R(r) if several_days(l, i, r))) => None,
            "SUM" | "MIN" | "MAX" | "AVERAGE" | "MEDIAN" | "LARGE" | "SMALL" | "ROUND" | "ROUNDUP" | "ROUNDDOWN" | "MROUND" | "CEILING" | "FLOOR" | "ABS" | "IFERROR" | "IFNA" | "SUMIFS" | "AVERAGEIFS" | "MAXIFS" | "MINIFS" => go(v.first()?),
            // Hours that end the next day: `MOD(end-start,1)`.
            "MOD" => go(v.first()?).filter(|f| sort(f) == Sort::Time),
            "SUBTOTAL" => go(v.get(1)?),
            "SUMIF" | "AVERAGEIF" => go(v.get(2).or(v.first())?),
            "IF" => go(v.get(1)?).or_else(|| go(v.get(2)?)),
            "SUMPRODUCT" => v.iter().map(go).reduce(product)?,
            "GETPIVOTDATA" => {
                // Only when the formula is written, and not at any price.
                let (h, f, c) = crate::eval::Ctx::limited(l, l.sheets.get(i)?, (0, 0), PIVOT_COST).pivot_cell(v).ok()?;
                Some(l.styles.format(h.style(f, c))).filter(|f| !f.is_general() && !f.is_text())
            }
            "XLOOKUP" => match v.get(2)? {
                Expr::R(r) => cells(l, i, r, None, true),
                _ => None,
            },
            "VLOOKUP" => match (v.get(1)?, v.get(2)?) {
                (Expr::R(r), Expr::V(crate::eval::Value::Num(n))) if *n >= 1. => cells(l, i, r, Some(*n as u32 - 1), true),
                _ => None,
            },
            "INDEX" => match (v.first()?, v.get(2)) {
                (Expr::R(r), None) => cells(l, i, r, None, true),
                (Expr::R(r), Some(Expr::V(crate::eval::Value::Num(n)))) if *n >= 1. => cells(l, i, r, Some(*n as u32 - 1), true),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}
fn sum<'a>(a: Option<&'a Format>, b: Option<&'a Format>) -> Option<&'a Format> {
    match (a.map(sort), b.map(sort)) {
        (Some(Sort::Percent), Some(Sort::Percent)) => a,
        (Some(Sort::Percent), x) => b.filter(|_| x != Some(Sort::Figure)),
        (x, Some(Sort::Percent)) => a.filter(|_| x != Some(Sort::Figure)),
        // Hours added to a day are still that day.
        (Some(Sort::Time), Some(Sort::Date)) => b,
        (Some(Sort::Figure), Some(_)) => b,
        _ => a.or(b),
    }
}
fn product<'a>(a: Option<&'a Format>, b: Option<&'a Format>) -> Option<&'a Format> {
    match (a.map(sort), b.map(sort)) {
        (Some(Sort::Money), Some(Sort::Money)) => None,
        (Some(Sort::Money), _) => a,
        (_, Some(Sort::Money)) => b,
        (Some(Sort::Percent), Some(Sort::Percent)) => a,
        _ => None,
    }
}
fn empty(l: &Workbook, i: usize, r: &CellRef) -> bool {
    let i = r.sheet.as_ref().map_or(Some(i), |n| l.sheet_index(n));
    i.and_then(|i| l.sheets.get(i)?.cell(r.a.2, r.a.0)).is_none_or(|x| x.kind == Kind::Blank)
}
/// A range that starts with a date and goes on with something that is not a number of days.
fn several_days(l: &Workbook, i: usize, r: &CellRef) -> bool {
    let Some(h) = r.sheet.as_ref().map_or(Some(i), |n| l.sheet_index(n)).and_then(|i| l.sheets.get(i)) else { return false };
    let (f0, f1, c0, c1) = (r.a.2.min(r.b.2), r.a.2.max(r.b.2), r.a.0.min(r.b.0), r.a.0.max(r.b.0));
    let mut kinds = (f0..=f1.min(f0 + ROWS)).flat_map(|f| (c0..=c1.min(c0 + ROWS)).map(move |c| (f, c))).filter_map(|(f, c)| h.cell(f, c)).filter(|x| x.kind == Kind::Num || x.formula).map(|x| sort(l.styles.format(x.style)));
    kinds.next() == Some(Sort::Date) && kinds.any(|k| matches!(k, Sort::Date | Sort::Money | Sort::Percent))
}
/// The format of the first number of a range, or of one of its columns.
fn cells<'a>(l: &'a Workbook, i: usize, r: &CellRef, col: Option<u32>, numbers: bool) -> Option<&'a Format> {
    let i = match &r.sheet {
        Some(n) => l.sheet_index(r.sheets().map_or(n, |x| x.0))?,
        None => i,
    };
    let h = l.sheets.get(i)?;
    let (f0, f1) = (r.a.2.min(r.b.2), r.a.2.max(r.b.2));
    let c = r.a.0.min(r.b.0) + col.unwrap_or(0);
    if c > r.a.0.max(r.b.0) {
        return None;
    }
    let one = f0 == f1 && !numbers;
    let x = (f0..=f1.min(f0 + ROWS)).filter_map(|f| h.cell(f, c)).find(|x| one || x.kind == Kind::Num || x.formula)?;
    Some(l.styles.format(x.style)).filter(|f| !f.is_general() && !f.is_text())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;

    /// Hours of the day with AM or PM added up, or taken one from another, are no longer an hour of the day.
    #[test]
    fn hours_with_am_and_pm() {
        for (code, x) in [("h:mm AM/PM", "[h]:mm"), ("[$-409]h:mm\\ AM/PM;@", "[h]:mm"), ("[$-F400]h:mm:ss AM/PM", "[h]:mm:ss"), ("AM/PM h:mm", "[h]:mm"), ("hh:mm A/P", "[hh]:mm"), ("[h]:mm", "[h]:mm"), ("[h]:mm;@", "[h]:mm;@"), ("mm:ss", "mm:ss"), ("h\" h\"", "h\" h\"")] {
            assert_eq!(beyond_a_day(code), x);
        }
        let mut q = crate::blank::template("Uno");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let v = ["8:30 AM", "9:15 PM", "10:45 PM", "0:30"].iter().enumerate().map(|(f, t)| (f as u32, 0, t.to_string())).collect();
        e.write(&mut l, 0, v).unwrap();
        for (f, x) in [("=SUMA(A1:A3)", "52:30"), ("=A2-A1", "12:45"), ("=RESIDUO(A1-A2;1)", "11:15"), ("=A2-A1-A4", "12:15"), ("=SI(A1=\"\";\"\";A2-A1)", "12:45"), ("=A1+A4", "9:00 AM"), ("=A2-A4", "8:45 PM"), ("=MAX(A1:A3)", "10:45 PM"), ("=A2", "9:15 PM"), ("=SUMAPRODUCTO(SUMAR.SI(A1:A3;A1:A3;A1:A3))", "52:30"), ("=SI(A1=\"\";\"\";SUMA(A1:A3))", "52:30"), ("=SI.ERROR(SUMA(A1:A3);0)", "52:30")] {
            e.write(&mut l, 0, vec![(0, 2, f.into())]).unwrap();
            assert_eq!(l.visible(&l.sheets[0], 0, 2), x, "{f}");
            e.undo(&mut l, false);
        }
    }

    /// The next check of a car, or nothing: it was seen as 46082.
    #[test]
    fn a_date_made_inside_the_formula() {
        let mut q = crate::blank::template("Uno");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.write(&mut l, 0, vec![(0, 0, "01/02/2026".into())]).unwrap();
        for f in ["=SI(A1=\"\";\"\";FECHA.MES(A1;1))", "=SI(A1<>\"\";FECHA.MES(A1;1);\"\")", "=SI.ERROR(FECHA(2026;3;1);0)", "=MAX(FECHA(2026;3;1);FECHA(2025;3;1))"] {
            e.write(&mut l, 0, vec![(1, 1, f.into())]).unwrap();
            assert_eq!(l.visible(&l.sheets[0], 1, 1), "01/03/2026", "{f}");
            e.undo(&mut l, false);
        }
        // Hours to the quarter are hours.
        e.write(&mut l, 0, vec![(3, 0, "7:40".into())]).unwrap();
        e.write(&mut l, 0, vec![(3, 1, "=MULTIPLO.INFERIOR(A4;1/96)".into())]).unwrap();
        assert_eq!(l.visible(&l.sheets[0], 3, 1), "7:30");
        // The cells of a table are named by their column.
        let rows = ["Uds.", "Precio", "Cobro", "Alta", "Valor"].iter().enumerate().map(|(c, t)| (9, c as u32, t.to_string()));
        e.write(&mut l, 0, rows.chain([(10, 0, "3".into()), (10, 1, "4,50 €".into()), (10, 2, "7 EUR".into()), (10, 3, "01/02/2026".into())]).collect()).unwrap();
        e.create_table(&mut l, 0, crate::Range::read("A10:E11").unwrap(), true, None).unwrap();
        for (f, x) in [("=[@[Uds.]]*[@Precio]", "13,50 €"), ("=[@[Uds.]]*[@Cobro]", "21,00 EUR"), ("=[@Alta]+1", "02/02/2026"), ("=[@Alta]-[@Alta]", "0")] {
            e.write(&mut l, 0, vec![(10, 4, f.into())]).unwrap();
            assert_eq!(l.visible(&l.sheets[0], 10, 4), x, "{f}");
            e.undo(&mut l, false);
        }
        // Days between dates and other figures are still numbers.
        for (f, x) in [("=SI(A1=\"\";\"\";FECHA(2026;3;1)-A1)", "28"), ("=SI(A1=\"\";5;HOY())", ""), ("=DIA(FECHA(2026;3;1))", "1")] {
            e.write(&mut l, 0, vec![(2, 2, f.into())]).unwrap();
            let t = l.visible(&l.sheets[0], 2, 2);
            assert!(if x.is_empty() { !t.contains('/') } else { t == x }, "{f}: {t}");
            e.undo(&mut l, false);
        }
    }
}
