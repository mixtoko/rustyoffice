//! Outline: the title and the main text of each slide as lines with their levels, to read and
//! write them from the outline view. Paragraphs whose text and level do not change are kept as
//! they are, with all their formatting; a changed one takes the look of the one it replaces.
use super::*;
use crate::text_edit::logical;

/// Deepest outline level (PowerPoint has nine, 0 to 8).
pub const MAX_LEVEL: u8 = 8;
/// Longest line kept.
const MAX_LINE: usize = 10_000;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OutlineSlide {
    /// Text of the title placeholder, on one line; `None` if the slide has none.
    pub title: Option<String>,
    /// Paragraphs of the main text placeholder with their level; `None` if it has none.
    pub body: Option<Vec<(u8, String)>>,
}

/// Whether a shape is the title (true) or a placeholder for the main text (false).
fn kind(f: &Elem) -> Option<(bool, bool)> {
    if !f.is("sp") {
        return None;
    }
    match placeholder_of(f)?.0.as_str() {
        "title" | "ctrTitle" => Some((true, true)),
        "body" | "obj" => Some((false, true)),
        // A subtitle is the main text only if there is nothing better.
        "subTitle" => Some((false, false)),
        _ => None,
    }
}
/// Ids of the title shape and of the main text shape.
pub(super) fn shapes(root: &Elem) -> (Option<u32>, Option<u32>) {
    let Some(t) = tree_of(root) else { return (None, None) };
    let (mut title, mut body, mut sub) = (None, None, None);
    for f in t.elems() {
        match kind(f) {
            Some((true, _)) if title.is_none() => title = Some(f.id),
            Some((false, true)) if body.is_none() => body = Some(f.id),
            Some((false, false)) if sub.is_none() => sub = Some(f.id),
            _ => {}
        }
    }
    (title, body.or(sub))
}
fn level(p: &Elem) -> u8 {
    p.child("pPr").and_then(|x| x.attr("lvl")).and_then(|l| l.parse::<u8>().ok()).unwrap_or(0).min(MAX_LEVEL)
}
/// A paragraph as the outline shows it.
pub(super) fn shown(p: &Elem) -> (u8, String) {
    (level(p), logical(p).replace(['\n', '\u{b}'], " "))
}
fn paragraphs(f: &Elem) -> Vec<(u8, String)> {
    let v: Vec<(u8, String)> = f.child("txBody").into_iter().flat_map(|t| t.elems()).filter(|e| e.is("p")).map(shown).collect();
    // A placeholder with one empty paragraph has no text.
    if v.len() == 1 && v[0].1.is_empty() {
        return vec![];
    }
    v
}
/// A new paragraph like `model`, at a level and with a text.
fn paragraph(a: &mut Tree, pre: &str, model: Option<&Elem>, lvl: u8, s: &str) -> Elem {
    let mut p = a.from_text(&format!("<{pre}:p/>"));
    let mut ppr = match model.and_then(|m| m.child("pPr")) {
        Some(x) => a.copy(x),
        None => a.new(&format!("{pre}:pPr")),
    };
    match lvl {
        0 => ppr.remove_attr("lvl"),
        l => ppr.set_attr("lvl", &l.to_string()),
    }
    if lvl > 0 || !ppr.children.is_empty() || ppr.attr("algn").is_some() || ppr.attr("indent").is_some() || ppr.attr("marL").is_some() {
        p.children.push(Child::E(ppr));
    }
    // The look of the first run, or of the paragraph's end.
    let rpr = model.and_then(|m| m.elems().find(|e| e.is("r")).and_then(|r| r.child("rPr")).or_else(|| m.child("endParaRPr")));
    if !s.is_empty() {
        let mut r = a.from_text(&format!("<{pre}:r><{pre}:t>{}</{pre}:t></{pre}:r>", ooxml::tree::escape(s)));
        if let Some(x) = rpr {
            let mut x = a.copy(x);
            x.name = format!("{pre}:rPr").into();
            r.children.insert(0, Child::E(x));
        }
        p.children.push(Child::E(r));
    }
    if let Some(x) = rpr {
        let mut x = a.copy(x);
        x.name = format!("{pre}:endParaRPr").into();
        x.children.clear();
        p.children.push(Child::E(x));
    }
    p
}
/// Writes the lines into a text body, keeping the paragraphs that stay the same.
fn write_lines(a: &mut Tree, tx: &mut Elem, pre: &str, lines: &[(u8, String)]) {
    let old: Vec<Elem> = tx.elems().filter(|e| e.is("p")).cloned().collect();
    let mut used = vec![false; old.len()];
    let mut j = 0;
    let mut new_ones = vec![];
    for (lvl, s) in lines {
        let s: String = s.chars().filter(|c| *c != '\n' && *c != '\r').take(MAX_LINE).collect();
        let lvl = (*lvl).min(MAX_LEVEL);
        if let Some(m) = (j..old.len()).find(|m| shown(&old[*m]) == (lvl, s.clone())) {
            used[m] = true;
            new_ones.push(old[m].clone());
            j = m + 1;
            continue;
        }
        // Replaces the next paragraph not kept, or follows the last one.
        let model = old.get(j).or(old.last());
        new_ones.push(paragraph(a, pre, model, lvl, &s));
        if j < old.len() && !used[j] {
            used[j] = true;
            j += 1;
        }
    }
    if new_ones.is_empty() {
        new_ones.push(paragraph(a, pre, old.first(), 0, ""));
    }
    let k = tx.children.iter().position(|h| matches!(h, Child::E(e) if e.is("p"))).unwrap_or(tx.children.len());
    tx.children.retain(|h| !matches!(h, Child::E(e) if e.is("p")));
    let k = k.min(tx.children.len());
    tx.children.splice(k..k, new_ones.into_iter().map(Child::E));
}

