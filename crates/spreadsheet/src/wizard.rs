//! Engine side of the Function Wizard: function lists by category and search, splitting a
//! typed call into its arguments, building it back and computing a formula without writing it.
//! Everything follows the engine locale (names, separator, decimals).
use ooxml::light_sort::LightSort as _;
use crate::catalog::{self, strip_accents, Function};
use crate::eval::{Ctx, Value};
use crate::{functions, Workbook, Range};
use ooxml::regional::{current, Language};

/// Longest text the wizard computes: anything bigger is not a hand-typed argument.
const MAX_FORMULA: usize = 8_192;

/// Functions of a category (`None`: all) whose name contains `search`, or whose help does,
/// sorted by name as the locale writes it. Names that match come before help that matches.
/// The help is searched in the language it is shown in, `l`.
pub fn list(category: Option<char>, search: &str, l: Language) -> Vec<&'static Function> {
    let q = strip_accents(search.trim());
    // Rank: name starts with it, name contains it, help contains it.
    let mut v: Vec<(u8, String, &'static Function)> = vec![];
    for f in catalog::every().iter().filter(|f| f.calculable() && category.is_none_or(|c| f.category == c)) {
        let name = strip_accents(f.name());
        let rank = if q.is_empty() || name.starts_with(&q) {
            0
        } else if name.contains(&q) {
            1
        } else if q.chars().count() >= 3 && strip_accents(f.help_in(l)).contains(&q) {
            2
        } else {
            continue;
        };
        v.push((rank, name, f));
    }
    v.light_sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    v.into_iter().map(|x| x.2).collect()
}

/// If the whole text (with or without `=`) is a single call `NAME(args)`, the function and
/// its arguments as typed.
pub fn split_call(text: &str) -> Option<(&'static Function, Vec<String>)> {
    let t = text.trim().trim_start_matches('=').trim();
    let open = t.find('(')?;
    let f = catalog::by_locale_name(t[..open].trim())?;
    let inner = t[open + 1..].strip_suffix(')')?;
    let args = split_args(inner)?;
    Some((f, args))
}

/// Arguments at the top level of `s`, split at the locale separator (and `;`, always taken).
/// `None` if the parentheses do not close inside it.
pub fn split_args(s: &str) -> Option<Vec<String>> {
    let sep = current().separator;
    let mut v = vec![];
    let mut cur = String::new();
    let (mut depth, mut braces, mut quote, mut sheet) = (0i32, 0i32, false, false);
    for c in s.chars() {
        if quote {
            quote = c != '"';
        } else if sheet {
            sheet = c != '\'';
        } else {
            match c {
                '"' => quote = true,
                '\'' => sheet = true,
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth < 0 {
                        return None;
                    }
                }
                '{' => braces += 1,
                '}' => braces -= 1,
                c if (c == sep || c == ';') && depth == 0 && braces == 0 => {
                    v.push(std::mem::take(&mut cur).trim().to_string());
                    continue;
                }
                _ => {}
            }
        }
        cur.push(c);
    }
    if depth != 0 || quote {
        return None;
    }
    if !cur.trim().is_empty() || !v.is_empty() {
        v.push(cur.trim().to_string());
    }
    Some(v)
}

/// `NAME(a; b)` in the locale, without trailing empty arguments.
pub fn build_call(f: &Function, args: &[String]) -> String {
    let n = args.iter().rposition(|a| !a.trim().is_empty()).map_or(0, |i| i + 1);
    let sep = current().separator.to_string();
    format!("{}({})", f.name(), args[..n].iter().map(|a| a.trim()).collect::<Vec<_>>().join(&sep))
}

/// How many argument fields to offer: the named ones of the syntax and, for functions that
/// repeat (`…`), one more than those filled in, up to `cap`.
pub fn slots(f: &Function, filled: usize, cap: usize) -> usize {
    let named = f.arguments().iter().filter(|a| **a != "…").count();
    let n = if f.arguments().contains(&"…") { named.max(filled + 1) } else { named.max(filled) };
    n.min(f.max).min(cap)
}

