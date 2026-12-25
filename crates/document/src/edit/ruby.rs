//! Puts, changes and takes away the phonetic guides of the text.
use super::*;
use crate::ruby::{Ruby, RubyAlign, LONGEST};

/// Guides over some text.
#[derive(Clone, Debug, PartialEq)]
pub struct RubySettings {
    /// With one for each letter, separated by spaces.
    pub text: String,
    pub each: bool,
    pub align: RubyAlign,
    /// In points.
    pub size: f32,
}
/// What there is where they go.
#[derive(Clone, Debug, PartialEq)]
pub struct RubyPlace {
    pub at: Selection,
    /// The text they are over.
    pub base: String,
    pub now: Option<RubySettings>,
    /// Half of that of the text.
    pub usual_size: f32,
}
/// More than what is read over a word.
const MAX_BASE: usize = 400;

/// If it is over what is at that place.
fn over(p: &Elem, id: u32) -> Option<u32> {
    let c = p.path(id)?;
    (1..c.len()).find_map(|n| p.at_path(&c[..n]).filter(|e| e.is("ruby")).map(|e| e.id))
}
/// Where to cut to stay outside the guide that begins or ends at a position.
pub(super) fn edge(p: &Elem, left: Option<u32>, right: Option<u32>) -> Option<(Vec<usize>, Cut)> {
    let (l, r) = (left.and_then(|id| over(p, id)), right.and_then(|id| over(p, id)));
    match (l, r) {
        _ if l == r => None,
        (Some(l), _) => Some((p.path(l)?, Cut::After)),
        (_, Some(r)) => Some((p.path(r)?, Cut::Before)),
        _ => None,
    }
}
/// Leaves in its place the text that was under a guide.
fn uncover(a: &mut Tree, p: &mut Elem, id: u32) {
    let Some(c) = p.path(id) else { return };
    let (Some((k, run)), Some(mut v)) = (c.split_last(), p.at_path(&c).and_then(|r| r.child("rubyBase")).map(|b| b.children.clone())) else { return };
    let Some((n, parent)) = run.split_last() else { return };
    let Some(r) = p.at_path_mut(run) else { return };
    // The run may have more before and after it.
    let after = cut(a, r, &[*k], Cut::After);
    r.children.remove(*k);
    let before = !stub(r);
    if !stub(&after) {
        v.push(Child::E(after));
    }
    if let Some(x) = p.at_path_mut(parent) {
        let from = n + usize::from(before);
        x.children.splice(from..n + 1, v);
    }
}

/// Whether there is a guide in a paragraph: asked at every key, so without looking for its text.
pub(super) fn has(e: &Elem) -> bool {
    e.elems().any(|x| match x.local() {
        "r" => x.elems().any(|y| y.is("ruby")),
        "pPr" | "rPr" => false,
        _ => has(x),
    })
}
/// What has just been put under a guide and cannot be there takes it away: another guide, a link, a
/// picture, a note or a field.
pub(super) fn tidy(a: &mut Tree, p: &mut Elem) {
    let mut v = vec![];
    p.walk(&mut |x| {
        if let Some(b) = x.child("rubyBase").filter(|_| x.is("ruby")) {
            let mut fits = true;
            b.walk(&mut |y| fits &= !matches!(y.local(), "ruby" | "hyperlink" | "sdt" | "fldSimple" | "smartTag" | "drawing" | "pict" | "object" | "AlternateContent" | "fldChar" | "footnoteReference" | "endnoteReference" | "oMath" | "oMathPara"));
            if !fits {
                v.push(x.id);
            }
        }
    });
    v.into_iter().for_each(|id| uncover(a, p, id));
}

