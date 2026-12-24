//! Drawing layers on the page: shapes of hidden layers are not drawn, and those of locked layers
//! are drawn but not offered for editing. The layer of a shape is in its ODF extension
//! (`urn:rustyoffice:odf`, see `odf::slides::extras`); without one it is on the default layer.
use ooxml::xml::Node;

/// The `ro:odf` element a shape carries in `p:nvPr`, if any.
pub(crate) fn odf_ext(shape: &Node) -> Option<&Node> {
    own_ext(shape.children.first()?.child("nvPr")?)
}
/// The one in the `extLst` of an element.
pub(crate) fn own_ext(n: &Node) -> Option<&Node> {
    n.child("extLst")?.all_items("ext").find(|e| e.attr("uri") == Some("urn:rustyoffice:odf"))?.child("odf")
}
pub(crate) fn layer_of(shape: &Node) -> Option<&str> {
    odf_ext(shape)?.attr("layer")
}

/// Layers that change how shapes are shown.
#[derive(Clone, Debug, Default)]
pub struct LayerState {
    pub hidden: Vec<String>,
    pub locked: Vec<String>,
    /// Not of the layers, but it is kept with them: what the dimension lines say.
    pub scale: ooxml::drawing_scale::Scale,
    /// Without the redaction marks: the page that is redacted.
    pub(crate) no_marks: bool,
    /// For the printer: with the shapes that are only for it, and without those only for the screen.
    pub(crate) paper: bool,
}
/// What a shape says of where it is seen, when it is not everywhere: `screen` or `printer`.
pub(crate) fn display_of(shape: &Node) -> Option<&str> {
    odf_ext(shape)?.attr("display")
}
/// Whether some shape of a slide, a layout or a master says where it is seen.
pub(crate) fn says_where(n: &Node) -> bool {
    n.is("odf") && n.attr("display").is_some() || n.children.iter().any(says_where)
}
impl LayerState {
    /// Whether the shape itself is hidden, whatever its layer is.
    pub(crate) fn hides(&self, shape: &Node) -> bool {
        match display_of(shape) {
            Some("printer") if self.paper => false,
            Some("screen") if self.paper => true,
            _ => shape.children.first().and_then(|n| n.child("cNvPr")).is_some_and(|c| crate::is_true(c.attr("hidden"))),
        }
    }
    /// Whether the shape is drawn, and whether it can be edited.
    pub(crate) fn of(&self, shape: &Node) -> (bool, bool) {
        if self.no_marks && crate::redact::is_mark(shape) {
            return (false, false);
        }
        if self.hidden.is_empty() && self.locked.is_empty() {
            return (true, true);
        }
        match layer_of(shape) {
            Some(l) => (!self.hidden.iter().any(|h| h == l), !self.locked.iter().any(|h| h == l)),
            None => (true, true),
        }
    }
}
impl LayerState {
    /// From the layer set `p:presentation` carries.
    pub(crate) fn of_presentation(pres: &Node) -> LayerState {
        let mut s = LayerState::default();
        let Some(l) = pres.child("extLst").and_then(|l| l.all_items("ext").find(|e| e.attr("uri") == Some("urn:rustyoffice:odf"))).and_then(|e| e.child("layers")) else { return s };
        s.scale = l.attr("scale").and_then(ooxml::drawing_scale::Scale::read).unwrap_or_default();
        for c in l.all_items("layer").take(256) {
            let Some(n) = c.attr("name").filter(|n| !n.is_empty()) else { continue };
            if c.attr("visible") == Some("0") {
                s.hidden.push(n.to_string());
            }
            if c.attr("locked") == Some("1") {
                s.locked.push(n.to_string());
            }
        }
        s
    }
}
