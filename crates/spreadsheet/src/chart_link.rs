//! Charts of other documents that are linked to this workbook: what they show, read from its cells.
use crate::{chart_visible, parse, Range, Workbook};
use ooxml::chart::{link, Chart};

/// Cells that all the references of a chart may add up to: one of a document could ask for the same ones thousands of times.
const MOST: u64 = 500_000;

/// Why a linked chart stays as it was.
#[derive(Debug, PartialEq)]
pub enum Unlinked {
    /// That sheet is no longer there.
    Sheet(String),
    /// Nothing of it says cells that are there.
    Nothing,
    TooMuch,
}

impl Workbook {
    /// The chart with what its cells say now, to have it in another document: without what is in hidden rows, but
    /// with each point where it was, as it is read again and again. `sheet` is where those that name none are.
    pub fn chart_for_link(&self, g: &Chart, sheet: usize) -> Chart {
        let mut g = self.refreshed_chart(g, sheet);
        self.axes_as_cells(&mut g, sheet);
        // What those of Office 2016 say of their points goes by their number.
        if g.modern.is_none() {
            let gone = self.hidden_points(&g, sheet);
            for (s, gone) in g.series_mut().zip(&gone) {
                if let Some(gone) = gone {
                    chart_visible::leave_cells_out(s, gone);
                }
            }
        }
        g
    }
    /// A linked chart of another document with what this workbook says now. Its references stay as they were.
    pub fn linked_chart(&self, g: &Chart) -> Result<Chart, Unlinked> {
        let mut here = g.clone();
        link::make_local(&mut here);
        let (mut cells, mut any) = (0u64, false);
        for r in link::refs_mut(&mut here.clone()) {
            let (Some((n, _)), Some(range)) = (r.rsplit_once('!'), Range::read(r)) else { continue };
            let n = parse::sheet_name(n);
            self.sheet_index(&n).ok_or(Unlinked::Sheet(n))?;
            cells += (range.f1 - range.f0 + 1) as u64 * (range.c1 - range.c0 + 1) as u64;
            any = true;
        }
        if cells > MOST {
            return Err(Unlinked::TooMuch);
        }
        if !any || self.sheets.is_empty() {
            return Err(Unlinked::Nothing);
        }
        let mut new = self.chart_for_link(&here, 0);
        let mut old = g.clone();
        for (r, was) in link::refs_mut(&mut new).zip(link::refs_mut(&mut old)) {
            std::mem::swap(r, was);
        }
        Ok(new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;
    use ooxml::chart::preset;

    fn book() -> (Editor, Workbook, Chart) {
        let mut q = crate::blank::template("Hoja 1");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let t = [["", "Norte"], ["ene", "3"], ["feb", "5"], ["mar", "7"]];
        e.write(&mut l, 0, t.iter().enumerate().flat_map(|(f, r)| r.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
        e.insert_chart(&mut l, 0, Range { f0: 0, c0: 0, f1: 3, c1: 1 }, preset::COLUMNS).unwrap();
        let crate::Content::Chart(g) = &l.sheets[0].objects[0].content else { panic!() };
        let mut g = l.chart_for_link(g, 0);
        link::name_book(&mut g, "Ventas de Ana.xlsx", "Hoja 1");
        (e, l, g)
    }

    #[test]
    fn reads_its_cells_and_says_what_is_missing() {
        let (mut e, mut l, g) = book();
        assert_eq!(g.series().next().unwrap().refs[2].as_deref(), Some("'[Ventas de Ana.xlsx]Hoja 1'!$B$2:$B$4"));
        assert_eq!(l.linked_chart(&g).unwrap(), g);
        e.write(&mut l, 0, vec![(1, 1, "30".into()), (0, 1, "Sur".into())]).unwrap();
        let n = l.linked_chart(&g).unwrap();
        let s = n.series().next().unwrap();
        assert_eq!((s.name.as_str(), &s.values[..], &s.refs), ("Sur", &[Some(30.), Some(5.), Some(7.)][..], &g.series().next().unwrap().refs));
        // A hidden row is not shown, however many times it is read, and it comes back.
        e.show_rows(&mut l, 0, true, &[(1, 1)], false).unwrap();
        let mut h = l.linked_chart(&n).unwrap();
        for _ in 0..3 {
            assert_eq!(h.series().next().unwrap().values, [Some(5.), Some(7.)]);
            h = l.linked_chart(&h).unwrap();
        }
        e.show_rows(&mut l, 0, true, &[(1, 1)], true).unwrap();
        assert_eq!(l.linked_chart(&h).unwrap(), n);
        // Another sheet.
        let mut other = g.clone();
        link::refs_mut(&mut other).for_each(|r| *r = r.replace("Hoja 1", "Otra"));
        assert_eq!(l.linked_chart(&other), Err(Unlinked::Sheet("Otra".into())));
        for bad in ["#REF!", "Hoja", "(A!A1,B!B1)", ""] {
            link::refs_mut(&mut other).for_each(|r| *r = bad.into());
            assert_eq!(l.linked_chart(&other), Err(Unlinked::Nothing), "{bad}");
        }
        let mut huge = g.clone();
        link::refs_mut(&mut huge).for_each(|r| *r = "'[a]Hoja 1'!$A$1:$XFD$1048576".into());
        assert_eq!(l.linked_chart(&huge), Err(Unlinked::TooMuch));
    }
}
