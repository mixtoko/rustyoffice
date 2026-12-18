//! Drawing layers on the page: shapes of hidden layers are not drawn, and those of locked layers
//! are drawn but not offered for editing. The layer of a shape is in its ODF extension
//! (`urn:rustyoffice:odf`, see `odf::laminas::extras`); without one it is on the default layer.
use ooxml::xml::Nodo;

/// The `ro:odf` element a shape carries in `p:nvPr`, if any.
pub(crate) fn odf_ext(shape: &Nodo) -> Option<&Nodo> {
    shape.hijos.first()?.hijo("nvPr")?.hijo("extLst")?.todos("ext").find(|e| e.atr("uri") == Some("urn:rustyoffice:odf"))?.hijo("odf")
}
pub(crate) fn layer_of(shape: &Nodo) -> Option<&str> {
    odf_ext(shape)?.atr("layer")
}

/// Layers that change how shapes are shown.
#[derive(Clone, Debug, Default)]
pub struct LayerState {
    pub hidden: Vec<String>,
    pub locked: Vec<String>,
}
impl LayerState {
    /// Whether the shape is drawn, and whether it can be edited.
    pub(crate) fn of(&self, shape: &Nodo) -> (bool, bool) {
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
    pub(crate) fn of_presentation(pres: &Nodo) -> LayerState {
        let mut s = LayerState::default();
        let Some(l) = pres.hijo("extLst").and_then(|l| l.todos("ext").find(|e| e.atr("uri") == Some("urn:rustyoffice:odf"))).and_then(|e| e.hijo("layers")) else { return s };
        for c in l.todos("layer").take(256) {
            let Some(n) = c.atr("name").filter(|n| !n.is_empty()) else { continue };
            if c.atr("visible") == Some("0") {
                s.hidden.push(n.to_string());
            }
            if c.atr("locked") == Some("1") {
                s.locked.push(n.to_string());
            }
        }
        s
    }
}
