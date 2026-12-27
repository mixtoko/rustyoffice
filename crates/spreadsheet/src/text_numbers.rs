//! Numbers kept as texts, which nothing adds up: which cells have one, and those where the file says that it is
//! meant (`ignoredErrors`).
use crate::dump::{insert, ORDER};
use crate::edit::{Editor, R};
use crate::input::{typed, Class};
use crate::{Cell, Kind, Range, Sheet, Workbook};
use ooxml::tree::Child;
use ooxml::xml::Node;
use std::sync::Arc;

/// Of more pieces than these the rest is warned of again.
const MOST: usize = 1000;
const FLAG: &str = "numberStoredAsText";

fn is_on(v: Option<&str>) -> bool {
    matches!(v, Some("1" | "true"))
}
/// The cells of an `ignoredErrors` where a number as text is meant.
pub(crate) fn read(n: &Node) -> Arc<[Range]> {
    n.all_items("ignoredError").filter(|e| is_on(e.attr(FLAG))).filter_map(|e| e.attr("sqref")).flat_map(Range::list).take(MOST).collect()
}

/// Whether a text is a number and nothing else. Codes with leading zeros and long card or account numbers are not:
/// as numbers they would lose figures. Nor are dates, nor `12E5`.
fn says_number(t: &str) -> bool {
    // A sheet asks it of each text it shows in each frame, and nearly all of them begin with a letter.
    if t.as_bytes().first().is_none_or(|b| b.is_ascii_alphabetic() && !b"EeUu".contains(b)) {
        return false;
    }
    let t = t.trim();
    // Nearly all the others are only figures.
    if t.bytes().all(|b| b.is_ascii_digit()) {
        return matches!(t.len(), 1..=15) && (t.len() == 1 || !t.starts_with('0'));
    }
    let first = |b: &u8| b.is_ascii_digit() || matches!(b, b'-' | b'+' | b'(' | b'$' | b'.' | b',' | b'E' | b'e' | b'U' | b'u' | 0x80..);
    if t.len() > 40 || !t.as_bytes().first().is_some_and(first) {
        return false;
    }
    let digits = t.bytes().filter(|b| b.is_ascii_digit()).count();
    let code = || {
        let whole = t.trim_start_matches(['-', '+']).as_bytes();
        whole.first() == Some(&b'0') && whole.get(1).is_some_and(u8::is_ascii_digit)
    };
    if digits == 0 || digits > 15 || code() {
        return false;
    }
    let letters = t.bytes().any(|b| b.is_ascii_alphabetic());
    typed(t, 0., false).is_some_and(|(_, k)| match k {
        Class::Number | Class::Thousands(_) | Class::Percent(_) => !letters,
        Class::Currency(..) | Class::Code(..) => true,
        _ => false,
    })
}

impl Workbook {
    /// Whether a cell has a number kept as a text without it being meant.
    #[inline]
    pub fn number_as_text(&self, h: &Sheet, f: u32, x: &Cell) -> bool {
        matches!(x.kind, Kind::SharedStr | Kind::Inline) && !x.formula && !self.csv && says_number(self.raw(h, x)) && self.not_meant(h, f, x.col as u32)
    }
    #[cold]
    fn not_meant(&self, h: &Sheet, f: u32, c: u32) -> bool {
        // The titles of a table are always texts, and nobody writes those of a pivot table.
        !h.pivots().iter().chain(h.meant_texts.iter()).any(|r| r.contains(f, c)) && !h.tables.iter().any(|t| t.header && t.range.f0 == f && t.range.contains(f, c))
    }
}

