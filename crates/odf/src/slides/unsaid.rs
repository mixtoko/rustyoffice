//! What a PPTX has and an ODP has not, or not from here: it goes without it, and this says so.
use ooxml::xml::Node;
use std::collections::BTreeSet;

fn say(o: &mut BTreeSet<String>, s: &str) {
    if !o.contains(s) {
        o.insert(s.into());
    }
}

/// Of a slide. What goes with it for this program only (`ppt_kept`) is said too: the others do not show it.
pub(super) fn slide(root: &Node, o: &mut BTreeSet<String>) {
    if own_guides(root) {
        say(o, GUIDES);
    }
    let mut left = vec![(root, "")];
    while let Some((n, within)) = left.pop() {
        match &*n.name {
            "ln" | "lnL" | "lnR" | "lnT" | "lnB" => {
                // Those of a table can be double.
                if n.attr("cmpd").is_some_and(|c| c != "sng" && (c != "dbl" || &*n.name == "ln")) && n.child("noFill").is_none() {
                    say(o, "las líneas dobles o triples se guardan, pero otros programas las enseñan sencillas");
                }
                if n.child("gradFill").or(n.child("pattFill")).is_some() {
                    say(o, PAINTED);
                }
            }
            // Only of letters that are there: a paragraph keeps the format of its end.
            "rPr" if matches!(within, "r" | "fld") => {
                if n.child("gradFill").or(n.child("pattFill")).is_some() {
                    say(o, PAINTED);
                }
                if ooxml::letter_fx::rim(n).is_some() {
                    say(o, "el borde de color de las letras se guarda, pero otros programas no lo enseñan");
                }
                if n.child("blipFill").is_some() {
                    say(o, "las letras rellenas con una imagen quedan de un solo color");
                }
                if n.child("effectLst").is_some_and(|e| ["blur", "fillOverlay", "innerShdw", "prstShdw", "reflection"].iter().any(|k| e.child(k).is_some())) {
                    say(o, super::KEPT_EFFECTS);
                }
            }
            "pPr" if matches!(n.attr("algn"), Some("dist" | "thaiDist" | "justLow")) => say(o, "los párrafos distribuidos de lado a lado se guardan, pero otros programas los enseñan justificados"),
            "custDataLst" if !n.children.is_empty() => say(o, TAGS),
            "path" if within == "gradFill" => {
                let side = |k: &str| n.child("fillToRect").and_then(|r| r.num::<f32>(k)).unwrap_or(0.);
                if (side("l") - side("r")).abs() > 1000. || (side("t") - side("b")).abs() > 1000. {
                    say(o, "los degradados que no salen del centro cambian un poco");
                }
            }
            _ => {}
        }
        left.extend(n.children.iter().map(|c| (c, &*n.name)));
    }
}
const PAINTED: &str = "las líneas y las letras en degradado o con trama se guardan, pero otros programas las enseñan de un solo color";
const TAGS: &str = "las etiquetas y los datos que los complementos ponen en la presentación se pierden";
pub(super) const DATA: &str = "los datos XML propios de la presentación (customXml) se pierden";
const GUIDES: &str = "las guías propias de una diapositiva, de un patrón o de un diseño se pierden";
fn own_guides(root: &Node) -> bool {
    root.child("extLst").is_some_and(|l| l.all_items("ext").any(|n| n.child("sldGuideLst").is_some_and(|l| !l.children.is_empty())))
}
/// Of the presentation, or of a master or a layout.
pub(super) fn around(root: &Node, o: &mut BTreeSet<String>) {
    let shapes = || root.path(&["cSld", "spTree"]).into_iter().flat_map(|t| &t.children).filter_map(|s| s.children.first()?.child("nvPr")?.child("custDataLst"));
    let own = root.child("custDataLst").or(root.path(&["cSld", "custDataLst"]));
    if own.into_iter().chain(shapes()).any(|l| !l.children.is_empty()) {
        say(o, TAGS);
    }
    // Those of the presentation do go.
    if root.child("cSld").is_some() && own_guides(root) {
        say(o, GUIDES);
    }
}
