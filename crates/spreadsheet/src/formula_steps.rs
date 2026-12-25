//! «Evaluate Formula»: a formula worked out piece by piece, as it would be done by hand, to see
//! where it goes wrong. Each step is the whole formula with one more piece replaced by its result.
use crate::eval::{Ctx, Value};
use crate::parse::{CellRef, Expr};
use crate::{functions, letters, Workbook};

/// Steps shown at most, and letters of each.
const STEPS: usize = 200;
const LETTERS: usize = 2000;

#[derive(Clone, PartialEq, Debug)]
pub struct Step {
    /// What is worked out, and what it gives, as they are written here.
    pub piece: String,
    pub gives: String,
    /// The formula after it.
    pub formula: String,
}

/// Those that take their values and nothing else of their cells, so that the value can be put in
/// their place: `SUM(A1)` is not `SUM("5")`, but `ROUND(A1;0)` is `ROUND(5;0)`.
const BY_VALUE: [&str; 38] = [
    "IF", "IFERROR", "IFNA", "NOT", "ROUND", "ROUNDUP", "ROUNDDOWN", "INT", "TRUNC", "ABS", "SQRT", "MOD", "POWER", "EXP", "LN", "LOG", "LOG10", "SIGN", "LEFT", "RIGHT", "MID", "LEN", "UPPER", "LOWER", "PROPER", "TRIM", "TEXT", "VALUE", "SUBSTITUTE",
    "FIND", "SEARCH", "REPT", "DATE", "YEAR", "MONTH", "DAY", "WEEKDAY", "EDATE",
];

fn value(v: &Value) -> String {
    match v {
        Value::Num(n) => format!("{n}"),
        Value::Txt(t) => format!("\"{}\"", t.replace('"', "\"\"")),
        Value::Log(b) => if *b { "TRUE" } else { "FALSE" }.into(),
        Value::Error(e) => crate::ERRORS.get(*e as usize).map_or("#VALUE!", |x| x.0).into(),
        Value::Empty => String::new(),
    }
}
fn corner(o: &mut String, (c, fixed_c, f, fixed_f): (u32, bool, u32, bool), columns: bool, rows: bool) {
    if columns {
        o.push_str(if fixed_c { "$" } else { "" });
        o.push_str(&letters(c));
    }
    if rows {
        o.push_str(if fixed_f { "$" } else { "" });
        o.push_str(&(f + 1).to_string());
    }
}
fn cells(o: &mut String, r: &CellRef) {
    if let Some(s) = &r.sheet {
        // Several sheets, or a sheet of another workbook, go in one pair of quotes.
        o.push_str(&functions::quote_sheet(s));
        o.push('!');
    }
    let whole_columns = r.a.2 == 0 && r.b.2 == crate::MAX_ROWS - 1;
    let whole_rows = !whole_columns && r.a.0 == 0 && r.b.0 == crate::MAX_COLS - 1;
    corner(o, r.a, !whole_rows, !whole_columns);
    if r.a != r.b {
        o.push(':');
        corner(o, r.b, !whole_rows, !whole_columns);
    }
}
/// How tightly it binds: what is inside something that binds more goes in parentheses.
fn strength(e: &Expr) -> u8 {
    match e {
        Expr::Bin(o, ..) => match *o {
            "&" => 2,
            "+" | "-" => 3,
            "*" | "/" => 4,
            "^" => 5,
            _ => 1,
        },
        Expr::V(Value::Num(n)) if *n < 0. => 6,
        Expr::Neg(_) => 6,
        Expr::Pct(_) => 7,
        _ => 8,
    }
}
/// The formula in English, as it goes in the file.
fn write(o: &mut String, e: &Expr) {
    if o.len() > 4 * LETTERS {
        return;
    }
    let inner = |o: &mut String, x: &Expr, least: u8| {
        let around = strength(x) < least;
        o.push_str(if around { "(" } else { "" });
        write(o, x);
        o.push_str(if around { ")" } else { "" });
    };
    match e {
        // Alone it is an empty cell; between operators, nothing would not be a formula.
        Expr::V(Value::Empty) => o.push_str("\"\""),
        Expr::V(v) => o.push_str(&value(v)),
        Expr::R(r) => cells(o, r),
        Expr::Name(n) => o.push_str(n),
        Expr::Neg(a) => {
            o.push('-');
            inner(o, a, 6);
        }
        Expr::Pct(a) => {
            inner(o, a, 7);
            o.push('%');
        }
        Expr::Bin(op, a, b) => {
            let s = strength(e);
            inner(o, a, s);
            o.push_str(op);
            inner(o, b, s + 1);
        }
        Expr::F(n, a) if matches!(&**n, ":" | " ") && a.len() == 2 => {
            write(o, &a[0]);
            o.push_str(n);
            write(o, &a[1]);
        }
        Expr::F(n, a) => {
            let mut a = &a[..];
            match (&**n, a) {
                (",", _) => {}
                ("()", [f, rest @ ..]) => {
                    write(o, f);
                    a = rest;
                }
                _ => o.push_str(n),
            }
            o.push('(');
            for (k, x) in a.iter().enumerate() {
                o.push_str(if k > 0 { "," } else { "" });
                if !matches!(x, Expr::V(Value::Empty)) {
                    write(o, x);
                }
            }
            o.push(')');
        }
        Expr::Matrix(m) => {
            o.push('{');
            for (k, row) in m.iter().enumerate() {
                o.push_str(if k > 0 { ";" } else { "" });
                o.push_str(&row.iter().map(value).collect::<Vec<_>>().join(","));
            }
            o.push('}');
        }
    }
}
fn shown(e: &Expr) -> String {
    let mut o = String::new();
    write(&mut o, e);
    let t = functions::to_local(&o);
    match t.char_indices().nth(LETTERS) {
        Some((i, _)) => format!("{}…", &t[..i]),
        None => t,
    }
}

