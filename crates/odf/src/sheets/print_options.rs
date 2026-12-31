//! What Excel says about a sheet that ODF has no words for: how it is printed (draft, black and
//! white, comments, errors), the view it is seen in and that it is hidden from the list of hidden
//! sheets. It goes in `ro:` attributes, or as items of the settings, that other programs skip.
use ooxml::xml::Node;

fn on(v: Option<&str>) -> bool {
    matches!(v, Some("1" | "true"))
}

/// What goes inside `style:print`, and the attributes of `style:page-layout-properties`.
pub(super) fn odf(setup: Option<&Node>) -> (bool, String) {
    let Some(p) = setup else { return (false, String::new()) };
    let mut o = String::new();
    for (xlsx, odf) in [("draft", "draft"), ("blackAndWhite", "black-and-white")] {
        if on(p.attr(xlsx)) {
            o.push_str(&format!(" ro:{odf}=\"true\""));
        }
    }
    let comments = p.attr("cellComments");
    if let Some(e) = ERRORS.iter().find(|e| p.attr("errors") == Some(e)) {
        o.push_str(&format!(" ro:errors=\"{e}\""));
    }
    (comments == Some("atEnd"), o)
}
/// What is said of a sheet that prints the comments where they are and has none that is always shown, or of
/// one that has them and does not print them. LibreOffice always prints those: the rest goes without saying,
/// and the sheets with the same page go on sharing it.
pub(super) fn notes(setup: Option<&Node>, shown: bool) -> &'static str {
    match (setup.and_then(|p| p.attr("cellComments")), shown) {
        (Some("asDisplayed"), false) => " ro:comments=\"as-displayed\"",
        (Some("asDisplayed" | "atEnd"), _) | (_, false) => "",
        _ => " ro:comments=\"none\"",
    }
}
const ERRORS: [&str; 3] = ["blank", "dash", "NA"];

/// What is printed or not in `style:print`, and in `ro:without` when it is not.
pub(super) const SEEN: [(&str, &str); 4] = [("charts", "charts"), ("drawings", "drawings"), ("objects", "images"), ("zero-values", "zeros")];

/// The attributes of `pageSetup` for a `style:page-layout-properties`, of a sheet with comments that
/// are always shown or without them.
pub(super) fn xlsx(p: &Node, shown: bool) -> String {
    let mut o = String::new();
    if on(p.attr("ro:black-and-white")) {
        o.push_str(" blackAndWhite=\"1\"");
    }
    if on(p.attr("ro:draft")) {
        o.push_str(" draft=\"1\"");
    }
    let at_end = p.attr("print").is_some_and(|v| v.split_whitespace().any(|x| x == "annotations"));
    o.push_str(match p.attr("ro:comments") {
        Some("as-displayed") => " cellComments=\"asDisplayed\"",
        _ if at_end => " cellComments=\"atEnd\"",
        Some("none") => "",
        _ if shown => " cellComments=\"asDisplayed\"",
        _ => "",
    });
    if let Some(v) = p.attr("print") {
        let without: Vec<&str> = SEEN.iter().filter(|k| !v.split_whitespace().any(|x| x == k.0)).map(|k| k.1).collect();
        if !without.is_empty() {
            o.push_str(&format!(" ro:without=\"{}\"", without.join(" ")));
        }
    }
    if let Some(e) = ERRORS.iter().find(|e| p.attr("ro:errors") == Some(e)) {
        o.push_str(&format!(" errors=\"{e}\""));
    }
    o
}

/// How a sheet is seen.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(super) enum View {
    #[default]
    Normal,
    /// With its page breaks, as LibreOffice has it for the whole workbook.
    Breaks,
    /// The pages as they are printed, that only Excel has.
    Pages,
}
impl View {
    pub(super) fn of(v: Option<&Node>) -> View {
        match v.and_then(|v| v.attr("view")) {
            Some("pageBreakPreview") => View::Breaks,
            Some("pageLayout") => View::Pages,
            _ => View::Normal,
        }
    }
    /// Its item in the settings.
    pub(super) fn item(self) -> Option<&'static str> {
        match self {
            View::Normal => None,
            View::Breaks => Some("ShowPageBreakPreview"),
            View::Pages => Some("ShowPageLayout"),
        }
    }
    pub(super) fn xlsx(self) -> &'static str {
        match self {
            View::Normal => "",
            View::Breaks => " view=\"pageBreakPreview\"",
            View::Pages => " view=\"pageLayout\"",
        }
    }
}
