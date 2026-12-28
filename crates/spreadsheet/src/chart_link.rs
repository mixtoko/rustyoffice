//! Charts of other documents that are linked to this workbook: what they show, read from its cells.
use crate::{chart_visible, most_cells, Range, Workbook};
use ooxml::chart::{link, Chart};
use std::cell::Cell;

/// Cells that a chart may read, each as many times as it is read: one of a document could ask for the same ones
/// thousands of times. A long text counts as one more for every `LETTERS` bytes.
const MOST: u64 = 500_000;
/// The same for all the charts that are brought at once.
pub const MOST_IN_ALL: u64 = 2_000_000;
pub(crate) const LETTERS: u64 = 32;

/// What can still be read. Past it nothing else is.
pub(crate) struct Room {
    left: Cell<u64>,
    over: Cell<bool>,
}
impl Room {
    fn new(left: u64) -> Room {
        Room { left: Cell::new(left), over: Cell::new(false) }
    }
    pub(crate) fn endless() -> Room {
        Room::new(u64::MAX)
    }
    pub(crate) fn take(&self, n: u64) -> bool {
        match self.left.get().checked_sub(n).filter(|_| !self.over.get()) {
            Some(left) => self.left.set(left),
            None => self.over.set(true),
        }
        !self.over.get()
    }
}

/// Why a linked chart stays as it was.
#[derive(Debug, PartialEq)]
pub enum Unlinked {
    /// That sheet is no longer there.
    Sheet(String),
    /// Nothing of it says cells that are there.
    Nothing,
    TooMuch,
    /// It is not for this chart, but for those read before it.
    Full,
}

