//! In an XLSX the line around a merged range is said by the cells at its edges, also by those that are covered.
//! In an ODS it is that of its first cell, all around, and nothing that the covered ones say is seen: what they
//! say of the right and of the bottom goes to the first one.
use super::*;

/// Ranges of several rows whose bottom is looked for in a sheet: each one has a style of its own.
const MAX_LATE: usize = 10_000;

#[derive(Default)]
pub(super) struct Edges {
    /// Whether some border has a right side, and a bottom one.
    any: [bool; 2],
    /// The formats made: a format with the right side of another.
    made: HashMap<(usize, usize), usize>,
    /// By range, the format of its first cell and that of the last covered one below it.
    late: HashMap<usize, (usize, usize)>,
    left: usize,
}

const SIDES: [&str; 2] = ["right", "bottom"];

impl Xlsx {
    fn border_side(&self, s: usize, side: usize) -> Option<&Node> {
        self.borders.get(self.xfs.get(s)?.border)?.child(SIDES[side]).filter(|x| x.attr("style").is_some_and(|v| v != "none"))
    }
    /// Once the styles are read.
    pub(super) fn find_edges(&mut self) {
        let any = [0, 1].map(|side| (0..self.xfs.len()).any(|s| self.border_side(s, side).is_some()));
        self.edges = Edges { any, left: MAX_LATE, ..Default::default() };
    }
    /// A copy of the format `s`, with that side as in `from`.
    fn with_side(&mut self, s: usize, side: usize, from: usize) -> usize {
        let x = self.xfs[s].clone();
        self.xfs.push(x);
        self.used.push(false);
        self.classes.push(None);
        let new = self.xfs.len() - 1;
        self.take_side(new, side, from);
        new
    }
    fn take_side(&mut self, s: usize, side: usize, from: usize) {
        let Some(line) = self.border_side(from, side).cloned() else { return };
        let mut b = self.borders.get(self.xfs[s].border).cloned().unwrap_or_default();
        b.children.retain(|x| !x.is(SIDES[side]));
        b.children.push(line);
        self.borders.push(b);
        self.xfs[s].border = self.borders.len() - 1;
    }
    /// The first cells of the ranges that begin in row `f`, with their right side; and what the row says of the
    /// bottom of those that go on.
    pub(super) fn merged_edges(&mut self, e: &WriteState, f: u32, cells: &mut [C]) {
        let any = self.edges.any;
        if e.comb.is_empty() || any == [false; 2] {
            return;
        }
        for i in &e.comb {
            let r = e.d.merged[*i];
            let at = |cells: &[C], col: u32| cells.binary_search_by_key(&col, |c| c.col).ok();
            if r.0 != f {
                if let Some(x) = self.edges.late.get_mut(i) {
                    x.1 = at(cells, r.1).map_or(e.row_style.unwrap_or(0), |k| cells[k].s);
                }
                continue;
            }
            let Some(k) = at(cells, r.1).filter(|k| cells[*k].s < self.xfs.len()) else { continue };
            if any[0] && r.3 > r.1 && self.border_side(cells[k].s, 0).is_none() {
                let (s, last) = (cells[k].s, at(cells, r.3).map_or(e.row_style.unwrap_or(0), |k| cells[k].s));
                if self.border_side(last, 0).is_some() {
                    let new = self.edges.made.get(&(s, last)).copied().unwrap_or_else(|| self.with_side(s, 0, last));
                    self.edges.made.insert((s, last), new);
                    cells[k].s = new;
                }
            }
            if any[1] && r.2 > r.0 && self.edges.left > 0 && self.border_side(cells[k].s, 1).is_none() {
                self.edges.left -= 1;
                cells[k].s = self.with_side(cells[k].s, 1, 0);
                self.edges.late.insert(*i, (cells[k].s, 0));
            }
        }
    }
    /// At the end of a sheet, with the bottom of each range known.
    pub(super) fn close_edges(&mut self) {
        for (s, last) in std::mem::take(&mut self.edges.late).into_values() {
            self.take_side(s, 1, last);
        }
    }
}
