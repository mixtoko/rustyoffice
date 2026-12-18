//! Formulas in table cells, as Word writes them in a `=` field: `=SUM(ABOVE)`, `=A1*B2`,
//! `=AVERAGE(B2:B5)`; and number recognition in the text of a cell.
//!
//! They are worked out on demand (when the formula is inserted, or Table > Update Formulas),
//! never while typing.

/// Most nesting and tokens a formula may have.
const MAX_DEPTH: usize = 32;
const MAX_TOKENS: usize = 2000;

/// A number written in a cell: `1.234,56`, `1,234.56`, `-12`, `(3)`, `15 %`, `12 €`, `$7`.
pub fn parse_number(s: &str) -> Option<f64> {
    let t = s.trim();
    if t.is_empty() || t.len() > 64 {
        return None;
    }
    let (neg, t) = match t.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
        Some(x) => (true, x.trim()),
        None => (false, t),
    };
    let t = t.trim_start_matches(['$', '€', '£']).trim_end_matches(['€', '$', '£']).trim();
    let (pct, t) = match t.strip_suffix('%') {
        Some(x) => (true, x.trim()),
        None => (false, t),
    };
    let (neg2, t) = match t.strip_prefix('-').or_else(|| t.strip_prefix('−')) {
        Some(x) => (true, x.trim_start()),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    let t: String = t.chars().filter(|c| !matches!(c, ' ' | '\u{a0}' | '\u{202f}' | '\'')).collect();
    if t.is_empty() || !t.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',') || !t.starts_with(|c: char| c.is_ascii_digit() || c == '.' || c == ',') {
        return None;
    }
    let (dots, commas) = (t.matches('.').count(), t.matches(',').count());
    // The last separator is the decimal one when both appear; a separator repeated groups thousands.
    let normal = match (dots, commas) {
        (0, 0) => t.clone(),
        (_, 0) if dots > 1 => t.replace('.', ""),
        (0, _) if commas > 1 => t.replace(',', ""),
        (_, 0) => t.clone(),
        (0, _) => t.replace(',', "."),
        _ => {
            if t.rfind('.') > t.rfind(',') {
                t.replace(',', "")
            } else {
                t.replace('.', "").replace(',', ".")
            }
        }
    };
    let v: f64 = normal.parse().ok().filter(|v: &f64| v.is_finite())?;
    let v = if pct { v / 100. } else { v };
    Some(if neg != neg2 { -v } else { v })
}

/// Cell values of a table: row and column (from 0) to the number in the cell, if it has one.
pub trait Grid {
    fn value(&self, row: usize, col: usize) -> Option<f64>;
    fn rows(&self) -> usize;
    fn cols(&self, row: usize) -> usize;
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Name(String),
    Op(char),
    Open,
    Close,
    Sep,
}

fn tokens(s: &str) -> Result<Vec<Tok>, String> {
    let mut v = vec![];
    let c: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < c.len() {
        if v.len() > MAX_TOKENS {
            return Err("fórmula demasiado larga".into());
        }
        let x = c[i];
        match x {
            ' ' | '\t' => i += 1,
            '0'..='9' | '.' => {
                let a = i;
                while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.') {
                    i += 1;
                }
                let t: String = c[a..i].iter().collect();
                v.push(Tok::Num(t.parse().map_err(|_| format!("número no válido: {t}"))?));
            }
            'a'..='z' | 'A'..='Z' | '$' => {
                let a = i;
                while i < c.len() && (c[i].is_ascii_alphanumeric() || c[i] == '$' || c[i] == ':') {
                    i += 1;
                }
                v.push(Tok::Name(c[a..i].iter().filter(|c| **c != '$').collect::<String>().to_ascii_uppercase()));
            }
            '+' | '-' | '*' | '/' | '^' | '%' => {
                v.push(Tok::Op(x));
                i += 1;
            }
            '(' => {
                v.push(Tok::Open);
                i += 1;
            }
            ')' => {
                v.push(Tok::Close);
                i += 1;
            }
            ',' | ';' => {
                v.push(Tok::Sep);
                i += 1;
            }
            _ => return Err(format!("carácter no válido en la fórmula: {x}")),
        }
    }
    Ok(v)
}

/// A cell name (`B3`) as row and column from 0.
pub fn cell_ref(s: &str) -> Option<(usize, usize)> {
    let k = s.find(|c: char| c.is_ascii_digit())?;
    let (l, n) = s.split_at(k);
    if l.is_empty() || l.len() > 3 || !l.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let col = l.chars().fold(0usize, |a, c| a * 26 + (c.to_ascii_uppercase() as usize - 'A' as usize + 1)) - 1;
    let row = n.parse::<usize>().ok().filter(|r| *r >= 1)? - 1;
    Some((row, col))
}
/// Column letters of a column from 0: `A`, `Z`, `AA`.
pub fn column_name(mut c: usize) -> String {
    let mut s = vec![];
    loop {
        s.push((b'A' + (c % 26) as u8) as char);
        if c < 26 {
            break;
        }
        c = c / 26 - 1;
    }
    s.iter().rev().collect()
}

