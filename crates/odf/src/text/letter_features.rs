//! What the font is asked for (old-style figures, small capitals of its own...): with the name of
//! the font in ODT, in elements of their own in DOCX.
use super::dom::E;
use super::model::*;
use ooxml::font_features as ff;
use std::collections::HashMap;
use std::fmt::Write;

const WORDS: &str = "http://schemas.microsoft.com/office/word/2010/wordml";

/// The name of the font without its features, which go where they belong.
pub fn from_name(c: &mut PropC) {
    let Some(f) = c.font.as_mut().filter(|f| f.contains(':')) else { return };
    if let (n, Some(x)) = ff::split(f) {
        c.features = Some(format!("!{x}"));
        *f = n.to_string();
    }
}
/// `features` over what there was, when `font` may take its place too.
pub fn over(was: &mut Option<String>, font: bool, new: &Option<String>) {
    match (new, was.as_deref()) {
        (Some(n), Some(w)) => *was = Some(ff::over(w, n)),
        (Some(_), None) => *was = new.clone(),
        // Those of a name go with it.
        (None, Some(w)) if font && w.starts_with(ff::WHOLE) => *was = None,
        _ => {}
    }
}

/// Reads one of the elements of a run; false if it is none of these.
pub fn read(x: &E, was: &mut Option<String>) -> bool {
    let new = if x.is("ro:features") {
        x.attr("w:val").filter(|v| !v.is_empty() && v.len() <= ff::MAX).map(String::from)
    } else {
        let Some(n) = x.n.strip_prefix("w14:") else { return false };
        ff::from_word(n, x.attr("w14:val"), x.elems().filter(|s| s.is("w14:styleSet")).filter_map(|s| s.attr("w14:id"))).map(|s| s.1)
    };
    if new.is_none() {
        return false;
    }
    over(was, false, &new);
    true
}
/// How much is seen of the letters that `w14:textFill` paints, in per cent, and their colour if it
/// is not one of the theme. Black can also be the automatic one.
pub fn fill(x: &E) -> (u8, Option<String>) {
    let Some(c) = x.child("w14:solidFill").and_then(|s| s.elems().next()) else { return (100, None) };
    let through = c.child("w14:alpha").and_then(|a| a.attr("w14:val")?.parse::<f32>().ok()).filter(|a| a.is_finite()).map_or(0., |a| (a / 1000.).round().clamp(0., 100.));
    let color = c.attr("w14:val").filter(|v| c.is("w14:srgbClr") && c.elems().all(|e| e.is("w14:alpha")) && v.len() == 6 && *v != "000000" && v.bytes().all(|b| b.is_ascii_hexdigit()));
    (100 - through as u8, color.map(|v| v.to_ascii_uppercase()))
}
/// Degrees that letters are turned and whether they are fitted to the line. Word only turns them one way.
pub fn turned(x: &E) -> (u16, bool) {
    let on = |k: &str| matches!(x.attr(k), Some("1" | "true" | "on"));
    match on("w:vert") {
        true => (if x.attr("ro:turn") == Some("270") { 270 } else { 90 }, !on("w:vertCompress")),
        false => (0, false),
    }
}
/// The automatic colour, that LibreOffice writes as if nothing of it were seen.
pub fn automatic(t: &E) -> bool {
    t.attr("style:use-window-font-color") == Some("true") && t.attr("loext:opacity") == Some("0%")
}
/// What an ODT says of both, if some text of the document is not as always.
pub fn from_odf(t: &E, telling: &[&str], c: &mut PropC) {
    if telling.contains(&"loext:opacity") {
        c.opacity = if automatic(t) { Some(100) } else { t.attr("loext:opacity").and_then(|v| v.trim_end_matches('%').parse::<f32>().ok()).filter(|v| v.is_finite()).map(|v| v.round().clamp(0., 100.) as u8) };
    }
    if telling.contains(&"style:text-rotation-angle") {
        c.turn = t.attr("style:text-rotation-angle").and_then(|v| v.trim_end_matches("deg").parse::<f32>().ok()).map(|v| match v as i32 {
            90 => (90, t.attr("style:text-rotation-scale") != Some("fixed")),
            270 | -90 => (270, t.attr("style:text-rotation-scale") != Some("fixed")),
            _ => (0, false),
        });
    }
}
pub fn to_odf(o: &mut String, c: &PropC) {
    if let Some(v) = c.opacity {
        let _ = write!(o, " loext:opacity=\"{v}%\"");
    }
    if let Some((d, fit)) = c.turn {
        let _ = write!(o, " style:text-rotation-angle=\"{d}\"{}", if d == 0 { "" } else if fit { " style:text-rotation-scale=\"line-height\"" } else { " style:text-rotation-scale=\"fixed\"" });
    }
}

