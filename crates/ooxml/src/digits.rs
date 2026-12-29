//! How wide the digits of a letter are: a sheet says the widths of its columns in them.
use crate::Node;

/// The widest digit, in ten-thousandths of the size. The metrics of the free ones are those of the
/// ones they stand for.
const DIGITS: &[(&str, u16)] = &[
    ("arial", 5562), ("helvetica", 5562), ("liberation sans", 5562), ("arimo", 5562), ("nimbus sans", 5562),
    ("times new roman", 5000), ("times", 5000), ("liberation serif", 5000), ("tinos", 5000),
    ("courier new", 6001), ("courier", 6001), ("liberation mono", 6001), ("cousine", 6001),
    ("cambria", 5542), ("caladea", 5542),
    ("verdana", 6357), ("dejavu sans", 6362), ("dejavu serif", 6362),
    ("tahoma", 5459), ("segoe ui", 5391), ("georgia", 6138),
    ("noto sans", 5720), ("open sans", 5718), ("noto serif", 5590), ("inter", 6460),
];
/// Calibri, and any that is not known.
const USUAL: u16 = 5068;

/// Pixels of a digit on a screen of 96 dots per inch, for a size in points: 7 in Calibri 11.
pub fn digit(name: &str, size: f64) -> f64 {
    let name = name.trim();
    let em = DIGITS.iter().find(|d| d.0.eq_ignore_ascii_case(name)).map_or(USUAL, |d| d.1);
    let size = if size.is_finite() { size.clamp(1., 409.) } else { 11. };
    (em as f64 / 1e4 * size * 96. / 72.).round().max(1.)
}
/// That of the Normal style of a workbook, from its `styleSheet`.
pub fn of_styles(n: &Node) -> f64 {
    let at = |list: &str, i: usize| n.child(list).and_then(|x| x.children.get(i));
    let normal = n.child("cellStyles").and_then(|x| x.all_items("cellStyle").find(|s| s.attr("builtinId") == Some("0"))).and_then(|s| s.num::<usize>("xfId"));
    let font = normal.and_then(|i| at("cellStyleXfs", i)).or_else(|| at("cellXfs", 0)).and_then(|x| x.num::<usize>("fontId")).unwrap_or(0);
    let Some(f) = at("fonts", font) else { return digit("Calibri", 11.) };
    digit(f.child("name").and_then(|x| x.attr("val")).unwrap_or("Calibri"), f.child("sz").and_then(|x| x.num("val")).unwrap_or(11.))
}
/// Pixels of a column for that many characters and the margins, in the steps of 8 that Excel takes: 64 for 8.
pub fn usual(characters: f64, digit: f64) -> f64 {
    ((characters * digit + 5.) / 8.).ceil() * 8.
}
/// The widest column there is: 255 characters and the margins.
pub fn widest(digit: f64) -> f64 {
    255. * digit + 5.
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_digits_of_each_letter() {
        for (name, size, px) in [("Calibri", 11., 7.), ("Calibri", 12., 8.), ("Arial", 10., 7.), ("ARIAL ", 8., 6.), ("Times New Roman", 12., 8.), ("Verdana", 10., 8.), ("Unknown", 11., 7.), ("Aptos Narrow", 11., 7.), ("Arial", f64::NAN, 8.), ("Arial", 0., 1.)] {
            assert_eq!(digit(name, size), px, "{name} {size}");
        }
        assert_eq!([7., 8.].map(|d| (usual(8., d), widest(d))), [(64., 1790.), (72., 2045.)]);
        // The font is that of Normal, wherever it is.
        let font = |s: &str| format!("<font><sz val='{s}'/><name val='Arial'/></font>");
        let read = |styles: &str| {
            let x = format!("<styleSheet><fonts>{}{}{}</fonts><cellStyleXfs><xf fontId='1'/><xf fontId='2'/></cellStyleXfs><cellXfs><xf fontId='1'/></cellXfs>{styles}</styleSheet>", font("10"), font("20"), font("30"));
            of_styles(&crate::Package::new(&[("s.xml", &x)]).xml("s.xml").unwrap())
        };
        assert_eq!(read("<cellStyles><cellStyle xfId='0' builtinId='3'/><cellStyle xfId='1' builtinId='0'/></cellStyles>"), 22.);
        assert_eq!((read(""), read("<cellStyles><cellStyle xfId='9' builtinId='0'/></cellStyles>")), (15., 15.));
    }
}
