//! What LibreOffice says of the pages of a sheet and Excel does not (their name, their background and border,
//! the size of their headers…) and of the settings of the calculation, carried in the XLSX (`text::kept`).
use crate::text::kept::{Kept, Row};
use ooxml::xml::{escape as escaped, Node};

static PAGE: &[Row] = &[
    ("style:scale-to", 1, "100%"),
    ("style:scale-to-pages", 1, ""),
    ("style:scale-to-X", 1, ""),
    ("style:scale-to-Y", 1, ""),
    ("style:print", 2, ""),
    ("style:num-format", 3, "1"),
    ("style:num-letter-sync", 3, "false"),
    ("fo:background-color", 4, "transparent"),
    ("fo:border-top", 5, "none"),
    ("fo:border-bottom", 5, "none"),
    ("fo:border-left", 5, "none"),
    ("fo:border-right", 5, "none"),
    ("style:border-line-width-top", 5, ""),
    ("style:border-line-width-bottom", 5, ""),
    ("style:border-line-width-left", 5, ""),
    ("style:border-line-width-right", 5, ""),
    ("fo:padding-top", 6, "0cm"),
    ("fo:padding-bottom", 6, "0cm"),
    ("fo:padding-left", 6, "0cm"),
    ("fo:padding-right", 6, "0cm"),
    ("style:shadow", 7, "none"),
    ("style:writing-mode", 8, "lr-tb"),
];
/// Of a header or a footer.
static ZONE: &[Row] = &[
    ("fo:min-height", 1, ""),
    ("svg:height", 1, ""),
    ("fo:margin-top", 1, ""),
    ("fo:margin-bottom", 1, ""),
    ("style:dynamic-spacing", 1, "false"),
    ("fo:margin-left", 2, "0cm"),
    ("fo:margin-right", 2, "0cm"),
    ("fo:border-top", 3, "none"),
    ("fo:border-bottom", 3, "none"),
    ("fo:border-left", 3, "none"),
    ("fo:border-right", 3, "none"),
    ("style:border-line-width-top", 3, ""),
    ("style:border-line-width-bottom", 3, ""),
    ("style:border-line-width-left", 3, ""),
    ("style:border-line-width-right", 3, ""),
    ("fo:padding-top", 4, "0cm"),
    ("fo:padding-bottom", 4, "0cm"),
    ("fo:padding-left", 4, "0cm"),
    ("fo:padding-right", 4, "0cm"),
    ("style:shadow", 5, "none"),
    ("fo:background-color", 6, "transparent"),
];
/// The page and its two zones: where they are in the layout and in `pageSetup`.
const PARTS: [(&str, &str, &[Row]); 3] = [("page-layout-properties", "page", PAGE), ("header-style", "header", ZONE), ("footer-style", "footer", ZONE)];
const USAGE: [&str; 3] = ["left", "right", "mirrored"];

/// The attributes of `pageSetup` for a layout and a master page, that would come back as `seen`.
pub(super) fn xlsx(layout: Option<&Node>, master: &Node, seen: &[String; 3]) -> String {
    let mut o = String::new();
    let name = master.attr("display-name").or(master.attr("name")).filter(|n| *n != "Default" && n.chars().count() < 200);
    if let Some(n) = name {
        o += &format!(" ro:style=\"{}\"", escaped(n));
    }
    let Some(d) = layout else { return o };
    if let Some(u) = d.attr("page-usage").filter(|u| USAGE.contains(u)) {
        o += &format!(" ro:usage=\"{u}\"");
    }
    for ((e, name, table), seen) in PARTS.iter().zip(seen) {
        let x = d.child(e).and_then(|x| if *name == "page" { Some(x) } else { x.child("header-footer-properties") });
        if let Some(x) = x {
            o += &Kept::from_attrs(table, x.attributes(), &[], || seen.clone()).attr(name);
        }
    }
    o
}
/// Puts in what is written for a sheet what its `pageSetup` keeps.
pub(super) fn put(setup: Option<&Node>, o: &mut [String; 3]) {
    let Some(p) = setup else { return };
    for ((_, name, table), x) in PARTS.iter().zip(o) {
        if let Some(v) = p.plain_attr(&format!("ro:{name}")){
            Kept::from_word(table, v).put(table, x);
        }
    }
}
/// The name of its style, and which pages it is for.
pub(super) fn name(setup: Option<&Node>) -> (Option<&str>, Option<&'static str>) {
    let of = |k: &str| setup.and_then(|p| p.plain_attr(k));
    (of("ro:style").filter(|n| !n.is_empty() && *n != "Default" && n.chars().count() < 200), USAGE.into_iter().find(|u| of("ro:usage") == Some(u)))
}

/// The settings of the calculation: what LibreOffice understands when they are not there, and what goes for those of Excel.
const SETTINGS: [(&str, &str, &str); 7] = [
    ("case-sensitive", "true", "false"),
    ("precision-as-shown", "false", "false"),
    ("search-criteria-must-apply-to-whole-cell", "true", "true"),
    ("automatic-find-labels", "true", "true"),
    ("use-regular-expressions", "true", "false"),
    ("use-wildcards", "false", "true"),
    ("null-year", "1930", "1930"),
];
/// Those of an ODS, as an attribute of `calcPr`.
pub(super) fn settings_xlsx(n: &Node) -> String {
    // Excel says this one too, with another name.
    let shown = if n.attr("precision-as-shown") == Some("true") { " fullPrecision=\"0\"" } else { "" };
    let v: Vec<String> = SETTINGS.iter().map(|s| (s, n.attr(s.0).unwrap_or(s.1))).filter(|(s, x)| *x != s.2 && good(s.0, x) && s.0 != "precision-as-shown").map(|(s, x)| format!("{}={x}", s.0)).collect();
    shown.to_string() + &if v.is_empty() { String::new() } else { format!(" ro:settings=\"{}\"", v.join(";")) }
}
fn good(k: &str, x: &str) -> bool {
    if k == "null-year" { x.len() <= 5 && x.bytes().all(|b| b.is_ascii_digit()) } else { matches!(x, "true" | "false") }
}
/// The attributes of `table:calculation-settings`.
pub(super) fn settings_odf(calc: Option<&Node>) -> String {
    let kept = calc.and_then(|c| c.plain_attr("ro:settings")).unwrap_or("");
    let shown = calc.is_some_and(|c| matches!(c.attr("fullPrecision"), Some("0" | "false")));
    let of = |k: &str| if k == "precision-as-shown" && shown { Some("true") } else { None }.or_else(|| kept.split(';').take(20).filter_map(|x| x.split_once('=')).find(|x| x.0 == k && good(k, x.1)).map(|x| x.1));
    SETTINGS.iter().map(|s| (s, of(s.0).unwrap_or(s.2))).filter(|(s, x)| *x != s.1).map(|(s, x)| format!(" table:{}=\"{x}\"", s.0)).collect()
}
