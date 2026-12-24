//! Dashes of a line: those with a name (`a:prstDash`) and the ones with lengths of their own
//! (`a:custDash`), which LibreOffice writes when the ends of the line are round or square.
use crate::tree::Elem;
use crate::xml::Node;

/// Name, dots after the long dash, length of this one and gap, in widths of the line.
pub const DASHES: [(&str, u32, f64, f64); 10] = [
    ("sysDot", 0, 1., 1.),
    ("dot", 0, 1., 3.),
    ("dash", 0, 4., 3.),
    ("dashDot", 1, 4., 3.),
    ("lgDash", 0, 8., 3.),
    ("lgDashDot", 1, 8., 3.),
    ("lgDashDotDot", 2, 8., 3.),
    ("sysDash", 0, 3., 1.),
    ("sysDashDot", 1, 3., 1.),
    ("sysDashDotDot", 2, 3., 1.),
];

/// The nearest to a dash `long` widths of the line, `dots` dots after it and gaps of `gap`, and how far it is.
fn near(dots: u32, long: f64, gap: f64) -> (&'static str, f64) {
    let far = |d: &(&str, u32, f64, f64)| (d.1 as f64 - dots.min(2) as f64).abs() * 100. + (d.2 - long.min(12.)).abs() * 2. + (d.3 - gap.min(4.)).abs();
    DASHES.iter().map(|d| (d.0, far(d))).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or(("dash", 0.))
}
pub fn nearest(dots: u32, long: f64, gap: f64) -> &'static str {
    near(dots, long, gap).0
}
/// The nearest to these dashes, each with the gap after it, in widths of the line.
fn of_lengths(v: &[(f64, f64)], round: bool) -> &'static str {
    let long = v.iter().map(|x| x.0).fold(0., f64::max);
    let dots = v.iter().filter(|x| x.0 < long * 0.5).count() as u32;
    let gap = v.first().map_or(0., |f| f.1);
    let said = near(dots, long, gap);
    // LibreOffice adds the round ends to the dashes, and takes them from the gaps.
    let without = near(dots, long - 0.99, gap + 0.99);
    if round && without.1 < said.1 { without.0 } else { said.0 }
}
const MOST: usize = 8;
fn length(v: Option<&str>) -> f64 {
    // Thousandths of a percent, or a percentage.
    let v = v.unwrap_or("0");
    v.strip_suffix('%').map_or_else(|| v.parse::<f64>().map(|v| v / 100_000.), |p| p.parse::<f64>().map(|v| v / 100.)).ok().filter(|v| v.is_finite()).unwrap_or(0.).max(0.)
}
/// The name of the dash of an `a:ln`, or that of the nearest. `None` if it does not say it.
pub fn of(ln: &Node) -> Option<&str> {
    if let Some(d) = ln.child("prstDash") {
        return d.attr("val");
    }
    let v: Vec<(f64, f64)> = ln.child("custDash")?.all_items("ds").take(MOST).map(|s| (length(s.attr("d")), length(s.attr("sp")))).collect();
    (!v.is_empty()).then(|| of_lengths(&v, ln.attr("cap") == Some("rnd")))
}
/// The same in a tree that is edited.
pub fn of_elem(ln: &Elem) -> Option<String> {
    if let Some(d) = ln.child("prstDash") {
        return d.attr("val");
    }
    let v: Vec<(f64, f64)> = ln.child("custDash")?.elems().filter(|e| e.is("ds")).take(MOST).map(|s| (length(s.attr("d").as_deref()), length(s.attr("sp").as_deref()))).collect();
    (!v.is_empty()).then(|| of_lengths(&v, ln.attr("cap").as_deref() == Some("rnd")).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What LibreOffice writes for each, with round and with square ends.
    #[test]
    fn those_of_libreoffice_with_other_ends() {
        let ds = |v: &[(u32, u32)]| v.iter().map(|(d, s)| format!("<a:ds d=\"{d}\" sp=\"{s}\"/>")).collect::<String>();
        for (name, cap, v) in [
            ("lgDash", "rnd", &[(899_000, 201_000)][..]),
            ("lgDash", "sq", &[(800_000, 300_000)]),
            ("dash", "rnd", &[(499_000, 201_000)]),
            ("dash", "sq", &[(400_000, 300_000)]),
            ("sysDot", "rnd", &[(100_000, 1_000)]),
            ("sysDot", "sq", &[(100_000, 100_000)]),
            ("dashDot", "rnd", &[(499_000, 201_000), (199_000, 201_000)]),
            ("dashDot", "sq", &[(400_000, 300_000), (100_000, 300_000)]),
            ("lgDashDotDot", "rnd", &[(899_000, 201_000), (199_000, 201_000), (199_000, 201_000)]),
            ("lgDashDotDot", "sq", &[(800_000, 300_000), (100_000, 300_000), (100_000, 300_000)]),
        ] {
            let x = format!("<a:ln xmlns:a=\"a\" cap=\"{cap}\"><a:custDash>{}</a:custDash></a:ln>", ds(v));
            assert_eq!(of(&Node::read(x.as_bytes()).unwrap()), Some(name), "{x}");
            assert_eq!(of_elem(&crate::tree::Tree::read(x.as_bytes()).unwrap().root).as_deref(), Some(name), "{x}");
        }
        let n = |x: &str| Node::read(x.as_bytes()).unwrap();
        assert_eq!(of(&n("<ln><custDash/></ln>")), None);
        assert_eq!(of(&n("<ln/>")), None);
        assert_eq!(of(&n("<ln><prstDash val=\"solid\"/></ln>")), Some("solid"));
    }
}
