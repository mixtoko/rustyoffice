//! What an automatic filter lets through: from the records of BIFF8 and BIFF12 to XLSX.
use crate::reading::{cp1252, L};
use crate::write::{num, xml_escape_text};
use std::fmt::Write as _;

/// What a value of the column is compared with.
enum Is {
    /// Its operator, from 1 to 6, and the value.
    Value(u8, String),
    Blank,
    Any,
}
const OPERATORS: [&str; 7] = ["", "lessThan", "equal", "lessThanOrEqual", "greaterThan", "notEqual", "greaterThanOrEqual"];

fn operator(sign: u8) -> Option<u8> {
    Some(if (1..=6).contains(&sign) { sign } else { return None })
}
fn number(sign: u8, v: f64) -> Option<Is> {
    let mut s = String::new();
    num(&mut s, v);
    Some(Is::Value(operator(sign)?, s))
}
fn logical(sign: u8, v: u8, error: bool) -> Option<Is> {
    let s = if error { crate::xls::formula::error(v) } else if v != 0 { "TRUE" } else { "FALSE" };
    Some(Is::Value(operator(sign)?, s.into()))
}
fn top(o: &mut String, column: u32, best: bool, percent: bool, n: f64) {
    let _ = write!(o, "<filterColumn colId=\"{column}\"><top10{}{} val=\"", if best { "" } else { " top=\"0\"" }, if percent { " percent=\"1\"" } else { "" });
    num(o, n);
    o.push_str("\"/></filterColumn>");
}
/// `false`, with nothing written, if XLSX cannot say it: blanks and something other than a value.
fn compared(o: &mut String, column: u32, all: bool, v: &[Is]) -> bool {
    let blanks = v.iter().any(|x| matches!(x, Is::Blank));
    if blanks && v.len() > 1 && (all || v.iter().any(|x| !matches!(x, Is::Blank | Is::Value(2, _)))) {
        return false;
    }
    let _ = write!(o, "<filterColumn colId=\"{column}\">");
    if blanks {
        // Blanks, alone or with a value.
        o.push_str("<filters blank=\"1\"");
        let rest: Vec<&String> = v.iter().filter_map(|x| if let Is::Value(2, s) = x { Some(s) } else { None }).collect();
        o.push_str(if rest.is_empty() { "/>" } else { ">" });
        for s in &rest {
            o.push_str("<filter val=\"");
            xml_escape_text(o, s);
            o.push_str("\"/>");
        }
        o.push_str(if rest.is_empty() { "" } else { "</filters>" });
    } else {
        o.push_str(if all && v.len() > 1 { "<customFilters and=\"1\">" } else { "<customFilters>" });
        for x in v {
            let (op, s) = match x {
                Is::Value(op, s) => (*op, s.as_str()),
                _ => (5, " "),
            };
            o.push_str("<customFilter");
            if op != 2 {
                let _ = write!(o, " operator=\"{}\"", OPERATORS[op as usize]);
            }
            o.push_str(" val=\"");
            xml_escape_text(o, s);
            o.push_str("\"/>");
        }
        o.push_str("</customFilters>");
    }
    o.push_str("</filterColumn>");
    true
}

/// `AutoFilter` of BIFF: one column. `None` if it says something that is not known.
pub(crate) fn of_biff8(d: &[u8], biff8: bool) -> Option<String> {
    let mut r = L::new(d);
    let (column, flags) = (r.u16()? as u32, r.u16()?);
    let mut o = String::new();
    if flags & 0x10 != 0 {
        top(&mut o, column, flags & 0x20 != 0, flags & 0x40 != 0, (flags >> 7) as f64);
        return Some(o);
    }
    let (a, b) = (r.bytes(10)?, r.bytes(10)?);
    let mut v = vec![];
    for x in [a, b] {
        let (kind, sign) = (x[0], x[1]);
        let mut y = L::new(&x[2..]);
        v.push(match kind {
            0 => continue,
            2 => number(sign, crate::xls::rk(y.u32()?))?,
            4 => number(sign, y.f64()?)?,
            6 => {
                let n = x[6] as usize;
                let s = if biff8 { let wide = r.u8()? & 1 != 0; r.chars(n, wide)? } else { cp1252(r.bytes(n)?) };
                Is::Value(operator(sign)?, s)
            }
            8 => logical(sign, x[2], x[3] != 0)?,
            0x0C => Is::Blank,
            0x0E => Is::Any,
            _ => return None,
        });
    }
    (!v.is_empty() && compared(&mut o, column, flags & 3 == 0, &v)).then_some(o)
}

/// The columns of a filter of an XLSB, record after record.
#[derive(Default)]
pub(crate) struct Columns {
    column: Option<u32>,
    all: bool,
    custom: Vec<Is>,
    /// The list of values being read: whether the blanks are in it, and the others.
    list: Option<(bool, String)>,
    /// Those that were left out.
    pub lost: bool,
}
impl Columns {
    /// Whether the record is of a filter.
    pub fn record(&mut self, t: u32, d: &[u8], o: &mut String) -> bool {
        let mut r = L::new(d);
        match t {
            163 => *self = Columns { column: r.u32(), lost: self.lost, ..Default::default() },
            165..=175 if self.column.is_none() => {}
            165 => self.list = Some((r.u32().unwrap_or(0) != 0, String::new())),
            166 => {
                if let Some((blank, s)) = self.list.take() {
                    let _ = write!(o, "<filterColumn colId=\"{}\"><filters{}>{s}</filters></filterColumn>", self.column.unwrap_or(0), if blank { " blank=\"1\"" } else { "" });
                }
            }
            167 => {
                if let Some((_, s)) = &mut self.list {
                    s.push_str("<filter val=\"");
                    xml_escape_text(s, &crate::xlsb::string(d, &mut 0).unwrap_or_default());
                    s.push_str("\"/>");
                }
            }
            170 => match (r.u8(), r.f64()) {
                (Some(f), Some(n)) => top(o, self.column.unwrap_or(0), f & 1 != 0, f & 2 != 0, n),
                _ => self.lost = true,
            },
            // 0 is "and"; 1, "or".
            172 => self.all = r.u32().unwrap_or(1) == 0,
            174 => match Self::custom(d) {
                Some(x) => self.custom.push(x),
                None => self.lost = true,
            },
            173 => {
                let v = std::mem::take(&mut self.custom);
                if !(1..=2).contains(&v.len()) || !compared(o, self.column.unwrap_or(0), self.all, &v) {
                    self.lost = true;
                }
            }
            // By colour, by icon, relative to today or by dates.
            168 | 169 | 171 | 175 => {
                self.lost = true;
                self.list = None;
            }
            _ => return false,
        }
        true
    }
    fn custom(d: &[u8]) -> Option<Is> {
        let mut r = L::new(d);
        let (kind, sign, v) = (r.u8()?, r.u8()?, r.bytes(8)?);
        match kind {
            4 => number(sign, f64::from_le_bytes(v.try_into().ok()?)),
            6 => Some(Is::Value(operator(sign)?, crate::xlsb::string(d, &mut 10)?)),
            8 => logical(sign, v[0], false),
            0x0C => Some(Is::Blank),
            0x0E => Some(Is::Any),
            _ => None,
        }
    }
}
