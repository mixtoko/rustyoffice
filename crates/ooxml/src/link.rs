//! The colour of the text of a link in a slide. PowerPoint paints it with that of the theme for links,
//! whatever the text says, unless the link says that the one of the text goes.
use crate::xml::Node;

/// What goes inside `a:hlinkClick` for the text to keep its own colour. `prefix` is that of DrawingML.
pub fn keeps_colour(prefix: &str) -> String {
    let a = if prefix.is_empty() { String::new() } else { format!("{prefix}:") };
    format!("<{a}extLst><{a}ext uri=\"{{A12FA001-AC4F-418D-AE19-62706E023703}}\"><ahyp:hlinkClr xmlns:ahyp=\"http://schemas.microsoft.com/office/drawing/2018/hyperlinkcolor\" val=\"tx\"/></{a}ext></{a}extLst>")
}
/// The target of a link of a text, if it can be kept: an address, a file or a place of the same file. It is
/// only kept: whoever opens it checks where it leads.
pub fn kept_target(to: &str) -> Option<String> {
    let to = to.trim();
    (to.len() < 5000 && (crate::is_safe_link(to) || crate::is_file_link(to) || to.len() > 1 && to.starts_with('#') && !to.contains(char::is_control))).then(|| to.to_string())
}
/// Whether the text of a link, with these properties, keeps its own colour.
pub fn own_colour(rpr: &Node) -> bool {
    let link = rpr.child("hlinkClick").and_then(|h| h.child("extLst"));
    link.is_some_and(|l| l.all_items("ext").filter_map(|e| e.child("hlinkClr")).any(|c| c.attr("val") == Some("tx")))
}
