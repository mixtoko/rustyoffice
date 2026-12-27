//! Charts between ODP and PowerPoint: an embedded object on one side, a chart part on the other.
use super::dom::{xml_escape, El, Node as N};
use super::model::ChartPart;
use super::Zip;
use crate::chart::{self, Budget, Data};
use ooxml::theme::Theme;
use ooxml::xml::Node;
use std::fmt::Write;

/// The element as XML; only local names are looked at, so no namespaces are declared.
pub(super) fn xml(e: &El, o: &mut String) {
    let _ = write!(o, "<{}", e.n);
    for (k, v) in &e.a {
        let _ = write!(o, " {k}=\"{}\"", xml_escape(v));
    }
    o.push('>');
    for h in &e.h {
        match h {
            N::E(x) => xml(x, o),
            N::T(t) => o.push_str(&xml_escape(t)),
        }
    }
    let _ = write!(o, "</{}>", e.n);
}

/// The chart of a `draw:frame`, if it holds one: the `content.xml` of the object, or inline in a
/// flat file.
pub(super) fn from_frame(e: &El, z: &mut Zip, budget: &mut Budget) -> Option<ChartPart> {
    let o = e.child("draw:object")?;
    let p = match o.child("office:document") {
        Some(d) => {
            let mut s = String::new();
            xml(d, &mut s);
            let doc = budget.read(s.as_bytes())?;
            budget.to_ooxml(&doc, Data::Own)?
        }
        None => {
            let path = chart::content_path(o.attr("xlink:href")?, |p| z.exists(p))?;
            budget.part(&path, |budget| {
                let b = z.read(&path)?;
                let doc = budget.read(&b)?;
                let was = budget.original(&doc, &b, &path, &mut |p, most| z.start(p, most));
                let mut p = budget.to_ooxml(&doc, Data::Own)?;
                if let Some(w) = was {
                    chart::keep(&mut p.xml, &w, Data::Own);
                }
                Some(p)
            })?
        }
    };
    Some(ChartPart { xml: p.xml, styles: String::new(), book: p.book, modern: p.modern, link: p.link, from: None })
}

const NO_FILL: &str = r#"<c:spPr xmlns:c="c" xmlns:a="a"><a:noFill/><a:ln><a:noFill/></a:ln></c:spPr>"#;

/// The object for ODF of the chart part `path`, drawn at that size in EMU.
pub(super) fn from_part(z: &mut Zip, path: &str, theme: &Theme, budget: &mut Budget, size: (i64, i64), on_slide: bool) -> Option<ChartPart> {
    let size = (size.0 as f64 / 12_700., size.1 as f64 / 12_700.);
    let mut link = None;
    let o = budget.drawn(path, size, |budget| {
        let mut n: Node = budget.read(&z.read(path)?)?;
        if on_slide && n.child("spPr").is_none() {
            // On a slide, one that says nothing lets see what is behind; in a sheet it is white.
            n.children.extend(Node::read(NO_FILL.as_bytes()).ok());
        }
        link = chart::link::of(&n, path, |p| z.read(p));
        let made = chart::from_ooxml(&n, theme, Data::Own, size)?;
        let own = link.is_some().then(|| made.clone());
        Some(chart::link::put(&n, theme, link.clone(), own, chart::give_back(&n, Data::Own, made)))
    })?;
    Some(ChartPart { xml: o.xml, styles: o.styles, book: None, modern: None, link, from: Some(path.into()) })
}

/// The object of a chart, to go inside its `draw:frame`.
pub(super) fn object(i: usize) -> String {
    format!("<draw:object xlink:href=\"./{}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"/>", folder(i))
}
/// Folder of the object of the chart in that position.
pub(super) fn folder(i: usize) -> String {
    format!("Chart {}", i + 1)
}
