//! Ready-made looks of a whole chart, to choose at a glance: its background, its grid and its
//! letters, and the colours of its data. The data and what the chart shows of it stay as they were.
use super::*;

/// How a style paints, with the colours of the document already put.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    pub area: Look,
    pub wall: Look,
    pub letters: Color,
    /// The lines of the values and those of the categories; without colour there are none.
    pub grid: [Option<Color>; 2],
}
/// Their names, as the interface has them: it translates them.
pub const STYLES: [&str; 8] = ["Claro", "Sin cuadrícula", "Cuadrícula completa", "Área de datos gris", "Fondo gris", "Fondo del color principal", "Fondo de color intenso", "Fondo oscuro"];
pub const PALETTES: [&str; 11] = ["Colores del documento", "Colores alternos", "Colores alternos al revés", "Colores al revés", "Tonos del color 1", "Tonos del color 2", "Tonos del color 3", "Tonos del color 4", "Tonos del color 5", "Tonos del color 6", "Grises"];
/// More slices than these are not given a colour each one: the ones that were not would look the
/// same after a turn anyway.
const MAX_SLICES: usize = 200;
const MAX_LEAVES: usize = 2_000;

/// A style by its place in [`STYLES`]; `accents`, the colours of the document.
pub fn style(i: usize, accents: &[Color]) -> Style {
    use AxisLine::{Color as Of, None as No};
    let accent = accents.first().copied().unwrap_or(0x4472C4);
    let (dark, line) = (0x595959, 0xD9D9D9);
    let paper = |fill: Color| Look { fill: Of(fill), line: No };
    let bare = Look::default();
    let (area, wall, letters, grid) = match i {
        0 => (Look { fill: Of(0xFFFFFF), line: Of(line) }, bare, dark, [Some(line), None]),
        1 => (paper(0xFFFFFF), bare, dark, [None, None]),
        2 => (Look { fill: Of(0xFFFFFF), line: Of(line) }, Look { fill: No, line: Of(line) }, dark, [Some(line), Some(line)]),
        3 => (paper(0xFFFFFF), paper(0xEDEDED), dark, [Some(0xFFFFFF), None]),
        4 => (paper(0xF2F2F2), bare, dark, [Some(0xCFCFCF), None]),
        5 => (paper(tint(accent, 0.85)), bare, tint(accent, -0.6), [Some(tint(accent, 0.6)), None]),
        6 => (paper(tint(accent, -0.55)), bare, 0xFFFFFF, [Some(tint(accent, -0.2)), None]),
        _ => (paper(0x262626), bare, 0xE6E6E6, [Some(0x595959), None]),
    };
    Style { area, wall, letters, grid }
}
impl Style {
    /// Dresses the chart. Its letters keep their size and their face.
    pub fn put(&self, g: &mut Chart) {
        (g.area, g.wall) = (self.area, self.wall);
        for a in [&mut g.x, &mut g.y, &mut g.y2] {
            a.font.color = None;
            a.title_font.color = None;
        }
        g.title_font.color = None;
        g.legend_font.color = None;
        if let Some(t) = &mut g.table {
            t.font.color = None;
        }
        g.font.color = Some(self.letters);
        if g.has_grid() {
            let [y, x] = self.grid;
            (g.y.grid, g.y.grid_color) = (y.is_some(), y);
            (g.x.grid, g.x.grid_color) = (x.is_some(), x);
        }
    }
    /// Whether the chart is dressed like this.
    pub fn is_on(&self, g: &Chart) -> bool {
        let line = |a: &Axis| a.grid.then_some(a.grid_color.unwrap_or(0xD9D9D9));
        (g.area, g.wall, g.font.color) == (self.area, self.wall, Some(self.letters)) && (!g.has_grid() || [line(&g.y), line(&g.x)] == self.grid)
    }
}
impl Chart {
    fn has_grid(&self) -> bool {
        !self.groups.iter().any(|q| q.kind.is_round()) && !matches!(self.modern, Some(Modern::Funnel | Modern::Treemap | Modern::Sunburst))
    }
}