struct Eval<'a> {
    t: Vec<Tok>,
    i: usize,
    g: &'a dyn Grid,
    here: (usize, usize),
    depth: usize,
}

impl Eval<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.t.get(self.i)
    }
    fn next(&mut self) -> Option<Tok> {
        let t = self.t.get(self.i).cloned();
        self.i += 1;
        t
    }
    fn expr(&mut self) -> Result<f64, String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err("fórmula demasiado anidada".into());
        }
        let mut v = self.term()?;
        while let Some(Tok::Op(o @ ('+' | '-'))) = self.peek().cloned() {
            self.i += 1;
            let w = self.term()?;
            v = if o == '+' { v + w } else { v - w };
        }
        self.depth -= 1;
        Ok(v)
    }
    fn term(&mut self) -> Result<f64, String> {
        let mut v = self.power()?;
        while let Some(Tok::Op(o @ ('*' | '/'))) = self.peek().cloned() {
            self.i += 1;
            let w = self.power()?;
            v = if o == '*' { v * w } else if w == 0. { return Err("división entre cero".into()) } else { v / w };
        }
        Ok(v)
    }
    fn power(&mut self) -> Result<f64, String> {
        let v = self.unary()?;
        if let Some(Tok::Op('^')) = self.peek() {
            self.i += 1;
            let w = self.power()?;
            return Ok(v.powf(w));
        }
        Ok(v)
    }
    fn unary(&mut self) -> Result<f64, String> {
        match self.peek() {
            Some(Tok::Op('-')) => {
                self.i += 1;
                Ok(-self.unary()?)
            }
            Some(Tok::Op('+')) => {
                self.i += 1;
                self.unary()
            }
            _ => {
                let v = self.atom()?;
                if let Some(Tok::Op('%')) = self.peek() {
                    self.i += 1;
                    return Ok(v / 100.);
                }
                Ok(v)
            }
        }
    }
    fn atom(&mut self) -> Result<f64, String> {
        match self.next() {
            Some(Tok::Num(n)) => Ok(n),
            Some(Tok::Open) => {
                let v = self.expr()?;
                match self.next() {
                    Some(Tok::Close) => Ok(v),
                    _ => Err("falta un paréntesis".into()),
                }
            }
            Some(Tok::Name(n)) if matches!(self.peek(), Some(Tok::Open)) => {
                self.i += 1;
                let mut args: Vec<f64> = vec![];
                let mut count = 0usize;
                if !matches!(self.peek(), Some(Tok::Close)) {
                    loop {
                        let (vals, c) = self.argument()?;
                        args.extend(vals);
                        count += c;
                        match self.next() {
                            Some(Tok::Sep) => continue,
                            Some(Tok::Close) => break,
                            _ => return Err("falta un paréntesis".into()),
                        }
                    }
                } else {
                    self.i += 1;
                }
                function(&n, &args, count)
            }
            Some(Tok::Name(n)) => match n.as_str() {
                "TRUE" => Ok(1.),
                "FALSE" => Ok(0.),
                _ => {
                    let v = self.range(&n)?;
                    Ok(v.iter().sum())
                }
            },
            _ => Err("fórmula incompleta".into()),
        }
    }
    /// An argument: a range or direction gives all its numbers, an expression one.
    fn argument(&mut self) -> Result<(Vec<f64>, usize), String> {
        if let Some(Tok::Name(n)) = self.peek().cloned() {
            let alone = !matches!(self.t.get(self.i + 1), Some(Tok::Open | Tok::Op(_)));
            if alone && (n.contains(':') || matches!(n.as_str(), "ABOVE" | "BELOW" | "LEFT" | "RIGHT")) {
                self.i += 1;
                let v = self.range(&n)?;
                let c = v.len();
                return Ok((v, c));
            }
        }
        Ok((vec![self.expr()?], 1))
    }
    /// The numbers of a cell, a range or a direction from the formula's cell.
    fn range(&self, n: &str) -> Result<Vec<f64>, String> {
        let (r, c) = self.here;
        let g = self.g;
        let cells: Vec<(usize, usize)> = match n {
            "ABOVE" => (0..r).map(|i| (i, c)).collect(),
            "BELOW" => (r + 1..g.rows()).map(|i| (i, c)).collect(),
            "LEFT" => (0..c).map(|j| (r, j)).collect(),
            "RIGHT" => (c + 1..g.cols(r)).map(|j| (r, j)).collect(),
            _ => match n.split_once(':') {
                Some((a, b)) => {
                    let (a, b) = (cell_ref(a).ok_or_else(|| format!("celda no válida: {a}"))?, cell_ref(b).ok_or_else(|| format!("celda no válida: {b}"))?);
                    let (r0, r1) = (a.0.min(b.0), a.0.max(b.0).min(4000));
                    let (c0, c1) = (a.1.min(b.1), a.1.max(b.1).min(64));
                    (r0..=r1).flat_map(|i| (c0..=c1).map(move |j| (i, j))).collect()
                }
                None => vec![cell_ref(n).ok_or_else(|| format!("nombre desconocido: {n}"))?],
            },
        };
        Ok(cells.into_iter().filter(|x| *x != self.here).filter_map(|(i, j)| g.value(i, j)).collect())
    }
}

