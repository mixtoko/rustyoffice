//! Zooms of PowerPoint (`zoom`): where each one goes and whether it comes back, new ones, their
//! pictures made again, and what they say kept true when the slides change.
use super::*;
use crate::zoom::MOST;

const PSLZ: &str = "http://schemas.microsoft.com/office/powerpoint/2016/slidezoom";
const P166: &str = "http://schemas.microsoft.com/office/powerpoint/2016/6/main";
const MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
/// How long its movement takes if it does not say it, and at most, in milliseconds.
const USUAL_MS: u32 = 1000;
const MAX_MS: u32 = 20_000;

/// Where a zoom goes.
#[derive(Clone, Debug, PartialEq)]
pub struct Zoom {
    /// The shape it is in, of those of the slide.
    pub shape: u32,
    /// The slides it goes through: one, or those of a section.
    pub slides: std::ops::Range<usize>,
    /// After the last one it goes back to where it was.
    pub back: bool,
    /// What the movement takes, in milliseconds.
    pub ms: u32,
    /// It has a picture chosen by hand, and not that of the slide.
    pub cover: bool,
}
fn is_zoom(e: &Elem) -> bool {
    matches!(e.local(), "sldZmObj" | "sectionZmObj" | "summaryZmObj")
}
fn yes(v: Option<String>) -> bool {
    matches!(v.as_deref(), Some("1" | "true"))
}
fn objects<'a>(e: &'a Elem, o: &mut Vec<&'a Elem>) {
    if o.len() >= MOST {
        return;
    }
    if is_zoom(e) {
        o.push(e);
    } else {
        e.elems().for_each(|c| objects(c, o));
    }
}
/// A frame with a zoom in it, and what other programs show in its place.
fn is_pair(e: &Elem) -> bool {
    e.is("AlternateContent") && e.child("Choice").and_then(|c| c.child("graphicFrame")).and_then(|f| f.child("graphic")?.child("graphicData")).is_some_and(|d| d.elems().any(|z| matches!(z.local(), "sldZm" | "sectionZm" | "summaryZm")))
}
fn has_pairs(e: &Elem) -> bool {
    is_pair(e) || e.elems().any(has_pairs)
}
fn first<'a>(e: &'a Elem, k: &str) -> Option<&'a Elem> {
    if e.is(k) { Some(e) } else { e.elems().find_map(|c| first(c, k)) }
}
fn first_mut<'a>(e: &'a mut Elem, k: &str) -> Option<&'a mut Elem> {
    if e.is(k) { Some(e) } else { e.elems_mut().find_map(|c| first_mut(c, k)) }
}

/// Leaves the zooms of a slide about to be saved saying what is true: one whose slide or section is gone is
/// its picture, one whose slide has another number has that, and one of another size, that size.
pub(super) fn settle(xml: &Tree, rels: &Tree, dir: &str, sids: &std::collections::HashMap<String, u32>, sections: &HashSet<String>) -> Option<Tree> {
    if !has_pairs(&xml.root) {
        return None;
    }
    let mut new = xml.clone();
    let links = list_rels(rels, dir);
    let numbers: HashSet<u32> = sids.values().copied().collect();
    let mut changed = false;
    new.root.walk_mut(&mut |e| {
        if !is_pair(e) {
            return;
        }
        let known = |o: &Elem| match o.local() {
            "sldZmObj" => o.attr("sldId").and_then(|i| i.parse::<u32>().ok()).is_some_and(|i| numbers.contains(&i)),
            _ => o.attr("sectionId").is_some_and(|i| sections.contains(&i.to_ascii_uppercase())),
        };
        let mut all = vec![];
        objects(e, &mut all);
        let dead = !all.is_empty() && !all.iter().any(|o| known(o));
        // Its number may be that of another slide, if it came from another presentation: the link says which one.
        let slide = all.first().filter(|o| all.len() == 1 && o.is("sldZmObj")).copied();
        let link = e.child("Fallback").and_then(|f| first(f, "hlinkClick")).and_then(|h| links.get(&h.attr("id")?)).filter(|r| !r.external && r.kind == "slide").and_then(|r| sids.get(&key(&r.target))).copied();
        let all_alone = all.len() == 1 && !all[0].is("summaryZmObj");
        let sid = link.filter(|s| slide.is_some_and(|o| o.attr("sldId") != Some(s.to_string())));
        if let (true, Some(s)) = (slide.is_some(), sid) {
            if let Some(o) = first_mut(e, "sldZmObj") {
                o.set_attr("sldId", &s.to_string());
                o.set_attr("cId", "0");
                changed = true;
            }
        } else if dead {
            let shown = e.child("Fallback").and_then(|f| Some((f, f.elems().next()?.clone())));
            if let Some((f, mut p)) = shown {
                p.declare_from(f, &[]);
                p.declare_from(e, &[]);
                *e = p;
                changed = true;
                return;
            }
        }
        let c = e.child("Choice").and_then(|c| c.child("graphicFrame"));
        // Those of a summary have their size as a part of the whole.
        let size = c.filter(|_| all_alone).and_then(|f| f.child("xfrm")?.child("ext")).and_then(|x| Some((x.attr("cx")?, x.attr("cy")?)));
        let own = e.child_mut("Choice").and_then(|c| first_mut(c, "zmPr")).and_then(|z| z.child_mut("spPr")?.child_mut("xfrm")?.child_mut("ext"));
        if let (Some((w, h)), Some(x)) = (size, own) {
            if x.attr("cx").as_ref() != Some(&w) || x.attr("cy").as_ref() != Some(&h) {
                x.set_attr("cx", &w);
                x.set_attr("cy", &h);
                changed = true;
            }
        }
    });
    changed.then_some(new)
}