/// Six colours of a palette by its place in [`PALETTES`], from those of the document.
pub fn palette(i: usize, accents: &[Color]) -> [Color; 6] {
    let of = |k: usize| accents.get(k).copied().unwrap_or(0x4472C4);
    let shades = |c: Color| [-0.5, -0.25, 0., 0.3, 0.55, 0.75].map(|t| tint(c, t));
    match i {
        0 => [0, 1, 2, 3, 4, 5].map(of),
        1 => [0, 2, 4, 1, 3, 5].map(of),
        2 => [1, 3, 5, 0, 2, 4].map(of),
        3 => [5, 4, 3, 2, 1, 0].map(of),
        4..=9 => shades(of(i - 4)),
        _ => [0x262626, 0x595959, 0x7F7F7F, 0xA6A6A6, 0xBFBFBF, 0xD9D9D9],
    }
}
/// Paints the data with them: each series with its own, or each slice.
pub fn paint(g: &mut Chart, colors: &[Color; 6]) {
    let base = Chart { colors: colors.to_vec(), ..Default::default() };
    let modern = g.modern.clone();
    let mut k = 0;
    for q in &mut g.groups {
        let slices = q.slices();
        q.bands.clear();
        for s in &mut q.series {
            s.point_colors.clear();
            if let Some(m) = &s.marker {
                s.marker = Some(Marker { color: None, ..*m });
            }
            let n = s.values.len();
            match &modern {
                // The colour is that of what it hangs from: each of the first level, one.
                Some(Modern::Treemap | Modern::Sunburst) => {
                    let top = s.levels.last();
                    let (mut at, mut seen) = (0, 0);
                    s.color = None;
                    s.point_colors = (0..n.min(MAX_LEAVES))
                        .map(|i| {
                            if top.is_none_or(|l| l.get(i).is_some_and(|t| !t.is_empty())) {
                                (at, seen) = (seen, seen + 1);
                            }
                            (i, base.palette(at))
                        })
                        .collect();
                }
                Some(Modern::Waterfall { totals, .. }) => {
                    s.color = Some(base.palette(0));
                    let kind = |i: usize| if totals.contains(&i) { 2 } else { s.values[i].is_some_and(|v| v < 0.) as usize };
                    s.point_colors = (0..n.min(MAX_SLICES)).map(|i| (i, kind(i))).filter(|p| p.1 > 0).map(|(i, c)| (i, base.palette(c))).collect();
                }
                _ if slices => {
                    s.color = None;
                    s.point_colors = (0..n.min(MAX_SLICES)).map(|i| (i, base.palette(i))).collect();
                }
                _ => s.color = Some(base.palette(k)),
            }
            k += 1;
        }
    }
}
/// Which palette the data has, if it is one of them.
pub fn palette_of(g: &Chart) -> Option<usize> {
    let mut worn: Vec<Color> = vec![];
    for q in &g.groups {
        for s in &q.series {
            if q.slices() && g.modern.is_none() {
                worn.extend((0..s.values.len().min(6)).map(|i| s.point_color(i).unwrap_or_else(|| g.palette(i))));
                break;
            }
            worn.push(s.color.or_else(|| s.point_color(0)).unwrap_or_else(|| g.palette(worn.len())));
            if worn.len() >= 6 {
                break;
            }
        }
    }
    worn.truncate(6);
    (!worn.is_empty()).then(|| (0..PALETTES.len()).find(|i| palette(*i, &g.colors).starts_with(&worn)))?
}
impl Group {
    /// Each point has its colour, and not each series.
    fn slices(&self) -> bool {
        self.kind.is_round() || self.vary && self.series.len() == 1 && !self.kind.is_line()
    }
}

#[cfg(test)]
#[path = "looks_tests.rs"]
mod tests;
