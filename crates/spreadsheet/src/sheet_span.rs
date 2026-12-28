//! References to the same cells of several sheets in a row, `Jan:Dec!B2`: which sheets they are,
//! and what happens to them when a sheet is renamed, moved or removed.
use crate::functions::{quote_sheet, Token};
use crate::parse::sheet_name;
use crate::recalc::{Graph, Pos};
use crate::edit::{Content, Editor};
use crate::structure::{fix, Op};
use crate::{Range, Workbook};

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
/// The formula with quotes in the pairs that need them, `'T1:T4'!A1`: Excel would take a file
/// without them for a broken one. `None` if there is nothing to change.
pub(crate) fn quoted(f: &str) -> Option<String> {
    let b = f.as_bytes();
    // Every formula of a file goes through here: only what may have one is cut in pieces.
    let name = |c: u8| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.') || c >= 0x80;
    let any = f.match_indices('!').any(|(i, _)| {
        let mut k = i;
        if k > 0 && b[k - 1] == b'\'' {
            k = b[..k - 1].iter().rposition(|c| *c == b'\'').unwrap_or(0);
        }
        while k > 0 && name(b[k - 1]) {
            k -= 1;
        }
        // `2026!A1` too.
        k > 0 && b[k - 1] == b':' || b[k].is_ascii_digit()
    });
    if !any {
        return None;
    }
    let v = crate::functions::tokens(f);
    let mut o = String::with_capacity(f.len() + 8);
    let mut i = 0;
    while i < v.len() {
        match span(&v, i) {
            Some((a, b, n)) => {
                o.push_str(&written(&a, &b));
                i += n;
            }
            None => {
                match v[i] {
                    Token::Ident(t) if t.ends_with('!') && t.starts_with(|c: char| c.is_ascii_digit()) => {
                        o.push_str(&quote_sheet(&sheet_name(t)));
                        o.push('!');
                    }
                    t => o.push_str(t.text()),
                }
                i += 1;
            }
        }
    }
    (o != f).then_some(o)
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
/// The formula with the cells it reads from several of `sheets`, and from no other, where `ops`
/// have taken them. `None` if there are none.
fn moved(l: &Workbook, f: &str, sheets: &[usize], ops: &[Op]) -> Option<String> {
    let v = crate::functions::tokens(f);
    let (mut o, mut i, mut changes) = (String::with_capacity(f.len() + 8), 0, false);
    while i < v.len() {
        let of = span(&v, i).and_then(|(a, b, n)| Some((l.sheets_between(&a, &b)?, n, crate::parse::read_ref(&v, i + n)?.2)));
        let Some((_, n, r)) = of.filter(|x| x.0.clone().all(|k| sheets.contains(&k))) else {
            o.push_str(v[i].text());
            i += 1;
            continue;
        };
        v[i..i + n].iter().for_each(|x| o.push_str(x.text()));
        let mut cells: String = v[i + n..i + n + r].iter().map(|x| x.text()).collect();
        for op in ops {
            if let Some(t) = fix(&cells, true, "", op) {
                cells = t;
                changes = true;
            }
        }
        o.push_str(&cells);
        i += n + r;
    }
    changes.then_some(o)
}
impl Editor {
    /// Cells of a sheet have moved while the same is being done on several.
    pub(crate) fn note_moved(&mut self, i: usize, op: &Op) {
        if let Some(v) = &mut self.in_group {
            v.push((i, op.clone()));
        }
    }
    /// The same rows, columns or cells have come or gone in all of `sheets`: what names cells of
    /// several of them at once follows. With only some of its sheets, it has nowhere to go.
    pub(crate) fn move_spans(&mut self, l: &mut Workbook, sheets: &[usize]) -> Result<(), String> {
        let ops = self.in_group.take().unwrap_or_default();
        let of = |i: usize| ops.iter().filter(move |x| x.0 == i).map(|x| &x.1);
        if ops.is_empty() || sheets.iter().any(|i| !of(*i).eq(of(sheets[0]))) {
            return Ok(());
        }
        let ops: Vec<Op> = of(sheets[0]).cloned().collect();
        let mut all = vec![];
        for (i, h) in l.sheets.iter().enumerate() {
            let new = |f: u32, c: u32| h.formula(f, c).filter(|t| maybe(t)).and_then(|t| moved(l, &t, sheets, &ops));
            let v: Vec<_> = h.formulas.iter().filter_map(|(f, c, _)| Some((*f, *c as u32, Some(Content::rewritten(new(*f, *c as u32)?)), None))).collect();
            if !v.is_empty() {
                all.push((i, v));
            }
        }
        let Some((i, p)) = all.first().map(|x| (x.0, (x.1[0].0, x.1[0].1))) else { return Ok(()) };
        self.moving = true;
        let r = self.change_unrecorded(l, all);
        self.moving = false;
        self.record_cells(r?, (i, Range::single(p.0, p.1)));
        Ok(())
    }
    /// Sheets have come, gone or changed places: what sums from one to another changes, and what finds them by their name.
    pub(crate) fn recompute_spans(&mut self, l: &mut Workbook) {
        let mut what: Vec<Pos> = vec![];
        let of_sheets = |t: &str| has_span(t) || ["INDIRECT(", "SHEET(", "SHEETS("].iter().any(|w| t.contains(w));
        let names = crate::structure::names_that(l, &of_sheets);
        for (i, h) in l.sheets.iter().enumerate() {
            what.extend(h.formulas.iter().filter(|(f, c, _)| h.formula(*f, *c as u32).is_some_and(|t| of_sheets(&t) || crate::structure::uses(&t, &names))).map(|(f, c, _)| (i, *f, *c as u32)));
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
    use crate::functions;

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
    /// What wants one table is an error, as in LibreOffice, and not a formula without a result.
    #[test]
    fn functions_of_one_table() {
        let (mut l, mut e) = year();
        for (f, r) in [
            ("SUMAPRODUCTO(Jan:Mar!A1:A2)", "#¡VALOR!"),
            ("SUMAPRODUCTO(Jan:Mar!A1:A2;Jan:Mar!B1:B2)", "#¡VALOR!"),
            ("SUMAPRODUCTO(Jan:Mar!A1:A2*2)", "#¡VALOR!"),
            ("1+COINCIDIR(10;Jan:Mar!A1:A2;0)", "#¡VALOR!"),
            ("BUSCARV(10;Jan:Mar!A1:B2;2;0)", "#¡VALOR!"),
            ("CONTAR.SI(Jan:Mar!A1:A2;10)", "#¡VALOR!"),
            ("SUMAR.SI(Jan:Mar!A1:A2;10)", "#¡VALOR!"),
            ("INDICE(Jan:Mar!A1:B2;1;1)", "#¡REF!"),
            ("SUMA(INDICE(Jan:Mar!A1:B2;1;1))", "#¡REF!"),
            ("SI.ERROR(INDICE(Jan:Mar!A1:B2;1;1);7)", "7"),
        ] {
            write(&mut l, &mut e, 3, "C1", &format!("={f}"));
            assert_eq!(see(&l, 3, "C1"), r, "{f}");
        }
        // With a sheet that is not there it is not known, and what the file says stays.
        write(&mut l, &mut e, 3, "C1", "=SUMAPRODUCTO(Jan:Dec!A1:A2)");
        assert!(l.sheets[3].no_value.contains(&(0, 2)));
    }
    /// A sheet named by INDIRECT is no longer there with another name, and it is once it has that one.
    #[test]
    fn a_name_made_up_by_a_formula() {
        let (mut l, mut e) = year();
        write(&mut l, &mut e, 3, "C1", "Jan");
        write(&mut l, &mut e, 3, "D1", "=INDIRECTO(C1&\"!A1\")*2");
        let was = see(&l, 3, "D1");
        assert_ne!(was, "#¡REF!");
        e.rename(&mut l, 0, "Jan 26").unwrap();
        assert_eq!(see(&l, 3, "D1"), "#¡REF!");
        e.rename(&mut l, 0, "Jan").unwrap();
        assert_eq!(see(&l, 3, "D1"), was);
        e.undo(&mut l, false);
        assert_eq!(see(&l, 3, "D1"), "#¡REF!");
    }
    /// The tables of the months one under another, as in Excel, and they follow what changes in any.
    #[test]
    fn stacked_sheets() {
        let (mut l, mut e) = year();
        for (f, r) in [
            ("FILAS(APILARV(Jan:Mar!A1:B2))", "6"),
            ("COLUMNAS(APILARH(Jan:Mar!A1:B2))", "6"),
            ("FILAS(ENCOL(Jan:Mar!A1:B2))", "12"),
            ("SUMA(APILARV(Jan:Mar!A1:A2))-SUMA(Jan:Mar!A1:A2)", "0"),
            ("INDICE(APILARV(Jan:Mar!A1:B2);5;1)-Mar!A1", "0"),
            ("INDICE(ENCOL(Jan:Mar!A1:B2;0;VERDADERO);9)-Mar!A1", "0"),
        ] {
            write(&mut l, &mut e, 3, "C1", &format!("={f}"));
            assert_eq!(see(&l, 3, "C1"), r, "{f}");
        }
        write(&mut l, &mut e, 3, "F1", "=APILARV(Jan:Mar!A1:A2)");
        write(&mut l, &mut e, 2, "A1", "4321");
        assert_eq!(see(&l, 3, "F5"), "4321");
    }
    /// What comes or goes in all of them takes along what adds them up.
    #[test]
    fn rows_of_all_of_them() {
        use crate::edit::Axis2;
        let (mut l, mut e) = year();
        write(&mut l, &mut e, 3, "A1", "=SUMA(Jan:Mar!A1)+Jan!A1");
        write(&mut l, &mut e, 3, "A2", "=SUMA(Jan:Mar!$A$1:B1)");
        write(&mut l, &mut e, 3, "A3", "=SUMA(Jan:'Feb 1'!B1)");
        let all = |l: &Workbook| ["A1", "A2", "A3"].map(|a| { let p = crate::cell_ref(a).unwrap(); (l.sheets[3].formula(p.0, p.1).unwrap().to_string(), see(l, 3, a)) });
        let before = all(&l);
        e.on_sheets(&mut l, &[1, 0, 2], &|e, l, i| e.insert_formatted(l, i, Axis2::Rows, 0, 2)).unwrap();
        let shifted = [("SUM('Jan:Mar'!A3)+Jan!A3", "70"), ("SUM('Jan:Mar'!$A$3:B3)", "123"), ("SUM('Jan:Feb 1'!B3)", "3")];
        let same = |l: &Workbook, w: &[(&str, &str); 3]| all(l).iter().zip(w).for_each(|(a, b)| assert_eq!((a.0.replace('\'', ""), a.1.as_str()), (b.0.replace('\'', ""), b.1)));
        same(&l, &shifted);
        e.undo(&mut l, false);
        assert_eq!(all(&l), before);
        e.undo(&mut l, true);
        same(&l, &shifted);
        let b = e.bytes(&l).unwrap();
        same(&Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap(), &shifted);
        // With two of the three, only what reads those two.
        e.on_sheets(&mut l, &[0, 1], &|e, l, i| e.remove_rows(l, i, 0, 1)).unwrap();
        assert_eq!(all(&l).map(|x| x.1), ["40".to_string(), "90".into(), "3".into()]);
        e.undo(&mut l, false);
        // Cells, and the row itself.
        e.on_sheets(&mut l, &[0, 1, 2], &|e, l, i| e.insert_cells(l, i, Range { f0: 2, f1: 2, c0: 0, c1: 1 }, Axis2::Columns)).unwrap();
        assert_eq!(all(&l)[1].0.replace('\'', ""), "SUM(Jan:Mar!$C$3:D3)");
        e.on_sheets(&mut l, &[0, 1, 2], &|e, l, i| e.remove_rows(l, i, 2, 1)).unwrap();
        assert!(all(&l).iter().all(|x| x.0.contains("#REF!")), "{:?}", all(&l));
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
    /// The value that the file keeps, with nothing computed again.
    fn kept(l: &Workbook, e: &mut Editor, i: usize, a: &str) -> String {
        let b = e.bytes(l).unwrap();
        let l = Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
        see(&l, i, a)
    }
    #[test]
    fn removing_a_sheet_in_the_middle() {
        let (mut l, mut e) = year();
        write(&mut l, &mut e, 3, "A1", "=SUMA(Jan:Mar!A1)");
        write(&mut l, &mut e, 3, "A2", "=A1+1");
        e.remove_sheet(&mut l, 1).unwrap();
        assert_eq!((see(&l, 2, "A1"), see(&l, 2, "A2"), kept(&l, &mut e, 2, "A1")), ("40".into(), "41".into(), "40".into()));
        e.undo(&mut l, false);
        assert_eq!((see(&l, 3, "A1"), kept(&l, &mut e, 3, "A2")), ("60".into(), "61".into()));
        e.undo(&mut l, true);
        assert_eq!((see(&l, 2, "A1"), kept(&l, &mut e, 2, "A2")), ("40".into(), "41".into()));
    }
    /// The tabs from right to left, `Year, Mar, Jan, Feb 1`: what is left has to be what was between.
    #[test]
    fn removing_an_end_of_a_span_backwards() {
        for (gone, now) in [("Jan", ("SUM(Mar:Mar!A1)", "30")), ("Mar", ("SUM(Jan:Jan!A1)", "10"))] {
            let (mut l, mut e) = year();
            write(&mut l, &mut e, 3, "A1", "=SUMA(Jan:Mar!A1)");
            e.move_sheet(&mut l, 2, 0).unwrap();
            e.move_sheet(&mut l, 3, 0).unwrap();
            assert_eq!(l.sheets.iter().map(|h| h.name.as_str()).collect::<Vec<_>>(), ["Year", "Mar", "Jan", "Feb 1"]);
            assert_eq!(see(&l, 0, "A1"), "40");
            let i = l.sheet_index(gone).unwrap();
            e.remove_sheet(&mut l, i).unwrap();
            assert_eq!((l.sheets[0].formula(0, 0).unwrap().replace('\'', "").as_str(), see(&l, 0, "A1").as_str()), now, "without {gone}");
        }
    }
    /// Sheets that are called as cells or as numbers are not cells.
    #[test]
    fn sheets_with_the_name_of_a_cell() {
        for names in [["T1", "T2", "T3", "Total"], ["2024", "2025", "2026", "Total"], ["Q1", "Q2", "Q3", "Total"]] {
            let (mut l, mut e) = year();
            for (i, n) in names.into_iter().enumerate() {
                e.rename(&mut l, i, n).unwrap();
            }
            let (a, b) = (names[0], names[2]);
            write(&mut l, &mut e, 0, "A2", "5");
            write(&mut l, &mut e, 3, "A1", &format!("=SUMA({a}:{b}!A1)"));
            assert_eq!(see(&l, 3, "A1"), "60", "{a}");
            assert_eq!(l.sheets[3].formula(0, 0).unwrap(), format!("SUM('{a}:{b}'!A1)"));
            write(&mut l, &mut e, 3, "B1", &format!("={a}!A1+{b}!A1"));
            assert_eq!(see(&l, 3, "B1"), "40");
            let formula = |l: &Workbook, f: u32| l.sheets[3].formula(f, 0).unwrap().to_string();
            e.fill_side(&mut l, 3, Range::read("A1:A2").unwrap(), crate::cells::Side::Down).unwrap();
            assert_eq!((formula(&l, 1), see(&l, 3, "A2")), (format!("SUM('{a}:{b}'!A2)"), "5".into()));
            // Rows that come and go in one of them, or in the one with the total.
            for i in [0, 1, 3] {
                e.insert(&mut l, i, crate::edit::Axis2::Rows, 0, 1).unwrap();
                e.undo(&mut l, false);
                e.insert(&mut l, i, crate::edit::Axis2::Rows, 5, -1).unwrap();
                assert_eq!(formula(&l, 0), format!("SUM('{a}:{b}'!A1)"), "{i}");
                e.undo(&mut l, false);
            }
            // As another program may have written it, without quotes.
            for op in [crate::structure::Op::Shift { axis: crate::edit::Axis2::Rows, en: 0, n: 1 }, crate::structure::Op::Shift { axis: crate::edit::Axis2::Rows, en: 0, n: -1 }] {
                for f in [format!("SUM({a}:{b}!A1)"), format!("SUM('{a}:{b}'!A1)")] {
                    assert_eq!(crate::structure::fix(&f, true, "Total", &op), None, "{f}");
                }
            }
            assert!(functions::shift(&format!("SUM({a}:{b}!A1)"), 1, 0).ends_with("!A2)") && functions::shift(&format!("SUM({a}:{b}!A1)"), 1, 0).contains(&format!("{a}:{b}")));
        }
    }
    /// 8 KB of formula can name a thousand times two hundred sheets, and a file repeats it for free.
    #[test]
    fn many_spans_do_not_take_the_memory() {
        let mut l = Workbook::default();
        for i in 0..255 {
            l.sheets.push(std::sync::Arc::new(crate::Sheet { name: format!("S{i}"), loaded: true, ..Default::default() }));
        }
        let f = format!("SUM({})", vec!["S0:S254!A1"; 200].join(","));
        let f = vec![f; 3].join("+");
        let t = testdir::CpuTimer::start();
        let v: Vec<_> = (0..30).map(|_| crate::parse::compile(&f).unwrap()).collect();
        assert!(t.elapsed().as_secs_f64() < 5., "{:?}", t.elapsed());
        let h = std::sync::Arc::make_mut(&mut l.sheets[0]);
        h.formulas = (0..100).map(|i| (i, 5, crate::Formula::Own(f.as_str().into()))).collect();
        assert!(Graph::new(&l).weight() < 1_000_000, "{}", Graph::new(&l).weight());
        assert!(v.iter().map(leaves).sum::<usize>() < 30 * 3 * 200 * 5, "{}", leaves(&v[0]));
    }
    /// The same in a file: 4 KB of XML that ask for 200 million cells.
    #[test]
    fn a_file_with_many_spans_opens() {
        let formula = vec![format!("SUM({})", vec!["S0:S254!B1"; 200].join(",")); 3].join("+");
        let mut q = ooxml::Package::from_bytes(crate::blank::template("S0").write().unwrap()).unwrap();
        let main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
        let rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let (mut sheets, mut rels) = (String::new(), String::new());
        for i in 0..255 {
            sheets += &format!("<sheet name=\"S{i}\" sheetId=\"{}\" r:id=\"rId{i}\"/>", i + 1);
            rels += &format!("<Relationship Id=\"rId{i}\" Type=\"{rel}/worksheet\" Target=\"worksheets/s{i}.xml\"/>");
            let rows: String = if i > 0 {
                "<row r=\"1\"><c r=\"B1\"><v>1</v></c></row>".into()
            } else {
                (1..=1000).map(|f| format!("<row r=\"{f}\"><c r=\"A{f}\"><f t=\"shared\" si=\"0\"{}</c></row>", if f == 1 { format!(" ref=\"A1:A1000\">{formula}</f>") } else { "/>".into() })).collect()
            };
            q.set(&format!("xl/worksheets/s{i}.xml"), format!("<worksheet xmlns=\"{main}\"><sheetData>{rows}</sheetData></worksheet>").into_bytes());
        }
        q.set("xl/workbook.xml", format!("<workbook xmlns=\"{main}\" xmlns:r=\"{rel}\"><sheets>{sheets}</sheets></workbook>").into_bytes());
        q.set("xl/_rels/workbook.xml.rels", format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{rels}</Relationships>").into_bytes());
        let b = q.write().unwrap();
        let t = testdir::CpuTimer::start();
        let l = Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
        assert_eq!((l.sheets.len(), see(&l, 0, "A1")), (255, (600 * 254).to_string()));
        assert_eq!(l.sheets[0].formulas.len(), 1000);
        assert!(t.elapsed().as_secs_f64() < 60., "{:?}", t.elapsed());
    }
    fn leaves(e: &crate::parse::Expr) -> usize {
        use crate::parse::Expr::*;
        1 + match e {
            Neg(a) | Pct(a) => leaves(a),
            Bin(_, a, b) => leaves(a) + leaves(b),
            F(_, v) => v.iter().map(leaves).sum(),
            _ => 0,
        }
    }
    #[test]
    fn a_name_of_several_sheets() {
        let (mut l, mut e) = year();
        e.define_name(&mut l, None, "Total", None, "Jan:Mar!$A$1").unwrap();
        write(&mut l, &mut e, 3, "A1", "=SUMA(Total)");
        assert_eq!(see(&l, 3, "A1"), "60");
        write(&mut l, &mut e, 1, "A1", "100");
        assert_eq!(see(&l, 3, "A1"), "140");
    }
    #[test]
    fn what_is_not_several_sheets() {
        for f in ["Hoja1!A1:B2", "A1:B2", "SUM(Hoja1!A1:Hoja1!B2)", "'[otro.xlsx]Hoja1'!A1:B2", "\"a:b!\"&C1", "A1:INDEX(Hoja1!A1:A9,2)", ":!A1", "Jan:", "Jan:!A1"] {
            assert!(!has_span(f), "{f}");
        }
        assert!(has_span("Jan:Dec!A1") && has_span("1+SUM('Jan 1:Dec'!A1:B2)"));
    }
}
