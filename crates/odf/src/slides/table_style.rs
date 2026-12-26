//! What a PowerPoint table style gives to each cell. ODF has nothing like it that other programs
//! honour, so its colours and borders are written in the cells, next to the name of the style;
//! coming back, what the style already says is taken out of them.
use super::model::*;
use ooxml::table_styles::Place;
use ooxml::theme::Theme;
use ooxml::xml::Node;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CellLook {
    pub fill: Option<Fill>,
    /// Left, right, top, bottom.
    pub borders: [Option<Line>; 4],
    pub color: Option<Color>,
    pub bold: Option<bool>,
}
/// The first row, last row, bands of rows, first column, last column and bands of columns.
pub const FLAGS: [(&str, &str); 6] = [("firstRow", "use-first-row-styles"), ("lastRow", "use-last-row-styles"), ("bandRow", "use-banding-rows-styles"), ("firstCol", "use-first-column-styles"), ("lastCol", "use-last-column-styles"), ("bandCol", "use-banding-columns-styles")];

/// Look of the cell from `(f, c)` up to `(ff, cf)`, not included, of a table of `size`.
pub fn look(style: &Node, t: &Theme, on: &[bool; 6], size: (usize, usize), (f, c): (usize, usize), (ff, cf): (usize, usize)) -> CellLook {
    let place = Place { row: f, col: c, row_end: ff, col_end: cf, rows: size.0, cols: size.1, on: *on };
    let parts: Vec<&Node> = place.parts(style).into_iter().map(|p| p.1).collect();
    let rgb = |n: &Node| t.color_alpha(n, None).map(|(rgb, a)| Color { rgb: rgb | ooxml::theme::picked::from_dml(n).unwrap_or(0), alpha: a as f32, auto: false });
    let mut o = CellLook::default();
    for p in &parts {
        let Some(s) = p.child("tcStyle").filter(|_| o.fill.is_none()) else { continue };
        o.fill = s.path(&["fill", "solidFill"]).and_then(rgb).map(Fill::Solid).or_else(|| s.child("fill")?.child("noFill").map(|_| Fill::Nothing)).or_else(|| s.child("fillRef").filter(|r| r.attr("idx") != Some("0")).and_then(rgb).map(Fill::Solid));
    }
    for (k, border) in o.borders.iter_mut().enumerate() {
        *border = parts.iter().find_map(|p| {
            let q = place.line(p, k)?;
            let l = |color, width| Line { color, width, ..Default::default() };
            match (q.child("ln"), q.child("lnRef")) {
                (Some(n), _) if n.child("noFill").is_some() => Some(l(None, 0)),
                (Some(n), _) => Some(l(Some(n.child("solidFill").and_then(rgb)?), n.num::<i64>("w").unwrap_or(12_700).clamp(0, 1_000_000))),
                (_, Some(r)) => Some(l(Some(rgb(r)?), 9_525)),
                _ => None,
            }
        });
    }
    let letters: Vec<&Node> = parts.iter().filter_map(|p| p.child("tcTxStyle")).collect();
    o.color = letters.iter().find_map(|s| rgb(s).or_else(|| rgb(s.child("fontRef")?)));
    o.bold = letters.iter().find_map(|s| s.attr("b")).map(|b| b == "on");
    o
}
/// The templates LibreOffice always has: naming them is enough.
pub const TEMPLATES: [&str; 11] = ["default", "black-dark", "black-gray", "blue-dark", "blue-gray", "orange-dark", "orange-gray", "teal-dark", "teal-gray", "magenta-dark", "magenta-gray"];
/// The style that a table template of LibreOffice gives to a cell: that of its place, by rows before by columns.
pub fn template_part<'a>(t: &'a super::dom::El, on: &[bool; 6], size: (usize, usize), (row, col): (usize, usize)) -> Option<&'a str> {
    let [first_row, last_row, rows, first_col, last_col, cols] = *on;
    let bands = |n: usize, even: &'static str, odd: &'static str| if n % 2 == 0 { even } else { odd };
    let places = [
        (first_row && row == 0, "table:first-row"),
        (last_row && row + 1 == size.0, "table:last-row"),
        (first_col && col == 0, "table:first-column"),
        (last_col && col + 1 == size.1, "table:last-column"),
        (rows, bands(row, "table:even-rows", "table:odd-rows")),
        (cols, bands(col, "table:even-columns", "table:odd-columns")),
        (true, "table:body"),
    ];
    places.iter().filter(|p| p.0).find_map(|p| t.child(p.1)?.attr("table:style-name"))
}
/// Two cells side by side have one line between them: the wider one, or that of the second if they are the same.
pub fn share_borders(t: &mut Table) {
    let alone = |c: &Cell| !c.covered && c.cols <= 1 && c.rows <= 1;
    let share = |a: &mut Option<Line>, b: &mut Option<Line>| {
        let width = |l: &Option<Line>| l.as_ref().map_or(-1, |l| if l.color.is_some() { l.width } else { 0 });
        if a != b {
            if width(a) > width(b) { b.clone_from(a) } else { a.clone_from(b) }
        }
    };
    for (_, row) in &mut t.rows {
        for k in 1..row.len() {
            let (l, r) = row.split_at_mut(k);
            if let (Some(l), Some(r)) = (l.last_mut().filter(|c| alone(c)), r.first_mut().filter(|c| alone(c))) {
                share(&mut l.borders[1], &mut r.borders[0]);
            }
        }
    }
    for k in 1..t.rows.len() {
        let (a, b) = t.rows.split_at_mut(k);
        for (a, b) in a[k - 1].1.iter_mut().zip(&mut b[0].1).filter(|(a, b)| alone(a) && alone(b)) {
            share(&mut a.borders[3], &mut b.borders[2]);
        }
    }
}
/// What is seen of a cell over the background of its table, which ODF does not have: the part of
/// it that falls behind the cell, tinged by a fill that lets it through.
pub fn over(cell: Option<Fill>, back: &Fill, table: &Rect, own: &Rect) -> Option<Fill> {
    let front = match &cell {
        None | Some(Fill::Nothing) => None,
        Some(Fill::Solid(c)) if c.alpha < 1. => Some(*c),
        _ => return cell,
    };
    let tinged = |b: Color| {
        let Some(c) = front else { return b };
        Color { rgb: ooxml::theme::mix(b.rgb, c.rgb, c.alpha as f64), alpha: c.alpha + b.alpha * (1. - c.alpha), auto: false }
    };
    Some(match back {
        Fill::Solid(b) => Fill::Solid(tinged(*b)),
        Fill::Gradient(g) => {
            let mut g = g.section(table, own);
            g.stops.iter_mut().for_each(|s| s.1 = tinged(s.1));
            Fill::Gradient(g)
        }
        _ => return cell,
    })
}
/// Takes out of a cell what its style already gives.
pub fn strip(ce: &mut Cell, l: &CellLook) {
    let same = |a: &Color, b: &Color| a.rgb == b.rgb && (a.alpha - b.alpha).abs() < 0.01;
    let equal = match (&ce.fill, &l.fill) {
        (Some(Fill::Solid(a)), Some(Fill::Solid(b))) => same(a, b),
        (Some(Fill::Nothing), None | Some(Fill::Nothing)) => true,
        _ => false,
    };
    if equal {
        ce.fill = None;
    }
    for (a, b) in ce.borders.iter_mut().zip(&l.borders) {
        let equal = match (&*a, b) {
            (Some(x), Some(y)) => match (&x.color, &y.color) {
                (Some(c), Some(d)) => same(c, d) && x.dash == y.dash && x.double == y.double && (x.width - y.width).abs() < 700,
                (None, None) => true,
                _ => false,
            },
            (Some(x), None) => x.color.is_none(),
            _ => false,
        };
        if equal {
            *a = None;
        }
    }
    let letter = |c: &mut Char| {
        if c.color.as_ref().zip(l.color.as_ref()).is_some_and(|(a, b)| same(a, b)) {
            c.color = None;
        }
        if c.bold == l.bold || c.bold == Some(false) && l.bold.is_none() {
            c.bold = None;
        }
    };
    each_letter(&mut ce.body, letter);
}
pub fn each_letter(b: &mut Body, mut f: impl FnMut(&mut Char)) {
    for p in &mut b.paragraphs {
        f(&mut p.end);
        for r in &mut p.runs {
            let (Run::Text(_, l) | Run::Break(l) | Run::Field(_, _, l) | Run::Equation(_, l)) = r;
            f(l);
        }
    }
}
/// The definition of a style of a file, or of those every program knows.
pub fn definition(id: &str, own: Option<&Node>) -> Option<Node> {
    own.and_then(|t| t.all_items("tblStyle").find(|s| s.attr("styleId").is_some_and(|s| s.eq_ignore_ascii_case(id)))).cloned().or_else(|| ooxml::table_styles::known(id))
}
