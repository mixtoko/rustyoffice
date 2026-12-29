//! Language of the text of a presentation: `fo:language` and `fo:country` in ODF, `lang` in PPTX.
//! What is not to be checked is in none: `zxx` in ODF and `noProof` in PPTX.
use super::model::{Char, Kind, Master, Paragraph, Pres, Run, Shape};

/// A tag like `es-ES` or `ast`, which takes no memory of its own.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Lang([u8; 16]);
impl Lang {
    /// Not to be checked.
    pub const NONE: Lang = Lang(*b"zxx\0\0\0\0\0\0\0\0\0\0\0\0\0");
    pub fn new(tag: &str) -> Option<Lang> {
        let b = tag.as_bytes();
        let good = (2..=16).contains(&b.len()) && b[0] != b'-' && b.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'-') && !matches!(tag, "none" | "zxx");
        good.then(|| {
            let mut l = [0; 16];
            l[..b.len()].copy_from_slice(b);
            Lang(l)
        })
    }
    /// Of a run in PPTX.
    pub fn from_pptx(lang: Option<&str>, no_proof: Option<&str>) -> Option<Lang> {
        if matches!(no_proof, Some("1" | "true")) { Some(Lang::NONE) } else { lang.and_then(Lang::new) }
    }
    /// `tag` is the whole one (`style:rfc-language-tag`), written when the other two cannot say it.
    pub fn from_odf(language: Option<&str>, country: Option<&str>, tag: Option<&str>) -> Option<Lang> {
        if language == Some("zxx") {
            return Some(Lang::NONE);
        }
        if let Some(l) = tag.and_then(Lang::new) {
            return Some(l);
        }
        let l = Lang::new(language?)?;
        country.filter(|c| *c != "none").and_then(|c| Lang::new(&format!("{}-{c}", l.as_str()))).or(Some(l))
    }
    pub fn as_str(&self) -> &str {
        let n = self.0.iter().position(|b| *b == 0).unwrap_or(16);
        std::str::from_utf8(&self.0[..n]).unwrap_or("")
    }
    /// Attributes of `style:text-properties`.
    pub fn odf(&self) -> String {
        let mut parts = self.as_str().split('-');
        let l = parts.next().unwrap_or_default();
        let simple = self.as_str().split('-').count() < 3;
        // After a script, or before a variant.
        let c = parts.find(|c| simple || c.len() == 2).unwrap_or("none");
        let whole = if simple { String::new() } else { format!(" style:rfc-language-tag=\"{}\"", self.as_str()) };
        format!("{whole} fo:language=\"{l}\" fo:country=\"{c}\"")
    }
}
/// The whole tag of a language of ODF. The writing and the variants may be in one of its own
/// (`style:rfc-language-tag`), and the writing also in another attribute (`fo:script`).
pub fn whole_tag(language: &str, script: Option<&str>, country: Option<&str>, tag: Option<&str>) -> String {
    let said = |v: &Option<&str>| v.is_some_and(|v| !v.is_empty() && v != "none");
    if let Some(t) = tag.filter(|t| said(&Some(t)) && Lang::new(t).is_some()) {
        return t.to_string();
    }
    let mut o = language.to_string();
    for p in [script, country].into_iter().filter(said).flatten() {
        o.push('-');
        o.push_str(p);
    }
    o
}
impl std::fmt::Debug for Lang {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

fn chars<'a>(p: &'a mut Paragraph, f: &mut dyn FnMut(&'a mut Char, usize)) {
    for r in &mut p.runs {
        match r {
            Run::Text(s, c) => f(c, s.len()),
            Run::Break(c) | Run::Field(_, _, c) | Run::Equation(_, c) => f(c, 0),
        }
    }
    f(&mut p.end, 0);
}
fn in_shapes(v: &mut [Shape], f: &mut dyn FnMut(&mut Char, usize)) {
    for s in v {
        s.text.iter_mut().flat_map(|t| &mut t.paragraphs).for_each(|p| chars(p, f));
        match &mut s.kind {
            Kind::Group(v) => in_shapes(v, f),
            Kind::Table(t) => t.rows.iter_mut().flat_map(|r| &mut r.1).flat_map(|c| &mut c.body.paragraphs).for_each(|p| chars(p, f)),
            _ => {}
        }
    }
}

/// Without one of its own, the commonest language becomes that of the presentation, and only what is in another keeps its own.
pub fn settle(p: &mut Pres) {
    let mut seen: Vec<(Lang, usize)> = vec![];
    let each = |p: &mut Pres, f: &mut dyn FnMut(&mut Char, usize)| {
        for s in &mut p.slides {
            in_shapes(&mut s.shapes, f);
            s.notes.iter_mut().for_each(|p| chars(p, f));
        }
    };
    each(p, &mut |c, n| {
        if let Some(l) = c.lang.filter(|l| *l != Lang::NONE) {
            match seen.iter().position(|x| x.0 == l) {
                Some(i) => seen[i].1 += n,
                None if seen.len() < 100 => seen.push((l, n)),
                None => {}
            }
        }
    });
    let mut masters = std::mem::take(&mut p.masters);
    if seen.iter().all(|x| x.1 == 0) {
        // Nothing written yet: that of the empty paragraphs, or that of the masters.
        let first = |m: &Master| [&m.other, &m.title].into_iter().chain(&m.body).find_map(|l| l.end.lang.filter(|l| *l != Lang::NONE));
        seen.extend(masters.iter().find_map(first).filter(|_| seen.is_empty()).map(|l| (l, 0)));
    }
    p.lang = p.lang.filter(|l| *l != Lang::NONE).or(seen.iter().rev().max_by_key(|x| x.1).map(|x| x.0));
    let common = p.lang;
    let clear = &mut |c: &mut Char, _: usize| c.lang = c.lang.filter(|l| Some(*l) != common);
    each(p, clear);
    for m in &mut masters {
        in_shapes(&mut m.shapes, clear);
        [&mut m.title, &mut m.subtitle, &mut m.other].into_iter().chain(&mut m.body).for_each(|l| l.end.lang = None);
    }
    p.masters = masters;
}

#[cfg(test)]
#[path = "language_tests.rs"]
mod tests;
