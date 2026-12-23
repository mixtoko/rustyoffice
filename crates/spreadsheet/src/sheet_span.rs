//! References to the same cells of several sheets in a row, `Jan:Dec!B2`: which sheets they are,
//! and what happens to them when a sheet is renamed, moved or removed.
use crate::functions::{quote_sheet, Token};
use crate::parse::sheet_name;
use crate::recalc::{Graph, Pos};
use crate::edit::Editor;
use crate::Workbook;

/// More than this many sheets are left uncomputed: a small file can ask for a huge sum.
const MAX_SHEETS: usize = 255;

/// The first and last sheet named at token `i`, and how many tokens it takes: `Jan:Dec!` are
/// three and `'Jan 1:Dec 1'!` one. The cells come after it.
pub(crate) fn span(v: &[Token], i: usize) -> Option<(String, String, usize)> {
    let word = |k: usize| match v.get(k) {
        Some(Token::Ident(t) | Token::Num(t)) => Some(*t),
        _ => None,
    };
    let t = word(i)?;
    if t.contains('[') {
        return None;
    }
    if t.ends_with('!') {
        // A sheet cannot have a colon in its name.
        let n = sheet_name(t);
        let (a, b) = n.split_once(':')?;
        return (!a.is_empty() && !b.is_empty()).then(|| (a.into(), b.into(), 1));
    }
    if i > 0 && matches!(&v[i - 1], Token::Ident(t) if t.ends_with('!')) || v.get(i + 1) != Some(&Token::Op(":")) {
        return None;
    }
    let last = word(i + 2).filter(|t| t.ends_with('!') && !t.contains(['[', ':']))?;
    Some((sheet_name(t), sheet_name(last), 3))
}
/// How the two are written in a formula.
pub(crate) fn written(a: &str, b: &str) -> String {
    if [a, b].iter().all(|n| !quote_sheet(n).starts_with('\'')) {
        format!("{a}:{b}!")
    } else {
        format!("'{}'!", format!("{a}:{b}").replace('\'', "''"))
    }
}
fn maybe(f: &str) -> bool {
    f.contains(':') && f.contains('!')
}
/// Whether a formula reads several sheets with one reference.
pub(crate) fn has_span(f: &str) -> bool {
    maybe(f) && {
        let v: Vec<Token> = crate::functions::tokens(f).into_iter().filter(|x| !matches!(x, Token::Op(o) if o.trim().is_empty())).collect();
        (0..v.len()).any(|i| span(&v, i).is_some())
    }
}

