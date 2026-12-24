//! Hands a workbook over to the accessibility check, and puts right what can be.
use crate::edit::{Editor, R};
use crate::stylize::Restyle;
use crate::tables_edit::Settings;
use crate::{Content, Kind, Range, Sheet, Workbook};
pub use ::accessibility::{Problem, MAX_ISSUES};
use ::accessibility::{Checker, Item};
use ooxml::tree::{Elem, Tree};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    Cells(Range),
    /// One of those over the cells.
    Object(usize),
    Table(usize),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub sheet: usize,
    pub what: What,
}
pub type Issue = ::accessibility::Issue<Place>;

/// Cells looked at in each sheet for their colours.
const MAX_CELLS: usize = 500_000;
/// And times that a cell is compared with a range of a table or of a rule.
const MAX_LOOKS: usize = 200_000_000;
const MAX_TEXT: usize = 4_000;

const OBJECTS: [&str; 5] = ["pic", "graphicFrame", "sp", "grpSp", "cxnSp"];
/// The first of the alternatives, where the charts of Office 2016 are.
fn inside(a: &Elem) -> &Elem {
    a.child("AlternateContent").and_then(|x| x.child("Choice")).unwrap_or(a)
}
pub(crate) fn labels(a: &Elem) -> Option<&Elem> {
    let o = inside(a).elems().find(|e| OBJECTS.contains(&e.local()))?;
    o.elems().find(|e| e.local().starts_with("nv"))?.child("cNvPr")
}
fn is_decorative(c: &Elem) -> bool {
    let mut yes = false;
    c.walk(&mut |e| yes |= e.is("decorative") && matches!(e.attr("val").as_deref(), Some("1" | "true")));
    yes
}
fn touches(a: &Range, b: &Range) -> bool {
    a.f0 <= b.f1 && b.f0 <= a.f1 && a.c0 <= b.c1 && b.c0 <= a.c1
}