/// Label of argument `i` (from zero), repeating ones numbered on: `number3`; named
/// in the language `l`.
pub fn arg_label(f: &Function, i: usize, l: Language) -> String {
    let syntax = f.syntax_in(l);
    let a: Vec<&str> = if syntax.is_empty() { vec![] } else { syntax.split(';').collect() };
    let named: Vec<&str> = a.iter().copied().filter(|x| *x != "…").collect();
    if let Some(x) = named.get(i) {
        return x.to_string();
    }
    let Some(k) = f.current_argument(i) else { return String::new() };
    let base = named.get(k).copied().unwrap_or("");
    let raw = base.trim_matches(['[', ']']);
    let stem = raw.trim_end_matches(|c: char| c.is_ascii_digit());
    if stem.len() == raw.len() {
        return base.to_string();
    }
    // Which repetition this is: groups of `width` arguments starting where the first numbered one is.
    let first = named.iter().position(|x| x.trim_end_matches(']').ends_with('1')).unwrap_or(0);
    let root = |x: &str| x.trim_matches(['[', ']']).trim_end_matches(|c: char| c.is_ascii_digit()).to_string();
    // «number1;[number2];…» repeats one argument; «range1;criteria1;…» a group.
    let single = named[first..].iter().all(|x| root(x) == root(named[first]));
    let width = if single { 1 } else { (named.len() - first).max(1) };
    let rep = (i - first) / width + 1;
    format!("[{stem}{rep}]")
}

/// Text of a computed value as the cell would show it in General format.
pub fn value_text(v: &Value) -> String {
    match v {
        Value::Num(n) => ooxml::format::general(*n, 15),
        Value::Txt(t) => t.clone(),
        Value::Log(b) => crate::logical(*b).to_string(),
        Value::Error(e) => functions::error_local(*e as usize).to_string(),
        Value::Empty => String::new(),
    }
}

/// Computes `formula` (as typed, in the locale, with or without `=`) as if it were in cell
/// `cell` of sheet `sheet`, without changing anything. `Err` with the reason if it cannot.
pub fn evaluate(l: &Workbook, sheet: usize, cell: (u32, u32), formula: &str) -> Result<String, String> {
    let t = formula.trim().trim_start_matches('=');
    if t.is_empty() {
        return Ok(String::new());
    }
    if t.len() > MAX_FORMULA {
        return Err(String::new());
    }
    let h = l.sheets.get(sheet).ok_or_else(String::new)?;
    let near = l.typed(t, &mut |_| Err(String::new()))?;
    let file = functions::from_local_with(near.as_deref().unwrap_or(t), &|n| l.defined(n))?;
    // A range on its own shows its first values, as LibreOffice does in the wizard.
    if let Some(r) = Range::read(&file).filter(|r| (r.f0, r.c0) != (r.f1, r.c1) && !file.contains(['(', '+', '&'])) {
        let target = file.rsplit_once('!').and_then(|(s, _)| l.sheet_index(s.trim_matches('\''))).map_or(&**h, |i| &*l.sheets[i]);
        let mut v = vec![];
        for (f, c) in target.in_range(r).take(6) {
            v.push(value_text(&crate::eval::cell_value(l, target, f, c.col as u32)));
        }
        let more = if v.len() == 6 { "…" } else { "" };
        v.truncate(5);
        let sep = if current().decimal == ',' { ";" } else { "," };
        return Ok(format!("{{{}{more}}}", v.join(sep)));
    }
    let e = crate::parse::compile(&file).ok_or_else(String::new)?;
    let ctx = Ctx::new(l, h, cell, cell);
    let v = ctx.compute(&e).ok_or_else(String::new)?;
    Ok(value_text(&v))
}

