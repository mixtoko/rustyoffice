//! What fills the tabs of ODF, and what their decimals are aligned at. DrawingML has neither: they go
//! in an extension of the paragraph, each with the place of its stop, while it stays there.
use crate::xml::Node;

/// From an `a:pPr` or the properties of a level: the place of each stop, in EMU, what fills it and
/// the separator, or a space for what it does not say. `most` is how many are read.
pub fn read(ppr: &Node, most: usize) -> Vec<(i64, char, char)> {
    let ext = ppr.child("extLst").and_then(|l| l.all_items("ext").find(|e| e.attr("uri") == Some("urn:rustyoffice:odf")));
    let mut said = vec![];
    let Some(v) = ext.and_then(|e| e.child("odf")?.attr("tabs")) else { return said };
    let mut c = v.chars();
    while said.len() < most {
        let n: String = c.by_ref().take_while(|c| *c != ' ').take(12).collect();
        let (Ok(n), Some(a), Some(b)) = (n.parse(), c.next(), c.next()) else { break };
        said.push((n, a, b));
    }
    said
}
