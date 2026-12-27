//! Where a click leads: a web page, another slide or a move of the show. Drawn pages carry it as
//! the target of a link: an address, `#slide:` and a part, or `#show:` and a move.
use ooxml::xml::Node;
use ooxml::Relationships;
use std::sync::Arc;

const SLIDE: &str = "#slide:";
const SHOW: &str = "#show:";
/// A slide by its identifier in the file, and the first one of a section by its own.
pub(crate) const SLIDE_ID: &str = "#sid:";
pub(crate) const SECTION: &str = "#section:";
/// Moves of the show a click can make: the name in the file and the one shown.
pub const JUMPS: [(&str, &str); 6] = [("nextslide", "Diapositiva siguiente"), ("previousslide", "Diapositiva anterior"), ("firstslide", "Primera diapositiva"), ("lastslide", "Última diapositiva"), ("lastslideviewed", "Última diapositiva vista"), ("endshow", "Terminar la presentación")];

/// What a click on something does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClickAction {
    /// Place in `JUMPS`.
    Jump(usize),
    /// Another slide of the presentation, by its position.
    Slide(usize),
    Web(String),
    /// A file, as the document names it: from its own folder, or whole.
    File(String),
}

/// The target of an `a:hlinkClick`, if it is one that can be followed. Programs and macros
/// are not, and files are only opened after asking.
pub(crate) fn target(h: &Node, rels: &Relationships) -> Option<Arc<str>> {
    of(h.attr("action").unwrap_or(""), h.rel("id").and_then(|i| rels.get(i)))
}
pub(crate) fn of(action: &str, rel: Option<&ooxml::Relationship>) -> Option<Arc<str>> {
    let a = action.trim().to_ascii_lowercase();
    if a.starts_with("ppaction://hlinksldjump") {
        return rel.filter(|r| !r.external && r.kind == "slide").map(|r| format!("{SLIDE}{}", r.target).into());
    }
    if let Some(q) = a.strip_prefix("ppaction://hlinkshowjump?jump=") {
        return JUMPS.iter().find(|j| j.0 == q).map(|j| format!("{SHOW}{}", j.0).into());
    }
    rel.filter(|r| r.external && (a.is_empty() || a.starts_with("ppaction://hlinkfile") || a.starts_with("ppaction://hlinkpres"))).map(|r| r.target.as_str().into())
}
/// The part of the slide a target leads to.
pub(crate) fn slide_part(target: &str) -> Option<&str> {
    target.strip_prefix(SLIDE)
}
pub(crate) fn jump(target: &str) -> Option<usize> {
    let t = target.strip_prefix(SHOW)?;
    JUMPS.iter().position(|j| j.0 == t)
}
