//! What a PowerPoint table style gives to each cell. ODF has nothing like it that other programs
//! honour, so its colours and borders are written in the cells, next to the name of the style;
//! coming back, what the style already says is taken out of them.
use super::model::*;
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
    let [first_row, last_row, band_row, first_col, last_col, band_col] = *on;
    let (pf, uf, pc, uc) = (first_row && f == 0, last_row && f + 1 == size.0, first_col && c == 0, last_col && c + 1 == size.1);
    // From strongest to weakest.
    let names = [
        (pf && pc, "nwCell"),
        (pf && uc, "neCell"),
        (uf && pc, "swCell"),
        (uf && uc, "seCell"),
        (pf, "firstRow"),
        (uf, "lastRow"),
        (pc, "firstCol"),
        (uc, "lastCol"),
        (band_row && !pf && !uf, if (f - (first_row && f > 0) as usize).is_multiple_of(2) { "band1H" } else { "band2H" }),
        (band_col && !pc && !uc, if (c - (first_col && c > 0) as usize).is_multiple_of(2) { "band1V" } else { "band2V" }),
        (true, "wholeTbl"),
    ];
    let parts: Vec<&Node> = names.iter().filter(|n| n.0).filter_map(|n| style.child(n.1)).collect();
    let rgb = |n: &Node| t.color_alpha(n, None).map(|(rgb, a)| Color { rgb, alpha: a as f32 });
    let mut o = CellLook::default();
    for p in &parts {
        let Some(s) = p.child("tcStyle").filter(|_| o.fill.is_none()) else { continue };
        o.fill = s.path(&["fill", "solidFill"]).and_then(rgb).map(Fill::Solid).or_else(|| s.child("fill")?.child("noFill").map(|_| Fill::Nothing)).or_else(|| s.child("fillRef").filter(|r| r.attr("idx") != Some("0")).and_then(rgb).map(Fill::Solid));
    }
    let sides = [("left", "insideV", c == 0), ("right", "insideV", cf >= size.1), ("top", "insideH", f == 0), ("bottom", "insideH", ff >= size.0)];
    for (k, (outside, inside, border)) in sides.into_iter().enumerate() {
        o.borders[k] = parts.iter().find_map(|p| {
            let b = p.path(&["tcStyle", "tcBdr"])?;
            let q = if border || !p.is("wholeTbl") { b.child(outside).or(if border { None } else { b.child(inside) }) } else { b.child(inside) }?;
            let l = |color, width| Line { color, width, dash: DashStyle::Solid, begin: None, end: None };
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
                (Some(c), Some(d)) => same(c, d) && x.dash == y.dash && (x.width - y.width).abs() < 700,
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
            let (Run::Text(_, l) | Run::Break(l) | Run::Field(_, _, l)) = r;
            f(l);
        }
    }
}
/// The definition of a style of a file, or of those every program knows.
pub fn definition(id: &str, own: Option<&Node>) -> Option<Node> {
    own.and_then(|t| t.all_items("tblStyle").find(|s| s.attr("styleId") == Some(id))).cloned().or_else(|| ooxml::table_styles::known(id))
}