enum Next<'a> {
    /// This piece is worked out.
    Here(&'a mut Expr),
    /// This function chooses one of its arguments, and the rest does not count.
    Choose(&'a mut Expr, usize),
    Nothing,
}
fn single(e: &Expr) -> bool {
    matches!(e, Expr::R(r) if (r.a.0, r.a.2) == (r.b.0, r.b.2) && r.sheets().is_none())
}
/// The first piece to work out: from the left, and what is inside before what is around it.
fn next<'a>(e: &'a mut Expr, ctx: &Ctx) -> Next<'a> {
    let settled = |x: &Expr| matches!(x, Expr::V(_));
    match e {
        Expr::V(_) | Expr::Matrix(_) => Next::Nothing,
        // One that is not a cell by itself is worked out where it is used.
        Expr::R(_) => if single(e) { Next::Here(e) } else { Next::Nothing },
        Expr::Name(_) => Next::Here(e),
        Expr::Neg(a) | Expr::Pct(a) => if settled(a) || !can_enter(a) { Next::Here(e) } else {
            let (Expr::Neg(a) | Expr::Pct(a)) = e else { return Next::Nothing };
            next(a, ctx)
        },
        Expr::Bin(_, a, b) => {
            let (left, right) = (settled(a) || !can_enter(a), settled(b) || !can_enter(b));
            if left && right {
                return Next::Here(e);
            }
            let Expr::Bin(_, a, b) = e else { return Next::Nothing };
            next(if left { b } else { a }, ctx)
        }
        Expr::F(n, a) => {
            let by_value = BY_VALUE.contains(&&**n);
            // Of a condition, only the side that it takes.
            if matches!(&**n, "IF" | "IFERROR" | "IFNA") && a.len() >= 2 {
                if let Expr::V(v) = &a[0] {
                    let k = match (&**n, v) {
                        ("IF", Value::Error(_) | Value::Txt(_)) => None,
                        ("IF", _) => Some(if v.num().is_some_and(|x| x != 0.) { 1 } else { 2 }),
                        ("IFERROR", Value::Error(_)) => Some(1),
                        ("IFNA", Value::Error(e)) if *e == crate::eval::ND => Some(1),
                        _ => Some(0),
                    };
                    return match k.filter(|k| *k < a.len()) {
                        Some(k) => Next::Choose(e, k),
                        None => Next::Here(e),
                    };
                }
                if can_enter(&a[0]) {
                    let Expr::F(_, a) = e else { return Next::Nothing };
                    return next(&mut a[0], ctx);
                }
                return Next::Here(e);
            }
            // These give names to things, or a function: they only have sense whole.
            let whole = matches!(&**n, "LET" | "LAMBDA" | "()" | "MAP" | "REDUCE" | "SCAN" | "BYROW" | "BYCOL" | "MAKEARRAY" | ":" | " " | ",");
            let k = if whole { None } else { a.iter().position(|x| !settled(x) && if by_value { can_enter(x) } else { !matches!(x, Expr::R(_) | Expr::Name(_)) && can_enter(x) && !crate::parse::da_ref(x) }) };
            match k {
                Some(k) => {
                    let Expr::F(_, a) = e else { return Next::Nothing };
                    next(&mut a[k], ctx)
                }
                None => Next::Here(e),
            }
        }
    }
}
/// Whether there is something to work out in it that gives a single value.
fn can_enter(e: &Expr) -> bool {
    match e {
        Expr::V(_) | Expr::Matrix(_) => false,
        Expr::R(_) => single(e),
        _ => true,
    }
}

