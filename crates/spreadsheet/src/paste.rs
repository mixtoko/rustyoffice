//! Paste special: only values, formats or formulas, transposed or operating with what is there.
use crate::edit::{Axis2, Content, Clipboard, CopiedNote, Editor, R, MAX_CELLS};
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
    /// Only the notes of the cells.
    Comments,
    /// Only what the cells accept.
    Validation,
    /// Everything, with the borders that there were.
    AllButBorders,
    /// Only how wide the columns are.
    Widths,
}
impl Paste {
    /// What is copied goes whole, with all that its cells have.
    fn whole(self) -> bool {
        matches!(self, Paste::All | Paste::AllButBorders)
    }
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
    /// Formulas that point to what was copied, instead of its content.
    pub link: bool,
    /// The cells there were make room, down (`Rows`) or right (`Columns`).
    pub shift: Option<Axis2>,
}
/// Notes and pieces of validation pasted at once: each one rewrites its part of the file.
const MAX_EXTRAS: usize = 500;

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
    let mut skip = 0;
    for (i, x) in v.iter().enumerate() {
        if i < skip {
            continue;
        }
        if let Some((_, _, n)) = crate::sheet_span::span(&v, i) {
            v[i..i + n].iter().for_each(|x| s.push_str(x.text()));
            skip = i + n;
            continue;
        }
        let Token::Ident(t) = x else {
            match x {
                Token::Str(t) | Token::Num(t) | Token::Error(t) | Token::Op(t) => s.push_str(t),
                Token::Ident(_) => {}
            }
            continue;
        };
        let func = v.get(i + 1) == Some(&Token::Op("(".into()));
        // Those on another sheet are not transposed.
        let sheet = |i: usize| matches!(&v[i], Token::Ident(p) if p.ends_with('!'));
        let another = i > 0 && sheet(i - 1) || i > 2 && v[i - 1] == Token::Op(":") && sheet(i - 3);
        let Some((c, cf, f, ff)) = ref_a1(t).filter(|_| !func) else {
            s.push_str(t);
            continue;
        };
        let to = |c: u32, cf: bool, f: u32, ff: bool| {
            let (nf, nc) = if !cf && !ff && !another && o.contains(f, c) {
                (begin.0 as i64 + (c - o.c0) as i64, begin.1 as i64 + (f - o.f0) as i64)
            } else {
                (if ff { f as i64 } else { f as i64 + df }, if cf { c as i64 } else { c as i64 + dc })
            };
            ((0..MAX_ROWS as i64).contains(&nf) && (0..MAX_COLS as i64).contains(&nc)).then_some((nf, nc))
        };
        // A range that loses one end is lost whole.
        let other = match (v.get(i + 1), v.get(i + 2)) {
            (Some(Token::Op(":")), Some(Token::Ident(t))) if v.get(i + 3) != Some(&Token::Op("(")) => ref_a1(t),
            _ => None,
        };
        let there = to(c, cf, f, ff).filter(|_| other.is_none_or(|(c, cf, f, ff)| to(c, cf, f, ff).is_some()));
        let Some((nf, nc)) = there else {
            s.push_str("#REF!");
            skip = if other.is_some() { i + 3 } else { skip };
            continue;
        };
        s.push_str(&format!("{}{}{}{}", if cf { "$" } else { "" }, crate::letters(nc as u32), if ff { "$" } else { "" }, nf + 1));
    }
    s
}