impl Editor {
    /// The numbers as texts of those cells are meant: nothing is said of them any more.
    pub fn keep_text_numbers(&mut self, l: &mut Workbook, i: usize, v: &[Range]) -> R<()> {
        let mut new = vec![];
        for r in crate::areas::disjoint(v) {
            new.extend(l.sheets[i].meant_texts.iter().fold(vec![r], |left, m| left.into_iter().flat_map(|p| crate::areas::subtract(p, *m)).collect()));
            if new.len() + l.sheets[i].meant_texts.len() > MOST {
                return Err("Son demasiados rangos".into());
            }
        }
        let Some(focus) = new.first().copied() else { return Ok(()) };
        self.whole(l, (i, focus), |s, l| {
            s.edit_sheet(l, i, |a, pre| {
                let at = a.root.children.iter().position(|c| matches!(c, Child::E(e) if e.is("ignoredErrors")));
                let mut list = match at.map(|k| a.root.children.remove(k)) {
                    Some(Child::E(e)) => e,
                    _ => a.new(&format!("{pre}ignoredErrors")),
                };
                let text = |v: &[Range]| v.iter().map(|r| r.a1()).collect::<Vec<_>>().join(" ");
                // A cell has only one element: what another says of it goes on there.
                let mut left = new.clone();
                let mut both = vec![];
                for c in &mut list.children {
                    let Child::E(e) = c else { continue };
                    let own = Range::list(&e.attr("sqref").unwrap_or_default());
                    if is_on(e.attr(FLAG).as_deref()) || own.len() > MOST {
                        continue;
                    }
                    let shared: Vec<Range> = own.iter().flat_map(|r| left.iter().filter_map(|n| crate::areas::intersect(*r, *n))).collect();
                    if shared.is_empty() {
                        continue;
                    }
                    let without = |v: Vec<Range>| shared.iter().fold(v, |v, s| v.into_iter().flat_map(|p| crate::areas::subtract(p, *s)).collect());
                    left = without(left);
                    let mut x = e.clone();
                    x.set_attr("sqref", &text(&shared));
                    x.set_attr(FLAG, "1");
                    both.push(Child::E(x));
                    e.set_attr("sqref", &text(&without(own)));
                }
                list.children.retain(|c| !matches!(c, Child::E(e) if e.is("ignoredError") && e.attr("sqref").as_deref() == Some("")));
                if !left.is_empty() {
                    let mut e = a.new(&format!("{pre}ignoredError"));
                    e.set_attr("sqref", &text(&left));
                    e.set_attr(FLAG, "1");
                    both.push(Child::E(e));
                }
                // Before an `extLst`, if there is one.
                let end = list.children.iter().position(|c| matches!(c, Child::E(e) if e.is("extLst"))).unwrap_or(list.children.len());
                list.children.splice(end..end, both);
                insert(&mut a.root, list, ORDER);
            })?;
            let h = Arc::make_mut(&mut l.sheets[i]);
            h.meant_texts = h.meant_texts.iter().copied().chain(new).collect();
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(b: Vec<u8>) -> (Workbook, Editor) {
        let mut q = ooxml::Package::from_bytes(b).unwrap();
        (Workbook::from_package(&mut q, &mut |_| {}).unwrap(), Editor::from_package(q).unwrap())
    }
    fn part(b: &[u8]) -> String {
        String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part("xl/worksheets/sheet1.xml").unwrap()).unwrap()
    }
    fn warned(l: &Workbook) -> Vec<String> {
        let h = &l.sheets[0];
        h.in_range(Range::read("A1:Z99").unwrap()).filter(|(f, x)| l.number_as_text(h, *f, x)).map(|(f, x)| Range::single(f, x.col as u32).a1()).collect()
    }
    fn r(t: &str) -> Vec<Range> {
        Range::list(t)
    }

    #[test]
    fn texts_that_are_numbers() {
        for t in ["12", "-3,5", "1.234,50", " 7 ", "5 %", "20 €", "12,50 EUR", "+4", "(3)"] {
            assert!(says_number(t), "{t}");
        }
        for t in ["", "a", "0012", "00", "1234567890123456", "5/3", "2026-01-02", "10:30", "12E5", "1.2.3", "A1", "12 kg", "912 345 678", "-", "€", "Uno"] {
            assert!(!says_number(t), "{t}");
        }
        assert!(says_number("0") && says_number("0,5"));
    }
    #[test]
    fn those_that_are_meant_are_kept_in_the_file() {
        let (mut l, mut e) = open(crate::blank::template("H").write().unwrap());
        let cells = ["'1", "'2", "'3", "x", "5"].iter().enumerate().map(|(f, t)| (f as u32, 0, t.to_string())).collect();
        e.write(&mut l, 0, cells).unwrap();
        assert_eq!(warned(&l), ["A1", "A2", "A3"]);
        e.keep_text_numbers(&mut l, 0, &r("A2:B2")).unwrap();
        e.keep_text_numbers(&mut l, 0, &r("A2")).unwrap();
        assert_eq!(warned(&l), ["A1", "A3"]);
        let b = e.bytes(&l).unwrap();
        assert!(part(&b).contains("<ignoredErrors><ignoredError sqref=\"A2:B2\" numberStoredAsText=\"1\"/></ignoredErrors>"), "{}", part(&b));
        // With another said of the same cells, and rows above.
        let mut p = ooxml::Package::from_bytes(b).unwrap();
        let x = part(&p.write().unwrap()).replace("<ignoredErrors>", "<ignoredErrors><ignoredError sqref=\"A3:A9\" formula=\"1\"/>");
        p.set("xl/worksheets/sheet1.xml", x.into_bytes());
        let (mut l, mut e) = open(p.write().unwrap());
        assert_eq!(warned(&l), ["A1", "A3"]);
        e.keep_text_numbers(&mut l, 0, &r("A1:A3")).unwrap();
        e.insert(&mut l, 0, crate::edit::Axis2::Rows, 0, 1).unwrap();
        assert_eq!(warned(&l), [""; 0]);
        let b = e.bytes(&l).unwrap();
        for s in ["sqref=\"A5:A10\" formula=\"1\"/>", "sqref=\"A4\" formula=\"1\" numberStoredAsText=\"1\"/>", "sqref=\"A2\" numberStoredAsText=\"1\"/>"] {
            assert!(part(&b).contains(s), "{s} {}", part(&b));
        }
        assert_eq!(warned(&open(b).0), [""; 0]);
        e.undo(&mut l, false).unwrap();
        e.undo(&mut l, false).unwrap();
        assert_eq!(warned(&l), ["A1", "A3"]);
    }
}
