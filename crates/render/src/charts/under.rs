//! What goes under the names of the categories: the names of their groups, and the data itself.
use super::*;
use ooxml::chart::DataTable;

/// The smallest letters a table is drawn with, in proportion to its own.
const SMALLEST: f32 = 0.6;

/// One group of categories: from which to which, and its name.
pub(super) type Span = (usize, usize, String);

/// The groups of the categories, from the nearest level to the axis.
pub(super) fn levels(g: &Chart, n: usize) -> Vec<Vec<Span>> {
    let Some(s) = g.series().find(|s| !s.levels.is_empty()) else { return vec![] };
    // A group ends where the one it is in does, also if the next one has no name.
    let mut starts = vec![false; n];
    let of = |l: &Vec<String>| {
        for (at, name) in starts.iter_mut().zip(l) {
            *at |= !name.is_empty();
        }
        let mut v: Vec<Span> = vec![];
        for (i, name) in l.iter().take(n).enumerate() {
            match v.last_mut() {
                Some(a) if !starts[i] => a.1 = i,
                _ => v.push((i, i, name.replace(['\n', '\r'], " "))),
            }
        }
        // Categories past the end of the level are of the last group.
        v.last_mut().into_iter().for_each(|a| a.1 = n - 1);
        v
    };
    let mut v: Vec<Vec<Span>> = s.levels.iter().rev().map(of).collect();
    v.reverse();
    v
}

/// The rows under the plot area, already measured.
pub(super) struct Table {
    /// Names of the series, which may be cut, and what is beside them.
    names: Vec<String>,
    cells: Vec<Vec<String>>,
    ink: Ink,
    /// Of a row, and of the column with the names.
    row: f32,
    pub names_wide: f32,
    keys: bool,
    look: DataTable,
}
impl Table {
    pub fn height(&self) -> f32 {
        self.row * self.names.len() as f32
    }
    /// `formats`: those of the values of the first axis and of the second one.
    pub fn new(d: &mut D, g: &Chart, n: usize, formats: [Option<&str>; 2], a: &Area) -> Option<Table> {
        let look = g.table.clone()?;
        let ink = d.ink(&look.font, &g.font, 1., false);
        let count = g.series().count();
        // With too many rows, smaller letters; and if they do not fit even so, no table.
        let k = (a.h * 0.55 / (count as f32 * ink.t * 1.5)).min(1.);
        if k < SMALLEST {
            return None;
        }
        let ink = Ink { t: ink.t * k, ..ink };
        let formats = formats.map(|f| Format::parse(f.unwrap_or("General")));
        let mut names = vec![];
        let mut cells = vec![];
        let mut left = MAX_LABELS * 5;
        for q in &g.groups {
            for s in &q.series {
                let name = if s.name.is_empty() { format!("Serie {}", names.len() + 1) } else { s.name.replace(['\n', '\r'], " ") };
                names.push(name);
                let own = &formats[q.secondary as usize];
                cells.push((0..n.min(left)).map(|i| s.values.get(i).copied().flatten().map(|v| own.number(v, false).text.trim().to_string()).unwrap_or_default()).collect::<Vec<_>>());
                left -= n.min(left);
            }
        }
        let key = if look.keys { ink.t * 1.4 } else { 0. };
        let most = a.w * 0.3 - key;
        let names: Vec<String> = names.iter().map(|s| d.crop(s, &ink, most)).collect();
        let wide = names.iter().map(|s| d.width(s, &ink)).fold(0., f32::max);
        Some(Table { names, cells, row: ink.t * 1.5, names_wide: wide + key + ink.t * 0.8, ink, keys: look.keys, look })
    }
    /// Under `top`, with the categories from `x` on, `band` wide each. `head`: where their names start, and
    /// `groups`, those of their groups, that have lines of their own.
    pub fn draw(&self, d: &mut D, g: &Chart, (x, band, n): (f32, f32, usize), (head, groups, top): (f32, f32, f32), center: &dyn Fn(usize) -> f32) {
        let t = self.ink.t;
        let (left, right, low) = (x - self.names_wide, x + band * n as f32, top + self.height());
        for (r, name) in self.names.iter().enumerate() {
            let y = top + self.row * (r as f32 + 0.5) + t * 0.35;
            if self.keys {
                if let Some((s, q)) = g.groups.iter().flat_map(|q| q.series.iter().map(move |s| (s, q))).nth(r) {
                    let c = color_of(g, s, r);
                    let shown = if q.kind.is_line() { Sample::Line(c, Some((s, r, q.markers)), s.dashed) } else { Sample::Box(c) };
                    key(d, left + t * 0.4, y, shown, t);
                }
            }
            d.text(name, left + t * 0.4 + if self.keys { t * 1.4 } else { 0. }, y, &self.ink, 0.);
            // A number that does not fit gets smaller letters: cut, it would be another one.
            for (i, s) in self.cells[r].iter().enumerate().filter(|c| !c.1.is_empty()) {
                let wide = d.width(s, &self.ink);
                let k = (band * 0.94 / wide.max(0.01)).min(1.);
                if k >= SMALLEST {
                    d.text(s, x + center(i), y, &Ink { t: t * k, ..self.ink.clone() }, 0.5);
                }
            }
        }
        let color = GRID_COLOR;
        if self.look.horizontal {
            (1..self.names.len()).for_each(|r| d.line(left, top + self.row * r as f32, right, top + self.row * r as f32, 1., color));
        }
        if self.look.vertical && band > 3. {
            for x in (1..n).map(|i| x + band * i as f32) {
                if groups < top {
                    d.line(x, head, x, groups, 1., color);
                    d.line(x, top, x, low, 1., color);
                } else {
                    d.line(x, head, x, low, 1., color);
                }
            }
        }
        if self.look.horizontal || self.look.outline {
            d.line(left, top, right, top, 1., color);
        }
        if self.look.vertical || self.look.outline {
            d.line(x, head, x, low, 1., color);
        }
        if self.look.outline {
            d.line(left, top, left, low, 1., color);
            d.line(left, low, right, low, 1., color);
            d.line(right, head, right, low, 1., color);
        }
    }
}
