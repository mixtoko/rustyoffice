//! Paste special: only values, formats or formulas, transposed or operating with what is there.
use crate::edit::{Content, Clipboard, Editor, R, MAX_CELLS};
use crate::eval::{Value, DIV0, NUM};
use crate::{functions, Workbook, Range, Kind, MAX_COLS, MAX_ROWS};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Paste {
    #[default]
    All,
    Values,
    Formats,
    /// Formulas and values, without formats.
    Formulas,
    /// Values with their format.
    ValuesFormats,
}
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Operation {
    #[default]
    Nothing,
    Add,
    Subtract,
    Multiply,
    Divide,
}
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Special {
    pub what: Paste,
    pub operation: Operation,
    pub transpose: bool,
    /// Empty cells of what was copied do not erase what is underneath.
    pub skip_blanks: bool,
}

fn operate(op: Operation, a: f64, b: f64) -> Value {
    let r = match op {
        Operation::Add => a + b,
        Operation::Subtract => a - b,
        Operation::Multiply => a * b,
        Operation::Divide if b == 0. => return Value::Error(DIV0),
        Operation::Divide => a / b,
        Operation::Nothing => b,
    };
    if r.is_finite() { Value::Num(r) } else { Value::Error(NUM) }
}
fn symbol(op: Operation) -> &'static str {
    match op {
        Operation::Add => "+",
        Operation::Subtract => "-",
        Operation::Multiply => "*",
        _ => "/",
    }
}

/// Formula of cell `de` carried to `a` when transposing block `o`, which starts at `begin`:
/// whatever points inside the block is transposed with it; the rest moves as when copying.
fn transpose_formula(t: &str, o: Range, begin: (u32, u32), de: (u32, u32), a: (u32, u32)) -> String {
    use crate::functions::{tokens, ref_a1, Token};
    let v = tokens(t);
    let (df, dc) = (a.0 as i64 - de.0 as i64, a.1 as i64 - de.1 as i64);
    let mut s = String::with_capacity(t.len() + 8);
    for (i, x) in v.iter().enumerate() {
        let Token::Ident(t) = x else {
            match x {
                Token::Str(t) | Token::Num(t) | Token::Error(t) | Token::Op(t) => s.push_str(t),
                Token::Ident(_) => {}
            }
            continue;
        };
        let func = v.get(i + 1) == Some(&Token::Op("(".into()));
        // Those on another sheet are not transposed.
        let another = i > 0 && matches!(&v[i - 1], Token::Ident(p) if p.ends_with('!'));
        let Some((c, cf, f, ff)) = ref_a1(t).filter(|_| !func) else {
            s.push_str(t);
            continue;
        };
        let (nf, nc) = if !cf && !ff && !another && o.contains(f, c) {
            (begin.0 as i64 + (c - o.c0) as i64, begin.1 as i64 + (f - o.f0) as i64)
        } else {
            (if ff { f as i64 } else { f as i64 + df }, if cf { c as i64 } else { c as i64 + dc })
        };
        if !(0..MAX_ROWS as i64).contains(&nf) || !(0..MAX_COLS as i64).contains(&nc) {
            s.push_str("#REF!");
            continue;
        }
        s.push_str(&format!("{}{}{}{}", if cf { "$" } else { "" }, crate::letters(nc as u32), if ff { "$" } else { "" }, nf + 1));
    }
    s
}

