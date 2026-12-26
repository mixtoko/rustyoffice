//! What Excel says of a workbook, of its sheets and of its names and OpenDocument has no word for,
//! carried through an ODS as it was. It is the engine of the slides (`ppt_kept`) with other tables.
//!
//! What says how a cell looks goes in its style instead, in attributes of its own.
use super::escaped;
use crate::slides::ppt_kept::{self, Own, Rule, NONE};
use crate::text::word_kept::content;
use ooxml::theme::{Color, Theme};
use ooxml::xml::Node;

/// What is said when nobody says it.
const ON: &[&str] = &["1", "true"];
const OFF: &[&str] = &["0", "false"];

static PAGE_SAYS: Rule = Rule { name: "pageSetUpPr", attrs: &["autoPageBreaks"], usual: &[("autoPageBreaks", ON)], ..NONE };
static SHEET_SAYS: Rule = Rule {
    name: "sheetPr",
    attrs: &["codeName", "enableFormatConditionsCalculation", "transitionEvaluation", "transitionEntry", "syncHorizontal", "syncVertical", "syncRef", "published"],
    whole: &["tabColor"],
    inside: &[&PAGE_SAYS],
    order: &["tabColor", "outlinePr", "pageSetUpPr"],
    usual: &[("enableFormatConditionsCalculation", ON), ("transitionEvaluation", OFF), ("transitionEntry", OFF), ("syncHorizontal", OFF), ("syncVertical", OFF), ("published", ON)],
    ..NONE
};
static VIEW: Rule = Rule {
    name: "sheetView",
    attrs: &["showRuler", "showOutlineSymbols", "defaultGridColor", "showWhiteSpace", "colorId", "zoomScalePageLayoutView", "windowProtection"],
    whole: &["selection"],
    there: true,
    usual: &[("showRuler", ON), ("showOutlineSymbols", ON), ("defaultGridColor", ON), ("showWhiteSpace", ON), ("colorId", &["64"]), ("zoomScalePageLayoutView", &["0"]), ("windowProtection", OFF)],
    ..NONE
};
static VIEWS: Rule = Rule { name: "sheetViews", inside: &[&VIEW], there: true, ..NONE };
static ROWS: Rule = Rule { name: "sheetFormatPr", attrs: &["baseColWidth", "thickTop", "thickBottom"], there: true, usual: &[("baseColWidth", &["8", "10"]), ("thickTop", OFF), ("thickBottom", OFF)], ..NONE };
/// What goes before the cells.
pub(super) static HEAD: Rule = Rule { name: "worksheet", inside: &[&SHEET_SAYS, &VIEWS, &ROWS], order: &["sheetPr", "dimension", "sheetViews", "sheetFormatPr", "cols"], ..NONE };

static CHECKS: Rule = Rule { name: "dataValidations", attrs: &["disablePrompts", "xWindow", "yWindow"], there: true, usual: &[("disablePrompts", OFF)], ..NONE };
static PRINTED: Rule = Rule { name: "pageSetup", attrs: &["copies", "horizontalDpi", "verticalDpi"], there: true, usual: &[("copies", &["1"]), ("horizontalDpi", &["600"]), ("verticalDpi", &["600"])], ..NONE };
static MARGINAL: Rule = Rule { name: "headerFooter", attrs: &["scaleWithDoc", "alignWithMargins"], there: true, usual: &[("scaleWithDoc", ON), ("alignWithMargins", ON)], ..NONE };
/// What goes after them.
#[rustfmt::skip]
pub(super) static TAIL: Rule = Rule {
    name: "worksheet",
    whole: &["protectedRanges", "sortState", "dataConsolidate", "cellWatches", "ignoredErrors"],
    inside: &[&CHECKS, &PRINTED, &MARGINAL],
    order: &[
        "sheetCalcPr", "sheetProtection", "protectedRanges", "scenarios", "autoFilter", "sortState", "dataConsolidate", "customSheetViews", "mergeCells", "phoneticPr", "conditionalFormatting", "dataValidations",
        "hyperlinks", "printOptions", "pageMargins", "pageSetup", "headerFooter", "rowBreaks", "colBreaks", "customProperties", "cellWatches", "ignoredErrors",
    ],
    ..NONE
};

