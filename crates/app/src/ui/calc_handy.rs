//! Orders of RustyCalc over what is under the mouse: the rows like this cell, objects to another sheet,
//! cells pasted as a picture, and the row and the column of the active cell marked on screen.
use super::calc_more::{order, More};
use super::*;
use ::spreadsheet::handy::Alike;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in super::super) enum Handy {
    FilterMenu,
    Filter(Alike),
    /// The sheets where the chosen objects can go, and one of them; `None`, a new one.
    SheetsMenu,
    ToSheet(Option<u16>),
    PastePicture,
    /// Marks the row and the column of the active cell.
    Cross,
    /// Take away the rows with nothing in them, or the spaces that are too many in the texts.
    EmptyRows,
    Trim,
}
pub(super) const fn handy(h: Handy) -> Action {
    order(More::Handy(h))
}
const LIKE: [(&str, Alike); 3] = [("Por el valor de la celda", Alike::Value), ("Por el color de la celda", Alike::Background), ("Por el color de la letra", Alike::Letters)];
const EVERYTHING: ::spreadsheet::Range = ::spreadsheet::Range { f0: 0, c0: 0, f1: ::spreadsheet::MAX_ROWS - 1, c1: ::spreadsheet::MAX_COLS - 1 };
/// In the list, at most.
const MOST_SHEETS: usize = 200;

