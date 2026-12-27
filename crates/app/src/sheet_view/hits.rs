//! What a search has found in a workbook: cells and, behind those of its sheet, pieces of the texts of
//! its shapes. Both lists are in order, and `which` counts in the two of them together.
use super::*;
use presentation::TextView;
use ooxml::text_edit::{said, BodyPos};
use spreadsheet::shape_words::readable;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Cell(usize, u32, u32),
    Shape(InShape),
}
impl Hit {
    pub fn sheet(&self) -> usize {
        match self {
            Hit::Cell(i, ..) => *i,
            Hit::Shape(x) => x.sheet,
        }
    }
}

impl SheetView {
    pub fn hit_count(&self) -> usize {
        self.matches.len() + self.in_shapes.len()
    }
    pub fn hit(&self, k: usize) -> Option<Hit> {
        // Each piece of a shape goes behind the cells of its sheet and of those before.
        let place = |j: usize| j + self.matches.partition_point(|x| x.0 <= self.in_shapes[j].sheet);
        let (mut a, mut b) = (0, self.in_shapes.len());
        while a < b {
            let m = (a + b) / 2;
            if place(m) < k {
                a = m + 1;
            } else {
                b = m;
            }
        }
        match self.in_shapes.get(a) {
            Some(x) if place(a) == k => Some(Hit::Shape(*x)),
            _ => self.matches.get(k - a).map(|x| Hit::Cell(x.0, x.1, x.2)),
        }
    }
    pub fn current_hit(&self) -> Option<Hit> {
        self.hit(self.which)
    }
    fn here(&self) -> (usize, u32, u32) {
        let cur = self.est.get(self.idx).map_or((0, 0), |s| s.cur);
        (self.idx, cur.0, cur.1)
    }
    /// The first one from a cell on.
    fn first_from(&self, cell: (usize, u32, u32)) -> usize {
        let k = self.matches.partition_point(|x| *x < cell) + self.in_shapes.partition_point(|x| x.sheet < cell.0);
        if k < self.hit_count() { k } else { 0 }
    }
    /// The results of a search, in the cells and in the shapes.
    pub fn set_hits(&mut self, cells: Vec<(usize, u32, u32)>, shapes: Vec<InShape>) {
        (self.matches, self.in_shapes) = (cells, shapes);
        // A longer text is looked for from where the first letter was.
        let now = self.here();
        let from = self.sought.filter(|s| s.1 == now).map_or(now, |s| s.0);
        self.which = self.first_from(from);
        // Another sheet waits until it is asked for.
        if self.is_here() {
            self.show();
        }
        self.sought = Some((from, self.here()));
    }
    /// The results are looked for from the cell of the cursor again.
    pub fn end_seeking(&mut self) {
        self.sought = None;
    }
    /// The cursor was on the result before it was looked for.
    pub fn was_on_hit(&self) -> bool {
        matches!((self.current_hit(), self.sought), (Some(Hit::Cell(i, f, c)), Some((from, _))) if (i, f, c) == from)
    }
    pub fn forget_hits(&mut self) {
        self.matches.clear();
        self.in_shapes.clear();
    }
    /// Whether the result it is at is in this sheet, and so in view.
    pub fn is_here(&self) -> bool {
        self.current_hit().is_some_and(|x| x.sheet() == self.idx)
    }
    pub fn next(&mut self, d: i32) {
        self.sought = None;
        let n = self.hit_count() as i64;
        if d > 0 && n > 0 && !self.is_here() {
            // The one that was waiting.
            self.show();
        } else if n > 0 {
            self.which = (self.which as i64 + d as i64).rem_euclid(n) as usize;
            self.show();
        }
    }
    fn show(&mut self) {
        let Some(x) = self.current_hit() else { return };
        if x.sheet() != self.idx {
            self.go_to_sheet(x.sheet());
        }
        // The text of a shape is opened where the fonts and the file are.
        if let Hit::Cell(_, f, c) = x {
            self.go_to_cell(f, c);
        }
    }
    /// Those of the texts of the shapes in the sheets that are searched, looking like the format asked for.
    pub fn found_in_shapes(&self, p: &search::Pattern, f: &mut Fonts) -> Vec<InShape> {
        let mut v = vec![];
        let only = self.only.as_ref().map(|o| &o.objects[..]);
        if only.is_some_and(<[_]>::is_empty) || p.empty() {
            return v;
        }
        for i in self.searched() {
            let left = search::MAX_MATCHES - v.len();
            let found = self.workbook.find_in_shapes(i, p, only, left);
            if p.format().empty() {
                v.extend(found);
            } else {
                v.extend(self.looking_like(i, found, only, p, f).into_iter().take(left));
            }
        }
        v
    }
    fn looking_like(&self, i: usize, found: Vec<InShape>, only: Option<&[usize]>, p: &search::Pattern, f: &mut Fonts) -> Vec<InShape> {
        let Some(h) = self.workbook.sheets.get(i) else { return vec![] };
        let mut v = vec![];
        for (object, member, s) in readable(h, 0).filter(|x| only.is_none_or(|v| v.binary_search(&x.0).is_ok())) {
            let a = found.partition_point(|x| (x.object, x.member) < (object, member));
            let b = found.partition_point(|x| (x.object, x.member) <= (object, member));
            if a == b && !p.no_text() {
                continue;
            }
            let Some(w) = s.text_written() else { continue };
            let view: TextView = shapes::loose(s, &w, None, &self.workbook.styles.theme).laid((300., 300.), f).view;
            let looks = crate::ui::shared::looks_of(&view, p.format());
            let at = |p: usize, i: u32| BodyPos { p, i: i as usize };
            if p.no_text() {
                v.extend(looks.iter().flat_map(|(q, r)| r.iter().map(|x| InShape { sheet: i, object, member, a: at(*q, x.0), b: at(*q, x.1) })));
            } else {
                v.extend(found[a..b].iter().filter(|x| looks.iter().any(|(q, r)| *q == x.a.p && search::covers(r, x.a.i as u32, x.b.i as u32))));
            }
        }
        v
    }
    /// The chosen objects where there is something to read, in order.
    pub fn chosen_with_words(&self) -> Vec<usize> {
        let Some(h) = self.workbook.sheets.get(self.idx) else { return vec![] };
        let mut v: Vec<usize> = self.picks().iter().filter_map(|x| if let spreadsheet::objects_many::Item::Object(k) = x { Some(*k) } else { None }).collect();
        v.sort_unstable();
        v.retain(|k| readable(h, *k).next().is_some_and(|x| x.0 == *k));
        v
    }
    /// What the paragraph of a piece says.
    pub fn paragraph_of(&self, x: &InShape) -> Option<String> {
        let h = self.workbook.sheets.get(x.sheet)?;
        let w = readable(h, x.object).find(|s| (s.0, s.1) == (x.object, x.member))?.2.text_written()?;
        let s = said(&w.body).nth(x.a.p).map(|s| s.text);
        s
    }
    /// The same with what its equations say, and where the piece is in it.
    pub fn told_around(&self, x: &InShape) -> Option<(String, [usize; 2])> {
        let h = self.workbook.sheets.get(x.sheet)?;
        let w = readable(h, x.object).find(|s| (s.0, s.1) == (x.object, x.member))?.2.text_written()?;
        let p = w.body.all_items("p").nth(x.a.p)?;
        Some(presentation::equation::told_paragraph(p, [x.a.i, x.b.i]))
    }
    /// Whether some result is in that object, and whether it is the current one.
    pub(super) fn hit_object(&self, k: usize) -> Option<bool> {
        let key = |x: &InShape| (x.sheet, x.object);
        let a = self.in_shapes.partition_point(|x| key(x) < (self.idx, k));
        self.in_shapes.get(a).filter(|x| key(x) == (self.idx, k))?;
        Some(matches!(self.current_hit(), Some(Hit::Shape(x)) if key(&x) == (self.idx, k)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use spreadsheet::Workbook;

    #[test]
    fn the_two_lists_as_one() {
        let mut v = SheetView::fresh(Workbook::default());
        let shape = |sheet, object| InShape { sheet, object, member: 0, a: BodyPos::default(), b: BodyPos { p: 0, i: 1 } };
        v.matches = vec![(0, 0, 0), (0, 5, 1), (2, 1, 1), (3, 0, 0)];
        v.in_shapes = vec![shape(0, 1), shape(0, 1), shape(1, 0), shape(3, 4)];
        let all: Vec<_> = (0..v.hit_count()).map(|k| v.hit(k).unwrap()).collect();
        let cell = |k: usize| Hit::Cell(v.matches[k].0, v.matches[k].1, v.matches[k].2);
        let of = |k: usize| Hit::Shape(v.in_shapes[k]);
        assert_eq!(all, [cell(0), cell(1), of(0), of(1), of(2), cell(2), cell(3), of(3)]);
        assert_eq!(v.hit(8), None);
        v.matches.clear();
        assert_eq!((v.hit(0), v.hit(3), v.hit(4)), (Some(of(0)), Some(of(3)), None));
    }
}