impl Editor {
    /// What the drawing of a sheet says of each of its objects: its description, or nothing at
    /// all if there is nothing to tell of it.
    fn descriptions(&mut self, h: &Sheet, i: usize) -> Vec<Option<String>> {
        if h.objects.is_empty() {
            return vec![];
        }
        self.package.refresh();
        let tree = self.drawing(i).and_then(|d| Tree::read(&self.package.part(&d).ok()?).ok());
        let anchors: Vec<&Elem> = tree.iter().flat_map(|t| t.root.elems()).collect();
        let one = |o: &crate::Object| {
            match &o.content {
                Content::Image(_) | Content::Chart(_) | Content::Group(_) => {}
                // A shape is its text, and a slicer says what it is.
                _ => return None,
            }
            let c = anchors.get(o.n).and_then(|a| labels(a));
            if c.is_some_and(is_decorative) {
                return None;
            }
            Some(["descr", "title"].iter().find_map(|k| c?.attr(k).filter(|s| !s.trim().is_empty())).unwrap_or_default())
        };
        h.objects.iter().map(one).collect()
    }
    /// Everything found, sheet by sheet; the hidden ones are not looked at.
    pub fn check_accessibility(&mut self, l: &Workbook, title: &str) -> Vec<Issue> {
        let mut c = Checker::default();
        c.document(title, Some("-"));
        for (i, h) in l.sheets.iter().enumerate().filter(|h| !h.1.hidden && h.1.loaded) {
            for (k, alt) in self.descriptions(h, i).into_iter().enumerate() {
                if let Some(alt) = alt {
                    c.add(Item::Object { place: Place { sheet: i, what: What::Object(k) }, alt: &alt });
                }
            }
            for (k, t) in h.tables.iter().enumerate() {
                c.add(Item::Table { place: Place { sheet: i, what: What::Table(k) }, rows: (t.range.f1 - t.range.f0 + 1) as usize, header: t.header, merged: false, text: &t.name });
            }
            for r in &h.merged {
                let text = l.visible(h, r.f0, r.c0);
                c.add(Item::Table { place: Place { sheet: i, what: What::Cells(*r) }, rows: 1, header: true, merged: true, text: &text });
            }
            for k in &h.links {
                // What leads somewhere else of the workbook is not an address.
                if k.target.starts_with('#') {
                    continue;
                }
                let text = l.visible(h, k.range.f0, k.range.c0);
                c.add(Item::Link { place: Place { sheet: i, what: What::Cells(Range::single(k.range.f0, k.range.c0)) }, text: &text, target: &k.target });
            }
            self.contrast(&mut c, l, h, i);
            if c.is_full() {
                break;
            }
        }
        c.finish()
    }
    fn contrast(&self, c: &mut Checker<Place>, l: &Workbook, h: &Sheet, i: usize) {
        // Those with a colour of their own, by style; most cells have none.
        let mut looks: HashMap<u16, Option<(u32, u32, f32, bool)>> = HashMap::new();
        // The colours of a table or of a rule are not in the cell.
        let painted: Vec<Range> = h.tables.iter().filter(|t| t.style.is_some()).map(|t| t.range).chain(h.pivots.iter().copied()).chain(h.conditional.iter().flat_map(|r| r.ranges.iter().copied())).collect();
        let mut looks_done = 0;
        let mut found: Vec<(u16, Range)> = vec![];
        // The last range of each style that can still grow.
        let mut open: HashMap<u16, Vec<usize>> = HashMap::new();
        for (f, x) in h.in_range(Range { f0: 0, c0: 0, f1: crate::MAX_ROWS - 1, c1: crate::MAX_COLS - 1 }).take(MAX_CELLS).filter(|x| x.1.kind != Kind::Blank) {
            let look = *looks.entry(x.style).or_insert_with(|| {
                let e = l.styles.style(x.style);
                let u = l.styles.font(e);
                let (color, background) = (u.color.unwrap_or(0), e.fill.unwrap_or(0xFFFFFF));
                (::accessibility::contrast(color, background) < ::accessibility::needed_contrast(u.size, u.bold)).then_some((color, background, u.size, u.bold))
            });
            if look.is_none() {
                continue;
            }
            let one = Range::single(f, x.col as u32);
            looks_done += painted.len();
            if looks_done > MAX_LOOKS {
                break;
            }
            if painted.iter().any(|r| touches(r, &one)) {
                continue;
            }
            // Beside the one before or, if the row above was the same, below it.
            let v = open.entry(x.style).or_default();
            let last = v.last().copied();
            if let Some(k) = last.filter(|k| found[*k].1.f1 == f && found[*k].1.f0 == f && found[*k].1.c1 + 1 == one.c0) {
                found[k].1.c1 = one.c0;
            } else {
                found.push((x.style, one));
                v.push(found.len() - 1);
            }
        }
        // Rows of the same width, one under another, are one thing.
        let mut whole: Vec<(u16, Range)> = vec![];
        let mut above: HashMap<(u16, u32, u32), usize> = HashMap::new();
        for (e, r) in found {
            match above.get(&(e, r.c0, r.c1)).filter(|k| whole[**k].1.f1 + 1 == r.f0) {
                Some(k) => whole[*k].1.f1 = r.f1,
                None => {
                    above.insert((e, r.c0, r.c1), whole.len());
                    whole.push((e, r));
                }
            }
        }
        for (e, r) in whole {
            let Some((color, background, size, bold)) = looks.get(&e).copied().flatten() else { continue };
            let text = l.visible(h, r.f0, r.c0);
            // Without anything to be read, as a cell that only gives ;;; as its format.
            c.add(Item::Text { place: Place { sheet: i, what: What::Cells(r) }, text: &text, color, background, size, bold });
        }
    }
    /// What an object says to who cannot see it.
    pub fn description(&mut self, l: &Workbook, i: usize, k: usize) -> Option<String> {
        let h = l.sheets.get(i)?.clone();
        let n = h.objects.get(k)?.n;
        self.package.refresh();
        let d = self.drawing(i)?;
        let t = Tree::read(&self.package.part(&d).ok()?).ok()?;
        let text = labels(t.root.elems().nth(n)?)?.attr("descr").unwrap_or_default();
        Some(text)
    }
    pub fn set_description(&mut self, l: &mut Workbook, i: usize, k: usize, text: &str) -> R<()> {
        let text: String = text.trim().chars().filter(|c| !c.is_control() || *c == '\n').take(MAX_TEXT).collect();
        self.touch_object(l, i, k, |t, n, h| {
            let a = t.root.elems_mut().nth(n)?;
            let a = if a.child("AlternateContent").is_some() { a.child_mut("AlternateContent")?.child_mut("Choice")? } else { a };
            let o = a.elems_mut().find(|e| OBJECTS.contains(&e.local()))?;
            let c = o.elems_mut().find(|e| e.local().starts_with("nv"))?.child_mut("cNvPr")?;
            if text.is_empty() { c.remove_attr("descr") } else { c.set_attr("descr", &text) }
            if let Content::Image(p) = &mut h.objects.get_mut(k)?.content {
                p.description = text;
            }
            Some(())
        })
    }
    /// Puts right, in one step, those that need no answer.
    pub fn fix_accessibility(&mut self, l: &mut Workbook, v: &[Issue]) -> R<()> {
        let at = v.iter().find_map(|i| i.place).map_or((0, Range::single(0, 0)), |p| (p.sheet, if let What::Cells(r) = p.what { r } else { Range::single(0, 0) }));
        self.whole(l, at, |e, l| {
            let mut done = false;
            for i in v {
                let Some(p) = i.place.filter(|p| p.sheet < l.sheets.len()) else { continue };
                match (i.problem, p.what) {
                    (Problem::NoHeaderRow, What::Table(k)) => {
                        let Some(t) = l.sheets[p.sheet].tables.get(k) else { continue };
                        let s = Settings { header: true, ..Settings::of(t) };
                        e.set_table(l, p.sheet, k, &s)?;
                    }
                    (Problem::LowContrast { better, .. }, What::Cells(r)) => e.style_many(l, p.sheet, &[r], &|_, _, _| vec![Restyle::Color(Some(better))])?,
                    (Problem::MergedCells, What::Cells(r)) if l.sheets[p.sheet].merged.contains(&r) => e.merge(l, p.sheet, r)?,
                    _ => continue,
                }
                done = true;
            }
            if done { Ok(()) } else { Err("este aviso no se arregla solo".into()) }
        })
    }
}
/// It can be put right without asking anything.
pub fn has_fix(p: Problem) -> bool {
    matches!(p, Problem::NoHeaderRow | Problem::LowContrast { .. } | Problem::MergedCells)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn found_and_put_right() {
        let mut q = ooxml::Package::from_bytes(crate::blank::template("Hoja1").write().unwrap()).unwrap();
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let put = |e: &mut Editor, l: &mut Workbook, f: u32, c: u32, s: &str| e.write(l, 0, vec![(f, c, s.into())]).unwrap();
        for f in 0..3 {
            for c in 0..2 {
                put(&mut e, &mut l, f, c, "claro");
            }
        }
        put(&mut e, &mut l, 0, 4, "1");
        put(&mut e, &mut l, 6, 0, "Unidas");
        e.style_many(&mut l, 0, &[Range::read("A1:B3").unwrap()], &|_, _, _| vec![Restyle::Color(Some(0xDDDDDD))]).unwrap();
        e.merge(&mut l, 0, Range::read("A7:C7").unwrap()).unwrap();
        e.link(&mut l, 0, (9, 0), Some("https://a.es/x".into()), Some("https://a.es/x".into())).unwrap();
        e.link(&mut l, 0, (10, 0), Some("https://a.es/x".into()), Some("La página".into())).unwrap();
        e.insert_chart(&mut l, 0, Range::read("E1:E1").unwrap(), 0).unwrap();
        let v = e.check_accessibility(&l, "");
        let kinds: Vec<_> = v.iter().map(|i| std::mem::discriminant(&i.problem)).collect();
        let low = Problem::LowContrast { color: 0, background: 0, ratio: 0., better: 0 };
        assert_eq!(kinds, [Problem::NoTitle, Problem::NoAltText, Problem::MergedCells, Problem::BareLink, low].map(|p| std::mem::discriminant(&p)), "{v:?}");
        // The six cells are one thing.
        assert_eq!(v[4].place.unwrap().what, What::Cells(Range::read("A1:B3").unwrap()));
        e.set_description(&mut l, 0, 0, "Ventas <por> mes").unwrap();
        assert_eq!(e.description(&l, 0, 0).as_deref(), Some("Ventas <por> mes"));
        e.fix_accessibility(&mut l, &v).unwrap();
        let left = e.check_accessibility(&l, "Libro");
        assert_eq!(left.iter().map(|i| i.problem).collect::<Vec<_>>(), [Problem::BareLink], "{left:?}");
        // One step.
        e.undo(&mut l, false).unwrap();
        assert_eq!(e.check_accessibility(&l, "").len(), v.len() - 1);
        assert!(e.fix_accessibility(&mut l, &left).is_err());
    }
}
