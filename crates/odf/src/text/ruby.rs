//! Phonetic guides (`w:ruby`, `text:ruby`).
use super::model::{Ins, PropC, Style};
pub use ooxml::ruby::RubyAlign;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Ruby {
    pub text: String,
    pub style: Option<String>,
    pub pc: PropC,
    /// How far over the line of the text its own is, if somebody said it.
    pub raise: Option<f32>,
    pub align: RubyAlign,
}
/// Reads the guide from what is in it.
pub fn guide(ins: &[Ins], raise: Option<f32>, align: RubyAlign) -> Option<Ruby> {
    let text: String = ins.iter().filter_map(|i| if let Ins::Text { t, .. } = i { Some(t.as_str()) } else { None }).flat_map(str::chars).take(ooxml::ruby::LONGEST).collect();
    let (style, pc) = ins.iter().find_map(|i| if let Ins::Text { t, style, pc } = i { (!t.is_empty()).then(|| (style.clone(), pc.clone())) } else { None })?;
    (!text.trim().is_empty()).then_some(Ruby { text, style, pc, raise, align })
}
/// The text `v` under its guide. What cannot be under one is left outside, and if that is not
/// possible the text goes alone.
pub fn under(r: Option<Ruby>, mut v: Vec<Ins>) -> Vec<Ins> {
    let Some(r) = r.filter(|_| v.iter().any(|i| matches!(i, Ins::Text { t, .. } if !t.is_empty()))) else { return v };
    // Links and changes of all of it.
    let mut out = 0;
    while let (Some(a), Some(z)) = (v.get(out), v.len().checked_sub(out + 1).and_then(|z| v.get(z))) {
        let whole = match (a, z) {
            (Ins::LinkStart(_), Ins::LinkEnd) => v.iter().filter(|i| matches!(i, Ins::LinkStart(_))).count() == 1,
            (Ins::ChangeStart { id: a, .. }, Ins::ChangeEnd(b)) => a == b,
            _ => false,
        };
        if !whole {
            break;
        }
        out += 1;
    }
    let mut depth = [0i32; 2];
    let good = v[out..v.len() - out].iter().all(|i| {
        match i {
            Ins::ChangeStart { .. } => depth[0] += 1,
            Ins::ChangeEnd(_) => depth[0] -= 1,
            Ins::FormatStart(_) => depth[1] += 1,
            Ins::FormatEnd => depth[1] -= 1,
            Ins::Text { .. } | Ins::Tab { .. } | Ins::Field { .. } | Ins::BookmarkStart(_) | Ins::BookmarkEnd(_) | Ins::CommentStart(_) | Ins::CommentEnd(_) => {}
            _ => return false,
        }
        depth.iter().all(|d| *d >= 0)
    });
    if good && depth == [0, 0] {
        v.insert(v.len() - out, Ins::RubyEnd);
        v.insert(out, Ins::RubyStart(Box::new(r)));
    }
    v
}
/// The size of a style, its own or that of an ancestor.
pub fn size_of(by_id: &HashMap<&str, &Style>, style: Option<&str>) -> Option<f32> {
    let mut at = style.and_then(|s| by_id.get(s));
    for _ in 0..40 {
        let s = at?;
        if s.pc.size.is_some() {
            return s.pc.size;
        }
        at = s.parent.as_deref().and_then(|p| by_id.get(p));
    }
    None
}
/// The size of the text after a guide begins, and that of the guide.
pub fn sizes(r: &Ruby, rest: &[Ins], by_id: &HashMap<&str, &Style>, paragraph: Option<&str>, usual: f32) -> (f32, f32) {
    let own = rest.iter().find_map(|i| if let Ins::Text { style, pc, .. } = i { Some(pc.size.or_else(|| size_of(by_id, style.as_deref()))) } else { None }).flatten();
    let base = own.or_else(|| size_of(by_id, paragraph)).unwrap_or(usual);
    (base, r.pc.size.or_else(|| size_of(by_id, r.style.as_deref())).unwrap_or(base / 2.))
}