/// The most values that a part of a formula is changed for.
const MAX_VALUES: usize = 1000;
/// The value of a part of a formula, as it is written in one: a text with its quotation marks and
/// several values between braces. `cell` is where the formula is.
pub fn literal(l: &Workbook, sheet: usize, cell: (u32, u32), part: &str) -> Result<String, String> {
    let t = part.trim().trim_start_matches('=');
    let h = l.sheets.get(sheet).ok_or_else(String::new)?;
    let near = l.typed(t, &mut |_| Err(String::new()))?;
    let file = functions::from_local_with(near.as_deref().unwrap_or(t), &|n| l.defined(n))?;
    if Range::read(&file).is_some_and(|r| (r.f1 - r.f0 + 1) as usize * (r.c1 - r.c0 + 1) as usize > MAX_VALUES) {
        return Err("Son demasiadas celdas de una vez".into());
    }
    let e = crate::parse::compile_cell(&file).ok_or_else(String::new)?;
    let ctx = Ctx::new(l, h, cell, cell);
    // All the cells of a range, and not the one in this row.
    ctx.is_array.set(true);
    let (rows, columns, v) = ctx.compute_spill(&e).ok_or_else(String::new)?;
    if v.len() > MAX_VALUES || rows * columns != v.len() {
        return Err("Son demasiadas celdas de una vez".into());
    }
    let one = |v: &Value| match v {
        Value::Num(n) => {
            let n: f64 = format!("{n:.14e}").parse().unwrap_or(*n);
            if n == 0. || (1e-5..1e15).contains(&n.abs()) { format!("{n}") } else { format!("{n:E}") }
        }
        Value::Txt(t) => format!("\"{}\"", t.replace('"', "\"\"")),
        Value::Log(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
        Value::Error(e) => crate::error_name(*e as usize).unwrap_or("#N/A").to_string(),
        Value::Empty => "0".into(),
    };
    let r = if let [x] = &v[..] { one(x) } else { format!("{{{}}}", v.chunks(columns).map(|f| f.iter().map(one).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join(";")) };
    if r.len() > MAX_FORMULA {
        return Err("Son demasiadas celdas de una vez".into());
    }
    Ok(functions::to_local(&r))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ooxml::regional::{with_regional, Regional};

    fn book() -> Workbook {
        let b = crate::blank::template("Hoja1").write().unwrap();
        let mut l = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        let mut e = crate::edit::Editor::new(b, false).unwrap();
        e.write(&mut l, 0, vec![(0, 0, "1".into()), (1, 0, "2".into()), (2, 0, "3".into()), (0, 1, "hola".into())]).unwrap();
        l
    }

    #[test]
    fn lists_by_category_and_search() {
        with_regional(Regional::EsEs, || {
            let v = list(Some('M'), "", Language::Es);
            assert!(v.iter().all(|f| f.category == 'M'));
            assert!(v.windows(2).all(|w| strip_accents(w[0].name()) <= strip_accents(w[1].name())));
            let s = list(None, "suma", Language::Es);
            assert_eq!(s.first().map(|f| f.english), Some("SUM"));
            // Accents do not matter, and help text is searched too.
            assert!(list(None, "busqueda", Language::Es).is_empty() || list(None, "busqueda", Language::Es).iter().all(|f| f.calculable()));
            assert!(list(None, "año", Language::Es).iter().any(|f| f.english == "YEAR"));
        });
        with_regional(Regional::EnUs, || {
            assert_eq!(list(None, "vlook", Language::En).first().map(|f| f.name()), Some("VLOOKUP"));
        });
        // Names follow the locale; the help, the language asked for.
        with_regional(Regional::FrFr, || {
            assert!(list(None, "ecart type", Language::Fr).iter().any(|f| f.english == "STDEV"));
            assert!(list(None, "standard deviation", Language::Fr).is_empty());
            assert!(list(None, "standard deviation", Language::En).iter().any(|f| f.english == "STDEV"));
        });
    }

    #[test]
    fn splits_and_builds_calls() {
        with_regional(Regional::EsEs, || {
            let (f, a) = split_call("=SUMA(A1:A3; 2;\"a;b\";SI(1;2;3))").unwrap();
            assert_eq!(f.english, "SUM");
            assert_eq!(a, vec!["A1:A3", "2", "\"a;b\"", "SI(1;2;3)"]);
            assert_eq!(build_call(f, &["A1".into(), "".into(), "".into()]), "SUMA(A1)");
            assert_eq!(build_call(f, &["A1".into(), "".into(), "3".into()]), "SUMA(A1;;3)");
            assert!(split_call("=SUMA(A1)+1").is_none());
            assert_eq!(split_call("=HOY()").map(|x| x.1.len()), Some(0));
        });
        with_regional(Regional::EnUs, || {
            let (f, a) = split_call("=IF(A1>1,\"x\",{1,2})").unwrap();
            assert_eq!((f.english, a.len()), ("IF", 3));
            assert_eq!(build_call(f, &a), "IF(A1>1,\"x\",{1,2})");
        });
    }

    #[test]
    fn argument_slots_and_labels() {
        with_regional(Regional::EsEs, || {
            let sum = catalog::by_en_name("SUM").unwrap();
            assert_eq!(slots(sum, 0, 30), 2);
            assert_eq!(slots(sum, 4, 30), 5);
            assert_eq!(arg_label(sum, 0, Language::Es), "número1");
            assert_eq!(arg_label(sum, 3, Language::Es), "[número4]");
            let sumifs = catalog::by_en_name("SUMIFS").unwrap();
            assert_eq!(arg_label(sumifs, 3, Language::Es), "[rango_criterios2]");
            assert_eq!(arg_label(sumifs, 4, Language::Es), "[criterio2]");
            let round = catalog::by_en_name("ROUND").unwrap();
            assert_eq!(slots(round, 0, 30), 2);
            assert_eq!(arg_label(sum, 2, Language::En), "[number3]");
            assert_eq!((arg_label(sum, 0, Language::Fr), arg_label(sumifs, 4, Language::De)), ("nombre1".into(), "[Kriterium2]".into()));
        });
    }

    #[test]
    fn a_part_of_a_formula_as_its_value() {
        with_regional(Regional::EsEs, || {
            let l = book();
            let v = |t: &str| literal(&l, 0, (5, 5), t).unwrap_or_else(|e| panic!("{t}: {e}"));
            assert_eq!([v("A1+A2"), v("SUMA(A1:A3)/4"), v("B1&\"x\""), v("A1=1"), v("1/0"), v("C9"), v("0,1+0,2"), v("-A3")], ["3", "1,5", "\"holax\"", "VERDADERO", "#¡DIV/0!", "0", "0,3", "-3"]);
            // Of a whole column, as far as there is something.
            assert_eq!(v("A:A"), "{1;2;3}");
            assert_eq!([v("A1:A3"), v("A1:B1"), v("A1:A2*1,5")], ["{1;2;3}", "{1\\\"hola\"}", "{1,5;3}"]);
            assert!(literal(&l, 0, (5, 5), "SUMA(").is_err() && literal(&l, 0, (5, 5), "NADA(1)").is_err());
        });
    }
    #[test]
    fn evaluates_without_writing() {
        with_regional(Regional::EsEs, || {
            let l = book();
            assert_eq!(evaluate(&l, 0, (5, 5), "=SUMA(A1:A3)/4"), Ok("1,5".into()));
            assert_eq!(evaluate(&l, 0, (5, 5), "A1:A3"), Ok("{1;2;3}".into()));
            assert_eq!(evaluate(&l, 0, (5, 5), "MAYUSC(B1)"), Ok("HOLA".into()));
            assert_eq!(evaluate(&l, 0, (5, 5), "1/0"), Ok("#¡DIV/0!".into()));
            assert!(evaluate(&l, 0, (5, 5), "SUMA(").is_err());
            assert_eq!(l.sheets[0].cell(5, 5).map(|c| c.kind), None);
        });
        with_regional(Regional::EnUs, || {
            let l = book();
            assert_eq!(evaluate(&l, 0, (5, 5), "=AVERAGE(A1:A3)*1.5"), Ok("3".into()));
        });
    }
}