static SHARING: Rule = Rule { name: "fileSharing", attrs: &["readOnlyRecommended", "reservationPassword", "algorithmName", "hashValue", "saltValue", "spinCount"], usual: &[("readOnlyRecommended", OFF)], ..NONE };
static BOOK_SAYS: Rule = Rule {
    name: "workbookPr",
    attrs: &[
        "showObjects", "showBorderUnselectedTables", "filterPrivacy", "promptedSolutions", "showInkAnnotation", "backupFile", "saveExternalLinkValues", "updateLinks", "codeName", "hidePivotFieldList",
        "showPivotChartFilter", "allowRefreshQuery", "publishItems", "checkCompatibility", "autoCompressPictures", "refreshAllConnections",
    ],
    there: true,
    usual: &[
        ("showObjects", &["all"]), ("showBorderUnselectedTables", ON), ("filterPrivacy", OFF), ("promptedSolutions", OFF), ("showInkAnnotation", ON), ("backupFile", OFF), ("saveExternalLinkValues", ON),
        ("updateLinks", &["userSet"]), ("hidePivotFieldList", OFF), ("showPivotChartFilter", OFF), ("allowRefreshQuery", OFF), ("publishItems", OFF), ("checkCompatibility", OFF), ("autoCompressPictures", ON),
        ("refreshAllConnections", OFF),
    ],
    ..NONE
};
static LOCKED: Rule = Rule { name: "workbookProtection", attrs: &["lockWindows", "lockRevision"], usual: &[("lockWindows", OFF), ("lockRevision", OFF)], ..NONE };
static WINDOW: Rule = Rule {
    name: "workbookView",
    attrs: &["minimized", "showHorizontalScroll", "showVerticalScroll", "showSheetTabs", "firstSheet", "tabRatio", "autoFilterDateGrouping"],
    there: true,
    usual: &[("minimized", OFF), ("showHorizontalScroll", ON), ("showVerticalScroll", ON), ("showSheetTabs", ON), ("firstSheet", &["0"]), ("tabRatio", &["600"]), ("autoFilterDateGrouping", ON)],
    ..NONE
};
static WINDOWS: Rule = Rule { name: "bookViews", inside: &[&WINDOW], there: true, ..NONE };
static CALCULATION: Rule = Rule {
    name: "calcPr",
    attrs: &["calcMode", "fullCalcOnLoad", "refMode", "calcCompleted", "calcOnSave", "concurrentCalc", "concurrentManualCount", "forceFullCalc"],
    there: true,
    usual: &[("calcMode", &["auto", "manual"]), ("fullCalcOnLoad", OFF), ("refMode", &["A1"]), ("calcCompleted", ON), ("calcOnSave", ON), ("concurrentCalc", ON), ("forceFullCalc", OFF)],
    ..NONE
};
static RECOVERY: Rule = Rule { name: "fileRecoveryPr", attrs: &["autoRecover"], usual: &[("autoRecover", ON)], ..NONE };
#[rustfmt::skip]
pub(super) static WORKBOOK: Rule = Rule {
    name: "workbook",
    whole: &["functionGroups"],
    inside: &[&SHARING, &BOOK_SAYS, &LOCKED, &WINDOWS, &CALCULATION, &RECOVERY],
    order: &[
        "fileVersion", "fileSharing", "workbookPr", "workbookProtection", "bookViews", "sheets", "functionGroups", "externalReferences", "definedNames", "calcPr", "oleSize", "customWorkbookViews", "pivotCaches",
        "smartTagPr", "smartTagTypes", "webPublishing", "fileRecoveryPr", "webPublishObjects", "extLst",
    ],
    ..NONE
};
/// A name: that of a macro, and what is said of one.
pub(super) static NAME: Rule = Rule {
    name: "definedName",
    attrs: &["customMenu", "description", "help", "statusBar", "function", "vbProcedure", "xlm", "functionGroupId", "shortcutKey", "publishToServer", "workbookParameter"],
    usual: &[("function", OFF), ("vbProcedure", OFF), ("xlm", OFF), ("publishToServer", OFF), ("workbookParameter", OFF)],
    ..NONE
};
/// The filter of a table or of a sheet, and how it is sorted.
static TABLE: Rule = Rule { name: "table", whole: &["autoFilter", "sortState"], order: &["autoFilter", "sortState", "tableColumns", "tableStyleInfo", "extLst"], ..NONE };
/// How a cell is painted.
static PAINT: Rule = Rule { name: "fill", whole: &["patternFill", "gradientFill"], ..NONE };