impl App {
    /// After «Filtrar» in the menu of the cells.
    pub(super) fn filter_like_entry() -> bar::Choice {
        op(format!("{} ▸", crate::lang::tr("Filtrar por esta celda")), "", handy(Handy::FilterMenu))
    }
    /// For the menu of the objects.
    pub(super) fn to_sheet_entry() -> bar::Choice {
        op(format!("{} ▸", crate::lang::tr("Mover a otra hoja")), "", handy(Handy::SheetsMenu))
    }
    /// In what is selected or, with only a cell, in all the sheet.
    fn tidy_cells(&mut self, rows: bool) {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let Some((i, ..)) = self.active() else { return };
        let mut v = self.ranges();
        if let [r] = v[..] {
            if (r.f0, r.c0) == (r.f1, r.c1) {
                v = vec![EVERYTHING];
            }
        }
        if !rows {
            let cells = self.cells_in(&v);
            self.edit_texts_apart(cells, move |e, l| e.trim_texts(l, i, &v), |app, n| match n {
                0 => app.notify("No hay espacios que quitar"),
                n => app.notify(trf!("Celdas con espacios de más arregladas: {}", n)),
            });
            return;
        }
        let whole: Vec<_> = v.iter().map(|r| ::spreadsheet::Range { c0: 0, c1: EVERYTHING.c1, ..*r }).collect();
        let cells = self.cells_in(&whole);
        self.edit_apart(cells, move |e, l| e.remove_empty_rows(l, i, &v), |app, n| {
            let mut s = if n.gone > 0 { trf!("Filas vacías eliminadas: {}", n.gone) } else { crate::lang::tr("No hay filas vacías que quitar").to_string() };
            if n.kept > 0 {
                s = format!("{s}. {}", trf!("Se quedan las que tienen encima una imagen, un comentario o celdas combinadas: {}", n.kept));
            }
            app.notify(s);
        });
    }
    pub(super) fn handy(&mut self, h: Handy) {
        let (x, y) = self.menu_pos;
        match h {
            Handy::Cross => {
                if let Some(v) = self.sheet_view() {
                    v.cross = !v.cross;
                }
            }
            Handy::EmptyRows | Handy::Trim => self.tidy_cells(h == Handy::EmptyRows),
            Handy::FilterMenu => self.open_menu(x, y, LIKE.map(|(s, a)| op(s, "", handy(Handy::Filter(a)))).into()),
            Handy::Filter(a) => {
                if !self.can_edit() || !self.confirm_cell(0, 0) {
                    return;
                }
                let Some((i, _, at)) = self.active() else { return };
                let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return };
                let had = h.filter.is_some();
                let list = sheet::whole_block(&h, at.0, at.1);
                self.edit(|e, v| e.filter_like(&mut v.workbook, i, at, a, list));
                if let Some(r) = self.sheet_view().and_then(|v| v.sheet()?.filter.as_ref().map(|g| g.range)).filter(|_| !had) {
                    self.grow_titles(i, r);
                }
            }
            Handy::SheetsMenu => {
                let Some(v) = self.sheet_view() else { return };
                if v.picks().is_empty() {
                    return self.notify("Elige antes un objeto");
                }
                let here = v.idx;
                let mut o: Vec<bar::Choice> = v.workbook.sheets.iter().enumerate().filter(|(i, h)| *i != here && !h.hidden).take(MOST_SHEETS).map(|(i, h)| op(h.name.clone(), "", handy(Handy::ToSheet(Some(i as u16))))).collect();
                if !o.is_empty() {
                    o.push(rule());
                }
                o.push(op("Hoja nueva", "", handy(Handy::ToSheet(None))));
                self.open_menu(x, y, o);
            }
            Handy::ToSheet(to) => {
                if self.chosen_pivot_chart().is_some() {
                    return self.notify("Un gráfico dinámico no puede ir a otra hoja");
                }
                let Some(v) = self.sheet_view() else { return };
                let (i, items) = (v.idx, v.picks());
                if items.is_empty() {
                    return;
                }
                let Some((j, new)) = self.edit(|e, v| e.move_items_to(&mut v.workbook, i, &items, to.map(|j| j as usize))) else { return };
                if let Some(v) = self.sheet_view() {
                    v.go_to_sheet(j);
                    v.pick(new);
                }
            }
            Handy::PastePicture => {
                let id = self.tabs.get(self.current).map(|t| t.id);
                let Some((of, r)) = self.internal.as_ref().filter(|c| Some(c.0) == id && !c.1.cut).map(|c| (c.2, c.1.mark)) else {
                    return self.notify("Copia antes unas celdas de este libro");
                };
                let Some((i, to, _)) = self.active() else { return };
                if let Some(k) = self.edit(|e, v| e.insert_cells_picture(&mut v.workbook, i, (to.f0, to.c0), (of, r))) {
                    self.choose_picture(k);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;
    use ::spreadsheet::{Content, Range};

    fn book(rows: &[[&str; 2]]) -> Bench {
        let mut b = Bench::new();
        b.app.new_workbook();
        b.wait();
        let v: Vec<_> = rows.iter().enumerate().flat_map(|(f, r)| r.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect();
        b.app.edit(|e, l| e.write(&mut l.workbook, 0, v)).unwrap();
        b.paint();
        b
    }
    fn view(b: &mut Bench) -> &mut SheetView {
        b.app.sheet_view().unwrap()
    }
    const FRUIT: [[&str; 2]; 4] = [["fruta", "kilos"], ["pera", "1"], ["uva", "2"], ["pera", "3"]];

    #[test]
    fn rows_like_the_cell_of_the_mouse() {
        let mut b = book(&FRUIT);
        view(&mut b).choose_pasted(Range::single(1, 0));
        let c = view(&mut b).bbox(Range::single(1, 0));
        b.app.right_click(c[0] + 5., c[1] + 5.);
        let has = |b: &Bench, a: Action| matches!(&b.app.menu.as_ref().unwrap().what, bar::List::Options(v) if v.iter().any(|o| o.order == Some(a)));
        assert!(has(&b, handy(Handy::FilterMenu)));
        b.app.make(handy(Handy::FilterMenu));
        assert!(has(&b, handy(Handy::Filter(Alike::Value))));
        b.app.menu = None;
        b.app.make(handy(Handy::Filter(Alike::Value)));
        let h = view(&mut b).sheet().unwrap();
        assert_eq!((1..4).filter(|f| h.filtered(*f)).collect::<Vec<_>>(), [2]);
        b.app.make(Action::Undo);
        assert!(view(&mut b).sheet().unwrap().filter.is_none());
    }
    #[test]
    fn a_list_from_elsewhere_made_ready() {
        let mut b = book(&[["fruta", "kilos"], ["", ""], ["'pera ", "1"], ["", ""], ["' uva", "2"]]);
        let texts = |b: &mut Bench| {
            let l = &view(b).workbook;
            (0..l.sheets[0].used.0).map(|f| l.visible(&l.sheets[0], f, 0)).collect::<Vec<_>>()
        };
        // Only what is selected, if there is more than a cell.
        view(&mut b).choose_pasted(Range { f0: 3, c0: 0, f1: 4, c1: 0 });
        b.app.make(handy(Handy::EmptyRows));
        assert_eq!(texts(&mut b), ["fruta", "", "pera ", " uva"]);
        view(&mut b).choose_pasted(Range::single(0, 0));
        b.app.make(handy(Handy::EmptyRows));
        b.app.make(handy(Handy::Trim));
        assert_eq!(texts(&mut b), ["fruta", "pera", "uva"]);
        b.app.make(Action::Undo);
        b.app.make(Action::Undo);
        assert_eq!(texts(&mut b), ["fruta", "", "pera ", " uva"]);
    }
    #[test]
    fn a_chart_to_a_sheet() {
        let mut b = book(&FRUIT);
        view(&mut b).choose_pasted(Range { f0: 0, c0: 0, f1: 3, c1: 1 });
        b.app.make(Action::Chart(0));
        b.paint();
        assert_eq!(view(&mut b).picks().len(), 1);
        b.app.make(handy(Handy::SheetsMenu));
        assert!(b.app.menu.is_some());
        b.app.menu = None;
        b.app.make(handy(Handy::ToSheet(None)));
        b.paint();
        let v = view(&mut b);
        assert_eq!((v.idx, v.workbook.sheets.len(), v.picks().len()), (1, 2, 1));
        assert!(v.workbook.sheets[0].objects.is_empty());
        // And back to the first.
        b.app.make(handy(Handy::ToSheet(Some(0))));
        let v = view(&mut b);
        assert_eq!((v.idx, v.workbook.sheets[0].objects.len(), v.workbook.sheets[1].objects.len()), (0, 1, 0));
    }
    #[test]
    fn cells_as_a_picture() {
        let mut b = book(&FRUIT);
        view(&mut b).choose_pasted(Range { f0: 0, c0: 0, f1: 3, c1: 1 });
        b.app.make(Action::Copy);
        view(&mut b).choose_pasted(Range::single(0, 4));
        crate::sheet_view::cameras::paint_for_others();
        b.app.make(handy(Handy::PastePicture));
        b.paint();
        let v = view(&mut b);
        let h = v.sheet().unwrap();
        let Content::Image(p) = &h.objects[0].content else { panic!() };
        // It does not follow the cells.
        assert!(p.camera.is_none() && p.data.starts_with(b"\x89PNG"));
        assert_eq!(v.picks().len(), 1);
    }
    #[test]
    fn row_and_column_marked() {
        let mut b = book(&FRUIT);
        // A point of its row, far from it, one of its column and one of neither.
        let cell = view(&mut b).bbox(Range::single(3, 1));
        let far = view(&mut b).bbox(Range::single(9, 4));
        let mid = |c: [f32; 4]| ((c[0] + c[2] / 2.) as usize, (c[1] + c[3] / 2.) as usize);
        let (own, other) = (mid(cell), mid(far));
        view(&mut b).choose_pasted(Range::single(3, 1));
        let tinted = |b: &mut Bench| {
            b.paint();
            [(other.0, own.1), (own.0, other.1), other].map(|(x, y)| b.pixel(x, y) & 0xFFFFFF != 0xFFFFFF)
        };
        assert_eq!(tinted(&mut b), [false; 3]);
        b.app.make(handy(Handy::Cross));
        assert_eq!(tinted(&mut b), [true, true, false]);
        b.app.make(handy(Handy::Cross));
        assert_eq!(tinted(&mut b), [false; 3]);
    }
}