impl Editor {
    pub fn paste_special(&mut self, l: &mut Workbook, i: usize, en: Range, what: &Clipboard, p: Special) -> R<Range> {
        self.pasted_in_tables(l, i, en, |s, l| s.paste_only_special(l, i, en, what, p))
    }
    fn paste_only_special(&mut self, l: &mut Workbook, i: usize, en: Range, what: &Clipboard, p: Special) -> R<Range> {
        if p.what == Paste::Widths {
            return self.paste_widths(l, i, en, what);
        }
        let extras = match p.what {
            Paste::All | Paste::AllButBorders => !p.link && !self.is_csv(),
            Paste::Comments | Paste::Validation => true,
            _ => false,
        };
        let kinds = (p.what != Paste::Validation, p.what != Paste::Comments);
        let any = extras && (kinds.0 && !what.notes.is_empty() || p.what == Paste::Validation && !what.rules.is_empty() || p.what.whole() && !what.merged.is_empty());
        if extras && !any && !p.what.whole() {
            return Err(if p.what == Paste::Comments { "Lo copiado no tiene comentarios" } else { "Lo copiado no tiene validación" }.into());
        }
        // Conditional formats go with the formats, and with all of it what the cells accept too.
        let ruled = (p.what.whole() || p.what == Paste::Formats) && !p.link && !what.cut && !l.sheets.is_empty();
        let rules = |s: &Editor, l: &Workbook| -> R<crate::carried_rules::Carried> {
            if !ruled {
                return Ok(Default::default());
            }
            let c = s.pasted_rules(l, i, what, Self::target(l, en, what, p.transpose)?.0, p.transpose);
            Ok(if p.what.whole() { c } else { c.only_formats() })
        };
        // Operating with what is there leaves its links alone.
        let linked = p.what.whole() && !p.link && p.operation == Operation::Nothing && self.links_change(l, i, Self::target(l, en, what, p.transpose)?.0, !what.links.is_empty());
        if !any && !linked && p.shift.is_none() && rules(self, l)?.is_empty() {
            return self.special_cells(l, i, en, what, p);
        }
        if what.cut {
            return Err("Lo cortado solo se pega entero: cópialo para el pegado especial".into());
        }
        self.whole(l, (i, en), |s, l| {
            s.unrecorded(|s| {
                let (dest, ..) = Self::target(l, en, what, p.transpose)?;
                if let Some(axis) = p.shift {
                    s.insert_cells(l, i, dest, axis)?;
                }
                if !matches!(p.what, Paste::Comments | Paste::Validation) {
                    s.special_cells(l, i, en, what, p)?;
                }
                if any {
                    if p.what.whole() {
                        let merged = Self::repeated(&l.sheets[i], dest, what, p.transpose, &what.merged)?;
                        if !merged.is_empty() {
                            s.merge_pasted(l, i, dest, merged)?;
                        }
                    }
                    s.bring(l, i, dest, what, p.transpose, (kinds.0, p.what == Paste::Validation))?;
                }
                if linked {
                    s.bring_links(l, i, dest, what, p.transpose, p.skip_blanks)?;
                }
                let rules = rules(s, l)?;
                s.put_rules(l, i, rules)?;
                Ok(dest)
            })
        })
    }
    /// The columns where it would be pasted, as wide as those that were copied.
    fn paste_widths(&mut self, l: &mut Workbook, i: usize, en: Range, what: &Clipboard) -> R<Range> {
        let (dest, _, an) = Self::target(l, en, what, false)?;
        let from = &l.sheets.get(what.sheet).ok_or("No hay hojas")?.width;
        let v: Vec<(u32, u32, f32)> = (dest.c0..=dest.c1).map(|c| (c, c, from.size(what.source((0, (c - dest.c0) % an)).1) as f32)).collect();
        self.widths_of(l, i, &v)?;
        Ok(dest)
    }
    /// Pieces of what was copied, counted from its corner, in each repetition of the target.
    fn repeated(h: &crate::Sheet, dest: Range, what: &Clipboard, transpose: bool, v: &[Range]) -> R<Vec<Range>> {
        let (al, an) = Self::one_target(dest, what, transpose);
        let unseen = Self::unseen(h, dest, what, al);
        let mut o = vec![];
        for f in (dest.f0..=dest.f1).step_by(al as usize).filter(|f| !unseen.contains(f)) {
            for c in (dest.c0..=dest.c1).step_by(an as usize) {
                for r in v {
                    let r = if transpose { Range { f0: r.c0, f1: r.c1, c0: r.f0, c1: r.f1 } } else { *r };
                    o.push(Range { f0: r.f0 + f, f1: r.f1 + f, c0: r.c0 + c, c1: r.c1 + c });
                }
                if o.len() > MAX_EXTRAS * 20 {
                    return Err("Son demasiadas celdas de una vez".into());
                }
            }
        }
        Ok(o)
    }
    /// Notes and validations of what was copied, onto cells already pasted.
    pub(crate) fn bring(&mut self, l: &mut Workbook, i: usize, dest: Range, what: &Clipboard, transpose: bool, (notes, rules): (bool, bool)) -> R<()> {
        let o = what.range;
        let mut texts = vec![];
        if notes {
            for (f, c, t) in &what.notes {
                texts.extend(Self::repeated(&l.sheets[i], dest, what, transpose, &[Range::single(*f, *c)])?.into_iter().map(|r| (r, t.clone())));
            }
        }
        let mut items = vec![];
        if rules {
            for (r, corner, v) in &what.rules {
                let rel = Range { f0: r.f0 - o.f0, f1: r.f1 - o.f0, c0: r.c0 - o.c0, c1: r.c1 - o.c0 };
                for to in Self::repeated(&l.sheets[i], dest, what, transpose, &[rel])? {
                    let mut v = v.clone();
                    // As its formulas are seen from the first cell of the new range.
                    let at = |t: &str| functions::shift(t, to.f0 as i64 - corner.0 as i64, to.c0 as i64 - corner.1 as i64);
                    (v.f1, v.f2) = (at(&v.f1), at(&v.f2));
                    items.push((to, v));
                }
            }
        }
        if texts.len() + items.len() > MAX_EXTRAS {
            return Err("Son demasiados comentarios o validaciones de una vez: pega solo las fórmulas o los valores".into());
        }
        self.unrecorded(|s| {
            for (r, t) in texts {
                match t {
                    CopiedNote::Note(t) => s.set_comment(l, i, (r.f0, r.c0), Some(t))?,
                    CopiedNote::Thread(t) => s.put_thread(l, i, (r.f0, r.c0), &t)?,
                }
            }
            items.into_iter().try_for_each(|(r, v)| s.validate(l, i, r, Some(v)))
        })
    }
    /// Cells that pasting covers, and the size of one repetition.
    fn target(l: &Workbook, en: Range, what: &Clipboard, transpose: bool) -> R<(Range, u32, u32)> {
        let o = what.range;
        let h = &l.sheets[what.sheet.min(l.sheets.len() - 1)];
        let (al, an) = (
            if o.f1 - o.f0 == MAX_ROWS - 1 { h.used.0.max(1) } else { o.f1 - o.f0 + 1 },
            if o.c1 - o.c0 == MAX_COLS - 1 { h.used.1.max(1) } else { o.c1 - o.c0 + 1 },
        );
        // Transposed, rows become columns.
        let (al, an) = if transpose { (an, al) } else { (al, an) };
        let whole = Self::whole_rows(o, transpose);
        let times = |a: u32, b: u32, n: u32, whole: bool| if !whole && (b - a + 1).is_multiple_of(n) && b - a < 100_000 { (b - a + 1) / n } else { 1 };
        let (vf, vc) = (times(en.f0, en.f1, al, whole.0), times(en.c0, en.c1, an, whole.1));
        if al as u64 * an as u64 * vf as u64 * vc as u64 > MAX_CELLS {
            return Err("Son demasiadas celdas de una vez".into());
        }
        let end = (en.f0 as u64 + al as u64 * vf as u64 - 1, en.c0 as u64 + an as u64 * vc as u64 - 1);
        if end.0 >= MAX_ROWS as u64 || end.1 >= MAX_COLS as u64 {
            return Err("No cabe en la hoja".into());
        }
        Ok((Range { f0: en.f0, c0: en.c0, f1: end.0 as u32, c1: end.1 as u32 }, al, an))
    }
    /// The size of one repetition of what is pasted.
    pub(crate) fn one_target(dest: Range, what: &Clipboard, transpose: bool) -> (u32, u32) {
        let o = what.range;
        let (whole, to) = (Self::whole_rows(o, transpose), (dest.f1 - dest.f0 + 1, dest.c1 - dest.c0 + 1));
        let (al, an) = (o.f1 - o.f0 + 1, o.c1 - o.c0 + 1);
        let (al, an) = if transpose { (an, al) } else { (al, an) };
        (if whole.0 { to.0 } else { al }, if whole.1 { to.1 } else { an })
    }
    /// Whether whole columns or whole rows were copied, which are pasted once, as far as they are used:
    /// down and to the right.
    fn whole_rows(o: Range, transpose: bool) -> (bool, bool) {
        let (down, right) = (o.f1 - o.f0 == MAX_ROWS - 1, o.c1 - o.c0 == MAX_COLS - 1);
        if transpose { (right, down) } else { (down, right) }
    }
    fn special_cells(&mut self, l: &mut Workbook, i: usize, en: Range, what: &Clipboard, p: Special) -> R<Range> {
        if what.cut {
            return Err("Lo cortado solo se pega entero: cópialo para el pegado especial".into());
        }
        if l.sheets.is_empty() {
            return Err("No hay hojas".into());
        }
        let o = what.range;
        let (dest, al, an) = Self::target(l, en, what, p.transpose)?;
        let from = crate::functions::quote_sheet(&l.sheets[what.sheet.min(l.sheets.len() - 1)].name);
        let cells = what.all_cells();
        let de: HashMap<(u32, u32), &(u32, u32, u16, Content, Value)> = cells.iter().map(|c| ((c.0, c.1), c)).collect();
        let target = &l.sheets[i];
        let mut v = Vec::new();
        let unseen = Self::unseen(target, dest, what, al);
        for f in (dest.f0..=dest.f1).filter(|f| !unseen.contains(f)) {
            for c in dest.c0..=dest.c1 {
                let k = ((f - dest.f0) % al, (c - dest.c0) % an);
                // The source cell that lands here.
                let ko = if p.transpose { (k.1, k.0) } else { k };
                let x = de.get(&ko);
                let is_blank = x.is_none_or(|x| x.3.formula.is_none() && x.4 == Value::Empty && x.3.value == Value::Empty);
                if is_blank && p.skip_blanks {
                    continue;
                }
                let styled = p.what.whole() || matches!(p.what, Paste::Formats | Paste::ValuesFormats);
                let style = match x {
                    Some(x) => x.2,
                    None if p.link || p.operation != Operation::Nothing => what.style_under(ko),
                    None => match what.blank(ko, &l.sheets[i], f, c, styled) {
                        Some(e) => e,
                        None => continue,
                    },
                };
                let style = match p.what {
                    Paste::AllButBorders => Some((style, target.style(f, c))),
                    _ if styled => Some((style, style)),
                    _ => None,
                };
                if p.what == Paste::Formats {
                    v.push((f, c, None, style));
                    continue;
                }
                let de = what.source(ko);
                if p.link {
                    let t = format!("{from}!${}${}", crate::letters(de.1), de.0 + 1);
                    v.push((f, c, Some(Content { formula: Some(t), ..Content::empty() }), style));
                    continue;
                }
                let mut new = x.map(|x| x.3.clone()).unwrap_or_else(Content::empty);
                if let (true, crate::edit::Fills::Fixed(rows, cols)) = (p.transpose, new.array) {
                    new.array = crate::edit::Fills::Fixed(cols, rows);
                }
                if let Some(t) = new.formula.take() {
                    new.formula = Some(if p.transpose {
                        // What is not together is turned as if it were.
                        let together = (o.f0 + ko.0, o.c0 + ko.1);
                        let t = if de == together { t } else { functions::shift(&t, together.0 as i64 - de.0 as i64, together.1 as i64 - de.1 as i64) };
                        let de = together;
                        // The transposed block starts where this repetition starts.
                        transpose_formula(&t, o, (f - k.0, c - k.1), de, (f, c))
                    } else {
                        functions::shift(&t, f as i64 - de.0 as i64, c as i64 - de.1 as i64)
                    });
                }
                if matches!(p.what, Paste::Values | Paste::ValuesFormats) && (new.formula.is_some() || new.covered) {
                    new = Content::from_value(x.map(|x| x.4.clone()).unwrap_or(Value::Empty));
                }
                if p.operation != Operation::Nothing {
                    // What an array says in each cell operates as the number that it is.
                    if new.array != crate::edit::Fills::One || new.covered {
                        new = Content::from_value(x.map(|x| x.4.clone()).unwrap_or(Value::Empty));
                    }
                    // A copied text is simply pasted.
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
                    if let Some(t) = &new.formula {
                        // A copied formula goes after what there is, as one more operand.
                        let before = match bottom.map(|_| crate::eval::cell_value(l, target, f, c)) {
                            _ if bottom.is_some_and(|a| a.formula) => target.formula(f, c).map(|t| format!("({t})")),
                            None | Some(Value::Empty) => Some("0".into()),
                            Some(Value::Num(n)) => Some(n.to_string()),
                            _ => None,
                        };
                        new.formula = match before {
                            Some(b) if b == "0" && p.operation == Operation::Add => Some(t.clone()),
                            Some(b) => Some(format!("{b}{}({t})", symbol(p.operation))),
                            None => continue,
                        };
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
        // Few styles for many cells.
        let mut made: HashMap<(u16, u16), u16> = HashMap::new();
        let mut done = Vec::with_capacity(v.len());
        for (f, c, new, style) in v {
            let style = match style {
                Some((a, b)) if a != b => Some(match made.get(&(a, b)) {
                    Some(k) => *k,
                    None => {
                        let k = self.derive(l, a, &crate::Restyle::BordersOf(b))?;
                        made.insert((a, b), k);
                        k
                    }
                }),
                s => s.map(|s| s.0),
            };
            done.push((f, c, new, style));
        }
        // What the cells that were merged there would hide is seen, unless only the look is pasted.
        let over = if self.is_csv() || p.what == Paste::Formats { vec![] } else { Self::may_hide(&l.sheets[i], dest, (al, an) != (1, 1) || (dest.f1, dest.c1) == (dest.f0, dest.c0)) };
        if p.what != Paste::Formats && !self.is_csv() {
            let below = Self::below_one(&l.sheets[i], dest, (al, an));
            done.iter_mut().filter(|x| below.contains(&(x.0, x.1))).for_each(|x| x.2 = Some(Content::empty()));
        }
        let id = self.version();
        if over.is_empty() {
            self.change(l, i, done, dest)?;
        } else {
            self.whole(l, (i, dest), |s, l| {
                s.change_unrecorded(l, vec![(i, done)])?;
                s.unmerge_hiding(l, i, dest, &over);
                Ok(())
            })?;
        }
        self.heights_since(l, i, dest.f0..=dest.f1, id);
        Ok(dest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;
    use crate::Restyle;

    #[test]
    fn formulas_turn_with_their_block() {
        let o = Range::read("A1:C3").unwrap();
        let t = |f: &str, a: (u32, u32)| transpose_formula(f, o, (4, 0), (0, 2), a);
        assert_eq!(t("SUM(A1:B1)+E1", (6, 0)), "SUM(A5:A6)+C7");
        // Those of another sheet only move, both ends, and with one out all of the range is.
        assert_eq!(t("SUM(Hoja2!C1:D2)", (6, 1)), "SUM(Hoja2!B7:C8)");
        assert_eq!(t("SUM(Hoja2!A1:D2,E9)", (6, 0)), "SUM(Hoja2!#REF!,C15)");
    }

    fn workbook() -> (Workbook, Editor) {
        let mut q = crate::blank::template("Hoja1");
        let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        (l, Editor::from_package(q).unwrap())
    }
    fn show(l: &Workbook, a1: &str) -> String {
        let (f, c) = crate::cell_ref(a1).unwrap();
        l.visible(&l.sheets[0], f, c)
    }

    /// A copied formula operates too, and an array does it with its numbers.
    #[test]
    fn formulas_and_arrays_operate() {
        let (mut l, mut e) = workbook();
        e.write(&mut l, 0, [(0, 0, "1"), (1, 0, "2"), (0, 2, "5"), (1, 2, "=A1*3"), (3, 2, "t"), (0, 1, "=A1+1")].map(|x| (x.0, x.1, x.2.to_string())).to_vec()).unwrap();
        let add = Special { operation: Operation::Add, ..Default::default() };
        let c = Editor::copy(&l, 0, Range::read("B1").unwrap(), String::new(), false);
        e.paste_special(&mut l, 0, Range::read("C1:C4").unwrap(), &c, add).unwrap();
        let f = |l: &Workbook, f: u32| l.sheets[0].formula(f, 2);
        assert_eq!((f(&l, 0), f(&l, 1), f(&l, 2), f(&l, 3)), (Some("5+(B1+1)".into()), Some("(A1*3)+(B2+1)".into()), Some("B3+1".into()), None));
        assert_eq!(["C1", "C2", "C3", "C4"].map(|a| show(&l, a)), ["8", "4", "1", "t"]);
        e.write_array(&mut l, 0, Range::read("E1:E2").unwrap(), "=A1:A2*2").unwrap();
        e.write(&mut l, 0, vec![(0, 6, "10".into()), (1, 6, "=A2".into())]).unwrap();
        let c = Editor::copy(&l, 0, Range::read("E1:E2").unwrap(), String::new(), false);
        e.paste_special(&mut l, 0, Range::read("G1").unwrap(), &c, add).unwrap();
        assert_eq!(["G1", "G2"].map(|a| show(&l, a)), ["12", "6"]);
        assert!(e.bytes(&l).is_ok());
    }

    /// What is pasted over merged cells is seen: they come apart if they would hide it, in the same step.
    #[test]
    fn special_pastes_over_merged_cells() {
        for (what, transpose, gone) in [(Paste::Values, false, true), (Paste::Formulas, false, true), (Paste::Values, true, false), (Paste::All, true, false), (Paste::Formats, false, false)] {
            let (mut l, mut e) = workbook();
            e.write(&mut l, 0, vec![(0, 0, "1".into()), (0, 1, "2".into())]).unwrap();
            let m = Range::read("D1:E1").unwrap();
            e.merge(&mut l, 0, m).unwrap();
            let c = Editor::copy(&l, 0, Range::read("A1:B1").unwrap(), String::new(), false);
            e.paste_special(&mut l, 0, Range::single(0, 3), &c, Special { what, transpose, ..Default::default() }).unwrap();
            assert_eq!(l.sheets[0].merged.is_empty(), gone, "{what:?} {transpose}");
            e.undo(&mut l, false);
            assert!(l.sheets[0].merged == [m] && show(&l, "D1").is_empty() && show(&l, "E1").is_empty(), "{what:?}");
        }
    }

    /// One cell over merged ones is there once: the others are not seen, and would be added up.
    #[test]
    fn one_cell_over_merged_ones_is_pasted_once() {
        for special in [false, true] {
            for to in ["D1:E1", "D1:E2"] {
                let (mut l, mut e) = workbook();
                e.write(&mut l, 0, vec![(0, 0, "1".into()), (4, 0, "=SUM(D1:E2)".into())]).unwrap();
                let m = Range::read("D1:E1").unwrap();
                e.merge(&mut l, 0, m).unwrap();
                let c = Editor::copy(&l, 0, Range::single(0, 0), String::new(), false);
                let to = Range::read(to).unwrap();
                if special {
                    e.paste_special(&mut l, 0, to, &c, Special { what: Paste::Values, ..Default::default() }).unwrap();
                } else {
                    e.paste(&mut l, 0, to, &c, false).unwrap();
                }
                assert_eq!(l.sheets[0].merged, [m]);
                assert_eq!((show(&l, "D1"), show(&l, "E1"), show(&l, "A5")), ("1".into(), "".into(), if to.f1 == 0 { "1" } else { "3" }.into()), "{special}");
            }
        }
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
    fn all_but_borders_and_widths() {
        let (mut l, mut e) = workbook();
        let r = |s: &str| Range::read(s).unwrap();
        e.write(&mut l, 0, vec![(0, 0, "7".into()), (0, 1, "=A1*2".into())]).unwrap();
        e.set_comment(&mut l, 0, (0, 0), Some("ojo".into())).unwrap();
        let (on, off) = (vec![Restyle::Bold(true), Restyle::Borders([Some(true); 4])], vec![Restyle::Borders([None, None, None, Some(true)])]);
        e.style(&mut l, 0, r("A1:B1"), &|_, _| on.clone()).unwrap();
        e.style(&mut l, 0, r("D4"), &|_, _| off.clone()).unwrap();
        e.width(&mut l, 0, 0, 0, 200.).unwrap();
        e.width(&mut l, 0, 1, 1, 30.).unwrap();
        let c = Editor::copy(&l, 0, r("A1:B1"), String::new(), false);
        e.paste_special(&mut l, 0, r("D4"), &c, Special { what: Paste::AllButBorders, ..Default::default() }).unwrap();
        assert_eq!((show(&l, "E4"), l.sheets[0].formula(3, 4)), ("14".into(), Some("D4*2".into())));
        let look = |l: &Workbook, a: &str| {
            let p = crate::cell_ref(a).unwrap();
            let x = l.styles.style(l.sheets[0].style(p.0, p.1)).clone();
            let b = l.styles.border(&x).clone();
            (l.styles.font(&x).bold, b.left.is_some(), b.bottom.is_some())
        };
        // The borders are those that were there.
        assert_eq!((look(&l, "D4"), look(&l, "E4"), look(&l, "A1")), ((true, false, true), (true, false, false), (true, true, true)));
        assert!(l.sheets[0].comments.contains_key(&(3, 3)));
        // Only the widths.
        let was = l.sheets[0].style(6, 6);
        e.paste_special(&mut l, 0, r("G7"), &c, Special { what: Paste::Widths, ..Default::default() }).unwrap();
        assert_eq!((l.sheets[0].width.size(6), l.sheets[0].width.size(7), l.sheets[0].width.size(3), show(&l, "G7"), l.sheets[0].style(6, 6)), (200., 30., 64., String::new(), was));
        e.undo(&mut l, false).unwrap();
        assert_eq!(l.sheets[0].width.size(6), 64.);
    }

    #[test]
    fn links_notes_validation_and_room() {
        let (mut l, mut e) = workbook();
        let r = |s: &str| Range::read(s).unwrap();
        e.write(&mut l, 0, vec![(0, 0, "7".into()), (1, 0, "8".into()), (4, 3, "x".into())]).unwrap();
        e.set_comment(&mut l, 0, (1, 0), Some("ojo".into())).unwrap();
        let v = crate::validation::Validation { class: crate::validation::Class::Own, f1: "B1>0".into(), ..Default::default() };
        e.validate(&mut l, 0, r("A1:A2"), Some(v)).unwrap();
        let c = Editor::copy(&l, 0, r("A1:A2"), String::new(), false);
        let n = e.done.len();
        // An ordinary paste brings everything, in one step.
        e.paste(&mut l, 0, r("C1"), &c, false).unwrap();
        assert_eq!((e.done.len(), l.sheets[0].comments.get(&(1, 2)).map(String::as_str)), (n + 1, Some("ojo")));
        // It is the same rule on more cells, and in C1 it looks at D1.
        let x = l.sheets[0].validation(0, 2).unwrap().clone();
        assert_eq!((x.ranges.clone(), x.f1.as_str()), (vec![r("A1:A2"), r("C1:C2")], "B1>0"));
        for (t, ok) in [("5", true), ("-5", false)] {
            e.write(&mut l, 0, vec![(0, 3, t.into())]).unwrap();
            assert_eq!(x.matches(&l, &l.sheets[0], (0, 2), &Value::Num(1.)), ok);
            e.undo(&mut l, false).unwrap();
        }
        e.undo(&mut l, false).unwrap();
        assert_eq!((show(&l, "C1"), l.sheets[0].comments.len()), (String::new(), 1));
        e.paste_special(&mut l, 0, r("C1"), &c, Special { what: Paste::Comments, ..Default::default() }).unwrap();
        assert_eq!((show(&l, "C2"), l.sheets[0].comments.len(), l.sheets[0].validation(0, 2).is_none()), (String::new(), 2, true));
        e.paste_special(&mut l, 0, r("C5"), &c, Special { what: Paste::Validation, transpose: true, ..Default::default() }).unwrap();
        assert!(l.sheets[0].validation(4, 3).is_some() && show(&l, "D5") == "x");
        // Links follow the original.
        e.paste_special(&mut l, 0, r("F1"), &c, Special { link: true, ..Default::default() }).unwrap();
        e.write(&mut l, 0, vec![(0, 0, "9".into())]).unwrap();
        assert_eq!((show(&l, "F1"), l.sheets[0].formula(1, 5).unwrap()), ("9".into(), "Hoja1!$A$2".into()));
        // Making room, and all of it undone at once.
        let n = e.done.len();
        e.paste_special(&mut l, 0, r("D5"), &c, Special { shift: Some(Axis2::Rows), what: Paste::Values, ..Default::default() }).unwrap();
        assert_eq!((show(&l, "D5"), show(&l, "D7"), e.done.len()), ("7".into(), "x".into(), n + 1));
        e.undo(&mut l, false).unwrap();
        assert_eq!(show(&l, "D5"), "x");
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
    /// What is copied to be taken later is the same, whatever happens to the sheet in the meantime.
    #[test]
    fn copied_for_later() {
        use crate::clip_table::Table;
        use std::sync::Arc;
        let (mut l, mut e) = workbook();
        let v = (0..60).flat_map(|f| [(f, 0, format!("{}", f % 7)), (f, 1, format!("=A{}*2", f + 1)), (f, 2, format!("a\"{f}"))]).collect();
        e.write(&mut l, 0, v).unwrap();
        e.style(&mut l, 0, Range::read("B1:B9").unwrap(), &|_, _| vec![Restyle::Bold(true)]).unwrap();
        for filtered in [false, true] {
            if filtered {
                let h = Arc::make_mut(&mut l.sheets[0]);
                (3..30).for_each(|f| h.height.set(f, f, 0.));
                h.filter = Some(crate::filter::Filter { any: vec![vec![]], ..crate::filter::Filter::new(Range::read("A1:C60").unwrap()) });
                assert!(h.has_filtered(0, 59));
            }
            for (r, cut) in [("A1:C60", false), ("A1:XFD1048576", false), ("B2:B2", false), ("A1:C60", true)] {
                let r = Range::read(r).unwrap();
                let h = l.sheets[0].clone();
                assert_eq!(Table::text_of(&l, &h, r), Table::copy(&l, &h, r).tsv());
                let (now, later) = (Editor::copy(&l, 0, r, String::new(), cut), Editor::copy_later(&Arc::new(l.clone()), 0, r, String::new(), cut));
                e.write(&mut l, 0, vec![(0, 0, "changed".into())]).unwrap();
                assert!(later.cells.is_empty() && !now.cells.is_empty());
                assert_eq!(format!("{:?}", now.cells), format!("{:?}", later.all_cells()));
                let mut after = |c: &Clipboard| {
                    let done = e.paste(&mut l, 0, Range::single(70, 5), c, false).is_ok();
                    let h = &l.sheets[0];
                    let all = h.in_range(Range { f0: 0, c0: 0, f1: 200, c1: 20 }).map(|(f, c)| (f, c.col, c.style, l.editable(h, f, c.col as u32), l.visible(h, f, c.col as u32)));
                    let o = (done, all.collect::<Vec<_>>());
                    if done {
                        e.undo(&mut l, false).unwrap();
                    }
                    o
                };
                assert_eq!(after(&now), after(&later));
                e.undo(&mut l, false).unwrap();
            }
        }
    }
}
