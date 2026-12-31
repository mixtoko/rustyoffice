//! Printing a sheet: fit to pages, rows and columns repeated on every page, manual page breaks.
use ooxml::light_sort::LightSort as _;
use crate::edit::{Editor, R};
use crate::functions::quote_sheet;
use crate::{letters, Workbook, Name, MAX_COLS, MAX_ROWS};
use ooxml::tree::{Tree, Child};
use std::sync::Arc;

/// Excel keeps at most 1026 manual breaks of each kind.
pub const MAX_BREAKS: usize = 1026;
const TITLES: &str = "_xlnm.Print_Titles";

impl Workbook {
    /// Columns repeated on every printed page of sheet `i`.
    pub fn repeated_columns(&self, i: usize) -> Option<(u32, u32)> {
        let n = self.names.iter().find(|x| x.sheet == Some(i) && x.name.eq_ignore_ascii_case(TITLES))?;
        n.formula.split(',').find_map(|p| {
            let (a, b) = p.rsplit('!').next()?.split_once(':')?;
            let c = |x: &str| {
                let x = x.trim().replace('$', "");
                (!x.is_empty() && x.chars().all(|c| c.is_ascii_alphabetic())).then(|| crate::cell_ref(&format!("{x}1")).map(|r| r.1)).flatten()
            };
            Some((c(a)?, c(b)?)).filter(|x| x.0 <= x.1)
        })
    }
}

/// Writes the manual breaks of the model; automatic ones in the file stay.
pub(crate) fn write_breaks(a: &mut Tree, pre: &str, (rows, cols): &(Vec<u32>, Vec<u32>)) {
    for (name, v, max) in [("rowBreaks", rows, MAX_COLS - 1), ("colBreaks", cols, MAX_ROWS - 1)] {
        let mut e = a.root.child(name).cloned().unwrap_or_else(|| a.new(&format!("{pre}{name}")));
        e.children.retain(|h| !matches!(h, Child::E(b) if b.is("brk") && matches!(b.attr("man").as_deref(), Some("1" | "true"))));
        for i in v.iter().take(MAX_BREAKS) {
            let mut b = a.new(&format!("{pre}brk"));
            b.set_attr("id", &i.to_string());
            b.set_attr("max", &max.to_string());
            b.set_attr("man", "1");
            e.children.push(Child::E(b));
        }
        let n = e.elems().filter(|b| b.is("brk")).count();
        a.root.remove(name);
        if n > 0 {
            e.set_attr("count", &n.to_string());
            e.set_attr("manualBreakCount", &v.len().min(MAX_BREAKS).to_string());
            crate::dump::insert(&mut a.root, e, crate::dump::ORDER);
        }
    }
}

/// What a sheet can be printed without: Excel does not have it, and OpenDocument does.
pub const WITHOUT: [&str; 4] = ["zeros", "charts", "images", "drawings"];

impl Workbook {
    /// Takes out of each sheet what it is printed without. The workbook is a copy, to be printed.
    pub fn on_paper(&mut self) {
        for h in self.sheets.iter_mut().filter(|h| h.leaves_out()) {
            Arc::make_mut(h).on_paper();
        }
    }
}
impl crate::Sheet {
    /// Whether something that it has is not printed.
    pub fn leaves_out(&self) -> bool {
        self.print.without != [false; 4] || self.objects.iter().any(|o| o.hidden)
    }
    pub fn on_paper(&mut self) {
        use crate::Content;
        let [zeros, charts, images, drawings] = self.print.without;
        self.zeros &= !zeros;
        self.objects.retain(|o| {
            !(o.hidden || match o.content {
                Content::Chart(_) => charts,
                Content::Image(_) => images,
                _ => drawings,
            })
        });
    }
}

/// How the pages of a sheet look, besides their size.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct PageLook {
    pub gridlines: bool,
    pub headings: bool,
    /// Across and down the page.
    pub centered: (bool, bool),
    /// Pages go to the right first, and then down.
    pub across: bool,
    pub first_page: Option<u32>,
    /// The comments of the cells, after the sheet.
    pub comments: bool,
    /// Those that are always shown, beside their cells. A file says one thing or the other.
    pub notes_in_place: bool,
    pub without: [bool; 4],
}
/// Size and repeated rows and columns, as [`Editor::fit_to_pages`] and [`Editor::print_titles`] take them.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PageSize {
    pub fit: Option<(u32, u32)>,
    pub scale: f32,
    pub rows: Option<(u32, u32)>,
    pub cols: Option<(u32, u32)>,
}

/// The paper and its margins, in points, as [`crate::Print`] has them.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PaperSetup {
    pub paper: (f32, f32),
    pub margin: [f32; 6],
}
/// The sides that a paper may have, in points: what a file can say and be read again.
pub const PAPER_SIDES: std::ops::RangeInclusive<f32> = 28. ..=8_640.;
/// The most that a margin of a sheet measures.
pub const MAX_MARGIN: f32 = 700.;

