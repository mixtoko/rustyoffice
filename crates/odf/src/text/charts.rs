//! Charts between ODT and Word: an embedded object on one side, a chart part on the other.
use super::dom::{xml_escape, E};
use super::model::{Chart, Doc, Ins};
use crate::chart::{self, Budget, Data};
use ooxml::theme::Theme;
use std::fmt::Write;

/// The chart of a `draw:frame` of an ODT, if it holds one: inline in a flat ODT, or the
/// `content.xml` of the embedded object. Without size, anchor or description.
pub(super) fn from_frame(f: &E, q: Option<&mut ooxml::Package>, budget: &mut Budget) -> Option<Chart> {
    let o = f.child("draw:object")?;
    let p = match o.child("office:document") {
        Some(d) => budget.to_ooxml(&super::formulas::node(d)?, Data::Own)?,
        None => {
            let (q, href) = (q?, o.attr("xlink:href")?);
            budget.part(href, |budget| {
                let (doc, was) = budget.object(q, href)?;
                let mut p = budget.to_ooxml(&doc, Data::Own)?;
                if let Some(w) = was {
                    chart::keep(&mut p.xml, &w, Data::Own);
                }
                Some(p)
            })?
        }
    };
    Some(Chart { xml: p.xml, book: p.book, modern: p.modern, link: p.link, ..Default::default() })
}

/// The object for ODF of the chart part `path` of a DOCX, drawn at that size in points.
pub(super) fn from_part(q: &mut ooxml::Package, path: &str, theme: &Theme, budget: &mut Budget, size: (f32, f32), linked: &mut bool) -> Option<Chart> {
    let size = (size.0 as f64, size.1 as f64);
    let o = budget.drawn(path, size, |budget| {
        let n = budget.read(&q.part(path).ok()?)?;
        let link = chart::link::of(&n, path, |p| q.part(p).ok());
        *linked |= link.is_some();
        let made = chart::from_ooxml(&n, theme, Data::Own, size)?;
        let own = link.is_some().then(|| made.clone());
        Some(chart::link::put(&n, theme, link, own, chart::give_back(&n, Data::Own, made)))
    })?;
    Some(Chart { xml: o.xml, styles: o.styles, ..Default::default() })
}

impl Chart {
    pub(super) fn placed(mut self, width: f32, height: f32, anchor: Option<super::model::Anchor>, description: String) -> Ins {
        (self.width, self.height, self.anchor, self.description) = (width, height, anchor, description);
        Ins::Chart(Box::new(self))
    }
}

/// Parts of the charts of a DOCX, with their content types. True if any has a workbook inside.
pub(super) fn docx_parts(charts: Vec<Chart>, kinds: &mut String, parts: &mut Vec<(String, Vec<u8>)>) -> bool {
    let mut any = false;
    for (i, c) in charts.into_iter().enumerate() {
        any |= c.book.is_some() || c.modern.is_some();
        for (n, kind, b) in chart::written(i + 1, c.xml, c.book, c.modern, c.link.as_deref()) {
            if let Some(k) = kind {
                let _ = write!(kinds, "<Override PartName=\"/word/{n}\" ContentType=\"{k}\"/>");
            }
            parts.push((format!("word/{n}"), b));
        }
    }
    any
}

/// The object of the `n`-th chart, to go inside its `draw:frame`.
pub(super) fn object(n: usize, description: &str) -> String {
    let d = if description.is_empty() { String::new() } else { format!("<svg:desc>{}</svg:desc>", xml_escape(description)) };
    format!("<draw:object xlink:href=\"./Chart {n}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"/>{d}")
}
/// Manifest entries and parts of the chart objects of an ODT.
pub(super) fn odt_parts(charts: Vec<(String, String)>, manifest: &mut String, parts: &mut Vec<(String, Vec<u8>)>) {
    for (i, (x, styles)) in charts.into_iter().enumerate() {
        let folder = format!("Chart {}", i + 1);
        manifest.push_str(&chart::manifest(&folder, !styles.is_empty()));
        if !styles.is_empty() {
            parts.push((format!("{folder}/styles.xml"), styles.into_bytes()));
        }
        parts.push((format!("{folder}/content.xml"), x.into_bytes()));
    }
}

/// Notes that an embedded object could not be read as what it is.
pub(super) fn warn(d: &mut Doc, shown: bool) {
    d.warn(if shown { "Los objetos incrustados se ven como imagen fija." } else { "Algunos objetos incrustados no se ven." });
}