impl Workbook {
    /// The sheets from one to another, in the order of their tabs; `None` if one is missing.
    pub(crate) fn sheets_between(&self, a: &str, b: &str) -> Option<std::ops::RangeInclusive<usize>> {
        let (a, b) = (self.sheet_index(a)?, self.sheet_index(b)?);
        let r = a.min(b)..=a.max(b);
        (r.clone().count() <= MAX_SHEETS).then_some(r)
    }
}
impl Editor {
    /// Sheets have come, gone or changed places: what sums from one to another changes.
    pub(crate) fn recompute_spans(&mut self, l: &mut Workbook) {
        let mut what: Vec<Pos> = vec![];
        for (i, h) in l.sheets.iter().enumerate() {
            what.extend(h.formulas.iter().filter(|(f, c, _)| h.formula(*f, *c as u32).is_some_and(|t| has_span(&t))).map(|(f, c, _)| (i, *f, *c as u32)));
        }
        if what.is_empty() {
            return;
        }
        let g = Graph::new(l);
        what.extend(g.affected(l, &what));
        what.sort_unstable();
        what.dedup();
        self.graph = Some(g);
        self.recompute(l, &what, &mut vec![]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pivot::tests::workbook;

    fn see(l: &Workbook, i: usize, a: &str) -> String {
        let p = crate::cell_ref(a).unwrap();
        l.visible(&l.sheets[i], p.0, p.1)
    }
    /// Three months and the year.
    fn year() -> (Workbook, Editor) {
        let (mut l, mut e) = workbook(&["10;1"]);
        for i in 0..3 {
            e.add_sheet(&mut l, i).unwrap();
        }
        for (i, a, t) in [(1, "A1", "20"), (1, "B1", "2"), (2, "A1", "30"), (2, "B1", "=A1*2")] {
            write(&mut l, &mut e, i, a, t);
        }
        for (i, n) in ["Jan", "Feb 1", "Mar", "Year"].into_iter().enumerate() {
            e.rename(&mut l, i, n).unwrap();
        }
        (l, e)
    }
    fn write(l: &mut Workbook, e: &mut Editor, i: usize, a: &str, t: &str) {
        let p = crate::cell_ref(a).unwrap();
        e.write(l, i, vec![(p.0, p.1, t.into())]).unwrap_or_else(|e| panic!("{t}: {e}"));
    }
    #[test]
    fn functions_over_several_sheets() {
        let (mut l, mut e) = year();
        for (k, (f, r)) in [
            ("SUMA(Jan:Mar!A1)", "60"),
            ("SUMA('Jan:Mar'!$A$1:B1)", "123"),
            ("SUMA(Jan:'Feb 1'!A1)", "30"),
            ("PROMEDIO(Jan:Mar!A1)", "20"),
            ("CONTAR(Jan:Mar!A1:B9)", "6"),
            ("CONTARA(Jan:Mar!A:A)", "3"),
            ("MAX(Jan:Mar!B1)-MIN(Jan:Mar!B1)", "59"),
            ("MEDIANA(Jan:Mar!A1)", "20"),
            ("SUMA(Jan:Jan!A1;1)", "11"),
            ("SUMA(Mar:Jan!A1)", "60"),
        ]
        .into_iter()
        .enumerate()
        {
            write(&mut l, &mut e, 3, &format!("C{}", k + 1), &format!("={f}"));
            assert_eq!(see(&l, 3, &format!("C{}", k + 1)), r, "{f}");
        }
        // A cell of any of them, and what hangs from it, moves the total and what reads it.
        write(&mut l, &mut e, 3, "D1", "=C2*2");
        write(&mut l, &mut e, 2, "A1", "100");
        assert_eq!([see(&l, 3, "C1"), see(&l, 3, "C2"), see(&l, 3, "D1")], ["130", "333", "666"]);
        e.undo(&mut l, false);
        assert_eq!(see(&l, 3, "D1"), "246");
        // A sheet that does not exist is not made up.
        write(&mut l, &mut e, 3, "E1", "=SUMA(Jan:Dec!A1)");
        assert_ne!(see(&l, 3, "E1"), "0");
    }
    #[test]
    fn sheets_renamed_moved_copied_and_removed() {
        let (mut l, mut e) = year();
        write(&mut l, &mut e, 3, "A1", "=SUMA(Jan:Mar!A1)");
        write(&mut l, &mut e, 3, "A2", "=A1+1");
        let formula = |l: &Workbook, i: usize| l.sheets[i].formula(0, 0).unwrap().to_string();
        e.rename(&mut l, 0, "January").unwrap();
        assert_eq!(formula(&l, 3), "SUM('January:Mar'!A1)");
        e.rename(&mut l, 2, "Mar 26").unwrap();
        assert_eq!(formula(&l, 3), "SUM('January:Mar 26'!A1)");
        // The second one out of the way, and back.
        e.move_sheet(&mut l, 1, 3).unwrap();
        assert_eq!((see(&l, 2, "A1"), see(&l, 2, "A2")), ("40".into(), "41".into()));
        e.undo(&mut l, false);
        assert_eq!(see(&l, 3, "A2"), "61");
        e.copy_sheet(&mut l, 0).unwrap();
        assert_eq!(see(&l, 4, "A2"), "71");
        e.undo(&mut l, false);
        // Without the first one it begins in the next, and in the end in none.
        e.remove_sheet(&mut l, 0).unwrap();
        assert_eq!((formula(&l, 2).as_str(), see(&l, 2, "A2").as_str()), ("SUM('Feb 1:Mar 26'!A1)", "51"));
        e.remove_sheet(&mut l, 1).unwrap();
        assert_eq!((formula(&l, 1).as_str(), see(&l, 1, "A2").as_str()), ("SUM('Feb 1:Feb 1'!A1)", "21"));
        e.remove_sheet(&mut l, 0).unwrap();
        assert_eq!(formula(&l, 0), "SUM(#REF!)");
        for _ in 0..3 {
            e.undo(&mut l, false);
        }
        assert_eq!((formula(&l, 3).as_str(), see(&l, 3, "A2").as_str()), ("SUM('January:Mar 26'!A1)", "61"));
    }
    #[test]
    fn what_is_not_several_sheets() {
        for f in ["Hoja1!A1:B2", "A1:B2", "SUM(Hoja1!A1:Hoja1!B2)", "'[otro.xlsx]Hoja1'!A1:B2", "\"a:b!\"&C1", "A1:INDEX(Hoja1!A1:A9,2)", ":!A1", "Jan:", "Jan:!A1"] {
            assert!(!has_span(f), "{f}");
        }
        assert!(has_span("Jan:Dec!A1") && has_span("1+SUM('Jan 1:Dec'!A1:B2)"));
    }
}
