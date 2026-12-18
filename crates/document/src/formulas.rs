//! Word equations (OMML) in the document model.
use crate::{Align, RunContent, PropP, Run};
use equations::Equation;
use ooxml::xml::Node;

/// The equations of an `m:oMath` or an `m:oMathPara`, with the element each one comes from.
pub(crate) fn read(n: &Node) -> Vec<(Equation, u32)> {
    if n.is("oMath") {
        return vec![(equations::omml::read(n), n.id)];
    }
    n.all_items("oMath")
        .map(|m| {
            let mut e = equations::omml::read(m);
            e.block = true;
            (e, m.id)
        })
        .collect()
}

/// An equation paragraph (`m:oMathPara`) carries its own alignment, centred unless it says otherwise.
pub(crate) fn fit(n: &Node, p: &mut PropP, chunks: &[Run]) {
    let Some(m) = n.children.iter().find(|h| h.is("oMathPara")) else { return };
    let only = |t: &Run| matches!(t.content, RunContent::Equation(_) | RunContent::LineBreak) || matches!(&t.content, RunContent::Text(s) if s.trim().is_empty());
    if !chunks.iter().all(only) {
        return;
    }
    p.align = match m.path(&["oMathParaPr", "jc"]).and_then(|j| j.attr("val")) {
        Some("left") => Align::Left,
        Some("right") => Align::Right,
        _ => Align::Center,
    };
}
