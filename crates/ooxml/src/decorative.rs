//! What says of an object that it is only decoration: a screen reader skips it.
const URI: &str = "{C183D7F6-B498-43B3-948B-1728B52AA6E4}";

/// The `a:extLst` of a `cNvPr`, with other extensions before.
pub fn ext_list(others: &str) -> String {
    format!("<a:extLst xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">{others}<a:ext uri=\"{URI}\"><adec:decorative xmlns:adec=\"http://schemas.microsoft.com/office/drawing/2017/decorative\" val=\"1\"/></a:ext></a:extLst>")
}
/// Whether a `cNvPr` says so.
pub fn of(props: &crate::xml::Node) -> bool {
    let list = props.child("extLst").into_iter().flat_map(|l| l.all_items("ext"));
    list.filter_map(|e| e.child("decorative")).any(|d| matches!(d.attr("val"), Some("1" | "true")))
}
