//! Word's frames (`w:framePr`), which OpenDocument has as text boxes: the paragraphs of one go
//! together into a box anchored to the paragraph after them.
use super::dom::E;
use super::typography::twips;
use super::model::*;
use std::collections::HashMap;

/// The place and the size of the box of a paragraph.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// None is as wide as its text.
    width: Option<f32>,
    height: f32,
    exact: bool,
    anchor: Anchor,
}
/// What LibreOffice and this program leave inside a text box.
const PADDING: f32 = 2.83;

/// A `w:framePr` that is not a drop cap.
pub fn read(x: &E) -> Option<Frame> {
    let size = |k: &str| x.attr(k).and_then(twips).filter(|v| v.is_finite()).map(|v| v.clamp(-3000., 3000.));
    let is = |k: &str, v: &[&str]| x.attr(k).is_some_and(|a| v.contains(&a));
    if !matches!(x.attr("w:dropCap"), None | Some("none")) {
        return None;
    }
    let inline = is("w:yAlign", &["inline"]);
    let rel_v = match x.attr("w:vAnchor") {
        _ if inline => RelV::Paragraph,
        Some("page") => RelV::Page,
        Some("text") => RelV::Paragraph,
        _ => RelV::Margin,
    };
    let of_text = rel_v == RelV::Paragraph;
    let v_align = match x.attr("w:yAlign") {
        // A paragraph has no height to be aligned in.
        _ if of_text => None,
        Some("top" | "inside") => Some(VAlign::Top),
        Some("center") => Some(VAlign::Center),
        Some("bottom" | "outside") => Some(VAlign::Bottom),
        _ => None,
    };
    let y = if inline || of_text && x.attr("w:yAlign").is_some() { 0. } else { size("w:y").unwrap_or(0.) };
    let (dx, dy) = (size("w:hSpace").unwrap_or(0.).clamp(0., 200.), size("w:vSpace").unwrap_or(0.).clamp(0., 200.));
    Some(Frame {
        width: size("w:w").filter(|w| *w > 0.),
        height: size("w:h").unwrap_or(0.).max(0.),
        exact: is("w:hRule", &["exact"]) && size("w:h").is_some_and(|h| h > 0.),
        anchor: Anchor {
            x: size("w:x").unwrap_or(0.) - PADDING,
            y: y - PADDING,
            rel_h: match x.attr("w:hAnchor") {
                Some("page") => RelH::Page,
                Some("margin") => RelH::Margin,
                _ => RelH::Column,
            },
            rel_v,
            h_align: match x.attr("w:xAlign") {
                Some("left" | "inside") => Some(HAlign::Left),
                Some("center") => Some(HAlign::Center),
                Some("right" | "outside") => Some(HAlign::Right),
                _ => None,
            },
            v_align,
            fitting: if is("w:wrap", &["none", "notBeside"]) { Wrap::TopAndBottom } else { Wrap::Square },
            side: WrapSide::Both,
            margin: [dy, dy, dx, dx],
            depth: None,
        },
    })
}

/// The size of the text of a paragraph, for the width of a box that does not say it.
fn text_size(p: &Paragraph, styles: &[Style], usual: f32) -> f32 {
    let own = p.ins.iter().find_map(|i| if let Ins::Text { pc, .. } | Ins::Field { pc, .. } = i { pc.size } else { None });
    let mut at = p.style.as_deref();
    let mut size = own;
    for _ in 0..10 {
        let Some(s) = at.filter(|_| size.is_none()).and_then(|n| styles.iter().find(|s| s.id == n && s.kind == StyleKind::Paragraph)) else { break };
        size = s.pc.size;
        at = s.parent.as_deref();
    }
    size.unwrap_or(usual)
}

/// Takes the frames of the text to boxes. `width` is that of the text of the page.
pub fn join(v: &mut Vec<Block>, styles: &[Style], usual: f32, width: f32) {
    // Envelopes have it in the style.
    let mut in_styles: HashMap<&str, &Frame> = HashMap::new();
    if styles.iter().any(|s| s.pp.frame.is_some()) {
        let by_id: HashMap<&str, &Style> = styles.iter().filter(|s| s.kind == StyleKind::Paragraph).map(|s| (s.id.as_str(), s)).collect();
        for s in by_id.values() {
            let mut at = Some(*s);
            for _ in 0..10 {
                let Some(x) = at else { break };
                if let Some(f) = &x.pp.frame {
                    in_styles.insert(&s.id, f);
                    break;
                }
                at = x.parent.as_deref().and_then(|p| by_id.get(p).copied());
            }
        }
    }
    let of = |b: &Block| if let Block::P(p) = b { p.pp.frame.as_deref().or_else(|| in_styles.get(p.style.as_deref()?).copied()).cloned() } else { None };
    if !v.iter().any(|b| of(b).is_some()) {
        return;
    }
    let mut out: Vec<Block> = Vec::with_capacity(v.len());
    // The boxes that wait for a paragraph.
    let mut waiting: Vec<Ins> = vec![];
    let mut breaks = false;
    let mut rest = std::mem::take(v).into_iter().peekable();
    while let Some(b) = rest.next() {
        let Some(f) = of(&b) else {
            match b {
                Block::P(mut p) => {
                    waiting.append(&mut p.ins);
                    p.ins = std::mem::take(&mut waiting);
                    if std::mem::take(&mut breaks) {
                        p.pp.page_break_before = Some(true);
                    }
                    out.push(Block::P(p));
                }
                b => {
                    // A table does not hold them.
                    if !waiting.is_empty() {
                        out.push(Block::P(Paragraph { ins: std::mem::take(&mut waiting), ..Default::default() }));
                    }
                    out.push(b);
                }
            }
            continue;
        };
        let mut blocks = vec![b];
        while rest.peek().and_then(of).is_some_and(|x| x == f) {
            blocks.extend(rest.next());
        }
        let mut most = 0f32;
        breaks |= matches!(&blocks[0], Block::P(p) if p.pp.page_break_before == Some(true));
        for b in &mut blocks {
            let Block::P(p) = b else { continue };
            (p.pp.frame, p.pp.page_break_before) = (None, None);
            if f.width.is_none() {
                let letters = super::user_fields::shown(&p.ins).chars().count().min(1000) as f32;
                most = most.max(letters * text_size(p, styles, usual) * 0.6 + p.pp.left.unwrap_or(0.).max(0.) + p.pp.right.unwrap_or(0.).max(0.));
                // The width is only near: the text stays at the side the box is at.
                if p.pp.align.is_none() {
                    p.pp.align = f.anchor.h_align.map(|a| [Align::Left, Align::Center, Align::Right][a as usize]);
                }
            }
        }
        let w = f.width.unwrap_or(most.clamp(12., width.max(12.))) + 2. * PADDING;
        waiting.push(Ins::TextBox(Box::new(TextBox { width: w, height: f.height.max(8.) + 2. * PADDING, anchor: Some(f.anchor), background: None, border: None, blocks, grows: !f.exact })));
    }
    if !waiting.is_empty() {
        // The last ones: with the paragraph before them, if there is one.
        match out.last_mut() {
            Some(Block::P(p)) => p.ins.append(&mut waiting),
            _ => out.push(Block::P(Paragraph { ins: waiting, ..Default::default() })),
        }
    }
    *v = out;
}