impl Workbook {
    /// The chart with what its cells say now, to have it in another document: without what is in hidden rows, but
    /// with each point where it was, as it is read again and again. `sheet` is where those that name none are.
    pub fn chart_for_link(&self, g: &Chart, sheet: usize) -> Chart {
        self.chart_within(g, sheet, &Room::endless())
    }
    fn chart_within(&self, g: &Chart, sheet: usize, room: &Room) -> Chart {
        let mut g = self.refreshed_within(g, sheet, room);
        if room.over.get() {
            return g;
        }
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
    /// What is read is taken from `left`, that is for all the charts, also if it comes to nothing.
    pub fn linked_chart(&self, g: &Chart, left: &mut u64) -> Result<Chart, Unlinked> {
        if self.sheets.is_empty() {
            return Err(Unlinked::Nothing);
        }
        let mut here = g.clone();
        link::make_local(&mut here);
        let (most, mut refs) = (most_cells(g), 0);
        for r in link::refs_mut(&mut here) {
            let Some(range) = Range::read(r) else { continue };
            self.sheet_of(r, 0).map_err(Unlinked::Sheet)?;
            if range.cells() > most {
                return Err(Unlinked::TooMuch);
            }
            refs += 1;
        }
        if refs == 0 {
            return Err(Unlinked::Nothing);
        }
        // Its sheet is looked for among all of them.
        *left = left.saturating_sub(refs * (1 + self.sheets.len() as u64 / 64));
        if *left == 0 {
            return Err(Unlinked::Full);
        }
        let given = MOST.min(*left);
        let room = Room::new(given);
        let mut new = self.chart_within(&here, 0, &room);
        if room.over.get() {
            *left -= given;
            return Err(if given == MOST { Unlinked::TooMuch } else { Unlinked::Full });
        }
        *left -= given - room.left.get();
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
        assert_eq!(read(&l, &g).unwrap(), g);
        e.write(&mut l, 0, vec![(1, 1, "30".into()), (0, 1, "Sur".into())]).unwrap();
        let n = read(&l, &g).unwrap();
        let s = n.series().next().unwrap();
        assert_eq!((s.name.as_str(), &s.values[..], &s.refs), ("Sur", &[Some(30.), Some(5.), Some(7.)][..], &g.series().next().unwrap().refs));
        // A hidden row is not shown, however many times it is read, and it comes back.
        e.show_rows(&mut l, 0, true, &[(1, 1)], false).unwrap();
        let mut h = read(&l, &n).unwrap();
        for _ in 0..3 {
            assert_eq!(h.series().next().unwrap().values, [Some(5.), Some(7.)]);
            h = read(&l, &h).unwrap();
        }
        e.show_rows(&mut l, 0, true, &[(1, 1)], true).unwrap();
        assert_eq!(read(&l, &h).unwrap(), n);
        // Another sheet.
        let mut other = g.clone();
        link::refs_mut(&mut other).for_each(|r| *r = r.replace("Hoja 1", "Otra"));
        assert_eq!(read(&l, &other), Err(Unlinked::Sheet("Otra".into())));
        for bad in ["#REF!", "Hoja", "(A!A1,B!B1)", ""] {
            link::refs_mut(&mut other).for_each(|r| *r = bad.into());
            assert_eq!(read(&l, &other), Err(Unlinked::Nothing), "{bad}");
        }
        let mut huge = g.clone();
        link::refs_mut(&mut huge).for_each(|r| *r = "'[a]Hoja 1'!$A$1:$XFD$1048576".into());
        assert_eq!(read(&l, &huge), Err(Unlinked::TooMuch));
    }
    fn read(l: &Workbook, g: &Chart) -> Result<Chart, Unlinked> {
        l.linked_chart(g, &mut MOST_IN_ALL.clone())
    }
    /// The chart with `n` series that are all as its first one.
    fn with_series(g: &Chart, n: usize, f: impl Fn(&mut ooxml::chart::Series)) -> Chart {
        let mut g = g.clone();
        let mut s = g.groups[0].series[0].clone();
        f(&mut s);
        (g.groups[0].series, g.title_ref) = (vec![s; n], None);
        g
    }
    #[test]
    fn what_is_read_is_what_is_counted() {
        let (_, l, g) = book();
        // Whether or not they say a sheet: 20 000 cells each time.
        for r in ["$A$1:$A$20000", "'[a.xlsx]Hoja 1'!$A$1:$A$20000"] {
            let many = |n| with_series(&g, n, |s| s.refs = [None, None, Some(r.into())]);
            let mut left = MOST_IN_ALL;
            assert!(l.linked_chart(&many(24), &mut left).is_ok());
            assert_eq!(MOST_IN_ALL - left, 24 * 20_001, "{r}");
            assert_eq!(l.linked_chart(&many(5000), &mut left), Err(Unlinked::TooMuch));
            // What it took is for all, and what does not fit any more says so.
            assert_eq!(MOST_IN_ALL - left, 24 * 20_001 + 5000 + MOST);
            let mut left = 30_000;
            assert_eq!(l.linked_chart(&many(2), &mut left), Err(Unlinked::Full));
            assert_eq!((left, l.linked_chart(&g, &mut left)), (0, Err(Unlinked::Full)));
        }
        let cost = |g: &Chart| {
            let mut left = MOST_IN_ALL;
            l.linked_chart(g, &mut left).unwrap();
            MOST_IN_ALL - left
        };
        // The categories that are also numbers are read twice, and those of several levels, each column.
        let r = |c: &str| Some(format!("$A$2:${c}$1001"));
        let one = |c: &'static str| with_series(&g, 1, move |s| s.refs = [None, r(c), Some("$F$2:$F$1001".into())]);
        let mut xy = one("A");
        let plain = cost(&one("A"));
        xy.groups[0].kind = ooxml::chart::Kind::Dispersion;
        assert_eq!((plain, cost(&xy)), (3002, 3002));
        assert_eq!(cost(&one("C")), 2 + 4000);
        // Seen more times than that, only the last levels.
        assert_eq!(cost(&with_series(&g, 1, |s| s.refs = [None, r("J"), Some("$F$2:$F$1001".into())])), 2 + 7000);
        // One reference with more than are read of one is not half brought.
        for r in ["$A$1:$A$20001", "'Hoja 1'!$A$1:$A$20001"] {
            assert_eq!(read(&l, &with_series(&g, 1, |s| s.refs[1] = Some(r.into()))), Err(Unlinked::TooMuch));
        }
    }
    #[test]
    fn long_texts_count_too() {
        let (mut e, mut l, g) = book();
        e.write(&mut l, 0, vec![(1, 0, "x".repeat(32_000))]).unwrap();
        let many = |n| with_series(&g, n, |s| s.refs = [Some("$A$2".into()), Some("$A$2:$A$4".into()), None]);
        let mut left = MOST_IN_ALL;
        assert!(l.linked_chart(&many(100), &mut left).is_ok());
        assert!((200_000..210_000).contains(&(MOST_IN_ALL - left)), "{left}");
        assert_eq!(read(&l, &many(300)), Err(Unlinked::TooMuch));
    }
    /// Reading the cells and looking whether they are there take the same sheet.
    #[test]
    fn a_lost_sheet_is_the_same_in_both() {
        let (_, l, g) = book();
        for (r, lost) in [("Otra!$A$1", Some("Otra")), ("'Hoja 1!'!$A$1", Some("Hoja 1!")), ("'HOJA 1'!$A$1", None), ("$A$1", None)] {
            let g = with_series(&g, 1, |s| s.refs = [None, None, Some(r.into())]);
            assert_eq!(read(&l, &g).err(), lost.map(|n| Unlinked::Sheet(n.into())), "{r}");
            assert_eq!(l.refreshed_chart(&g, 0).series().next().unwrap().values.len(), if lost.is_some() { 3 } else { 1 }, "{r}");
        }
    }
}