/// The elements that say all this in a DOCX, after all the others of the run.
pub fn write(o: &mut String, c: &PropC) {
    if let Some(v) = c.opacity {
        let color = c.color.as_deref().filter(|c| *c != "auto").map_or("<w14:schemeClr w14:val=\"tx1\">".to_string(), |c| format!("<w14:srgbClr w14:val=\"{c}\">"));
        let end = if color.contains("scheme") { "schemeClr" } else { "srgbClr" };
        let _ = write!(o, "<w14:textFill xmlns:w14=\"{WORDS}\"><w14:solidFill>{color}<w14:alpha w14:val=\"{}\"/></w14:{end}></w14:solidFill></w14:textFill>", (100 - v.min(100) as u32) * 1000);
    }
    let Some(f) = c.features.as_deref() else { return };
    ff::write(o, f);
}

/// The font of some letters and what it is asked for, as the styles leave them.
type Said = (Option<String>, Option<String>);
fn put(a: &mut Said, c: &PropC) {
    over(&mut a.1, c.font.is_some(), &c.features);
    if c.font.is_some() {
        a.0 = c.font.clone();
    }
}
/// The name for what `c` leaves over `below`, if it changes something of it.
fn name(c: &mut PropC, below: &Said, usual: &str) {
    if c.font.is_none() && c.features.is_none() {
        return;
    }
    let mut all = below.clone();
    put(&mut all, c);
    let f = ff::plain(all.1.as_deref().unwrap_or(""));
    if !f.is_empty() || c.features.is_some() {
        c.font = Some(ff::join(all.0.as_deref().unwrap_or(usual), &f));
    }
    c.features = None;
}
/// All the fonts of a document with what they are asked for in their name, as ODF has it.
pub fn into_names(d: &mut Doc) {
    let mut any = d.default_rp.features.is_some() || d.styles.iter().any(|s| s.pc.features.is_some());
    if !any {
        d.each_letters(&mut |_, _, c| any |= c.features.is_some());
    }
    if !any {
        return;
    }
    let usual = d.default_rp.font.clone().unwrap_or_else(|| "Times New Roman".into());
    let base: Said = (d.default_rp.font.clone(), d.default_rp.features.clone());
    let mut said: HashMap<String, Said> = HashMap::new();
    let by_id: HashMap<&str, &Style> = d.styles.iter().map(|s| (s.id.as_str(), s)).collect();
    for s in &d.styles {
        let mut chain = vec![s];
        while let Some(p) = chain.last().and_then(|s| s.parent.as_deref()).and_then(|p| by_id.get(p)).filter(|_| chain.len() < 40) {
            chain.push(p);
        }
        let mut a = if s.kind == StyleKind::Paragraph { base.clone() } else { (None, None) };
        chain.iter().rev().for_each(|s| put(&mut a, &s.pc));
        said.insert(s.id.clone(), a);
    }
    // What a style of letters asks of a font that it does not say is asked in each text.
    let mut bare: HashMap<String, String> = HashMap::new();
    for s in &mut d.styles {
        let own = s.pc.features.clone();
        if s.kind == StyleKind::Character && said.get(&s.id).is_some_and(|a| a.0.is_none()) {
            if let Some(f) = own.and(said.get(&s.id)).and_then(|a| a.1.clone()) {
                bare.insert(s.id.clone(), f);
            }
            s.pc.features = None;
            continue;
        }
        let below = match s.parent.as_ref().and_then(|p| said.get(p)) {
            Some(b) => b.clone(),
            None if s.kind == StyleKind::Paragraph => base.clone(),
            None => (None, None),
        };
        name(&mut s.pc, &below, &usual);
    }
    let standard = d.styles.iter().find(|s| s.kind == StyleKind::Paragraph && (s.id == "Normal" || s.name.eq_ignore_ascii_case("normal"))).map(|s| s.id.clone());
    d.each_letters(&mut |paragraph, letters, c| {
        let mut below = paragraph.or(standard.as_deref()).and_then(|s| said.get(s)).unwrap_or(&base).clone();
        if let Some(l) = letters {
            if let Some(f) = bare.get(l).filter(|_| c.features.is_none()) {
                c.features = Some(f.clone());
            }
            if let Some(a) = said.get(l) {
                put(&mut below, &PropC { font: a.0.clone(), features: a.1.clone(), ..Default::default() });
            }
        }
        name(c, &below, &usual);
    });
    let mut own = PropC { font: d.default_rp.font.take(), features: d.default_rp.features.take(), ..Default::default() };
    name(&mut own, &(None, None), &usual);
    d.default_rp.font = own.font;
    for l in d.lists.iter_mut().flat_map(|l| &mut l.levels) {
        if l.pc.font.is_some() {
            name(&mut l.pc, &(None, None), &usual);
        }
        l.pc.features = None;
    }
}
