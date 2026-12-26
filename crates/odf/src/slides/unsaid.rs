//! What a PPTX has and an ODP has not, or not from here: it goes without it, and this says so.
use ooxml::xml::Node;
use std::collections::BTreeSet;

fn say(o: &mut BTreeSet<String>, s: &str) {
    if !o.contains(s) {
        o.insert(s.into());
    }
}

/// Of a slide.
pub(super) fn slide(root: &Node, o: &mut BTreeSet<String>) {
    let mut left = vec![(root, "")];
    while let Some((n, within)) = left.pop() {
        match &*n.name {
            "hlinkClick" if n.child("snd").is_some() => say(o, "los sonidos al hacer clic se pierden"),
            "ln" | "lnL" | "lnR" | "lnT" | "lnB" => {
                // Those of a table can be double.
                if n.attr("cmpd").is_some_and(|c| c != "sng" && (c != "dbl" || &*n.name == "ln")) && n.child("noFill").is_none() {
                    say(o, "las líneas dobles o triples quedan sencillas");
                }
                if n.child("gradFill").is_some() {
                    say(o, "las líneas y las letras en degradado quedan de un solo color");
                }
            }
            // Only of letters that are there: a paragraph keeps the format of its end.
            "rPr" if matches!(within, "r" | "fld") => {
                if n.child("gradFill").is_some() {
                    say(o, "las líneas y las letras en degradado quedan de un solo color");
                }
                let own = n.child("uLn").or(n.child("uFill"));
                if own.is_some_and(|u| u.is("uLn") || u.child("solidFill").is_none()) && n.attr("u").is_some_and(|u| u != "none") {
                    say(o, "el color del subrayado se pierde");
                }
            }
            "pPr" if matches!(n.attr("algn"), Some("dist" | "thaiDist" | "justLow")) => say(o, "los párrafos distribuidos de lado a lado quedan justificados"),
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

/// Of the whole presentation.
pub(super) fn presentation(pres: &Node, props: Option<&Node>, o: &mut BTreeSet<String>) {
    // PowerPoint always says one: that it has by itself is red.
    let red = |n: &Node| n.children.iter().all(|c| matches!((&*c.name, c.attr("val")), ("prstClr", Some("red")) | ("srgbClr", Some("FF0000" | "ff0000"))));
    if props.and_then(|p| p.path(&["showPr", "penClr"])).is_some_and(|p| !red(p)) {
        say(o, "el color del lápiz de la presentación se pierde");
    }
    if matches!(pres.attr("showSpecialPlsOnTitleSld"), Some("0" | "false")) {
        say(o, "la opción de no poner fecha, pie y número en las diapositivas de título nuevas se pierde");
    }
}