/// The attribute of an ODS.
pub(super) fn attr(own: &Own) -> String {
    own.as_ref().map_or(String::new(), |s| format!(" ro:excel=\"{}\"", escaped(s)))
}
/// Of a sheet: what goes before the cells and after them, in one.
pub(super) fn of_sheet(w: &Node) -> Own {
    let split = w.path(&["sheetViews", "sheetView", "pane"]).is_some();
    let (a, b) = (ppt_kept::of(&HEAD, Some(w)), ppt_kept::of(&TAIL, Some(w)));
    // Which cells are chosen in each part of a window is not carried.
    let a = a.map(|a| if split { without(&a, "selection") } else { a.to_string() });
    let whole = format!("<worksheet>{}{}</worksheet>", a.as_deref().map_or("", content), b.as_deref().map_or("", content));
    (whole != "<worksheet></worksheet>").then(|| whole.into())
}
/// `s` without the elements of that name, and without what is left empty.
fn without(s: &str, tag: &str) -> String {
    let mut o = String::new();
    let mut left = s;
    while let Some(i) = left.find(&format!("<{tag} ")) {
        o.push_str(&left[..i]);
        let Some(end) = left[i..].find("/>") else { return o };
        left = &left[i + end + 2..];
    }
    o + left
}
pub(super) fn read(rule: &'static Rule, s: Option<&str>) -> Own {
    ppt_kept::from_odf(rule, s)
}
pub(super) fn of(rule: &Rule, x: &Node) -> Own {
    ppt_kept::of(rule, Some(x))
}
/// Puts it over the elements that are written from there on, that are those of one of that rule.
pub(super) fn over(rule: &Rule, own: &Own, start: usize, o: &mut String) {
    if own.is_none() {
        return;
    }
    let name = rule.name;
    let mut s = format!("<{name}>{}</{name}>", &o[start..]);
    ppt_kept::put(rule, own, 0, &mut s, &mut |_| None);
    o.truncate(start);
    o.push_str(content(&s));
}
/// The attributes of a name, as they are written.
pub(super) fn of_name(n: &Node) -> String {
    let own = read(&NAME, n.attr("ro:excel"));
    own.as_deref().and_then(|s| s.strip_prefix("<definedName")?.strip_suffix("/>")).unwrap_or_default().to_string()
}

/// Whether a filter has something that ODF does not say, or says as it is now.
fn filter_wanted(a: &Node) -> bool {
    let mut some = a.child("sortState").is_some();
    for c in a.all_items("filterColumn") {
        some |= ["hiddenButton", "showButton"].iter().any(|k| c.attr(k).is_some());
        some |= c.child("iconFilter").is_some() || c.child("dynamicFilter").is_some() || c.child("filters").is_some_and(|f| f.child("dateGroupItem").is_some() || f.attr("calendarType").is_some());
    }
    some
}
/// By the format of a cell: its number is another one when it comes back.
fn by_format(n: &Node) -> bool {
    let mut any = false;
    n.walk(&mut |x| any |= x.attr("dxfId").is_some());
    any
}
/// Of a sheet or of a table: their filter and, in one of a table, how it is sorted.
pub(super) fn of_filter(filter: &Node, sort: Option<&Node>) -> Own {
    let children: Vec<Node> = [Some(filter).filter(|f| filter_wanted(f)), sort].into_iter().flatten().filter(|n| !by_format(n)).cloned().collect();
    of(&TABLE, &Node::from_parts(b"table", vec![], children, String::new(), 0))
}
pub(super) fn filter(b: &Node) -> Own {
    read(&TABLE, b.attr("ro:excel"))
}
/// What is kept of a filter over that range, without its own element.
pub(super) fn filter_of(own: &Own, reference: &str) -> Option<String> {
    let x = Node::read(own.as_ref()?.as_bytes()).ok()?;
    x.child("autoFilter").filter(|a| a.attr("ref") == Some(reference))?;
    let s = own.as_ref()?;
    let i = s.find("<autoFilter")?;
    Some(s[i..s.find("</autoFilter>")?].split_once('>')?.1.to_string())
}
pub(super) fn sort_of(own: &Own) -> &str {
    let Some(s) = own.as_deref() else { return "" };
    // That of a sheet goes inside its filter.
    let s = s.rsplit_once("</autoFilter>").map_or(content(s), |x| x.1.trim_end_matches("</table>"));
    if s.starts_with("<sortState") { s } else { "" }
}

