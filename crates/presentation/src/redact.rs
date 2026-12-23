//! Redaction marks: rectangles of a drawing that say what has to be taken out of the redacted PDF.
//! They are shapes like the others, so any program shows them; what makes them marks is their name.
//! By themselves they hide nothing, and they are drawn so that nobody thinks they do.
use ooxml::xml::Node;

/// What the name of a mark begins with.
pub const MARK: &str = "RustyOffice redaction mark";
/// Colour of its border, and of its translucent inside.
pub const COLOR: &str = "D0021B";

pub fn is_mark_name(name: &str) -> bool {
    name.trim_start().starts_with(MARK)
}
pub(crate) fn is_mark(shape: &Node) -> bool {
    shape.children.first().and_then(|n| n.child("cNvPr")).and_then(|c| c.attr("name")).is_some_and(is_mark_name)
}