impl Workbook {
    /// The formula of a cell and the steps to its result. Nothing if it has none, or it cannot be
    /// worked out here.
    pub fn formula_steps(&self, i: usize, (f, c): (u32, u32)) -> Option<(String, Vec<Step>)> {
        let h = self.sheets.get(i)?;
        let text = h.formula(f, c)?;
        let mut e = crate::parse::compile_cell(&text)?;
        let array = h.array(f, c).map(|a| a.range);
        // One that gives several cells has no middle steps of a single value.
        let mut ctx = Ctx::new(self, h, (f, c), (f, c));
        let mut several = array.is_some() || ctx.gives_array(&e);
        let mut last = if several { None } else { ctx.compute(&e) };
        if last.is_none() {
            ctx = Ctx::new(self, h, (f, c), (f, c));
            ctx.own = array;
            ctx.is_array.set(true);
            several = true;
            last = Some(ctx.compute_spill(&e)?.2.into_iter().next()?);
        }
        let last = last?;
        let first = shown(&e);
        let mut v: Vec<Step> = vec![];
        while !several && !matches!(e, Expr::V(_)) && v.len() < STEPS {
            let (piece, gives) = match next(&mut e, &ctx) {
                Next::Nothing => break,
                Next::Here(x) => {
                    let piece = shown(x);
                    if ctx.gives_array(x) && !matches!(x, Expr::F(..)) {
                        break;
                    }
                    let Some(v) = ctx.compute(x) else { break };
                    *x = Expr::V(v);
                    (piece, shown(x))
                }
                Next::Choose(x, k) => {
                    let piece = shown(x);
                    let Expr::F(_, a) = x else { break };
                    *x = a.swap_remove(k);
                    // Nothing in the place of what it takes is a zero.
                    if matches!(x, Expr::V(Value::Empty)) {
                        *x = Expr::V(Value::Num(0.));
                    }
                    (piece, shown(x))
                }
            };
            v.push(Step { piece, gives, formula: shown(&e) });
        }
        // What the cell has is what counts: if the steps do not reach it, they are not shown.
        let same = match (&e, &last) {
            (Expr::V(Value::Empty), Value::Num(n)) => *n == 0.,
            (Expr::V(a), b) => a == b,
            _ => false,
        };
        if !same {
            let e = Expr::V(last);
            v = vec![Step { piece: first.clone(), gives: shown(&e), formula: shown(&e) }];
        }
        Some((first, v))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ooxml::regional::{with_regional, Regional};

    fn steps(formula: &str) -> Vec<String> {
        with_regional(Regional::EsEs, || {
            let mut q = crate::blank::template("Hoja1");
            let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
            let mut e = crate::edit::Editor::from_package(q).unwrap();
            let cells = [(0, 0, "12"), (1, 0, "3,5"), (2, 0, "hola"), (3, 0, "=1/0"), (0, 4, formula)];
            e.write(&mut l, 0, cells.iter().map(|x| (x.0, x.1, x.2.to_string())).collect()).unwrap();
            let (first, v) = l.formula_steps(0, (0, 4)).unwrap_or_else(|| panic!("{formula} {} {:?}", l.visible(&l.sheets[0], 0, 4), l.sheets[0].formula(0, 4).map(|t| (crate::parse::compile(&t).is_some(), t))));
            let shown = l.visible(&l.sheets[0], 0, 4);
            let last = v.last().map_or(first.clone(), |s| s.formula.clone());
            let bare = last.trim_matches('"');
            assert!(bare == shown || bare.is_empty() && shown == "0" || bare.contains(&shown[..shown.len().min(6)]), "{formula}: {last} {shown}");
            std::iter::once(first).chain(v.into_iter().map(|s| s.formula)).collect()
        })
    }
    #[test]
    fn piece_by_piece() {
        assert_eq!(steps("=A1*2+A2"), ["A1*2+A2", "12*2+A2", "24+A2", "24+3,5", "27,5"]);
        assert_eq!(steps("=(A1+1)*2"), ["(A1+1)*2", "(12+1)*2", "13*2", "26"]);
        assert_eq!(steps("=SUMA(A1:A2)/2"), ["SUMA(A1:A2)/2", "15,5/2", "7,75"]);
        assert_eq!(steps("=A1-(A2-1)"), ["A1-(A2-1)", "12-(A2-1)", "12-(3,5-1)", "12-2,5", "9,5"]);
    }
    #[test]
    fn only_the_side_that_counts() {
        assert_eq!(steps("=SI(A1>10;\"sí\";1/0)"), ["SI(A1>10;\"sí\";1/0)", "SI(12>10;\"sí\";1/0)", "SI(VERDADERO;\"sí\";1/0)", "\"sí\""]);
        assert_eq!(steps("=SI.ERROR(A4;0)+1"), ["SI.ERROR(A4;0)+1", "SI.ERROR(#¡DIV/0!;0)+1", "0+1", "1"]);
        assert_eq!(steps("=SI(A9;1;2)").last().unwrap(), "2");
    }
    #[test]
    fn what_reads_the_cells_keeps_them() {
        assert_eq!(steps("=FILA(A2)+1"), ["FILA(A2)+1", "2+1", "3"]);
        assert_eq!(steps("=CONTARA(A3)&\"x\""), ["CONTARA(A3)&\"x\"", "1&\"x\"", "\"1x\""]);
        assert_eq!(steps("=SUMA(A1;A1*2)"), ["SUMA(A1;A1*2)", "SUMA(A1;12*2)", "SUMA(A1;24)", "36"]);
        // An empty cell, a negative one, and what is worked out whole.
        for f in ["=A9&\"b\"", "=-A1^2", "=-(A1+1)", "=A1%*2", "=LET(x;A1;x*2)", "=SUMAPRODUCTO((A1:A2>5)*1)", "=INDICE(A1:A2;2)", "=SUMA(A1:A2*2)", "=2^-1", "=BUSCARV(12;A1:A3;1;0)", "=A1", "=Y(A1>1;A2>1)", "=MAX(A1:INDICE(A1:A3;2))", "=A3&A9", "=Hoja1!A1+1", "=SUMA(A:A)", "={1;2}"] {
            steps(f);
        }
    }
    #[test]
    fn long_ones_end() {
        let v = steps(&format!("={}", vec!["A1"; 900].join("+")));
        assert!(v.len() <= STEPS + 1, "{}", v.len());
        steps(&format!("={}A1{}", "ABS(".repeat(60), ")".repeat(60)));
    }
}