/// The text of a colour as it says it: one of the theme, or which one it is.
fn color(tag: &str, c: &Node, seen: Option<Color>) -> String {
    if let Some(t) = theme_color(c) {
        return format!("<{tag}{}/>", theme(Some(&t)).unwrap_or_default());
    }
    match seen {
        Some(c) => format!("<{tag} rgb=\"FF{:06X}\"/>", c & 0xFF_FFFF),
        None => format!("<{tag} indexed=\"64\"/>"),
    }
}
/// Which colour of the theme it is, and how light: `4 0.4`.
pub(super) fn theme_color(c: &Node) -> Option<String> {
    let k = c.num::<u8>("theme").filter(|k| *k < 12)?;
    let tint = c.num::<f64>("tint").filter(|t| t.is_finite() && t.abs() <= 1. && *t != 0.);
    Some(tint.map_or(k.to_string(), |t| format!("{k} {t}")))
}
/// The attributes of a colour of `theme_color`.
pub(super) fn theme(s: Option<&str>) -> Option<String> {
    let mut p = s?.split(' ');
    let k = p.next()?.parse::<u8>().ok().filter(|k| *k < 12)?;
    let tint = p.next().and_then(|t| t.parse::<f64>().ok()).filter(|t| t.is_finite() && t.abs() <= 1.).map(|t| format!(" tint=\"{t}\"")).unwrap_or_default();
    Some(format!(" theme=\"{k}\"{tint}"))
}

/// The paint of a cell that is not of one colour, as an attribute of its style. `seen`: which colour
/// one is here.
pub(super) fn paint(fill: &Node, seen: &dyn Fn(&Node) -> Option<Color>) -> Option<String> {
    let mut o = String::from("<fill>");
    if let Some(p) = fill.child("patternFill") {
        o += &format!("<patternFill patternType=\"{}\">", escaped(p.attr("patternType")?));
        for k in ["fgColor", "bgColor"] {
            if let Some(c) = p.child(k) {
                o += &color(k, c, seen(c));
            }
        }
        o += "</patternFill></fill>";
    } else {
        let g = fill.child("gradientFill")?;
        o += "<gradientFill";
        for k in ["type", "degree", "left", "right", "top", "bottom"] {
            if let Some(v) = g.attr(k) {
                o += &format!(" {k}=\"{}\"", escaped(v));
            }
        }
        o.push('>');
        for s in g.all_items("stop").take(100) {
            let c = s.child("color")?;
            o += &format!("<stop position=\"{}\">{}</stop>", s.num::<f64>("position").filter(|v| v.is_finite())?, color("color", c, seen(c)));
        }
        o += "</gradientFill></fill>";
    }
    Some(format!(" ro:fill=\"{}\"", escaped(&read(&PAINT, Some(&o))?)))
}
pub(super) fn painted(s: &str) -> Own {
    read(&PAINT, Some(s))
}

/// What says of a font which one stands for it: its set, its family and which one of the theme it is.
pub(super) fn font(f: &Node, theme: &Theme) -> String {
    let v = |k: &str| f.child(k).and_then(|x| x.attr("val"));
    let mut o = String::new();
    for k in ["charset", "family"] {
        if let Some(n) = v(k).and_then(|v| v.parse::<u8>().ok()) {
            o += &format!("{k}={n} ");
        }
    }
    // With another name it would be another font there.
    let name = v("name").or(v("rFont"));
    if let Some(s) = v("scheme").filter(|s| *s == "major" && name == Some(&theme.major) || *s == "minor" && name == Some(&theme.minor)) {
        o += &format!("scheme={s}");
    }
    o.trim_end().to_string()
}
/// The elements of a font: those that go before its name and after it. `fonts`: those of the theme.
pub(super) fn font_xlsx(s: &str, name: &str, fonts: &[String; 2]) -> String {
    let of = |k: &str| s.split(' ').take(4).filter_map(|p| p.split_once('=')).find(|p| p.0 == k).map(|p| p.1);
    let n = |k: &str, max: u8| of(k).and_then(|v| v.parse::<u8>().ok()).filter(|v| *v <= max).map(|v| format!("<{k} val=\"{v}\"/>")).unwrap_or_default();
    let mut o = n("family", 14) + &n("charset", 255);
    if let Some(k) = of("scheme").filter(|k| *k == "major" && fonts[0] == name || *k == "minor" && fonts[1] == name) {
        o += &format!("<scheme val=\"{k}\"/>");
    }
    o
}

