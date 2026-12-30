//! The end-of-paragraph mark and the tab stops, where the two formats do not think alike.
//!
//! In Word the number of a list looks as the mark of its paragraph. In ODF it takes the format of
//! the text when a single span covers it all, and LibreOffice keeps the one of the mark in
//! `loext:marker-style-name`, which it heeds with a rule of the document.
use super::model::*;
use ooxml::light_sort::LightSort as _;

/// The rule of the document with which LibreOffice looks at `loext:marker-style-name`.
pub const RULE: &str = "ApplyParagraphMarkFormatToNumbering";

/// What a number takes: neither underlines nor backgrounds.
pub fn of_number(c: &PropC) -> PropC {
    PropC {
        font: c.font.clone(),
        font_east_asia: c.font_east_asia.clone(),
        font_complex: c.font_complex.clone(),
        size: c.size,
        size_complex: c.size_complex,
        bold: c.bold,
        bold_complex: c.bold_complex,
        italic: c.italic,
        italic_complex: c.italic_complex,
        color: c.color.clone(),
        caps: c.caps,
        small_caps: c.small_caps,
        ..Default::default()
    }
}
/// The format of the text, if it is the same in all of it.
fn whole(ins: &[Ins]) -> Option<&PropC> {
    let mut found = None;
    for i in ins {
        match i {
            Ins::BookmarkStart(_) | Ins::BookmarkEnd(_) | Ins::FormatStart(_) | Ins::FormatEnd => {}
            Ins::Text { t, .. } if t.is_empty() => {}
            Ins::Text { pc, style: None, .. } if found.is_none() => found = Some(pc),
            _ => return None,
        }
    }
    found
}
/// The format the number needs to be told, besides what it takes from the text. `style` is all
/// that the style of the paragraph gives.
pub fn told(p: &Paragraph, ins: &[Ins], style: &PropC) -> Option<PropC> {
    let mut mark = of_number(&p.pc);
    let text = whole(ins).map(of_number).unwrap_or_default();
    if mark == text {
        return None;
    }
    // What the text says and the mark does not is as in the style.
    let usual = PropC { bold: Some(false), italic: Some(false), color: Some("auto".into()), size: Some(10.), caps: Some(false), small_caps: Some(false), ..Default::default() };
    macro_rules! back { ($($c:ident),*) => { $( if text.$c.is_some() && mark.$c.is_none() { mark.$c = style.$c.clone().or(usual.$c.clone()); } )* } }
    back!(font, font_east_asia, font_complex, size, size_complex, bold, bold_complex, italic, italic_complex, color, caps, small_caps);
    (!mark.empty()).then_some(mark)
}

/// The tab stops that hold after those of the style: Word adds them up, one by one.
pub fn add_tabs(own: &mut Option<Vec<Tab>>, style: &[Tab]) {
    let Some(v) = own else { return };
    let mut all: Vec<Tab> = style.iter().filter(|x| !v.iter().any(|y| (x.pos - y.pos).abs() < 0.03)).cloned().collect();
    all.extend(v.drain(..).filter(|x| x.kind != TabKind::Clear));
    all.light_sort_by(|a, b| a.pos.total_cmp(&b.pos));
    all.truncate(64);
    *own = Some(all);
}
/// The other way round: those of the style that are not in the paragraph are taken away.
pub fn clear_tabs(own: &mut Option<Vec<Tab>>, style: &[Tab]) {
    let Some(v) = own else { return };
    // As they are written: 16.999 and 17 cm, as LibreOffice says the one of an index and that of its style, are two.
    let twips = |x: &Tab| (x.pos * 20.).round();
    let gone: Vec<Tab> = style.iter().filter(|x| !v.iter().any(|y| twips(x) == twips(y))).map(|x| Tab { pos: x.pos, kind: TabKind::Clear, fill: None, sign: None }).collect();
    if !gone.is_empty() {
        v.extend(gone);
        v.light_sort_by(|a, b| a.pos.total_cmp(&b.pos));
    }
}
