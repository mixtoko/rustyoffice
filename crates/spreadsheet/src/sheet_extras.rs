//! Commands on the cells and the sheet that change many things at once: formulas into values, the
//! case of texts, clearing only some of what is in the cells, random numbers, shuffled rows, names
//! taken from the titles, every note, and what the view of a sheet shows.
use crate::edit::{Content, Editor, R};
use crate::eval::{cell_value, Value};
use crate::{letters, Kind, Range, Restyle, Workbook, MAX_COLS, MAX_ROWS};
use std::sync::Arc;

/// What the view of a sheet shows, kept in the file with it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shows {
    Gridlines,
    Headers,
    Zeros,
}

/// What [`Editor::clear`] takes away.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Clear {
    pub texts: bool,
    pub numbers: bool,
    pub dates: bool,
    pub formulas: bool,
    pub notes: bool,
    pub formats: bool,
}
impl Clear {
    pub const ALL: Clear = Clear { texts: true, numbers: true, dates: true, formulas: true, notes: true, formats: true };
    fn contents(self) -> bool {
        self.texts || self.numbers || self.dates || self.formulas
    }
}

/// How the random numbers are spread.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Spread {
    /// Any number between two.
    Uniform(f64, f64),
    /// A whole number between two, both included.
    Whole(f64, f64),
    /// Mean and standard deviation.
    Normal(f64, f64),
}

/// SplitMix64: small, and the same seed gives the same numbers on every system.
pub struct Random(pub u64);
impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// From 0 to 1, without reaching it.
    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    /// Below `n`, which is not zero.
    pub fn below(&mut self, n: usize) -> usize {
        (self.unit() * n as f64) as usize
    }
    fn draw(&mut self, s: Spread) -> f64 {
        match s {
            Spread::Uniform(a, b) => a + (b - a) * self.unit(),
            Spread::Whole(a, b) => (a.ceil() + (self.unit() * (b.floor() - a.ceil() + 1.)).floor()).min(b.floor()),
            Spread::Normal(mean, dev) => mean + dev * (-2. * (1. - self.unit()).ln()).sqrt() * (std::f64::consts::TAU * self.unit()).cos(),
        }
    }
}

const TOO_MANY: &str = "Son demasiadas celdas de una vez";

/// The selected ranges without repeated cells, and the box around them.
fn chosen(v: &[Range]) -> Option<(Vec<Range>, Range)> {
    let v = crate::areas::disjoint(v);
    let first = *v.first()?;
    let all = v.iter().fold(first, |a, b| Range { f0: a.f0.min(b.f0), c0: a.c0.min(b.c0), f1: a.f1.max(b.f1), c1: a.c1.max(b.c1) });
    Some((v, all))
}