fn function(n: &str, a: &[f64], count: usize) -> Result<f64, String> {
    let one = || a.first().copied().ok_or_else(|| format!("{n} necesita un valor"));
    Ok(match n {
        "SUM" => a.iter().sum(),
        "AVERAGE" | "MEAN" => {
            if a.is_empty() {
                return Err("no hay números que promediar".into());
            }
            a.iter().sum::<f64>() / a.len() as f64
        }
        "MIN" if a.is_empty() => 0.,
        "MAX" if a.is_empty() => 0.,
        "MIN" => a.iter().copied().fold(f64::INFINITY, f64::min),
        "MAX" => a.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        "PRODUCT" => a.iter().product(),
        "COUNT" => {
            let _ = count;
            a.len() as f64
        }
        "ABS" => one()?.abs(),
        "INT" => one()?.floor(),
        "SIGN" => one()?.signum(),
        "ROUND" => {
            let d = a.get(1).copied().unwrap_or(0.).clamp(-10., 10.);
            let k = 10f64.powf(d);
            (one()? * k).round() / k
        }
        "MOD" => {
            let b = a.get(1).copied().unwrap_or(0.);
            if b == 0. {
                return Err("división entre cero".into());
            }
            one()?.rem_euclid(b)
        }
        _ => return Err(format!("función desconocida: {n}")),
    })
}

/// Works out a formula (without its `=`) in the cell `here` (row, column from 0).
pub fn evaluate(formula: &str, g: &dyn Grid, here: (usize, usize)) -> Result<f64, String> {
    let f = formula.trim().trim_start_matches('=');
    let t = tokens(f)?;
    if t.is_empty() {
        return Err("la fórmula está vacía".into());
    }
    let mut e = Eval { t, i: 0, g, here, depth: 0 };
    let v = e.expr()?;
    if e.i < e.t.len() {
        return Err("sobra algo al final de la fórmula".into());
    }
    if !v.is_finite() {
        return Err("el resultado no es un número".into());
    }
    Ok(v)
}

/// The formula of a field instruction (`= SUM(ABOVE) \# "0.00"`) and its number picture.
pub fn parse_instruction(instr: &str) -> Option<(String, Option<String>)> {
    let t = instr.trim().strip_prefix('=')?;
    let (f, pic) = match t.find("\\#") {
        Some(k) => {
            let r = t[k + 2..].trim_start();
            let p = if let Some(q) = r.strip_prefix('"') { q.split('"').next().unwrap_or("") } else { r.split_whitespace().next().unwrap_or("") };
            (&t[..k], Some(p.chars().take(60).collect::<String>()))
        }
        None => (t, None),
    };
    let f = f.split("\\*").next().unwrap_or("").trim();
    Some((f.to_string(), pic.filter(|p| !p.is_empty())))
}

/// A result as Word shows it: with a picture (`0.00`, `#,##0`, `#,##0.00 €`) or, without one,
/// up to two decimals. `comma` uses the comma for decimals (and the dot for thousands).
pub fn format_number(v: f64, picture: Option<&str>, comma: bool) -> String {
    let (dec_sep, group_sep) = if comma { (',', '.') } else { ('.', ',') };
    let (decimals, group, prefix, suffix) = match picture {
        Some(p) => {
            let first = p.find(['0', '#']).unwrap_or(p.len());
            let last = p.rfind(['0', '#']).map_or(p.len(), |k| k + 1);
            let body = &p[first..last.max(first)];
            let decimals = body.find('.').map_or(0, |k| body[k + 1..].chars().filter(|c| *c == '0' || *c == '#').count());
            (Some(decimals.min(10)), body.contains(','), p[..first].to_string(), p[last.max(first)..].to_string())
        }
        None => (None, false, String::new(), String::new()),
    };
    // Halves round away from zero, as Word does (the formatter rounds them to even).
    let round = |d: usize| {
        let k = 10f64.powi(d as i32);
        (v * k).round() / k
    };
    let s = match decimals {
        Some(d) => format!("{:.*}", d, round(d)),
        None => {
            let s = format!("{:.2}", round(2));
            let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
            if s == "-0" { "0".into() } else { s }
        }
    };
    let (neg, s) = match s.strip_prefix('-') {
        Some(x) => (true, x.to_string()),
        None => (false, s),
    };
    let (int, frac) = s.split_once('.').map_or((s.as_str(), None), |(a, b)| (a, Some(b)));
    let int = if group {
        let d: Vec<char> = int.chars().collect();
        let mut o = String::new();
        for (k, c) in d.iter().enumerate() {
            if k > 0 && (d.len() - k) % 3 == 0 {
                o.push(group_sep);
            }
            o.push(*c);
        }
        o
    } else {
        int.to_string()
    };
    let mut out = format!("{}{prefix}{int}", if neg { "-" } else { "" });
    if let Some(f) = frac {
        out.push(dec_sep);
        out.push_str(f);
    }
    out + &suffix
}