impl Editor {
    /// The zooms of a slide whose slides are there.
    pub fn zooms(&mut self, i: usize) -> Vec<Zoom> {
        let Ok(x) = self.xml(i) else { return vec![] };
        if !has_pairs(&x.0.root) {
            return vec![];
        }
        let mut found = vec![];
        for s in scoped(&x.0).into_iter().flat_map(|t| t.elems()) {
            let mut all = vec![];
            objects(s, &mut all);
            for o in all {
                let z = o.child("zmPr");
                let of = |k: &str| z.and_then(|z| z.attr(k));
                let ms = of("transitionDur").and_then(|d| d.parse::<u32>().ok()).unwrap_or(USUAL_MS).min(MAX_MS);
                found.push((s.id, o.is("sldZmObj"), o.attr("sldId").or(o.attr("sectionId")).unwrap_or_default(), yes(of("returnToParent")), ms, of("imageType").as_deref() == Some("cover")));
                if found.len() >= MOST {
                    break;
                }
            }
        }
        let place = |slide: bool, id: &str| if slide { self.slide_of_id(id).map(|k| k..k + 1) } else { self.section_of_id(id) };
        found.into_iter().take(MOST).filter_map(|(shape, slide, id, back, ms, cover)| Some(Zoom { shape, slides: place(slide, &id)?, back, ms, cover })).collect()
    }
    pub(super) fn slide_of_id(&self, id: &str) -> Option<usize> {
        let id = id.parse::<u32>().ok()?;
        self.state.slides.iter().position(|d| d.sid == id)
    }
    /// The slides of a section, by the identifier it has in the file.
    pub(super) fn section_of_id(&self, id: &str) -> Option<std::ops::Range<usize>> {
        let k = self.state.slides.iter().position(|d| d.section.as_ref().is_some_and(|s| s.is_called(id)))?;
        Some(self.section_of(k))
    }
    /// Puts zooms in slide `i`: each one with where it goes and its picture, a PNG. They go in rows, in the middle.
    pub fn insert_zooms(&mut self, i: usize, to: &[(usize, Vec<u8>)], back: bool) -> R<Vec<u32>> {
        if to.is_empty() || to.len() > MOST {
            return Err("elige alguna diapositiva".into());
        }
        let mut slides = vec![];
        for (k, _) in to {
            let d = self.state.slides.get(*k).ok_or("no existe esa diapositiva")?;
            let (part, sid) = (d.part.clone(), d.sid);
            slides.push((part, sid, self.creation_id(*k)));
        }
        let part = self.d(i).ok_or("no existe esa diapositiva")?.part.clone();
        let (sw, sh) = self.size_of(i);
        let n = to.len();
        let across = (n as f32).sqrt().ceil().max(1.);
        let down = (n as f32 / across).ceil();
        // One alone, a third of the slide; several, with a gap of a tenth of each.
        let k = if n == 1 { 1. / 3. } else { (0.8 / (across * 1.1)).min(0.7 / (down * 1.1)) };
        let (w, h) = (sw * k, sh * k);
        let (x0, y0) = ((sw - w * (across * 1.1 - 0.1)) / 2., (sh - h * (down * 1.1 - 0.1)) / 2.);
        self.group(|e| {
            let mut ids = vec![];
            for (n, ((to_part, sid, cid), (_, png))) in slides.iter().zip(to).enumerate() {
                let media = e.zoom_media(png.clone());
                let (image, link) = e.make(None, |e| {
                    let rels = &mut e.touch(i)?.1;
                    Ok((add_rel(rels, dir_of(&part), "image", &media, false), add_rel(rels, dir_of(&part), "slide", to_part, false)))
                })?;
                let (col, row) = ((n as f32) % across, (n as f32 / across).floor());
                let c = [x0 + col * w * 1.1, y0 + row * h * 1.1, w, h];
                let (cx, cy) = (emu(c[2]), emu(c[3]));
                let guid = format!("{{5EC71012-0000-4000-8000-{:012X}}}", (*sid as u64) << 16 | (n as u64 & 0xFFFF));
                let back = u8::from(back);
                ids.push(e.put(i, |p, a, r, n| {
                    let name = format!("{} {n}", ooxml::word("Zoom de diapositiva"));
                    let place = format!("<{a}:off x=\"{}\" y=\"{}\"/><{a}:ext cx=\"{cx}\" cy=\"{cy}\"/>", emu(c[0]), emu(c[1]));
                    let line = format!("<{a}:ln w=\"3175\"><{a}:solidFill><{a}:prstClr val=\"ltGray\"/></{a}:solidFill></{a}:ln>");
                    let fill = format!("<{a}:blip {r}:embed=\"{image}\"/><{a}:stretch><{a}:fillRect/></{a}:stretch>");
                    format!(
                        "<mc:AlternateContent xmlns:mc=\"{MC}\"><mc:Choice xmlns:pslz=\"{PSLZ}\" Requires=\"pslz\"><{p}:graphicFrame><{p}:nvGraphicFramePr><{p}:cNvPr id=\"{n}\" name=\"{name}\"/><{p}:cNvGraphicFramePr><{a}:graphicFrameLocks noChangeAspect=\"1\"/></{p}:cNvGraphicFramePr><{p}:nvPr/></{p}:nvGraphicFramePr><{p}:xfrm>{place}</{p}:xfrm><{a}:graphic><{a}:graphicData uri=\"{PSLZ}\"><pslz:sldZm><pslz:sldZmObj sldId=\"{sid}\" cId=\"{cid}\"><pslz:zmPr id=\"{guid}\" returnToParent=\"{back}\" transitionDur=\"{USUAL_MS}\"><p166:blipFill xmlns:p166=\"{P166}\">{fill}</p166:blipFill><p166:spPr xmlns:p166=\"{P166}\"><{a}:xfrm><{a}:off x=\"0\" y=\"0\"/><{a}:ext cx=\"{cx}\" cy=\"{cy}\"/></{a}:xfrm><{a}:prstGeom prst=\"rect\"><{a}:avLst/></{a}:prstGeom>{line}</p166:spPr></pslz:zmPr></pslz:sldZmObj></pslz:sldZm></{a}:graphicData></{a}:graphic></{p}:graphicFrame></mc:Choice><mc:Fallback><{p}:pic><{p}:nvPicPr><{p}:cNvPr id=\"{n}\" name=\"{name}\"><{a}:hlinkClick {r}:id=\"{link}\" action=\"ppaction://hlinksldjump\"/></{p}:cNvPr><{p}:cNvPicPr><{a}:picLocks noChangeAspect=\"1\"/></{p}:cNvPicPr><{p}:nvPr/></{p}:nvPicPr><{p}:blipFill>{fill}</{p}:blipFill><{p}:spPr><{a}:xfrm>{place}</{a}:xfrm><{a}:prstGeom prst=\"rect\"><{a}:avLst/></{a}:prstGeom>{line}</{p}:spPr></{p}:pic></mc:Fallback></mc:AlternateContent>"
                    )
                })?);
            }
            Ok(ids)
        })
    }
    fn zoom_media(&mut self, png: Vec<u8>) -> String {
        let media = self.free_part("ppt/media", "imagen", "png");
        self.q.set(&media, png);
        self.added.push((media.clone(), "image/png".into()));
        media
    }
    /// What PowerPoint numbers a slide with, besides its identifier.
    fn creation_id(&mut self, i: usize) -> u32 {
        let Ok(x) = self.xml(i) else { return 0 };
        let own = x.0.root.child("cSld").and_then(|c| c.child("extLst")).or_else(|| x.0.root.child("extLst"));
        own.and_then(|l| first(l, "creationId")).and_then(|c| c.attr("val")?.parse().ok()).unwrap_or(0)
    }
    /// Gives new pictures to the zooms of slide `i`, by where they go; those with a picture chosen by hand keep
    /// it. `picture` makes them. Returns how many changed.
    pub fn renew_zooms(&mut self, i: usize, picture: &mut dyn FnMut(&mut Editor, usize) -> Option<Vec<u8>>) -> R<usize> {
        // A summary has one picture for each section, that is found by its place.
        let all = self.zooms(i);
        let mut made: Vec<(Zoom, String)> = vec![];
        for z in all.into_iter().filter(|z| !z.cover) {
            // The same picture for all those that go to the same slide.
            let had = made.iter().find(|m| m.0.slides.start == z.slides.start).map(|m| m.1.clone());
            let media = had.or_else(|| picture(self, z.slides.start).map(|png| self.zoom_media(png)));
            made.extend(media.map(|m| (z, m)));
        }
        if made.is_empty() {
            return Ok(0);
        }
        let part = self.d(i).ok_or("no existe esa diapositiva")?.part.clone();
        let sids: Vec<String> = made.iter().map(|m| self.state.slides[m.0.slides.start].sid.to_string()).collect();
        let sections: Vec<Option<String>> = made.iter().map(|m| self.section_ids_at(m.0.slides.start)).collect();
        self.make(None, |e| {
            let x = e.touch(i)?;
            let r = prefix(&mut x.0.root, RNS, "r");
            let mut n = 0;
            for (k, (z, media)) in made.iter().enumerate() {
                let rel = add_rel(&mut x.1, dir_of(&part), "image", media, false);
                let Some(s) = x.0.root.find_mut(z.shape) else { continue };
                let mut place = None;
                let mut at = 0;
                s.walk_mut(&mut |o| {
                    if !is_zoom(o) {
                        return;
                    }
                    let this = o.attr("sldId").is_some_and(|i| i == sids[k]) || o.attr("sectionId").is_some_and(|i| sections[k].as_ref().is_some_and(|s| s.eq_ignore_ascii_case(&i)));
                    if let (true, Some(b)) = (this, first_mut(o, "blip")) {
                        b.set_attr(&format!("{r}:embed"), &rel);
                        place = Some(at);
                    }
                    at += 1;
                });
                // The same one in what other programs show.
                if let Some(q) = place {
                    let mut at = 0;
                    if let Some(f) = s.elems_mut().find(|c| c.is("Fallback")) {
                        f.walk_mut(&mut |p| {
                            if p.is("pic") {
                                if let (true, Some(b)) = (at == q, first_mut(p, "blip")) {
                                    b.set_attr(&format!("{r}:embed"), &rel);
                                }
                                at += 1;
                            }
                        });
                    }
                    n += 1;
                }
            }
            Ok(n)
        })
    }
    fn section_ids_at(&self, i: usize) -> Option<String> {
        self.state.slides.get(i)?.section.as_ref().map(|s| s.called().to_string())
    }
    /// What `settle` has to know, of the slides as they are now.
    pub(super) fn zoom_places(&self) -> (std::collections::HashMap<String, u32>, HashSet<String>) {
        let s = &self.state.slides;
        (s.iter().map(|d| (key(&d.part), d.sid)).collect(), s.iter().filter_map(|d| Some(d.section.as_ref()?.called().to_ascii_uppercase())).collect())
    }
}

#[cfg(test)]
#[path = "zooms_tests.rs"]
mod tests;
