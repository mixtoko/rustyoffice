//! Engine side of the Function Wizard: function lists by category and search, splitting a
//! typed call into its arguments, building it back and computing a formula without writing it.
//! Everything follows the engine locale (names, separator, decimals).
use crate::catalogo::{self, sin_tildes, Funcion};
use crate::evaluar::{Ctx, Valor};
use crate::{funciones, Libro, Rango};
use ooxml::regional::actual;

/// Longest text the wizard computes: anything bigger is not a hand-typed argument.
const MAX_FORMULA: usize = 8_192;

/// Functions of a category (`None`: all) whose name contains `search`, or whose help does,
/// sorted by name as the locale writes it. Names that match come before help that matches.
pub fn list(category: Option<char>, search: &str) -> Vec<&'static Funcion> {
    let q = sin_tildes(search.trim());
    // Rank: name starts with it, name contains it, help contains it.
    let mut v: Vec<(u8, String, &'static Funcion)> = vec![];
    for f in catalogo::todas().iter().filter(|f| f.calculable() && category.is_none_or(|c| f.categoria == c)) {
        let name = sin_tildes(f.nombre());
        let rank = if q.is_empty() || name.starts_with(&q) {
            0
        } else if name.contains(&q) {
            1
        } else if q.chars().count() >= 3 && sin_tildes(f.ayuda_local()).contains(&q) {
            2
        } else {
            continue;
        };
        v.push((rank, name, f));
    }
    v.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    v.into_iter().map(|x| x.2).collect()
}

/// If the whole text (with or without `=`) is a single call `NAME(args)`, the function and
/// its arguments as typed.
pub fn split_call(text: &str) -> Option<(&'static Funcion, Vec<String>)> {
    let t = text.trim().trim_start_matches('=').trim();
    let open = t.find('(')?;
    let f = catalogo::por_local(t[..open].trim())?;
    let inner = t[open + 1..].strip_suffix(')')?;
    let args = split_args(inner)?;
    Some((f, args))
}