impl Editor {
    /// Shows or hides the grid lines, the headers or the zeros of a sheet.
    pub fn show_in_view(&mut self, l: &mut Workbook, i: usize, what: Shows, on: bool) -> R<()> {
        let set = |l: &mut Workbook| {
            let h = Arc::make_mut(&mut l.sheets[i]);
            *match what {
                Shows::Gridlines => &mut h.gridlines,
                Shows::Headers => &mut h.headers,
                Shows::Zeros => &mut h.zeros,
            } = on;
        };
        if self.is_csv() {
            set(l);
            return Ok(());
        }
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            set(l);
            s.k[i].view = true;
            Ok(())
        })
    }

    /// Replaces the formulas of the ranges with what they give. Returns how many there were.
    pub fn formulas_to_values(&mut self, l: &mut Workbook, i: usize, v: &[Range]) -> R<usize> {
        let Some((v, focus)) = chosen(v) else { return Ok(0) };
        let h = &l.sheets[i];
        let mut x = vec![];
        let mut n = 0;
        for (f, k) in v.iter().flat_map(|r| h.in_range(*r)) {
            let c = k.col as u32;
            let covered = h.array(f, c).is_some();
            if !k.formula && !covered {
                continue;
            }
            if h.no_value.contains(&(f, c)) {
                return Err("Hay fórmulas que no se han podido calcular".into());
            }
            n += k.formula as usize;
            x.push((f, c, Some(Content::from_value(cell_value(l, h, f, c))), None));
        }
        if n > 0 {
            self.change(l, i, x, focus)?;
        }
        Ok(n)
    }

    /// Passes the texts typed in the ranges through `f`; formulas and numbers stay.
    pub fn change_texts(&mut self, l: &mut Workbook, i: usize, v: &[Range], change: &dyn Fn(&str) -> String) -> R<()> {
        let Some((v, focus)) = chosen(v) else { return Ok(()) };
        let h = &l.sheets[i];
        let mut x = vec![];
        let mut rich: Vec<(usize, u64, String)> = vec![];
        for (f, k) in v.iter().flat_map(|r| h.in_range(*r)) {
            if k.formula || !matches!(k.kind, Kind::SharedStr | Kind::Inline) || h.array(f, k.col as u32).is_some() {
                continue;
            }
            let t = l.raw(h, k);
            let new = change(t);
            if new != t {
                if l.rich_runs(k).is_some() {
                    rich.push((x.len(), k.datum, new.clone()));
                }
                x.push((f, k.col as u32, Some(Content::from_value(Value::Txt(new))), None));
            }
        }
        for (n, d, new) in rich {
            let d = l.same_runs_for(d, &new).ok_or("Hay celdas con letras de varios formatos: no se cambian aquí")?;
            if let Some(Some(c)) = x.get_mut(n).map(|x| x.2.as_mut()) {
                c.shared = Some(d);
            }
        }
        self.change(l, i, x, focus)
    }

    /// Takes away what is asked, in one step, and leaves the rest of each cell.
    pub fn clear(&mut self, l: &mut Workbook, i: usize, v: &[Range], what: Clear) -> R<()> {
        let Some((v, focus)) = chosen(v) else { return Ok(()) };
        let h = &l.sheets[i];
        let mut cells = vec![];
        if what.contents() {
            for (f, k) in v.iter().flat_map(|r| h.in_range(*r)).filter(|(f, _)| !h.filtered(*f)) {
                let c = k.col as u32;
                let goes = match k.kind {
                    _ if k.formula || h.array(f, c).is_some() => what.formulas,
                    Kind::Blank => false,
                    Kind::Num => {
                        let date = l.styles.format(k.style).is_date();
                        if date { what.dates } else { what.numbers }
                    }
                    Kind::Bool | Kind::Error => what.numbers,
                    _ => what.texts,
                };
                if goes {
                    cells.push((f, c, Some(Content::empty()), None));
                }
            }
        }
        let notes: Vec<(u32, u32)> = if what.notes { h.comments.keys().copied().filter(|p| v.iter().any(|r| r.contains(p.0, p.1))).collect() } else { vec![] };
        if !what.formats && notes.is_empty() {
            return self.change(l, i, cells, focus);
        }
        self.whole(l, (i, focus), |s, l| {
            s.unrecorded(|s| {
                s.change(l, i, cells, focus)?;
                if what.formats {
                    s.style_many(l, i, &v, &|_, _, _| vec![Restyle::Clear])?;
                }
                notes.iter().try_for_each(|p| s.set_comment(l, i, *p, None))
            })
        })
    }

    /// Fills the ranges with random numbers: values, not formulas. `decimals` rounds them.
    pub fn fill_random(&mut self, l: &mut Workbook, i: usize, v: &[Range], spread: Spread, decimals: Option<u8>, seed: u64) -> R<()> {
        let ok = match spread {
            Spread::Uniform(a, b) => a.is_finite() && b.is_finite() && a <= b,
            Spread::Whole(a, b) => a.is_finite() && b.is_finite() && a.ceil() <= b.floor(),
            Spread::Normal(m, d) => m.is_finite() && d.is_finite() && d >= 0.,
        };
        if !ok {
            return Err("El mínimo tiene que ser menor que el máximo".into());
        }
        let Some((v, focus)) = chosen(v) else { return Ok(()) };
        let total: u64 = v.iter().map(|r| (r.f1 - r.f0 + 1) as u64 * (r.c1 - r.c0 + 1) as u64).sum();
        if total > crate::edit::MAX_CELLS {
            return Err(TOO_MANY.into());
        }
        let mut z = Random(seed);
        let k = decimals.map(|d| 10f64.powi(d.min(15) as i32));
        let mut x = Vec::with_capacity(total as usize);
        for r in &v {
            for c in r.c0..=r.c1 {
                for f in r.f0..=r.f1 {
                    let n = z.draw(spread);
                    let n = k.map(|k| (n * k).round() / k).filter(|x| x.is_finite()).unwrap_or(n);
                    x.push((f, c, Some(Content::from_value(Value::Num(n))), None));
                }
            }
        }
        self.change(l, i, x, focus)
    }

    /// Puts the rows of a range in random order.
    pub fn shuffle_rows(&mut self, l: &mut Workbook, i: usize, r: Range, header: bool, seed: u64) -> R<()> {
        let h = &l.sheets[i];
        if h.merged.iter().any(|m| crate::areas::intersect(*m, r).is_some()) {
            return Err("No se puede ordenar con celdas combinadas".into());
        }
        let r = h.in_use(r);
        let first = r.f0 + header as u32;
        let end = crate::list_totals::end_of_data(h, r, first, r.f1)?;
        let rows: Vec<u32> = (first..end).filter(|f| !h.filtered(*f)).collect();
        let mut order = rows.clone();
        let mut z = Random(seed);
        for k in (1..order.len()).rev() {
            order.swap(k, z.below(k + 1));
        }
        self.put_back(l, i, r, &rows, &order)
    }

    /// Names the cells of a range after its titles: those of the first or last row name their
    /// columns, and those of the first or last column, their rows. Returns the names made;
    /// one that already exists is changed.
    pub fn names_from_titles(&mut self, l: &mut Workbook, i: usize, r: Range, [top, left, bottom, right]: [bool; 4]) -> R<Vec<String>> {
        if self.is_csv() {
            return Err("Un CSV no guarda nombres: guárdalo como Excel".into());
        }
        let r = l.sheets[i].in_use(r);
        let inner = Range { f0: r.f0 + top as u32, c0: r.c0 + left as u32, f1: r.f1.saturating_sub(bottom as u32), c1: r.c1.saturating_sub(right as u32) };
        if inner.f0 > inner.f1 || inner.c0 > inner.c1 {
            return Err("Selecciona los datos junto con sus títulos".into());
        }
        let mut v: Vec<(String, Range)> = vec![];
        let mut add = |l: &Workbook, f: u32, c: u32, to: Range| {
            let h = &l.sheets[i];
            let Some(x) = h.cell(f, c).filter(|x| matches!(x.kind, Kind::SharedStr | Kind::Inline)) else { return };
            let Some(n) = name_of(l.raw(h, x)) else { return };
            if !v.iter().any(|y| y.0.to_lowercase() == n.to_lowercase()) {
                v.push((n, to));
            }
        };
        for (on, f) in [(top, r.f0), (bottom, r.f1)] {
            if on {
                (inner.c0..=inner.c1).for_each(|c| add(l, f, c, Range { c0: c, c1: c, ..inner }));
            }
        }
        for (on, c) in [(left, r.c0), (right, r.c1)] {
            if on {
                (inner.f0..=inner.f1).for_each(|f| add(l, f, c, Range { f0: f, f1: f, ..inner }));
            }
        }
        if v.is_empty() {
            return Err("No hay títulos que sirvan de nombre".into());
        }
        if v.len() > 1_000 {
            return Err("Son demasiados nombres de una vez".into());
        }
        self.whole(l, (i, r), |s, l| {
            s.unrecorded(|s| {
                for (n, to) in &v {
                    let old = l.names.iter().find(|x| x.sheet.is_none() && x.name.to_lowercase() == n.to_lowercase()).map(|x| x.name.clone());
                    let to = crate::names::absolute_ref(l, i, *to);
                    s.define_name(l, old.as_deref().map(|o| (o, None)), n, None, &to)?;
                }
                Ok(())
            })
        })?;
        Ok(v.into_iter().map(|x| x.0).collect())
    }

    /// Shows or hides every note of a sheet, or deletes them (`None`), in one step.
    pub fn all_notes(&mut self, l: &mut Workbook, i: usize, show: Option<bool>) -> R<()> {
        let v: Vec<(u32, u32)> = l.sheets[i].comments.keys().copied().collect();
        if v.is_empty() {
            return Err("La hoja no tiene comentarios".into());
        }
        if v.len() > 2_000 {
            return Err("Son demasiados comentarios de una vez".into());
        }
        self.whole(l, (i, Range::single(v[0].0, v[0].1)), |s, l| {
            s.unrecorded(|s| {
                v.iter().try_for_each(|p| match show {
                    Some(on) => s.show_comment(l, i, *p, on),
                    None => s.set_comment(l, i, *p, None),
                })
            })
        })
    }
}

