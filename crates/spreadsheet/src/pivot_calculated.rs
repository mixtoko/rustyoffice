//! Calculated fields of a pivot table: a formula over the sums of other fields. It is computed
//! for each cell of the table, totals too, with what the other fields add up to there.
use super::{fields, By, Definition, Extra};
use crate::eval::{Ctx, Value, VALUE};
use crate::parse::Expr;
use crate::Workbook;
use ooxml::regional::Conventions;
use std::collections::{BTreeSet, HashMap};

/// What Excel lets be typed in a cell.
const MAX_FORMULA: usize = 8_192;
/// Bytes of all the formulas, and fields of the table, times the cells they are computed in.
const MAX_WORK: usize = 400_000_000;
const UNKNOWN: &str = "La fórmula de un campo calculado usa algo que no es un campo de la tabla";

/// A piece of a formula: a field, or what is between them.
enum Piece<'a> {
    Text(&'a str),
    Field(usize),
}
fn begins(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}
fn goes_on(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '.')
}
/// Cuts a formula in pieces. `typed` is one that a person writes: the names may go without
/// quotes even if they have spaces, and the words are those of the language.
fn pieces<'a>(f: &'a str, names: &[String], typed: bool) -> Result<Vec<Piece<'a>>, String> {
    let lower: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
    let by_name: HashMap<&str, usize> = lower.iter().enumerate().rev().map(|(i, n)| (n.as_str(), i)).collect();
    let mut o = vec![];
    let (mut from, mut i) = (0, 0);
    while let Some(c) = f[i..].chars().next() {
        let rest = &f[i..];
        match c {
            '"' => i += rest[1..].find('"').map(|k| k + 2).ok_or("falta cerrar unas comillas")?,
            '\'' => {
                let (mut name, mut k) = (String::new(), 1);
                loop {
                    let n = rest[k..].find('\'').ok_or("falta cerrar unas comillas")?;
                    name.push_str(&rest[k..k + n]);
                    k += n + 1;
                    if !rest[k..].starts_with('\'') {
                        break;
                    }
                    name.push('\'');
                    k += 1;
                }
                let field = *by_name.get(name.trim().to_lowercase().as_str()).ok_or(UNKNOWN)?;
                o.extend([Piece::Text(&f[from..i]), Piece::Field(field)]);
                i += k;
                from = i;
            }
            // A number, with its exponent.
            c if c.is_ascii_digit() => i += rest.find(|c: char| !goes_on(c)).unwrap_or(rest.len()),
            c if begins(c) => {
                let mut end = rest.find(|c: char| !goes_on(c)).unwrap_or(rest.len());
                let mut field = by_name.get(rest[..end].to_lowercase().as_str()).copied();
                if typed {
                    // The longest name that is there.
                    for (k, n) in names.iter().enumerate() {
                        let whole = n.len() > end && rest.get(..n.len()).is_some_and(|t| t.to_lowercase() == lower[k]) && !rest[n.len()..].starts_with(goes_on);
                        if whole {
                            (end, field) = (n.len(), Some(k));
                        }
                    }
                }
                let call = rest[end..].trim_start().starts_with('(');
                match field.filter(|_| !call) {
                    Some(k) => {
                        o.extend([Piece::Text(&f[from..i]), Piece::Field(k)]);
                        from = i + end;
                    }
                    None if typed || call || matches!(&*rest[..end].to_ascii_uppercase(), "TRUE" | "FALSE") => {}
                    None => return Err(UNKNOWN.into()),
                }
                i += end;
            }
            // There are no cells here.
            '$' | '!' | ':' | '[' | ']' | '@' | '#' => return Err(UNKNOWN.into()),
            c => i += c.len_utf8(),
        }
    }
    o.push(Piece::Text(&f[from..]));
    Ok(o)
}
/// What stands for a field while the rest of the formula is translated or read.
fn stand_in(k: usize) -> String {
    format!("_field.{k}_")
}
/// A name as a formula writes it.
fn quoted(n: &str) -> String {
    let plain = n.starts_with(begins) && n.chars().all(|c| c.is_alphabetic() || c == '_') && !matches!(&*n.to_ascii_uppercase(), "TRUE" | "FALSE");
    if plain { n.to_string() } else { format!("'{}'", n.replace('\'', "''")) }
}
fn joined(v: Vec<Piece>, field: &dyn Fn(usize) -> String) -> String {
    v.into_iter().map(|p| match p {
        Piece::Text(t) => t.to_string(),
        Piece::Field(k) => field(k),
    }).collect()
}