/// Arguments at the top level of `s`, split at the locale separator (and `;`, always taken).
/// `None` if the parentheses do not close inside it.
pub fn split_args(s: &str) -> Option<Vec<String>> {
    let sep = actual().separador;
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
pub fn build_call(f: &Funcion, args: &[String]) -> String {
    let n = args.iter().rposition(|a| !a.trim().is_empty()).map_or(0, |i| i + 1);
    let sep = actual().separador.to_string();
    format!("{}({})", f.nombre(), args[..n].iter().map(|a| a.trim()).collect::<Vec<_>>().join(&sep))
}

/// How many argument fields to offer: the named ones of the syntax and, for functions that
/// repeat (`…`), one more than those filled in, up to `cap`.
pub fn slots(f: &Funcion, filled: usize, cap: usize) -> usize {
    let named = f.argumentos().iter().filter(|a| **a != "…").count();
    let n = if f.argumentos().contains(&"…") { named.max(filled + 1) } else { named.max(filled) };
    n.min(f.max).min(cap)
}

/// Label of argument `i` (from zero), repeating ones numbered on: `number3`; in English
/// or in Spanish.
pub fn arg_label(f: &Funcion, i: usize, english: bool) -> String {
    let syntax = if english { f.sintaxis_en } else { f.sintaxis };
    let a: Vec<&str> = if syntax.is_empty() { vec![] } else { syntax.split(';').collect() };
    let named: Vec<&str> = a.iter().copied().filter(|x| *x != "…").collect();
    if let Some(x) = named.get(i) {
        return x.to_string();
    }
    let Some(k) = f.argumento_actual(i) else { return String::new() };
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
pub fn value_text(v: &Valor) -> String {
    match v {
        Valor::Num(n) => ooxml::formato::general(*n, 15),
        Valor::Txt(t) => t.clone(),
        Valor::Log(b) => crate::logico(*b).to_string(),
        Valor::Error(e) => funciones::error_local(*e as usize).to_string(),
        Valor::Vacio => String::new(),
    }
}

/// Computes `formula` (as typed, in the locale, with or without `=`) as if it were in cell
/// `cell` of sheet `sheet`, without changing anything. `Err` with the reason if it cannot.
pub fn evaluate(l: &Libro, sheet: usize, cell: (u32, u32), formula: &str) -> Result<String, String> {
    let t = formula.trim().trim_start_matches('=');
    if t.is_empty() {
        return Ok(String::new());
    }
    if t.len() > MAX_FORMULA {
        return Err(String::new());
    }
    let h = l.hojas.get(sheet).ok_or_else(String::new)?;
    let file = funciones::de_local(t)?;
    // A range on its own shows its first values, as LibreOffice does in the wizard.
    if let Some(r) = Rango::leer(&file).filter(|r| (r.f0, r.c0) != (r.f1, r.c1) && !file.contains(['(', '+', '&'])) {
        let target = file.rsplit_once('!').and_then(|(s, _)| l.indice_hoja(s.trim_matches('\''))).map_or(&**h, |i| &*l.hojas[i]);
        let mut v = vec![];
        for (f, c) in target.en_rango(r).take(6) {
            v.push(value_text(&crate::evaluar::valor_celda(l, target, f, c.col as u32)));
        }
        let more = if v.len() == 6 { "…" } else { "" };
        v.truncate(5);
        let sep = if actual().decimal == ',' { ";" } else { "," };
        return Ok(format!("{{{}{more}}}", v.join(sep)));
    }
    let e = crate::analizar::compilar(&file).ok_or_else(String::new)?;
    let ctx = Ctx::nuevo(l, h, cell, cell);
    let v = ctx.calcular(&e).ok_or_else(String::new)?;
    Ok(value_text(&v))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ooxml::regional::{con, Regional};

    fn book() -> Libro {
        let b = crate::nuevo::plantilla("Hoja1").escribir().unwrap();
        let mut l = Libro::de_paquete(&mut ooxml::Paquete::de_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        let mut e = crate::edicion::Editor::nuevo(b, false).unwrap();
        e.escribir(&mut l, 0, vec![(0, 0, "1".into()), (1, 0, "2".into()), (2, 0, "3".into()), (0, 1, "hola".into())]).unwrap();
        l
    }

    #[test]
    fn lists_by_category_and_search() {
        con(Regional::EsEs, || {
            let v = list(Some('M'), "");
            assert!(v.iter().all(|f| f.categoria == 'M'));
            assert!(v.windows(2).all(|w| sin_tildes(w[0].nombre()) <= sin_tildes(w[1].nombre())));
            let s = list(None, "suma");
            assert_eq!(s.first().map(|f| f.ingles), Some("SUM"));
            // Accents do not matter, and help text is searched too.
            assert!(list(None, "busqueda").is_empty() || list(None, "busqueda").iter().all(|f| f.calculable()));
            assert!(list(None, "año").iter().any(|f| f.ingles == "YEAR"));
        });
        con(Regional::EnUs, || {
            assert_eq!(list(None, "vlook").first().map(|f| f.nombre()), Some("VLOOKUP"));
        });
    }

    #[test]
    fn splits_and_builds_calls() {
        con(Regional::EsEs, || {
            let (f, a) = split_call("=SUMA(A1:A3; 2;\"a;b\";SI(1;2;3))").unwrap();
            assert_eq!(f.ingles, "SUM");
            assert_eq!(a, vec!["A1:A3", "2", "\"a;b\"", "SI(1;2;3)"]);
            assert_eq!(build_call(f, &["A1".into(), "".into(), "".into()]), "SUMA(A1)");
            assert_eq!(build_call(f, &["A1".into(), "".into(), "3".into()]), "SUMA(A1;;3)");
            assert!(split_call("=SUMA(A1)+1").is_none());
            assert_eq!(split_call("=HOY()").map(|x| x.1.len()), Some(0));
        });
        con(Regional::EnUs, || {
            let (f, a) = split_call("=IF(A1>1,\"x\",{1,2})").unwrap();
            assert_eq!((f.ingles, a.len()), ("IF", 3));
            assert_eq!(build_call(f, &a), "IF(A1>1,\"x\",{1,2})");
        });
    }

    #[test]
    fn argument_slots_and_labels() {
        con(Regional::EsEs, || {
            let sum = catalogo::por_ingles("SUM").unwrap();
            assert_eq!(slots(sum, 0, 30), 2);
            assert_eq!(slots(sum, 4, 30), 5);
            assert_eq!(arg_label(sum, 0, false), "número1");
            assert_eq!(arg_label(sum, 3, false), "[número4]");
            let sumifs = catalogo::por_ingles("SUMIFS").unwrap();
            assert_eq!(arg_label(sumifs, 3, false), "[rango_criterios2]");
            assert_eq!(arg_label(sumifs, 4, false), "[criterio2]");
            let round = catalogo::por_ingles("ROUND").unwrap();
            assert_eq!(slots(round, 0, 30), 2);
            assert_eq!(arg_label(sum, 2, true), "[number3]");
        });
    }

    #[test]
    fn evaluates_without_writing() {
        con(Regional::EsEs, || {
            let l = book();
            assert_eq!(evaluate(&l, 0, (5, 5), "=SUMA(A1:A3)/4"), Ok("1,5".into()));
            assert_eq!(evaluate(&l, 0, (5, 5), "A1:A3"), Ok("{1;2;3}".into()));
            assert_eq!(evaluate(&l, 0, (5, 5), "MAYUSC(B1)"), Ok("HOLA".into()));
            assert_eq!(evaluate(&l, 0, (5, 5), "1/0"), Ok("#¡DIV/0!".into()));
            assert!(evaluate(&l, 0, (5, 5), "SUMA(").is_err());
            assert_eq!(l.hojas[0].celda(5, 5).map(|c| c.tipo), None);
        });
        con(Regional::EnUs, || {
            let l = book();
            assert_eq!(evaluate(&l, 0, (5, 5), "=AVERAGE(A1:A3)*1.5"), Ok("3".into()));
        });
    }
}