#[cfg(test)]
mod tests {
    use super::*;

    struct G(Vec<Vec<Option<f64>>>);
    impl Grid for G {
        fn value(&self, r: usize, c: usize) -> Option<f64> {
            self.0.get(r)?.get(c).copied().flatten()
        }
        fn rows(&self) -> usize {
            self.0.len()
        }
        fn cols(&self, r: usize) -> usize {
            self.0.get(r).map_or(0, |x| x.len())
        }
    }

    #[test]
    fn numbers_in_cells() {
        assert_eq!(parse_number("1.234,56"), Some(1234.56));
        assert_eq!(parse_number("1,234.56"), Some(1234.56));
        assert_eq!(parse_number("12,5"), Some(12.5));
        assert_eq!(parse_number("1.000.000"), Some(1_000_000.));
        assert_eq!(parse_number("(30)"), Some(-30.));
        assert_eq!(parse_number(" 15 % "), Some(0.15));
        assert_eq!(parse_number("12 €"), Some(12.));
        assert_eq!(parse_number("-7"), Some(-7.));
        assert_eq!(parse_number("Total"), None);
        assert_eq!(parse_number("12a"), None);
        assert_eq!(parse_number(""), None);
    }

    #[test]
    fn formulas() {
        // A header row, then numbers; the formula is in row 3, column 1.
        let g = G(vec![vec![None, None], vec![Some(1.), Some(10.)], vec![Some(2.), Some(20.)], vec![Some(3.), None]]);
        let e = |f: &str| evaluate(f, &g, (3, 1));
        assert_eq!(e("=SUM(ABOVE)"), Ok(30.));
        assert_eq!(e("sum(left)"), Ok(3.));
        assert_eq!(e("=AVERAGE(B2:B3)"), Ok(15.));
        assert_eq!(e("=A2*B3+1"), Ok(21.));
        assert_eq!(e("=MAX(A2:A4; 7)"), Ok(7.));
        assert_eq!(e("=ROUND(10/3, 2)"), Ok(3.33));
        assert_eq!(e("=-(2+3)*2^2"), Ok(-20.));
        assert_eq!(e("=COUNT(A1:A4)"), Ok(3.));
        assert_eq!(e("=PRODUCT(A2:A4)"), Ok(6.));
        assert_eq!(e("=50%"), Ok(0.5));
        assert!(e("=1/0").is_err());
        assert!(e("=SUM(ABOVE").is_err());
        assert!(e("=FOO(1)").is_err());
        assert!(e("=((((((((((((((((((((((((((((((((((1))))))))))))))))))))))))))))))))))").is_err());
    }

    #[test]
    fn instructions_and_pictures() {
        assert_eq!(parse_instruction(" =SUM(ABOVE) \\# \"#,##0.00\" "), Some(("SUM(ABOVE)".into(), Some("#,##0.00".into()))));
        assert_eq!(parse_instruction("= A1+A2 \\* MERGEFORMAT"), Some(("A1+A2".into(), None)));
        assert_eq!(parse_instruction("PAGE"), None);
        assert_eq!(format_number(1234.5, Some("#,##0.00"), true), "1.234,50");
        assert_eq!(format_number(1234.5, Some("#,##0.00 €"), true), "1.234,50 €");
        assert_eq!(format_number(1234.5, Some("$#,##0"), false), "$1,235");
        assert_eq!(format_number(2.5, None, true), "2,5");
        assert_eq!(format_number(1. / 3., None, false), "0.33");
        assert_eq!(format_number(-4., None, false), "-4");
        assert_eq!(cell_ref("AB12"), Some((11, 27)));
        assert_eq!(column_name(27), "AB");
        assert_eq!(column_name(0), "A");
    }
}