impl Editor {
    /// Tree ids of the title and of the main text shape of slide `i`.
    pub fn outline_shapes(&mut self, i: usize) -> (Option<u32>, Option<u32>) {
        self.xml(i).map(|x| shapes(&x.0.root)).unwrap_or_default()
    }
    pub fn outline(&mut self, i: usize) -> OutlineSlide {
        let Ok(x) = self.xml(i) else { return OutlineSlide::default() };
        let (t, b) = shapes(&x.0.root);
        let r = &x.0.root;
        OutlineSlide {
            title: t.and_then(|t| r.find(t)).map(|f| paragraphs(f).into_iter().map(|p| p.1).collect::<Vec<_>>().join(" ")),
            body: b.and_then(|b| r.find(b)).map(paragraphs),
        }
    }
    /// Writes a slide's outline; `typing` joins the change with the previous typing in this slide.
    /// A part the slide has no placeholder for is left out.
    pub fn set_outline(&mut self, i: usize, o: &OutlineSlide, typing: bool) -> R<()> {
        let now = self.outline(i);
        if now == *o {
            return Ok(());
        }
        let (t, b) = shapes(&self.xml(i)?.0.root);
        // The same slide's typing is one undo step; the key cannot be a body id.
        let opened = typing.then_some((i, u32::MAX));
        self.make(opened, |e| {
            let x = &mut e.touch(i)?.0;
            if let (Some(t), Some(s)) = (t, o.title.as_ref().filter(|s| Some(*s) != now.title.as_ref())) {
                let c = Self::body(x, t, 0)?;
                with_body(x, c, |a, tx, pre| write_lines(a, tx, pre, &[(0, s.clone())])).ok_or("el título ya no está")?;
            }
            if let (Some(b), Some(v)) = (b, o.body.as_ref().filter(|v| Some(*v) != now.body.as_ref())) {
                let c = Self::body(x, b, 0)?;
                with_body(x, c, |a, tx, pre| write_lines(a, tx, pre, v)).ok_or("el texto ya no está")?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
#[path = "outline_tests.rs"]
mod tests;