impl Editor {
    /// [`Editor::set_pages`] and, if it is given, another paper or other margins.
    pub fn set_pages_on(&mut self, l: &mut Workbook, i: usize, size: PageSize, look: PageLook, on: Option<PaperSetup>) -> R<()> {
        // What is as it was may stay, whatever it is.
        let was = l.sheets.get(i).map(|h| PaperSetup { paper: h.print.paper, margin: h.print.margin });
        let on = on.filter(|p| was != Some(*p));
        if let Some(p) = on {
            let (w, h) = p.paper;
            if !PAPER_SIDES.contains(&w) || !PAPER_SIDES.contains(&h) {
                return Err("Ese tamaño de papel no es válido".into());
            }
            let m = p.margin;
            if m.iter().any(|v| !(0. ..=MAX_MARGIN).contains(v)) || m[0] + m[1] > w - 20. || m[2] + m[3] > h - 20. {
                return Err("Los márgenes no dejan sitio para las celdas".into());
            }
        }
        self.whole(l, (i, crate::Range::single(0, 0)), |s, l| {
            s.unrecorded(|s| s.set_pages(l, i, size, look))?;
            if let Some(p) = on {
                let to = &mut Arc::make_mut(&mut l.sheets[i]).print;
                (to.paper, to.margin) = (p.paper, p.margin);
                s.k[i].print = true;
            }
            Ok(())
        })
    }
    /// All that the sheet printing dialog changes, in one step.
    pub fn set_pages(&mut self, l: &mut Workbook, i: usize, size: PageSize, look: PageLook) -> R<()> {
        if look.first_page.is_some_and(|n| (n == 0 || n > 9_999) && l.sheets[i].print.first_page != Some(n)) {
            return Err("El número de la primera página va de 1 a 9999".into());
        }
        self.whole(l, (i, crate::Range::single(0, 0)), |s, l| {
            s.unrecorded(|s| {
                s.fit_to_pages(l, i, size.fit, size.scale)?;
                s.print_titles(l, i, size.rows, size.cols)
            })?;
            let p = &mut Arc::make_mut(&mut l.sheets[i]).print;
            (p.gridlines, p.headings, p.centered, p.across, p.first_page, p.comments, p.notes_in_place, p.without) = (look.gridlines, look.headings, look.centered, look.across, look.first_page, look.comments, look.notes_in_place && !look.comments, look.without);
            s.k[i].print = true;
            Ok(())
        })
    }
    /// Fits the printout in `fit` pages wide and tall (zero is any number), or prints it
    /// at `scale` (1 is actual size).
    pub fn fit_to_pages(&mut self, l: &mut Workbook, i: usize, fit: Option<(u32, u32)>, scale: f32) -> R<()> {
        if fit.is_some_and(|(a, b)| a > 999 || b > 999 || a == 0 && b == 0) {
            return Err("Escribe de 1 a 999 páginas de ancho o de alto".into());
        }
        if fit.is_none() && !(0.1..=4.).contains(&scale) {
            return Err("La escala va del 10 % al 400 %".into());
        }
        self.whole(l, (i, crate::Range::single(0, 0)), |s, l| {
            let p = &mut Arc::make_mut(&mut l.sheets[i]).print;
            (p.fit, p.scale) = (fit, if fit.is_some() { 1. } else { scale });
            s.k[i].print = true;
            Ok(())
        })
    }
    /// Rows and columns printed on every page; `None` is none.
    pub fn print_titles(&mut self, l: &mut Workbook, i: usize, rows: Option<(u32, u32)>, cols: Option<(u32, u32)>) -> R<()> {
        if self.is_csv() {
            return Err("Un CSV no guarda cómo se imprime: guárdalo como Excel".into());
        }
        if rows.is_some_and(|f| f.0 > f.1 || f.1 >= MAX_ROWS) || cols.is_some_and(|c| c.0 > c.1 || c.1 >= MAX_COLS) {
            return Err("Esas filas o columnas no existen".into());
        }
        let h = quote_sheet(&l.sheets[i].name);
        let mut parts = vec![];
        if let Some((a, b)) = cols {
            parts.push(format!("{h}!${}:${}", letters(a), letters(b)));
        }
        if let Some((a, b)) = rows {
            parts.push(format!("{h}!${}:${}", a + 1, b + 1));
        }
        let new = (!parts.is_empty()).then(|| Name { name: TITLES.into(), sheet: Some(i), formula: parts.join(",") });
        let before = l.names.iter().find(|n| n.sheet == Some(i) && n.name.eq_ignore_ascii_case(TITLES)).map(|n| (n.name.clone(), n.sheet));
        if before.is_none() && new.is_none() {
            return Ok(());
        }
        self.whole(l, (i, crate::Range::single(0, 0)), |s, l| s.write_names(l, before.as_ref(), new.as_ref()))
    }
    /// Puts or takes away a manual page break before row (or column) `n`.
    pub fn page_break(&mut self, l: &mut Workbook, i: usize, rows: bool, n: u32, set: bool) -> R<()> {
        if n == 0 || n >= if rows { MAX_ROWS } else { MAX_COLS } {
            return Err("Ahí no puede empezar una página".into());
        }
        let v = if rows { &l.sheets[i].print.breaks.0 } else { &l.sheets[i].print.breaks.1 };
        if v.contains(&n) == set {
            return Ok(());
        }
        if set && v.len() >= MAX_BREAKS {
            return Err("Son demasiados saltos de página".into());
        }
        self.whole(l, (i, crate::Range::single(0, 0)), |s, l| {
            let p = &mut Arc::make_mut(&mut l.sheets[i]).print;
            let v = if rows { &mut p.breaks.0 } else { &mut p.breaks.1 };
            if set {
                v.push(n);
                v.light_sort();
            } else {
                v.retain(|x| *x != n);
            }
            s.k[i].print = true;
            Ok(())
        })
    }
    /// Moves the page break before row (or column) `from` to `to`: it becomes a manual one.
    /// To the start of the sheet, it goes away.
    pub fn move_break(&mut self, l: &mut Workbook, i: usize, rows: bool, from: u32, to: u32) -> R<()> {
        let max = if rows { MAX_ROWS } else { MAX_COLS };
        let old = if rows { &l.sheets[i].print.breaks.0 } else { &l.sheets[i].print.breaks.1 };
        let mut new: Vec<u32> = old.iter().copied().filter(|x| *x != from).chain((to > 0 && to < max).then_some(to)).collect();
        new.light_sort();
        new.dedup();
        if from == to || new == *old {
            return Ok(());
        }
        if new.len() > MAX_BREAKS {
            return Err("Son demasiados saltos de página".into());
        }
        self.whole(l, (i, crate::Range::single(0, 0)), |s, l| {
            let p = &mut Arc::make_mut(&mut l.sheets[i]).print;
            *(if rows { &mut p.breaks.0 } else { &mut p.breaks.1 }) = new;
            s.k[i].print = true;
            Ok(())
        })
    }
    /// Takes every manual page break away.
    pub fn remove_breaks(&mut self, l: &mut Workbook, i: usize) -> R<()> {
        if l.sheets[i].print.breaks == (vec![], vec![]) {
            return Ok(());
        }
        self.whole(l, (i, crate::Range::single(0, 0)), |s, l| {
            Arc::make_mut(&mut l.sheets[i]).print.breaks = (vec![], vec![]);
            s.k[i].print = true;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;

    fn reread(e: &mut Editor, l: &Workbook) -> (Workbook, String) {
        let mut q = ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap();
        let x = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
        (Workbook::from_package(&mut q, &mut |_| {}).unwrap(), x)
    }

    #[test]
    fn fit_titles_and_breaks() {
        let mut q = crate::blank::template("Hoja 1");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.write(&mut l, 0, vec![(0, 0, "x".into())]).unwrap();
        e.fit_to_pages(&mut l, 0, Some((2, 0)), 1.).unwrap();
        e.print_titles(&mut l, 0, Some((0, 1)), Some((0, 0))).unwrap();
        e.page_break(&mut l, 0, true, 20, true).unwrap();
        e.page_break(&mut l, 0, true, 10, true).unwrap();
        e.page_break(&mut l, 0, false, 3, true).unwrap();
        assert!(e.page_break(&mut l, 0, true, 0, true).is_err());
        let (m, x) = reread(&mut e, &l);
        let h = &m.sheets[0];
        assert_eq!(h.print.fit, Some((2, 0)));
        // LibreOffice writes `man="true"`.
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let y = x.replace("man=\"1\"", "man=\"true\"");
        q.set("xl/worksheets/sheet1.xml", y.into_bytes());
        let mut q = ooxml::Package::from_bytes(q.write().unwrap()).unwrap();
        assert_eq!(Workbook::from_package(&mut q, &mut |_| {}).unwrap().sheets[0].print.breaks.0, [10, 20]);
        assert_eq!(h.print.breaks, (vec![10, 20], vec![3]));
        assert_eq!((m.print_area(0).1, m.repeated_columns(0)), (Some((0, 1)), Some((0, 0))));
        assert!(x.contains(r#"<rowBreaks count="2" manualBreakCount="2"><brk id="10" max="16383" man="1"/><brk id="20" max="16383" man="1"/></rowBreaks>"#), "{x}");
        // A scale, no titles, one break less.
        e.fit_to_pages(&mut l, 0, None, 0.8).unwrap();
        e.print_titles(&mut l, 0, None, None).unwrap();
        e.page_break(&mut l, 0, true, 10, false).unwrap();
        e.page_break(&mut l, 0, false, 3, false).unwrap();
        let (m, x) = reread(&mut e, &l);
        let h = &m.sheets[0];
        assert_eq!((h.print.fit, h.print.scale, h.print.breaks.clone()), (None, 0.8, (vec![20], vec![])));
        assert!(m.names.is_empty() && !x.contains("colBreaks"), "{x}");
        assert!(e.fit_to_pages(&mut l, 0, None, 5.).is_err());
        e.undo(&mut l, false).unwrap();
        assert_eq!(l.sheets[0].print.breaks.1, [3]);
    }
}