impl Editor {
    pub fn paste_special(&mut self, l: &mut Workbook, i: usize, en: Range, what: &Clipboard, p: Special) -> R<Range> {
        if what.cut {
            return Err("Lo cortado solo se pega entero: cópialo para el pegado especial".into());
        }
        if l.sheets.is_empty() {
            return Err("No hay hojas".into());
        }
        let o = what.range;
        let h = &l.sheets[what.sheet.min(l.sheets.len() - 1)];
        let (al, an) = (
            if o.f1 - o.f0 == MAX_ROWS - 1 { h.used.0.max(1) } else { o.f1 - o.f0 + 1 },
            if o.c1 - o.c0 == MAX_COLS - 1 { h.used.1.max(1) } else { o.c1 - o.c0 + 1 },
        );
        // Transposed, rows become columns.
        let (al, an) = if p.transpose { (an, al) } else { (al, an) };
        let times = |a: u32, b: u32, n: u32| if (b - a + 1).is_multiple_of(n) && b - a < 100_000 { (b - a + 1) / n } else { 1 };
        let (vf, vc) = (times(en.f0, en.f1, al), times(en.c0, en.c1, an));
        let total = al as u64 * an as u64 * vf as u64 * vc as u64;
        if total > MAX_CELLS {
            return Err("Son demasiadas celdas de una vez".into());
        }
        let end = (en.f0 as u64 + al as u64 * vf as u64 - 1, en.c0 as u64 + an as u64 * vc as u64 - 1);
        if end.0 >= MAX_ROWS as u64 || end.1 >= MAX_COLS as u64 {
            return Err("No cabe en la hoja".into());
        }
        let dest = Range { f0: en.f0, c0: en.c0, f1: end.0 as u32, c1: end.1 as u32 };
        let de: HashMap<(u32, u32), &(u32, u32, u16, Content, Value)> = what.cells.iter().map(|c| ((c.0, c.1), c)).collect();
        let target = &l.sheets[i];
        let mut v = Vec::with_capacity(total as usize);
        for f in dest.f0..=dest.f1 {
            for c in dest.c0..=dest.c1 {
                let k = ((f - dest.f0) % al, (c - dest.c0) % an);
                // The source cell that lands here.
                let ko = if p.transpose { (k.1, k.0) } else { k };
                let x = de.get(&ko);
                let is_blank = x.is_none_or(|x| x.3.formula.is_none() && x.4 == Value::Empty && x.3.value == Value::Empty);
                if is_blank && p.skip_blanks {
                    continue;
                }
                let style = x.map_or(0, |x| x.2);
                let style = match p.what {
                    Paste::All | Paste::Formats | Paste::ValuesFormats => Some(style),
                    Paste::Values | Paste::Formulas => None,
                };
                if p.what == Paste::Formats {
                    v.push((f, c, None, style));
                    continue;
                }
                let mut new = x.map(|x| x.3.clone()).unwrap_or_else(Content::empty);
                if let Some(t) = new.formula.take() {
                    let de = (o.f0 + ko.0, o.c0 + ko.1);
                    new.formula = Some(if p.transpose {
                        // The transposed block starts where this repetition starts.
                        transpose_formula(&t, o, (f - k.0, c - k.1), de, (f, c))
                    } else {
                        functions::shift(&t, f as i64 - de.0 as i64, c as i64 - de.1 as i64)
                    });
                }
                if matches!(p.what, Paste::Values | Paste::ValuesFormats) && new.formula.is_some() {
                    new = Content::from_value(x.map(|x| x.4.clone()).unwrap_or(Value::Empty));
                }
                if p.operation != Operation::Nothing {
                    // Only a copied number operates with what is underneath; otherwise it is simply pasted.
                    let s = match (&new.formula, x.map(|x| &x.4)) {
                        (None, Some(Value::Num(n))) => Some(*n),
                        (None, None) => Some(0.),
                        (None, Some(Value::Empty)) => Some(0.),
                        _ => None,
                    };
                    let bottom = target.cell(f, c);
                    // Empty with empty does not write a zero.
                    if is_blank && bottom.is_none_or(|a| a.kind == Kind::Blank && !a.formula) {
                        continue;
                    }
                    if let Some(s) = s {
                        let formula = bottom.filter(|a| a.formula).and_then(|_| target.formula(f, c));
                        new = match formula {
                            Some(t) => Content { formula: Some(format!("({t}){}{s}", symbol(p.operation))), ..Content::empty() },
                            None => {
                                let d = match bottom.map(|_| crate::eval::cell_value(l, target, f, c)) {
                                    None | Some(Value::Empty) => Some(0.),
                                    Some(Value::Num(n)) => Some(n),
                                    _ => None,
                                };
                                match d {
                                    Some(d) => Content::from_value(operate(p.operation, d, s)),
                                    // The text underneath stays.
                                    None => continue,
                                }
                            }
                        };
                    }
                }
                v.push((f, c, Some(new), style));
            }
        }
        self.change(l, i, v, dest)?;
        self.heights(l, i, (dest.f0..=dest.f1).collect());
        Ok(dest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;
    use crate::Restyle;

    fn workbook() -> (Workbook, Editor) {
        let mut q = crate::blank::template("Hoja1");
        let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        (l, Editor::from_package(q).unwrap())
    }
    fn show(l: &Workbook, a1: &str) -> String {
        let (f, c) = crate::cell_ref(a1).unwrap();
        l.visible(&l.sheets[0], f, c)
    }

    #[test]
    fn values_formats_and_transpose() {
        let (mut l, mut e) = workbook();
        e.write(&mut l, 0, vec![(0, 0, "1".into()), (0, 1, "2".into()), (1, 0, "=A1+B1".into()), (1, 1, "x".into())]).unwrap();
        e.style(&mut l, 0, Range::read("A1:B2").unwrap(), &|_, _| vec![Restyle::Bold(true)]).unwrap();
        let r = Range::read("A1:B2").unwrap();
        let c = Editor::copy(&l, 0, r, String::new(), false);
        // Values only: the formula stays as its result and without bold.
        e.paste_special(&mut l, 0, Range::single(4, 0), &c, Special { what: Paste::Values, ..Default::default() }).unwrap();
        assert_eq!(show(&l, "A6"), "3");
        assert!(!l.sheets[0].cell(5, 0).unwrap().formula);
        let bold = |l: &Workbook, f, c| l.styles.font(l.styles.style(l.sheets[0].style(f, c))).bold;
        assert!(!bold(&l, 5, 0));
        // Formats only: the content underneath stays.
        e.write(&mut l, 0, vec![(8, 0, "hola".into())]).unwrap();
        e.paste_special(&mut l, 0, Range::single(8, 0), &c, Special { what: Paste::Formats, ..Default::default() }).unwrap();
        assert_eq!(show(&l, "A9"), "hola");
        assert!(bold(&l, 8, 0));
        // Transposed: B1 goes to A2 and the formula follows its cell.
        e.paste_special(&mut l, 0, Range::single(10, 3), &c, Special { transpose: true, ..Default::default() }).unwrap();
        assert_eq!((show(&l, "D11"), show(&l, "E11"), show(&l, "D12"), show(&l, "E12")), ("1".into(), "3".into(), "2".into(), "x".into()));
        assert_eq!(l.sheets[0].formula(10, 4).as_deref(), Some("D11+D12"));
    }

    #[test]
    fn operations_and_empty() {
        let (mut l, mut e) = workbook();
        e.write(&mut l, 0, vec![(0, 0, "10".into()), (1, 0, "".into()), (2, 0, "4".into())]).unwrap();
        e.write(&mut l, 0, vec![(0, 2, "5".into()), (1, 2, "7".into()), (2, 2, "texto".into()), (3, 2, "=1+1".into())]).unwrap();
        let c = Editor::copy(&l, 0, Range::read("A1:A4").unwrap(), String::new(), false);
        e.paste_special(&mut l, 0, Range::single(0, 2), &c, Special { what: Paste::Values, operation: Operation::Multiply, skip_blanks: true, ..Default::default() }).unwrap();
        assert_eq!((show(&l, "C1"), show(&l, "C2"), show(&l, "C3"), show(&l, "C4")), ("50".into(), "7".into(), "texto".into(), "2".into()));
        e.paste_special(&mut l, 0, Range::single(0, 2), &c, Special { what: Paste::Values, operation: Operation::Divide, skip_blanks: true, ..Default::default() }).unwrap();
        assert_eq!(show(&l, "C1"), "5");
        // Subtracting from a formula wraps it.
        let d = Editor::copy(&l, 0, Range::read("A1").unwrap(), String::new(), false);
        e.paste_special(&mut l, 0, Range::single(3, 2), &d, Special { what: Paste::Values, operation: Operation::Subtract, ..Default::default() }).unwrap();
        assert_eq!(l.sheets[0].formula(3, 2).as_deref(), Some("(1+1)-10"));
        assert_eq!(show(&l, "C4"), "-8");
        // Everything is undone step by step.
        e.undo(&mut l, false).unwrap();
        assert_eq!(show(&l, "C4"), "2");
    }
}