/// The calculated fields that some values need, ready to be computed.
pub(super) struct Program {
    /// Columns of the source whose sums they use.
    pub columns: Vec<usize>,
    /// Each field after those it uses.
    steps: Vec<(usize, Expr)>,
    size: usize,
    bytes: usize,
}
impl Program {
    pub fn new(l: &Workbook, d: &Definition, wanted: impl Iterator<Item = usize>) -> Result<Program, String> {
        let mut p = Program { columns: vec![], steps: vec![], size: d.len(), bytes: 0 };
        let wanted: BTreeSet<usize> = wanted.filter(|f| d.calculated(*f).is_some()).collect();
        if wanted.is_empty() {
            return Ok(p);
        }
        let names = fields(l, d);
        let mut columns = BTreeSet::new();
        // Being looked at, and done.
        let mut seen: HashMap<usize, bool> = HashMap::new();
        // Without recursion: a formula may use another, and so on, as many times as there are.
        let mut ready: HashMap<usize, Expr> = HashMap::new();
        let mut left: Vec<(usize, bool)> = wanted.into_iter().map(|f| (f, false)).collect();
        while let Some((f, after)) = left.pop() {
            if after {
                seen.insert(f, true);
                p.steps.extend(ready.remove(&f).map(|e| (f, e)));
                continue;
            }
            match seen.get(&f) {
                Some(true) => continue,
                Some(false) => return Err("La fórmula de un campo calculado se usa a sí misma".into()),
                None => {}
            }
            seen.insert(f, false);
            let text = d.calculated(f).ok_or(UNKNOWN)?;
            p.bytes += text.len();
            let v = pieces(text, &names, false)?;
            left.push((f, true));
            for x in &v {
                match x {
                    Piece::Field(k) if *k < d.width() => {
                        columns.insert(*k);
                    }
                    Piece::Field(k) if d.calculated(*k).is_none() => return Err("Un campo calculado no puede usar los grupos de otro".into()),
                    Piece::Field(k) if seen.get(k) == Some(&true) => {}
                    Piece::Field(k) => left.push((*k, false)),
                    Piece::Text(_) => {}
                }
            }
            let e = crate::parse::parse(&joined(v, &stand_in)).filter(|e| only_values(e)).ok_or("La fórmula de un campo calculado no está bien escrita")?;
            ready.insert(f, e);
        }
        p.columns = columns.into_iter().collect();
        Ok(p)
    }
    /// That it can be computed in so many cells.
    pub fn check(&self, cells: usize) -> Result<(), String> {
        if self.bytes > 0 && cells.saturating_mul(self.bytes + self.size) > MAX_WORK { Err("La tabla dinámica saldría demasiado grande: pon menos campos en filas o columnas".into()) } else { Ok(()) }
    }
    /// The value of a field, with the sums of [`Program::columns`].
    pub fn value(&self, l: &Workbook, sheet: usize, field: usize, sums: &dyn Fn(usize) -> f64) -> Value {
        let mut known: Vec<Value> = vec![Value::Num(0.); self.size];
        self.columns.iter().enumerate().for_each(|(i, c)| known[*c] = Value::Num(sums(i)));
        let cx = Ctx::new(l, &l.sheets[sheet], (0, 0), (0, 0));
        for (f, e) in &self.steps {
            let v = match cx.compute(&filled(e, &known)) {
                Some(v @ (Value::Num(_) | Value::Error(_))) => v,
                _ => Value::Error(VALUE),
            };
            if *f == field {
                return v;
            }
            known[*f] = v;
        }
        Value::Error(VALUE)
    }
}
/// Without cells nor names of the workbook.
fn only_values(e: &Expr) -> bool {
    match e {
        Expr::V(_) | Expr::Matrix(_) => true,
        Expr::Name(n) => n.starts_with("_field."),
        Expr::R(_) => false,
        Expr::Neg(a) | Expr::Pct(a) => only_values(a),
        Expr::Bin(_, a, b) => only_values(a) && only_values(b),
        Expr::F(n, a) => !matches!(n.as_str(), "INDIRECT" | "OFFSET" | "LET" | "LAMBDA") && a.iter().all(only_values),
    }
}
fn filled(e: &Expr, known: &[Value]) -> Expr {
    let one = |e: &Expr| Box::new(filled(e, known));
    match e {
        Expr::Name(n) => {
            let k = n.trim_start_matches("_field.").trim_end_matches('_').parse::<usize>().ok();
            Expr::V(k.and_then(|k| known.get(k)).cloned().unwrap_or(Value::Error(VALUE)))
        }
        Expr::Neg(a) => Expr::Neg(one(a)),
        Expr::Pct(a) => Expr::Pct(one(a)),
        Expr::Bin(o, a, b) => Expr::Bin(o, one(a), one(b)),
        Expr::F(n, a) => Expr::F(n.clone(), a.iter().map(|x| filled(x, known)).collect()),
        e => e.clone(),
    }
}

