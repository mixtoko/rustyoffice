//! Sparklines: the extension of Excel 2010 to `calcext:sparkline-groups`, and back.
use super::{color_hex, escaped, formulas};
use ooxml::theme::Color;
use ooxml::xml::Node;
use std::fmt::Write;

const COLORS: [(&str, &str); 8] = [
    ("colorSeries", "color-series"),
    ("colorNegative", "color-negative"),
    ("colorAxis", "color-axis"),
    ("colorMarkers", "color-markers"),
    ("colorFirst", "color-first"),
    ("colorLast", "color-last"),
    ("colorHigh", "color-high"),
    ("colorLow", "color-low"),
];
const FLAGS: [(&str, &str); 9] = [
    ("markers", "markers"),
    ("high", "high"),
    ("low", "low"),
    ("first", "first"),
    ("last", "last"),
    ("negative", "negative"),
    ("displayXAxis", "display-x-axis"),
    ("displayHidden", "display-hidden"),
    ("rightToLeft", "right-to-left"),
];
const MAX: usize = 100_000;

/// The groups of an `extLst`. `address` turns a reference of Excel into one of ODF.
pub fn odf(ext: &Node, sheet: &str, color: &dyn Fn(&Node) -> Option<Color>) -> String {
    let mut o = String::new();
    let on = |g: &Node, k: &str| g.attr(k).is_some_and(|v| v == "1" || v == "true");
    ext.walk(&mut |g| {
        if !g.is("sparklineGroup") || o.len() > 50_000_000 {
            return;
        }
        let kind = match g.attr("type") {
            Some("column") => "column",
            Some("stacked") => "stacked",
            _ => "line",
        };
        let mut a = format!("calcext:type=\"{kind}\" calcext:line-width=\"{}pt\" calcext:display-empty-cells-as=\"{}\"", g.num::<f64>("lineWeight").unwrap_or(0.75).clamp(0., 100.), escaped(g.attr("displayEmptyCellsAs").unwrap_or("zero")));
        for (x, y) in FLAGS {
            if on(g, x) {
                let _ = write!(a, " calcext:{y}=\"true\"");
            }
        }
        for (x, y) in [("minAxisType", "min-axis-type"), ("maxAxisType", "max-axis-type"), ("manualMin", "manual-min"), ("manualMax", "manual-max")] {
            if let Some(v) = g.attr(x) {
                let _ = write!(a, " calcext:{y}=\"{}\"", escaped(v));
            }
        }
        for (x, y) in COLORS {
            if let Some(c) = g.child(x).and_then(color) {
                let _ = write!(a, " calcext:{y}=\"#{:06x}\"", c & 0xFFFFFF);
            }
        }
        let mut v = String::new();
        for s in g.child("sparklines").into_iter().flat_map(|l| l.all_items("sparkline")).take(MAX) {
            let (Some(f), Some(r)) = (s.child("f"), s.child("sqref")) else { continue };
            let (Some(data), Some(at)) = (address(f.text.trim(), sheet), address(r.text.trim(), sheet)) else { continue };
            let _ = write!(v, "<calcext:sparkline calcext:cell-address=\"{}\" calcext:data-range=\"{}\"/>", escaped(&at), escaped(&data));
        }
        if !v.is_empty() {
            let _ = write!(o, "<calcext:sparkline-group {a}><calcext:sparklines>{v}</calcext:sparklines></calcext:sparkline-group>");
        }
    });
    if o.is_empty() { o } else { format!("<calcext:sparkline-groups>{o}</calcext:sparkline-groups>") }
}
/// `Hoja!A1:B2` or `A1` as `Hoja.A1:Hoja.B2`.
fn address(t: &str, sheet: &str) -> Option<String> {
    let (name, r) = match t.rsplit_once('!') {
        Some((n, r)) => (n.trim_start_matches('\'').trim_end_matches('\'').replace("''", "'"), r),
        None => (sheet.to_string(), t),
    };
    let quoted = super::write_ods::sheet_address(&name);
    let v: Vec<String> = r.replace('$', "").split(':').map(|c| format!("{quoted}.{c}")).collect();
    (v.len() <= 2 && r.len() < 40).then(|| v.join(":"))
}

/// `extLst` of a sheet for the `calcext:sparkline-groups` of its table.
pub fn xlsx(n: &Node) -> String {
    let mut o = String::new();
    for g in n.all_items("sparkline-group").take(MAX) {
        let mut v = String::new();
        for s in g.child("sparklines").into_iter().flat_map(|l| l.all_items("sparkline")).take(MAX) {
            let (Some(at), Some(data)) = (s.attr("cell-address"), s.attr("data-range")) else { continue };
            let (Ok(at), Ok(data)) = (formulas::address_to_excel(at), formulas::address_to_excel(data)) else { continue };
            let at = at.rsplit('!').next().unwrap_or("").replace('$', "");
            let _ = write!(v, "<x14:sparkline><xm:f>{}</xm:f><xm:sqref>{}</xm:sqref></x14:sparkline>", escaped(&data.replace('$', "")), escaped(&at));
        }
        if v.is_empty() {
            continue;
        }
        let mut a = String::new();
        match g.attr("type") {
            Some("column") => a += " type=\"column\"",
            Some("stacked") => a += " type=\"stacked\"",
            _ => {}
        }
        if let Some(w) = g.attr("line-width").and_then(super::points) {
            let _ = write!(a, " lineWeight=\"{}\"", super::short(w));
        }
        for (x, y) in FLAGS {
            if g.attr(y) == Some("true") {
                let _ = write!(a, " {x}=\"1\"");
            }
        }
        for (x, y) in [("displayEmptyCellsAs", "display-empty-cells-as"), ("minAxisType", "min-axis-type"), ("maxAxisType", "max-axis-type"), ("manualMin", "manual-min"), ("manualMax", "manual-max")] {
            if let Some(v) = g.attr(y).filter(|v| *v != "individual") {
                let _ = write!(a, " {x}=\"{}\"", escaped(v));
            }
        }
        let _ = write!(o, "<x14:sparklineGroup{a}>");
        for (x, y) in COLORS {
            if let Some(c) = g.attr(y).and_then(color_hex) {
                let _ = write!(o, "<x14:{x} rgb=\"FF{c}\"/>");
            }
        }
        let _ = write!(o, "<x14:sparklines>{v}</x14:sparklines></x14:sparklineGroup>");
    }
    if o.is_empty() {
        return o;
    }
    format!("<extLst><ext xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\" uri=\"{{05C60535-1F16-4fd2-B633-F4F36F0B64E0}}\"><x14:sparklineGroups xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\">{o}</x14:sparklineGroups></ext></extLst>")
}