/// The styles of table of a workbook: what they take in the file, with their formats inside.
const MAX_STYLES: usize = 64 << 10;
static FORMAT: Rule = Rule { name: "x", whole: &["font", "numFmt", "fill", "alignment", "border", "protection"], order: &["font", "numFmt", "fill", "alignment", "border", "protection"], ..NONE };
/// Those of a workbook, as an attribute, and the names of those that fit. `n`: its `styleSheet`.
pub(super) fn table_styles(n: &Node) -> (String, Vec<String>) {
    let (mut o, mut names) = (String::new(), vec![]);
    let Some(all) = n.child("tableStyles") else { return (o, names) };
    let formats: Vec<&Node> = n.child("dxfs").iter().flat_map(|x| x.all_items("dxf")).collect();
    for s in all.all_items("tableStyle").take(200) {
        let Some(name) = s.attr("name").filter(|n| !n.is_empty() && n.chars().count() < 256) else { continue };
        let mut one = format!("<style name=\"{}\"", escaped(name));
        for k in ["pivot", "table"] {
            if s.attr(k).is_some_and(|v| OFF.contains(&v)) {
                one += &format!(" {k}=\"0\"");
            }
        }
        one.push('>');
        for e in s.all_items("tableStyleElement").take(40) {
            let Some(kind) = e.attr("type").filter(|k| k.bytes().all(|b| b.is_ascii_alphanumeric())) else { continue };
            let format = e.num::<usize>("dxfId").and_then(|i| of(&FORMAT, formats.get(i)?));
            let size = e.num::<u8>("size").map(|v| format!(" size=\"{v}\"")).unwrap_or_default();
            one += &format!("<e type=\"{kind}\"{size}>{}</e>", format.as_deref().map_or("", content));
        }
        one += "</style>";
        if o.len() + one.len() <= MAX_STYLES {
            o += &one;
            names.push(name.to_string());
        }
    }
    let usual: String = [("defaultTableStyle", "table"), ("defaultPivotStyle", "pivot")]
        .iter()
        .filter_map(|(k, a)| all.attr(k).filter(|v| names.iter().any(|n| n == v) || super::tables_kept::built_in(v) && *v != "TableStyleMedium2" && *v != "TableStyleMedium9").map(|v| format!(" {a}=\"{}\"", escaped(v))))
        .collect();
    if o.is_empty() && usual.is_empty() {
        return (o, names);
    }
    (format!(" ro:table-styles=\"{}\"", escaped(&format!("<s{usual}>{o}</s>"))), names)
}
/// The styles of table of an ODS made from an XLSX.
#[derive(Default)]
pub(super) struct TableStyles {
    pub names: std::collections::HashSet<String>,
    list: String,
    usual: String,
}
impl TableStyles {
    /// `dxfs`: where their formats go.
    pub fn read(s: &str, dxfs: &mut Vec<String>) -> TableStyles {
        let mut o = TableStyles::default();
        let Some(all) = Some(s).filter(|s| s.len() <= 2 * MAX_STYLES).and_then(|s| Node::read(s.as_bytes()).ok()) else { return o };
        for s in all.all_items("style").take(200) {
            let Some(name) = s.attr("name").filter(|n| !n.is_empty() && n.chars().count() < 256) else { continue };
            if !o.names.insert(name.to_string()) {
                continue;
            }
            let (mut inside, mut n) = (String::new(), 0);
            for e in s.all_items("e").take(40) {
                let Some(kind) = e.attr("type").filter(|k| !k.is_empty() && k.bytes().all(|b| b.is_ascii_alphanumeric())) else { continue };
                let as_format = Node::from_parts(b"x", vec![], e.children.clone(), String::new(), 0);
                let format = of(&FORMAT, &as_format).map(|f| {
                    dxfs.push(format!("<dxf>{}</dxf>", content(&f)));
                    format!(" dxfId=\"{}\"", dxfs.len() - 1)
                });
                let size = e.num::<u8>("size").map(|v| format!(" size=\"{v}\"")).unwrap_or_default();
                inside += &format!("<tableStyleElement type=\"{kind}\"{size}{}/>", format.unwrap_or_default());
                n += 1;
            }
            let not: String = ["pivot", "table"].iter().filter(|k| s.attr(k) == Some("0")).map(|k| format!(" {k}=\"0\"")).collect();
            o.list += &format!("<tableStyle name=\"{}\"{not} count=\"{n}\">{inside}</tableStyle>", escaped(name));
        }
        for (k, a, other) in [("defaultTableStyle", "table", "TableStyleMedium2"), ("defaultPivotStyle", "pivot", "PivotStyleLight16")] {
            let v = all.attr(a).filter(|v| o.names.contains(*v) || super::tables_kept::built_in(v)).unwrap_or(other);
            o.usual += &format!(" {k}=\"{}\"", escaped(v));
        }
        o
    }
    /// The element of `styles.xml`.
    pub fn xlsx(&self) -> String {
        if self.usual.is_empty() {
            return String::new();
        }
        format!("<tableStyles count=\"{}\"{}>{}</tableStyles>", self.names.len(), self.usual, self.list)
    }
}

#[cfg(test)]
#[path = "excel_kept_tests.rs"]
mod tests;