impl Editor {
    /// The guides in the selection or, with nothing selected, the one at the cursor or the word there.
    pub fn ruby_at(&self, sel: Selection) -> Option<RubyPlace> {
        let (a, b) = self.normalized(sel);
        let p = self.paragraph(a.p).filter(|_| a.p == b.p)?;
        let mut i = 0;
        let mut v = vec![];
        for t in &p.chunks {
            let end = i + t.content.len() as u32;
            v.push((i, end, t));
            i = end;
        }
        // Where each guide is, and how many letters it has under it.
        let mut all: Vec<(&Ruby, u32, u32, usize)> = vec![];
        for x in &v {
            let Some(r) = &x.2.prop.ruby else { continue };
            let n = if let RunContent::Text(t) = &x.2.content { t.chars().count() } else { 0 };
            match all.last_mut() {
                Some(l) if l.0.id == r.id => (l.2, l.3) = (x.1, l.3 + n),
                _ => all.push((r, x.0, x.1, n)),
            }
        }
        // Whole guides, also if only a part of one is chosen.
        let its = if a.i == b.i {
            all.iter().position(|g| g.1 <= a.i && a.i <= g.2).map(|k| {
                // The letters of a word with one each come together.
                let joined = |x: &(&Ruby, u32, u32, usize), y: &(&Ruby, u32, u32, usize)| x.3 == 1 && y.3 == 1 && x.2 == y.1;
                let (mut l, mut r) = (k, k);
                while l > 0 && joined(&all[l - 1], &all[l]) {
                    l -= 1;
                }
                while r + 1 < all.len() && joined(&all[r], &all[r + 1]) {
                    r += 1;
                }
                (all[l].1, all[r].2)
            })
        } else {
            let mut touched = all.iter().filter(|g| g.1 < b.i && a.i < g.2);
            touched.next().map(|f| (f.1, touched.next_back().unwrap_or(f).2))
        };
        let (from, to) = match its {
            Some(s) if a.i == b.i => s,
            Some(s) => (s.0.min(a.i), s.1.max(b.i)),
            None if a.i == b.i => self.word_at(a).map(|(s, _)| (s.0.i, s.1.i))?,
            None => (a.i, b.i),
        };
        let base = self.logical(a.p).get(from as usize..to as usize)?.to_string();
        let size = v.iter().find(|x| x.0 < to && from < x.1)?.2.prop.size;
        let guides: Vec<_> = all.iter().filter(|g| g.1 < to && from < g.2).collect();
        let now = guides.first().map(|(r, ..)| RubySettings {
            text: guides.iter().map(|g| g.0.text.trim()).collect::<Vec<_>>().join(" "),
            each: guides.len() > 1 && guides.iter().all(|g| g.3 == 1),
            align: r.align,
            size: r.prop.size,
        });
        Some(RubyPlace { at: (TextPos { i: from, ..a }, TextPos { i: to, ..a }), base, now, usual_size: (size / 2.).max(1.) })
    }
    /// Puts guides over the text of `ruby_at`, or takes them away.
    pub fn set_ruby(&mut self, sel: Selection, s: Option<RubySettings>) -> R<Selection> {
        let at = self.ruby_at(sel).ok_or("selecciona una palabra o unas letras de un párrafo para ponerles una guía fonética")?;
        if s.is_none() && at.now.is_none() {
            return Err("ahí no hay ninguna guía fonética".into());
        }
        let (a, b) = at.at;
        // Each guide, with the letters it goes over.
        let mut v: Vec<(u32, u32, String)> = vec![];
        if let Some(s) = &s {
            let text: String = s.text.chars().filter(|c| !c.is_control()).collect();
            let words: Vec<&str> = text.split_whitespace().collect();
            if words.is_empty() {
                return Err("escribe la guía fonética".into());
            }
            if s.each {
                let letters: Vec<(usize, char)> = at.base.char_indices().filter(|c| !c.1.is_whitespace()).collect();
                if letters.len() != words.len() {
                    return Err(format!("con una guía para cada letra hacen falta tantas como letras, separadas por espacios: {} para {}", words.len(), letters.len()));
                }
                v.extend(letters.iter().zip(&words).map(|((i, c), w)| (a.i + *i as u32, a.i + (i + c.len_utf8()) as u32, w.to_string())));
            } else {
                v.push((a.i, b.i, words.join(" ")));
            }
            if v.iter().any(|g| g.2.chars().count() > LONGEST) || at.base.len() > MAX_BASE {
                return Err("es demasiado texto para una guía fonética".into());
            }
            if !(1. ..=200.).contains(&s.size) {
                return Err("el tamaño de la guía va de 1 a 200 puntos".into());
            }
            let p = self.paragraph(a.p).ok_or("no se encuentra el párrafo")?;
            let mut i = 0;
            let only_text = p.chunks.iter().all(|t| {
                let from = i;
                i += t.content.len() as u32;
                from >= b.i || i <= a.i || matches!(t.content, RunContent::Text(_))
            });
            if !only_text {
                return Err("una guía fonética solo va sobre texto".into());
            }
        }
        self.step(sel, false, |e| {
            let (pp, k, mut x) = e.place(a.p)?;
            let mut f = e.fonts(a.p);
            let mut old: Vec<u32> = runs(&f).filter(|(i, y)| y.id != 0 && y.len > 0 && *i < b.i && a.i < i + y.len).filter_map(|(_, y)| over(&x, y.id)).collect();
            old.dedup();
            let was = old.first().and_then(|id| x.find(*id)).cloned();
            for id in old {
                uncover(&mut e.tree, &mut x, id);
            }
            if let Some(s) = &s {
                for (from, to, text) in v.iter().rev() {
                    e.guide_over(&mut x, &mut f, (*from, *to), text, s, at.usual_size * 2., was.as_ref())?;
                }
            }
            e.unrecorded |= e.doc.track_changes;
            e.set_paragraph(pp, k, x);
            Ok(sel)
        })
    }
    #[allow(clippy::too_many_arguments)]
    fn guide_over(&mut self, x: &mut Elem, f: &mut Vec<Font>, (a, b): (u32, u32), text: &str, s: &RubySettings, base: f32, was: Option<&Elem>) -> R<()> {
        isolate(&mut self.tree, x, f, b);
        isolate(&mut self.tree, x, f, a);
        let mut paths: Vec<Vec<usize>> = vec![];
        for (_, y) in runs(f).filter(|(i, y)| y.len > 0 && *i < b && a < i + y.len) {
            let c = path(x, y.id).filter(|_| y.id != 0).ok_or("ahí no se puede poner una guía fonética")?;
            paths.push(c[..c.len() - 1].to_vec());
        }
        const APART: &str = "la guía fonética tiene que ir sobre un texto seguido, sin una parte de un enlace, de un campo o de un cambio";
        let (Some((lo, parent)), Some((hi, other))) = (paths.first().and_then(|c| c.split_last()), paths.last().and_then(|c| c.split_last())) else { return Err(APART.into()) };
        let e = x.at_path_mut(parent).ok_or(APART)?;
        if parent != other || lo > hi || e.children[*lo..=*hi].iter().any(|h| matches!(h, Child::E(y) if !matches!(y.local(), "r" | "proofErr" | "bookmarkStart" | "bookmarkEnd" | "commentRangeStart" | "commentRangeEnd"))) {
            return Err(APART.into());
        }
        let first = e.children[*lo..=*hi].iter().find_map(|h| if let Child::E(y) = h { y.is("r").then(|| y.child("rPr").map(clean_rpr)) } else { None }).flatten();
        // The one that there was keeps its letters.
        let kept = was.and_then(|r| r.child("rt")).and_then(|r| r.child("r")?.child("rPr")).map(clean_rpr);
        let mut look = kept.or_else(|| {
            let mut r = first?;
            ["rStyle", "u", "overline", "strike", "dstrike", "highlight", "shd", "bdr", "vertAlign", "position", "spacing", "w", "kern", "eastAsianLayout"].iter().for_each(|n| {
                r.remove(n);
            });
            Some(r)
        });
        let half = |v: f32| (v * 2.).round().clamp(2., 400.);
        let raise = was.and_then(|r| r.child("rubyPr")?.child("hpsRaise")?.attr("val")?.parse::<f32>().ok()).filter(|_| was.is_some_and(|r| r.child("rubyPr").and_then(|q| q.child("hpsBaseText")?.attr("val")) == Some(half(base).to_string())));
        let lang = was.and_then(|r| r.child("rubyPr")?.child("lid")?.attr("val")).unwrap_or_else(|| "ja-JP".into());
        let mut run = self.run(text, look.take().as_ref());
        self.format_run(&mut run, &[CharFormat::Size(s.size)]);
        let mut r = self.xml(&format!(
            "<w:r><w:ruby><w:rubyPr><w:rubyAlign w:val=\"{}\"/><w:hps w:val=\"{}\"/><w:hpsRaise w:val=\"{}\"/><w:hpsBaseText w:val=\"{}\"/><w:lid w:val=\"{}\"/></w:rubyPr><w:rt/><w:rubyBase/></w:ruby></w:r>",
            s.align.word(),
            half(s.size),
            raise.unwrap_or_else(|| (base * 1.8).round()),
            half(base),
            crate::export::escape(&lang)
        ));
        let e = x.at_path_mut(parent).ok_or(APART)?;
        let inner: Vec<Child> = e.children.drain(*lo..=*hi).collect();
        if let Some(q) = r.child_mut("ruby") {
            if let Some(t) = q.child_mut("rt") {
                t.children.push(Child::E(run));
            }
            if let Some(t) = q.child_mut("rubyBase") {
                t.children = inner;
            }
        }
        e.children.insert(*lo, Child::E(r));
        Ok(())
    }
}
