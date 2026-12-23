//! What a data bar has besides its two ends and its colour: in ODF, attributes; in Excel, a twin
//! rule in the `extLst` of the sheet.
use super::formulas;
use super::*;
use ooxml::theme::Color;
use ooxml::xml::Node;
use std::fmt::Write as _;

pub const X14: &str = "http://schemas.microsoft.com/office/spreadsheetml/2009/9/main";

/// The twin rule of a `calcext:data-bar`.
pub fn x14(c: &Node, id: &str, sqref: &str) -> String {
    let length = |k: &str, d: f64| c.num::<f64>(k).unwrap_or(d).clamp(0., 100.);
    let mut o = format!(
        "<x14:conditionalFormatting xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\"><x14:cfRule type=\"dataBar\" id=\"{id}\"><x14:dataBar minLength=\"{}\" maxLength=\"{}\" gradient=\"{}\" axisPosition=\"{}\">",
        length("min-length", 0.),
        length("max-length", 100.),
        (c.attr("gradient") != Some("false")) as u8,
        match c.attr("axis-position") {
            Some("none") => "none",
            Some("middle") => "middle",
            _ => "automatic",
        }
    );
    for e in c.all_items("formatting-entry").take(2) {
        let kind = match e.attr("type").unwrap_or("") {
            "auto-minimum" => "autoMin",
            "auto-maximum" => "autoMax",
            "minimum" => "min",
            "maximum" => "max",
            t @ ("percent" | "percentile" | "formula") => t,
            _ => "num",
        };
        let v = e.attr("value").unwrap_or("0");
        let _ = match kind {
            "autoMin" | "autoMax" | "min" | "max" => write!(o, "<x14:cfvo type=\"{kind}\"/>"),
            "formula" => write!(o, "<x14:cfvo type=\"formula\"><xm:f>{}</xm:f></x14:cfvo>", escaped(&formulas::to_excel(&format!("of:={v}")).unwrap_or_else(|_| "0".into()))),
            _ => write!(o, "<x14:cfvo type=\"{kind}\"><xm:f>{}</xm:f></x14:cfvo>", escaped(v)),
        };
    }
    for (k, tag, other) in [("negative-color", "negativeFillColor", "FF0000"), ("axis-color", "axisColor", "000000")] {
        let _ = write!(o, "<x14:{tag} rgb=\"FF{}\"/>", c.attr(k).and_then(color_hex).unwrap_or_else(|| other.into()));
    }
    let _ = write!(o, "</x14:dataBar></x14:cfRule><xm:sqref>{sqref}</xm:sqref></x14:conditionalFormatting>");
    o
}
/// A rule with the icons that only the extension of the sheet can have. `at`: its number and priority.
pub fn x14_icons(c: &Node, set: &str, more: &str, at: (usize, usize), sqref: &str) -> String {
    let mut o = format!(
        "<x14:conditionalFormatting xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\"><x14:cfRule type=\"iconSet\" priority=\"{}\" id=\"{{00000000-0000-4000-8000-{:012X}}}\"><x14:iconSet iconSet=\"{set}\"{more}>",
        at.1, at.0
    );
    for e in c.all_items("formatting-entry").take(5) {
        let v = e.attr("value").unwrap_or("0");
        let kind = match e.attr("type").unwrap_or("") {
            t @ ("percent" | "percentile" | "formula") => t,
            _ => "num",
        };
        let v = if kind == "formula" { formulas::to_excel(&format!("of:={v}")).unwrap_or_else(|_| "0".into()) } else { v.to_string() };
        let _ = write!(o, "<x14:cfvo type=\"{kind}\"{}><xm:f>{}</xm:f></x14:cfvo>", if e.attr("gte") == Some("false") { " gte=\"0\"" } else { "" }, escaped(&v));
    }
    let _ = write!(o, "</x14:iconSet></x14:cfRule><xm:sqref>{sqref}</xm:sqref></x14:conditionalFormatting>");
    o
}
/// The `extLst` of a sheet with its twin rules and what it had already.
pub fn ext_list(rules: &str, other: &str) -> String {
    if rules.is_empty() {
        return other.to_string();
    }
    let other = other.strip_prefix("<extLst>").and_then(|o| o.strip_suffix("</extLst>")).unwrap_or("");
    format!("<extLst><ext xmlns:x14=\"{X14}\" uri=\"{{78C0D931-6437-407d-A8EE-F0AAD7539E65}}\"><x14:conditionalFormattings>{rules}</x14:conditionalFormattings></ext>{other}</extLst>")
}

/// The `calcext:data-bar` of a rule. `ext`: the `extLst` of its sheet.
pub fn odf(rule: &Node, bar: &Node, ext: Option<&Node>, color: &dyn Fn(&Node) -> Option<Color>, threshold: &dyn Fn(&Node) -> (String, &'static str)) -> String {
    let mut id = None;
    if let Some(e) = rule.child("extLst") {
        e.walk(&mut |x| id = id.take().or(x.is("id").then(|| x.text.trim())));
    }
    let mut twin = None;
    if let (Some(e), Some(id)) = (ext, id) {
        e.walk(&mut |x| twin = twin.or(x.child("dataBar").filter(|_| x.attr("id") == Some(id))));
    }
    let e = twin.unwrap_or(bar);
    let hex = |c: Color| format!("#{:06x}", c & 0xFFFFFF);
    let own = bar.child("color").and_then(color).unwrap_or(0x638EC6);
    let own = e.child("fillColor").and_then(color).unwrap_or(own);
    let on = |k: &str| e.attr(k).is_some_and(|v| v == "1" || v == "true");
    let negative = if on("negativeBarColorSameAsPositive") { own } else { e.child("negativeFillColor").and_then(color).unwrap_or(0xFF0000) };
    let mut o = format!(
        "<calcext:data-bar calcext:min-length=\"{}\" calcext:max-length=\"{}\" calcext:positive-color=\"{}\" calcext:negative-color=\"{}\" calcext:axis-color=\"{}\"",
        e.num::<f64>("minLength").unwrap_or(10.).clamp(0., 100.),
        e.num::<f64>("maxLength").unwrap_or(90.).clamp(0., 100.),
        hex(own),
        hex(negative),
        hex(e.child("axisColor").and_then(color).unwrap_or(0))
    );
    // Without a twin, those of Excel 2007, which have no axis.
    match e.attr("axisPosition").or(twin.is_none().then_some("none")) {
        Some(p @ ("none" | "middle")) => {
            let _ = write!(o, " calcext:axis-position=\"{p}\"");
        }
        _ => {}
    }
    if e.attr("gradient").is_some_and(|v| v == "0" || v == "false") {
        o.push_str(" calcext:gradient=\"false\"");
    }
    if bar.attr("showValue").is_some_and(|v| v == "0" || v == "false") {
        o.push_str(" calcext:show-value=\"false\"");
    }
    o.push('>');
    for v in e.all_items("cfvo").take(2) {
        let (val, kind) = match v.attr("type") {
            Some("autoMin") => ("0".into(), "auto-minimum"),
            Some("autoMax") => ("0".into(), "auto-maximum"),
            _ => threshold(v),
        };
        let _ = write!(o, "<calcext:formatting-entry calcext:value=\"{}\" calcext:type=\"{kind}\"/>", escaped(&val));
    }
    o + "</calcext:data-bar>"
}
