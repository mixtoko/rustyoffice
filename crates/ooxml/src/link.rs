//! The colour of the text of a link in a slide. PowerPoint paints it with that of the theme for links,
//! whatever the text says, unless the link says that the one of the text goes.
use crate::xml::Node;

/// What goes inside `a:hlinkClick` for the text to keep its own colour. `prefix` is that of DrawingML.
pub fn keeps_colour(prefix: &str) -> String {
    let a = if prefix.is_empty() { String::new() } else { format!("{prefix}:") };
    format!("<{a}extLst><{a}ext uri=\"{{A12FA001-AC4F-418D-AE19-62706E023703}}\"><ahyp:hlinkClr xmlns:ahyp=\"http://schemas.microsoft.com/office/drawing/2018/hyperlinkcolor\" val=\"tx\"/></{a}ext></{a}extLst>")
}
/// Whether the text of a link, with these properties, keeps its own colour.
pub fn own_colour(rpr: &Node) -> bool {
    let link = rpr.child("hlinkClick").and_then(|h| h.child("extLst"));
    link.is_some_and(|l| l.all_items("ext").filter_map(|e| e.child("hlinkClr")).any(|c| c.attr("val") == Some("tx")))
}
