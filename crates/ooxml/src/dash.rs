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
/// The longest dash or gap, in widths of the line.
pub const LONGEST: f64 = 100.;
/// A dash and a gap that are those of none with a name, in hundredths of the width of the line.
pub fn own_of(long: f64, gap: f64) -> Option<(u16, u16)> {
    let named = DASHES.iter().any(|d| d.1 == 0 && (d.2 - long).abs() < 0.05 && (d.3 - gap).abs() < 0.05);
    let part = |v: f64| (v.min(LONGEST) * 100.).round() as u16;
    // Without a gap it is as whole, and without a dash there is nothing to see.
    (!named && long >= 0.05 && gap >= 0.05).then(|| (part(long), part(gap)))
}
/// The same for the pairs of a file: all of them have to be alike.
fn own_lengths(v: &[(f64, f64)], round: bool) -> Option<(u16, u16)> {
    let (long, gap) = *v.first()?;
    if v.iter().any(|x| (x.0 - long).abs() > 0.01 || (x.1 - gap).abs() > 0.01) {
        return None;
    }
    // One with a name as LibreOffice writes it with round ends: 4.99 and 2.01, not 5 and 2.
    if round && DASHES.iter().any(|d| d.1 == 0 && (d.2 + 0.99 - long).abs() < 0.005 && (d.3 - 0.99 - gap).abs() < 0.005) {
        return None;
    }
    own_of(long, gap)
}
/// The dash and the gap of an `a:ln` that has its own, in hundredths of its width.
pub fn own(ln: &Node) -> Option<(u16, u16)> {
    let v: Vec<(f64, f64)> = ln.child("custDash").filter(|_| ln.child("prstDash").is_none())?.all_items("ds").take(MOST).map(|s| (length(s.attr("d")), length(s.attr("sp")))).collect();
    own_lengths(&v, ln.attr("cap") == Some("rnd"))
}
/// The same in a tree that is edited.
pub fn own_elem(ln: &Elem) -> Option<(u16, u16)> {
    let v: Vec<(f64, f64)> = ln.child("custDash").filter(|_| ln.child("prstDash").is_none())?.elems().filter(|e| e.is("ds")).take(MOST).map(|s| (length(s.attr("d").as_deref()), length(s.attr("sp").as_deref()))).collect();
    own_lengths(&v, ln.attr("cap").as_deref() == Some("rnd"))
}
/// The `custDash` of those, with the prefix of the file.
pub fn own_xml(pa: &str, (long, gap): (u16, u16)) -> String {
    format!("<{pa}:custDash><{pa}:ds d=\"{}\" sp=\"{}\"/></{pa}:custDash>", long as u32 * 1000, gap as u32 * 1000)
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
            assert_eq!(own(&Node::read(x.as_bytes()).unwrap()), None, "{x}");
            assert_eq!(of_elem(&crate::tree::Tree::read(x.as_bytes()).unwrap().root).as_deref(), Some(name), "{x}");
        }
        let n = |x: &str| Node::read(x.as_bytes()).unwrap();
        assert_eq!(of(&n("<ln><custDash/></ln>")), None);
        assert_eq!(of(&n("<ln/>")), None);
        assert_eq!(of(&n("<ln><prstDash val=\"solid\"/></ln>")), Some("solid"));
    }
    #[test]
    fn those_of_its_own() {
        let ln = |cap: &str, v: &str| format!("<a:ln xmlns:a=\"a\"{cap}><a:custDash>{v}</a:custDash></a:ln>");
        for (cap, v, want) in [
            ("", "<a:ds d=\"600000\" sp=\"250000\"/>", Some((600, 250))),
            (" cap=\"rnd\"", "<a:ds d=\"600000\" sp=\"250000\"/>", Some((600, 250))),
            (" cap=\"rnd\"", "<a:ds d=\"500000\" sp=\"200000\"/>", Some((500, 200))),
            ("", "<a:ds d=\"50%\" sp=\"1250%\"/><a:ds d=\"50000\" sp=\"1250000\"/>", Some((50, 1250))),
            // With a name, with dots, without a gap, and out of all measure.
            ("", "<a:ds d=\"400000\" sp=\"300000\"/>", None),
            ("", "<a:ds d=\"600000\" sp=\"250000\"/><a:ds d=\"100000\" sp=\"250000\"/>", None),
            ("", "<a:ds d=\"600000\" sp=\"0\"/>", None),
            ("", "<a:ds d=\"-5\" sp=\"x\"/>", None),
            ("", "", None),
            ("", "<a:ds d=\"1e300\" sp=\"200000\"/>", Some((10_000, 200))),
        ] {
            let x = ln(cap, v);
            assert_eq!(own(&Node::read(x.as_bytes()).unwrap()), want, "{x}");
            assert_eq!(own_elem(&crate::tree::Tree::read(x.as_bytes()).unwrap().root), want, "{x}");
            if let Some(d) = want {
                let x = ln(cap, &own_xml("a", d).replace("<a:custDash>", "").replace("</a:custDash>", ""));
                assert_eq!(own(&Node::read(x.as_bytes()).unwrap()), want, "{x}");
            }
        }
    }
}