/// A title as a name: what a name cannot have becomes `_`, as in Excel and LibreOffice.
fn name_of(t: &str) -> Option<String> {
    let t = t.trim();
    if !t.chars().any(char::is_alphanumeric) {
        return None;
    }
    let mut n: String = t.chars().take(200).map(|c| if c.is_alphanumeric() || c == '_' || c == '.' { c } else { '_' }).collect();
    if !n.starts_with(|c: char| c.is_alphabetic() || c == '_') || looks_like_cell(&n) {
        n.insert(0, '_');
    }
    crate::names::valid(&n).is_ok().then_some(n)
}
fn looks_like_cell(n: &str) -> bool {
    crate::cell_ref(n).is_some_and(|(f, c)| f < MAX_ROWS && c < MAX_COLS && n.eq_ignore_ascii_case(&format!("{}{}", letters(c), f + 1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workbook(cells: &[(u32, u32, &str)]) -> (Workbook, Editor) {
        let mut q = crate::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.write(&mut l, 0, cells.iter().map(|x| (x.0, x.1, x.2.to_string())).collect()).unwrap();
        (l, e)
    }
    fn reread(e: &mut Editor, l: &Workbook) -> Workbook {
        let mut q = ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap();
        Workbook::from_package(&mut q, &mut |_| {}).unwrap()
    }
    fn shown(l: &Workbook, f: u32, c: u32) -> String {
        l.visible(&l.sheets[0], f, c)
    }
    const A: Range = Range { f0: 0, c0: 0, f1: 9, c1: 5 };

    #[test]
    fn formulas_become_their_values() {
        let (mut l, mut e) = workbook(&[(0, 0, "2"), (1, 0, "=A1*3"), (2, 0, "=A2&\"x\""), (0, 1, "=A2+1")]);
        assert_eq!(e.formulas_to_values(&mut l, 0, &[Range { c1: 0, ..A }, Range::single(1, 0)]), Ok(2));
        assert_eq!((l.sheets[0].formula(1, 0), shown(&l, 1, 0), shown(&l, 2, 0)), (None, "6".into(), "6x".into()));
        assert!(l.sheets[0].formula(0, 1).is_some());
        assert_eq!(e.formulas_to_values(&mut l, 0, &[Range::single(0, 0)]), Ok(0));
        e.undo(&mut l, false);
        assert!(l.sheets[0].formula(1, 0).is_some());
    }

    #[test]
    fn clearing_only_some_of_it() {
        let cells = [(0, 0, "hola"), (1, 0, "5"), (2, 0, "31/12/2025"), (3, 0, "=1+1")];
        for (what, left) in [
            (Clear { texts: true, ..Default::default() }, [false, true, true, true]),
            (Clear { numbers: true, ..Default::default() }, [true, false, true, true]),
            (Clear { dates: true, ..Default::default() }, [true, true, false, true]),
            (Clear { formulas: true, ..Default::default() }, [true, true, true, false]),
            (Clear::ALL, [false; 4]),
        ] {
            let (mut l, mut e) = workbook(&cells);
            e.set_comment(&mut l, 0, (0, 0), Some("nota".into())).unwrap();
            e.clear(&mut l, 0, &[A], what).unwrap();
            assert_eq!([0, 1, 2, 3].map(|f| !shown(&l, f, 0).is_empty()), left, "{what:?}");
            assert_eq!(l.sheets[0].comments.is_empty(), what.notes);
            e.undo(&mut l, false);
            assert_eq!((shown(&l, 0, 0), l.sheets[0].comments.len()), ("hola".into(), 1));
        }
    }

    #[test]
    fn texts_change_and_the_rest_stays() {
        let (mut l, mut e) = workbook(&[(0, 0, "hola"), (1, 0, "5"), (2, 0, "=A1&\"b\"")]);
        e.change_texts(&mut l, 0, &[A], &|t| t.to_uppercase()).unwrap();
        assert_eq!([0, 1, 2].map(|f| shown(&l, f, 0)), ["HOLA", "5", "HOLAb"]);
    }

    #[test]
    fn random_numbers_and_shuffled_rows() {
        let (mut l, mut e) = workbook(&[]);
        let r = Range { f0: 0, c0: 0, f1: 499, c1: 1 };
        e.fill_random(&mut l, 0, &[r], Spread::Whole(1., 6.), None, 7).unwrap();
        let v: Vec<f64> = (0..500).map(|f| cell_value(&l, &l.sheets[0], f, 0).num().unwrap()).collect();
        assert!(v.iter().all(|x| x.fract() == 0. && (1. ..=6.).contains(x)) && (1..=6).all(|k| v.contains(&(k as f64))));
        e.fill_random(&mut l, 0, &[r], Spread::Normal(10., 2.), Some(3), 7).unwrap();
        let v: Vec<f64> = (0..500).map(|f| cell_value(&l, &l.sheets[0], f, 0).num().unwrap()).collect();
        assert!((v.iter().sum::<f64>() / 500. - 10.).abs() < 0.4);
        assert!(e.fill_random(&mut l, 0, &[r], Spread::Uniform(3., 1.), None, 7).is_err());
        // The rows move whole, and the header stays.
        let cells: Vec<(u32, u32, String)> = (0..50).flat_map(|f| [(f, 0, f.to_string()), (f, 1, (f * 2).to_string())]).collect();
        e.write(&mut l, 0, cells).unwrap();
        e.shuffle_rows(&mut l, 0, Range { f0: 0, c0: 0, f1: 49, c1: 1 }, true, 3).unwrap();
        let v: Vec<(f64, f64)> = (0..50).map(|f| (cell_value(&l, &l.sheets[0], f, 0).num().unwrap(), cell_value(&l, &l.sheets[0], f, 1).num().unwrap())).collect();
        assert!(v[0] == (0., 0.) && v.iter().all(|x| x.1 == x.0 * 2.) && v.windows(2).any(|w| w[0].0 > w[1].0));
        let mut k: Vec<f64> = v.iter().map(|x| x.0).collect();
        k.sort_by(f64::total_cmp);
        assert_eq!(k, (0..50).map(f64::from).collect::<Vec<_>>());
    }

    #[test]
    fn names_from_the_titles() {
        let (mut l, mut e) = workbook(&[(0, 1, "Ventas 2025"), (0, 2, "A1"), (1, 0, "Enero"), (1, 1, "1"), (1, 2, "2"), (2, 0, "¿?"), (2, 1, "3"), (2, 2, "4"), (4, 0, "=SUMA(Ventas_2025)")]);
        let v = e.names_from_titles(&mut l, 0, Range { f0: 0, c0: 0, f1: 2, c1: 2 }, [true, true, false, false]).unwrap();
        assert_eq!(v, ["Ventas_2025", "_A1", "Enero"]);
        assert_eq!(crate::names::range_of(&l, "Ventas_2025", 0), Some((0, Range { f0: 1, c0: 1, f1: 2, c1: 1 })));
        assert_eq!(shown(&l, 4, 0), "4");
        // Again: the same names, changed in place.
        e.names_from_titles(&mut l, 0, Range { f0: 0, c0: 0, f1: 1, c1: 2 }, [true, false, false, false]).unwrap();
        assert_eq!(l.names.len(), 3);
        assert_eq!(reread(&mut e, &l).names.len(), 3);
        e.undo(&mut l, false);
        e.undo(&mut l, false);
        assert!(l.names.is_empty());
    }

    #[test]
    fn every_note_at_once() {
        let (mut l, mut e) = workbook(&[]);
        assert!(e.all_notes(&mut l, 0, Some(true)).is_err());
        for f in 0..3 {
            e.set_comment(&mut l, 0, (f, 0), Some("n".into())).unwrap();
        }
        e.all_notes(&mut l, 0, Some(true)).unwrap();
        assert_eq!(reread(&mut e, &l).sheets[0].comments.len(), 3);
        e.all_notes(&mut l, 0, None).unwrap();
        assert!(l.sheets[0].comments.is_empty());
        e.undo(&mut l, false);
        assert_eq!(l.sheets[0].comments.len(), 3);
    }

    #[test]
    fn view_and_pages_are_kept() {
        use crate::pages::{PageLook, PageSize};
        let (mut l, mut e) = workbook(&[(0, 0, "0")]);
        for w in [Shows::Gridlines, Shows::Headers, Shows::Zeros] {
            e.show_in_view(&mut l, 0, w, false).unwrap();
        }
        let look = PageLook { gridlines: true, headings: true, centered: (true, false), across: true, first_page: Some(3), comments: true, notes_in_place: false, without: [true, false, true, false] };
        e.set_pages(&mut l, 0, PageSize { fit: None, scale: 0.8, rows: Some((0, 0)), cols: None }, look).unwrap();
        let n = reread(&mut e, &l);
        let h = &n.sheets[0];
        assert!(!h.gridlines && !h.headers && !h.zeros);
        let p = &h.print;
        assert_eq!((p.gridlines, p.headings, p.centered, p.across, p.first_page, p.scale, p.comments), (true, true, (true, false), true, Some(3), 0.8, true));
        assert_eq!(p.without, [true, false, true, false]);
        // Back to what a new sheet has.
        e.show_in_view(&mut l, 0, Shows::Headers, true).unwrap();
        e.set_pages(&mut l, 0, PageSize { fit: None, scale: 1., rows: None, cols: None }, PageLook::default()).unwrap();
        let n = reread(&mut e, &l);
        assert!(n.sheets[0].headers && !n.sheets[0].print.comments && n.sheets[0].print.without == [false; 4] && !n.sheets[0].print.headings && n.sheets[0].print.first_page.is_none());
        assert!(e.set_pages(&mut l, 0, PageSize { fit: None, scale: 1., rows: None, cols: None }, PageLook { first_page: Some(0), ..Default::default() }).is_err());
    }
}
