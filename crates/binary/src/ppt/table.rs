//! Tables of a .ppt: PowerPoint keeps them as a group of rectangles with text and of lines.
use ooxml::light_sort::LightSort as _;
use super::Shape;

/// Largest table taken as such. The rest stay as loose shapes, which look the same.
const MAX_CELLS: usize = 2500;
/// Two edges closer than this (EMU) are the same one.
const NEAR: i64 = 6350;

/// Colour and width of a line.
type Line = Option<(u32, i64)>;

#[derive(Clone, Default)]
pub(crate) struct Table<'a> {
    pub columns: Vec<i64>,
    pub rows: Vec<i64>,
    pub cells: Vec<Cell<'a>>,
    /// For each place of the grid, the cell that covers it.
    pub grid: Vec<Option<usize>>,
}

#[derive(Clone, Default)]
pub(crate) struct Cell<'a> {
    pub row: usize,
    pub column: usize,
    pub rows: usize,
    pub columns: usize,
    pub shape: Shape<'a>,
    /// Borders: left, right, top and bottom.
    pub borders: [Line; 4],
    /// The kind of dash of each one.
    pub dashes: [u32; 4],
}

fn edges(mut v: Vec<i64>) -> Vec<i64> {
    v.light_sort();
    v.dedup_by(|b, a| (*b - *a).abs() <= NEAR);
    v
}
fn index(v: &[i64], x: i64) -> usize {
    v.partition_point(|e| *e < x - NEAR)
}

fn back<'a>(lines: Vec<Shape<'a>>, cells: Vec<Shape<'a>>) -> Result<Shape<'a>, Vec<Shape<'a>>> {
    Err(cells.into_iter().chain(lines).collect())
}

/// The table drawn by the shapes of a group, or the shapes back if they do not make one.
pub(crate) fn build(shapes: Vec<Shape>) -> Result<Shape, Vec<Shape>> {
    let (lines, cells): (Vec<Shape>, Vec<Shape>) = shapes.into_iter().partition(|s| s.kind == 20);
    if cells.is_empty() || cells.len() > MAX_CELLS || lines.len() > 4 * MAX_CELLS || cells.iter().any(|c| c.w <= NEAR || c.h <= NEAR || c.rotation != 0) {
        return back(lines, cells);
    }
    let xs = edges(cells.iter().flat_map(|c| [c.x, c.x + c.w]).collect());
    let ys = edges(cells.iter().flat_map(|c| [c.y, c.y + c.h]).collect());
    let (nc, nr) = (xs.len() - 1, ys.len() - 1);
    if nc * nr > 4 * MAX_CELLS {
        return back(lines, cells);
    }
    let mut grid = vec![None; nc * nr];
    let mut places = vec![];
    for (k, c) in cells.iter().enumerate() {
        let (c0, c1, r0, r1) = (index(&xs, c.x), index(&xs, c.x + c.w).min(nc), index(&ys, c.y), index(&ys, c.y + c.h).min(nr));
        if c1 <= c0 || r1 <= r0 {
            return back(lines, cells);
        }
        for r in r0..r1 {
            for g in &mut grid[r * nc + c0..r * nc + c1] {
                if g.replace(k).is_some() {
                    return back(lines, cells);
                }
            }
        }
        places.push((r0, c0, r1 - r0, c1 - c0));
    }
    let cells = cells
        .into_iter()
        .zip(places)
        .map(|(s, (row, column, rows, columns))| {
            let (mx, my) = (s.x + s.w / 2, s.y + s.h / 2);
            let border = |x: i64, y: i64| {
                lines.iter().rfind(|l| x >= l.x - NEAR && x <= l.x + l.w + NEAR && y >= l.y - NEAR && y <= l.y + l.h + NEAR && (l.w <= NEAR || l.h <= NEAR)).and_then(|l| Some((l.line?, l.art.get(0x1CE).unwrap_or(0))))
            };
            let sides = [border(s.x, my), border(s.x + s.w, my), border(mx, s.y), border(mx, s.y + s.h)];
            let borders = sides.map(|b| b.map(|b| b.0).or(s.line));
            let dashes = sides.map(|b| b.map_or(0, |b| b.1));
            Cell { row, column, rows, columns, shape: s, borders, dashes }
        })
        .collect();
    let widths = |v: &[i64]| v.windows(2).map(|w| w[1] - w[0]).collect::<Vec<_>>();
    let t = Table { columns: widths(&xs), rows: widths(&ys), cells, grid };
    Ok(Shape { x: xs[0], y: ys[0], w: xs[nc] - xs[0], h: ys[nr] - ys[0], table: Some(Box::new(t)), ..Default::default() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(kind: u16, x: i64, y: i64, w: i64, h: i64) -> Shape<'static> {
        Shape { kind, x, y, w, h, line: (kind == 20).then_some((1, 12_700)), ..Default::default() }
    }

    #[test]
    fn cells_and_borders() {
        const U: i64 = 100_000;
        // A cell over two columns, two below, and a line on the left of the lower ones.
        let Ok(s) = build(vec![rect(1, 0, 0, 4 * U, U), rect(1, 0, U, U, U), rect(1, U, U, 3 * U, U), rect(20, 0, U, 0, U)]) else { panic!("es una tabla") };
        let t = s.table.unwrap();
        assert_eq!((t.columns, t.rows, t.grid), (vec![U, 3 * U], vec![U, U], vec![Some(0), Some(0), Some(1), Some(2)]));
        assert_eq!(t.cells[0].columns, 2);
        assert_eq!((t.cells[1].borders[0], t.cells[0].borders[0]), (Some((1, 12_700)), None));
        // Overlapping cells are not a table.
        assert_eq!(build(vec![rect(1, 0, 0, 4 * U, U), rect(1, U, 0, U, U)]).err().map(|v| v.len()), Some(2));
    }
}