impl Definition {
    /// The formula of a field, as the file writes it, if it is a calculated one.
    pub fn calculated(&self, field: usize) -> Option<&str> {
        match &self.extra.get(field.checked_sub(self.width())?)?.by {
            By::Formula(f) => Some(f),
            _ => None,
        }
    }
    /// The same as a person writes it, in the language of `cv`.
    pub fn calculated_text(&self, l: &Workbook, field: usize, cv: &Conventions) -> Option<String> {
        let f = self.calculated(field)?;
        let names = fields(l, self);
        let Ok(v) = pieces(f, &names, false) else { return Some(format!("={f}")) };
        Some(format!("={}", named(crate::functions::to_regional(&joined(v, &stand_in), cv), &names)))
    }
    /// Makes a calculated field, or changes the one that is there. Gives its place.
    pub fn set_calculated(&mut self, l: &Workbook, field: Option<usize>, name: &str, formula: &str, cv: &Conventions) -> Result<usize, String> {
        let (name, formula) = (name.trim(), formula.trim().trim_start_matches('=').trim());
        if name.is_empty() {
            return Err("Escribe el nombre del campo".into());
        }
        if formula.is_empty() || formula.len() > MAX_FORMULA {
            return Err("Escribe la fórmula, como =Ventas*0,21".replace("0,21", &format!("0{}21", cv.decimal)));
        }
        let names = fields(l, self);
        if names.iter().enumerate().any(|(i, n)| Some(i) != field && n.to_lowercase() == name.to_lowercase()) {
            return Err("Ya hay un campo que se llama así".into());
        }
        let text = crate::functions::from_regional(&joined(pieces(formula, &names, true)?, &stand_in), cv)?;
        let text = named(text, &names);
        let mut d = self.clone();
        let k = match field.filter(|f| self.calculated(*f).is_some()) {
            Some(k) => k,
            None => {
                if self.len() >= super::MAX_FIELDS as usize {
                    return Err("La tabla dinámica tiene demasiados campos".into());
                }
                d.extra.push(Extra { name: name.into(), base: usize::MAX, by: By::Formula(String::new()) });
                d.len() - 1
            }
        };
        d.extra[k - self.width()].by = By::Formula(text);
        // Tried with the old name, which is the one the others know it by.
        Program::new(l, &d, std::iter::once(k))?;
        if d.extra[k - self.width()].name != name {
            let others: Vec<(usize, String)> = (0..d.extra.len()).filter_map(|x| {
                let v = pieces(d.calculated(self.width() + x)?, &names, false).ok()?;
                Some((x, joined(v, &|f| quoted(if f == k { name } else { names.get(f).map_or("", |n| n) }))))
            }).collect();
            others.into_iter().for_each(|(x, f)| d.extra[x].by = By::Formula(f));
            d.extra[k - self.width()].name = name.into();
        }
        *self = d;
        Ok(k)
    }
    /// Takes away a calculated field, if no other one uses it.
    pub fn remove_calculated(&mut self, l: &Workbook, field: usize) -> Result<(), String> {
        if self.calculated(field).is_none() {
            return Err("Ese campo no es calculado".into());
        }
        let names = fields(l, self);
        let uses = |f: usize| f != field && self.calculated(f).and_then(|t| pieces(t, &names, false).ok()).is_some_and(|v| v.iter().any(|p| matches!(p, Piece::Field(k) if *k == field)));
        if (self.width()..self.len()).any(uses) {
            return Err("Otro campo calculado usa este: quita antes el otro".into());
        }
        self.remove(field);
        self.drop_extra(&[field]);
        Ok(())
    }
    /// The column whose number format fits its results: the first one it uses, unless it divides.
    pub(super) fn format_of(&self, names: &[String], field: usize) -> Option<usize> {
        let Some(f) = self.calculated(field) else { return Some(field) };
        let v = pieces(f, names, false).ok()?;
        if v.iter().any(|p| matches!(p, Piece::Text(t) if t.contains('/'))) {
            return None;
        }
        v.iter().find_map(|p| if let Piece::Field(k) = p { Some(*k) } else { None }).filter(|k| *k < self.width())
    }
}
/// The names again in place of what stood for them.
fn named(text: String, names: &[String]) -> String {
    let mut o = String::with_capacity(text.len());
    let mut rest = &text[..];
    while let Some(i) = rest.find("_field.") {
        o.push_str(&rest[..i]);
        let k = &rest[i + 7..];
        let n = k.find('_').unwrap_or(k.len());
        o.push_str(&k[..n].parse::<usize>().ok().and_then(|k| names.get(k)).map_or(String::new(), |n| quoted(n)));
        rest = &k[(n + 1).min(k.len())..];
    }
    o + rest
}

#[cfg(test)]
#[path = "pivot_calculated_tests.rs"]
mod tests;
