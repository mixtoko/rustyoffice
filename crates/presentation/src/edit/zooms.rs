//! Zooms of PowerPoint (`zoom`): where each one goes and whether it comes back, new ones, their
//! pictures made again, and what they say kept true when the slides change.
use super::*;
use crate::zoom::MOST;
use ooxml::tree::escape;
use std::collections::HashMap;

const PSLZ: &str = "http://schemas.microsoft.com/office/powerpoint/2016/slidezoom";
const PSEZ: &str = "http://schemas.microsoft.com/office/powerpoint/2016/sectionzoom";
const PSUZ: &str = "http://schemas.microsoft.com/office/powerpoint/2016/summaryzoom";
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
/// It comes back unless it says that it does not: the schema of `CT_ZoomObjectProperties` (MS-PPTX 2.8.3.1) has
/// `returnToParent` as optional, true by default.
fn comes_back(v: Option<String>) -> bool {
    !matches!(v.as_deref(), Some("0" | "false"))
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
/// its picture, one whose slide has another number has that, one of another size, that size, and what other
/// programs show leads to the slide its section begins with now.
pub(super) fn settle(xml: &Tree, rels: &mut Tree, dir: &str, sids: &HashMap<String, u32>, sections: &HashMap<String, String>) -> Option<Tree> {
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
            _ => o.attr("sectionId").is_some_and(|i| sections.contains_key(&i.to_ascii_uppercase())),
        };
        let mut all = vec![];
        objects(e, &mut all);
        let firsts: Vec<Option<String>> = all.iter().map(|o| sections.get(&o.attr("sectionId")?.to_ascii_uppercase()).cloned()).collect();
        let dead = !all.is_empty() && !all.iter().any(|o| known(o));
        // Its number may be that of another slide, if it came from another presentation: the link says which one.
        let slide = all.first().filter(|o| all.len() == 1 && o.is("sldZmObj")).copied();
        let link = e.child("Fallback").and_then(|f| first(f, "hlinkClick")).and_then(|h| links.get(&h.attr("id")?)).filter(|r| !r.external && r.kind == "slide").and_then(|r| sids.get(&key(&r.target))).copied();
        let all_alone = all.len() == 1 && !all[0].is("summaryZmObj");
        let by_section = slide.is_none() && !all.is_empty();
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
        if by_section {
            if let Some(f) = e.child_mut("Fallback") {
                let mut clicks = 0;
                f.walk_mut(&mut |h| clicks += usize::from(h.is("hlinkClick")));
                let mut at = 0;
                f.walk_mut(&mut |h| {
                    if clicks != firsts.len() || !h.is("hlinkClick") {
                        return;
                    }
                    let to = firsts[at].as_ref();
                    at += 1;
                    let (Some(to), Some(id)) = (to, h.attr("id")) else { return };
                    if links.get(&id).is_some_and(|r| !r.external && r.kind == "slide" && key(&r.target) != key(to)) {
                        h.set_attr("r:id", &add_rel(rels, dir, "slide", to, false));
                        changed = true;
                    }
                });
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

/// The zooms of a slide that comes from another presentation go where its links do: the numbers they have are
/// those of the slides there. One whose slide has not come goes nowhere.
fn received(xml: &mut Tree, rels: &Tree, dir: &str, sids: &HashMap<String, u32>) {
    let links = list_rels(rels, dir);
    xml.root.walk_mut(&mut |e| {
        if !is_pair(e) {
            return;
        }
        let to = e.child("Fallback").and_then(|f| first(f, "hlinkClick")).and_then(|h| links.get(&h.attr("id")?)).filter(|r| !r.external && r.kind == "slide").and_then(|r| sids.get(&key(&r.target))).copied().unwrap_or(0);
        if let Some(o) = first_mut(e, "sldZmObj").filter(|o| o.attr("sldId") != Some(to.to_string())) {
            o.set_attr("sldId", &to.to_string());
            o.set_attr("cId", "0");
        }
    });
}

/// The relationship of the picture of a zoom, and the names of the spaces it is written with.
struct Look<'a> {
    a: &'a str,
    r: &'a str,
    image: &'a str,
}
impl Look<'_> {
    fn fill(&self) -> String {
        let Look { a, r, image } = self;
        format!("<{a}:blip {r}:embed=\"{image}\"/><{a}:stretch><{a}:fillRect/></{a}:stretch>")
    }
    fn outline(&self) -> String {
        let a = self.a;
        format!("<{a}:prstGeom prst=\"rect\"><{a}:avLst/></{a}:prstGeom><{a}:ln w=\"3175\"><{a}:solidFill><{a}:prstClr val=\"ltGray\"/></{a}:solidFill></{a}:ln>")
    }
    /// What PowerPoint reads: `z` is the prefix of its kind.
    fn properties(&self, z: &str, id: &str, back: u8, c: [f32; 4]) -> String {
        let a = self.a;
        format!("<{z}:zmPr id=\"{id}\" returnToParent=\"{back}\" transitionDur=\"{USUAL_MS}\"><p166:blipFill xmlns:p166=\"{P166}\">{}</p166:blipFill><p166:spPr xmlns:p166=\"{P166}\"><{a}:xfrm>{}</{a}:xfrm>{}</p166:spPr></{z}:zmPr>", self.fill(), spot(a, c), self.outline())
    }
    /// What the other programs show.
    fn picture(&self, p: &str, n: u32, name: &str, about: &str, link: &str, place: &str) -> String {
        let Look { a, r, .. } = self;
        let about = if about.is_empty() { String::new() } else { format!(" descr=\"{}\"", escape(about)) };
        format!("<{p}:pic><{p}:nvPicPr><{p}:cNvPr id=\"{n}\" name=\"{name}\"{about}><{a}:hlinkClick {r}:id=\"{link}\" action=\"ppaction://hlinksldjump\"/></{p}:cNvPr><{p}:cNvPicPr><{a}:picLocks noChangeAspect=\"1\"/></{p}:cNvPicPr><{p}:nvPr/></{p}:nvPicPr><{p}:blipFill>{}</{p}:blipFill><{p}:spPr><{a}:xfrm>{place}</{a}:xfrm>{}</{p}:spPr></{p}:pic>", self.fill(), self.outline())
    }
}
fn spot(a: &str, c: [f32; 4]) -> String {
    format!("<{a}:off x=\"{}\" y=\"{}\"/><{a}:ext cx=\"{}\" cy=\"{}\"/>", emu(c[0]), emu(c[1]), emu(c[2]), emu(c[3]))
}
fn guid(sid: u32, n: usize) -> String {
    format!("{{5EC71012-0000-4000-8000-{:012X}}}", (sid as u64) << 16 | (n as u64 & 0xFFFF))
}
/// The frame of a zoom, with the space of its kind, and what other programs show.
fn pair(p: &str, a: &str, (z, ns): (&str, &str), (n, name, place): (u32, &str, &str), data: &str, shown: &str) -> String {
    format!("<mc:AlternateContent xmlns:mc=\"{MC}\"><mc:Choice xmlns:{z}=\"{ns}\" Requires=\"{z}\"><{p}:graphicFrame><{p}:nvGraphicFramePr><{p}:cNvPr id=\"{n}\" name=\"{name}\"/><{p}:cNvGraphicFramePr><{a}:graphicFrameLocks noChangeAspect=\"1\"/></{p}:cNvGraphicFramePr><{p}:nvPr/></{p}:nvGraphicFramePr><{p}:xfrm>{place}</{p}:xfrm><{a}:graphic><{a}:graphicData uri=\"{ns}\">{data}</{a}:graphicData></{a}:graphic></{p}:graphicFrame></mc:Choice><mc:Fallback>{shown}</mc:Fallback></mc:AlternateContent>")
}
/// Places for `n` pictures of that shape (its width over its height) in rows, as large as they fit in an area
/// and in the middle of it, with a gap of a tenth of each.
fn in_rows(n: usize, [x, y, w, h]: [f32; 4], shape: f32) -> Vec<[f32; 4]> {
    let shape = shape.clamp(0.05, 20.);
    let size = |across: usize| {
        let down = n.div_ceil(across);
        (w / (across as f32 * 1.1 - 0.1)).min(h / (down as f32 * 1.1 - 0.1) * shape)
    };
    let across = (1..=n).max_by(|a, b| size(*a).total_cmp(&size(*b)).then(b.cmp(a))).unwrap_or(1);
    let (pw, down) = (size(across), n.div_ceil(across));
    let ph = pw / shape;
    let (x0, y0) = (x + (w - pw * (across as f32 * 1.1 - 0.1)) / 2., y + (h - ph * (down as f32 * 1.1 - 0.1)) / 2.);
    (0..n).map(|k| [x0 + (k % across) as f32 * pw * 1.1, y0 + (k / across) as f32 * ph * 1.1, pw, ph]).collect()
}

/// Where the pictures of a summary go down the slide, for a title that goes from here to there, all of them parts
/// of its height: under it or, if it is at the bottom, over it.
fn beside_title(title: Option<[f32; 2]>) -> (f32, f32) {
    match title {
        Some([_, end]) if (0.25..=0.6).contains(&end) => (end + 0.02, 0.92),
        Some([from, end]) if end > 0.6 && from >= 0.35 => (0.06, from.min(0.94) - 0.02),
        _ => (0.27, 0.92),
    }
}
/// The pictures inside a summary, that have their place in its frame, change with it.
pub(super) fn fit_summary(shape: &mut Elem, to: [f32; 4]) {
    if let Some(f) = shape.child_mut("Choice").and_then(|c| c.child_mut("graphicFrame")) {
        fit_frame(f, to);
    }
}
/// The same of the frame of a summary, before it takes its new size.
pub(super) fn fit_frame(f: &mut Elem, to: [f32; 4]) {
    let was = |f: &Elem, k: &str| f.child("xfrm")?.child("ext")?.attr(k)?.parse::<f64>().ok().filter(|v| *v > 0.);
    let (Some(w), Some(h)) = (was(f, "cx"), was(f, "cy")) else { return };
    let by = [to[2] as f64 * EMU as f64 / w, to[3] as f64 * EMU as f64 / h];
    if by.iter().any(|k| !k.is_finite() || *k <= 0. || *k > 1e4) || by.iter().all(|k| (k - 1.).abs() < 1e-4) {
        return;
    }
    let Some(all) = f.child_mut("graphic").and_then(|g| g.child_mut("graphicData")).and_then(|d| d.child_mut("summaryZm")) else { return };
    for z in all.elems_mut().filter(|z| z.is("summaryZmObj")).take(MOST) {
        let Some(x) = z.child_mut("zmPr").and_then(|p| p.child_mut("spPr")).and_then(|p| p.child_mut("xfrm")) else { continue };
        for (name, keys) in [("off", ["x", "y"]), ("ext", ["cx", "cy"])] {
            let Some(e) = x.child_mut(name) else { continue };
            for (key, by) in keys.iter().zip(by) {
                if let Some(v) = e.attr(key).and_then(|v| v.parse::<f64>().ok()) {
                    e.set_attr(key, &format!("{:.0}", (v * by).clamp(-1e12, 1e12)));
                }
            }
        }
    }
}

impl Editor {
    /// Leaves those of some slides that have just come going where they went.
    pub(super) fn receive_zooms(&mut self, new: std::ops::Range<usize>) {
        let sids: HashMap<String, u32> = self.state.slides.iter().map(|d| (key(&d.part), d.sid)).collect();
        for d in &mut self.state.slides[new] {
            let d = Arc::make_mut(d);
            if let Some((xml, rels)) = d.x.as_deref_mut().filter(|x| has_pairs(&x.0.root)) {
                received(xml, rels, dir_of(&d.part), &sids);
            }
        }
    }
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
                found.push((s.id, o.is("sldZmObj"), o.attr("sldId").or(o.attr("sectionId")).unwrap_or_default(), comes_back(of("returnToParent")), ms, of("imageType").as_deref() == Some("cover")));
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
        self.put_zooms(i, to, back, false)
    }
    /// The same of the sections of some slides: they go through all of theirs. Their pictures are those of
    /// the slides they begin with.
    pub fn insert_section_zooms(&mut self, i: usize, to: &[(usize, Vec<u8>)], back: bool) -> R<Vec<u32>> {
        self.put_zooms(i, to, back, true)
    }
    fn put_zooms(&mut self, i: usize, to: &[(usize, Vec<u8>)], back: bool, whole: bool) -> R<Vec<u32>> {
        if to.is_empty() || to.len() > MOST {
            return Err("elige alguna diapositiva".into());
        }
        let mut slides = vec![];
        for (k, _) in to {
            let k = if whole { self.section_of(*k).start } else { *k };
            let d = self.state.slides.get(k).ok_or("no existe esa diapositiva")?;
            let section = d.section.as_ref().map(|s| s.called().to_string());
            if whole && section.is_none() {
                return Err("aquí no hay ninguna sección".into());
            }
            let (part, sid) = (d.part.clone(), d.sid);
            slides.push((part, sid, self.creation_id(k), section.unwrap_or_default()));
        }
        let (sw, sh) = self.size_of(i);
        // One alone, a third of the slide; several, with a gap of a tenth of each.
        let places = if to.len() == 1 { vec![[sw / 3., sh / 3., sw / 3., sh / 3.]] } else { in_rows(to.len(), [sw * 0.1, sh * 0.15, sw * 0.8, sh * 0.7], sw / sh.max(1.)) };
        self.group(|e| {
            let mut ids = vec![];
            for (n, ((to_part, sid, cid, section), (_, png))) in slides.iter().zip(to).enumerate() {
                let (image, link) = e.zoom_rels(i, png.clone(), to_part)?;
                let c = places[n];
                let (id, back) = (guid(*sid, n), u8::from(back));
                ids.push(e.put(i, |p, a, r, n| {
                    let name = format!("{} {n}", ooxml::word(if whole { "Zoom de sección" } else { "Zoom de diapositiva" }));
                    let place = spot(a, c);
                    let look = Look { a, r, image: &image };
                    let pr = |z: &str| look.properties(z, &id, back, [0., 0., c[2], c[3]]);
                    let (z, ns, data) = if whole {
                        ("psez", PSEZ, format!("<psez:sectionZm><psez:sectionZmObj sectionId=\"{}\">{}</psez:sectionZmObj></psez:sectionZm>", escape(section), pr("psez")))
                    } else {
                        ("pslz", PSLZ, format!("<pslz:sldZm><pslz:sldZmObj sldId=\"{sid}\" cId=\"{cid}\">{}</pslz:sldZmObj></pslz:sldZm>", pr("pslz")))
                    };
                    let pic = look.picture(p, n, &name, "", &link, &place);
                    pair(p, a, (z, ns), (n, &name, &place), &data, &pic)
                })?);
            }
            Ok(ids)
        })
    }
    /// A summary of the presentation before the first of those slides, in a section of its own: a picture of
    /// each one, with its section, that begins there if none did. `to` has their pictures and what to call the
    /// sections there are to make; `names`, the one of the summary, its section and that of the slides before.
    /// Returns where it is.
    pub fn insert_summary_zoom(&mut self, to: &[(usize, Vec<u8>, String)], names: [&str; 3]) -> R<usize> {
        let mut to: Vec<_> = to.iter().collect();
        to.sort_by_key(|t| t.0);
        to.dedup_by_key(|t| t.0);
        if to.is_empty() || to.len() > MOST || to.last().is_some_and(|t| t.0 >= self.num()) {
            return Err("elige alguna diapositiva".into());
        }
        let layout = self.layout_with(&["title"]);
        self.group(|e| {
            let at = to[0].0;
            for (k, _, name) in &to {
                if e.section_name(*k).is_none() || e.section_of(*k).start != *k {
                    e.add_section(*k, name, names[2])?;
                }
            }
            let i = e.new_slide(at.checked_sub(1), layout)?;
            e.section_apart(i, names[1])?;
            e.fill_placeholder(i, &["title", "ctrTitle"], &[names[0].to_string()])?;
            let mut each = vec![];
            for (k, png, _) in &to {
                let d = &e.state.slides[k + 1];
                let (part, sid) = (d.part.clone(), d.sid);
                let (id, name) = d.section.as_ref().map(|s| (s.called().to_string(), s.name().to_string())).unwrap_or_default();
                let (image, link) = e.zoom_rels(i, png.clone(), &part)?;
                each.push((sid, id, name, image, link));
            }
            let (sw, sh) = e.size_of(i);
            let title = e.layouts.get(layout).and_then(|l| l.title).map(|t| t.map(|y| y / sh.max(1.)));
            let (top, end) = beside_title(title);
            let area = [sw * 0.07, sh * top, sw * 0.86, sh * (end - top)];
            let places = in_rows(each.len(), area, sw / sh.max(1.));
            e.put(i, |p, a, r, n| {
                let name = format!("{} {n}", ooxml::word("Zoom de resumen"));
                let place = spot(a, area);
                let (mut data, mut pics) = (String::from("<psuz:summaryZm>"), String::new());
                for (k, (sid, section, title, image, link)) in each.iter().enumerate() {
                    let c = places[k];
                    let look = Look { a, r, image };
                    // Inside the frame, from its corner.
                    let pr = look.properties("psuz", &guid(*sid, k), 1, [c[0] - area[0], c[1] - area[1], c[2], c[3]]);
                    data += &format!("<psuz:summaryZmObj sectionId=\"{}\" title=\"{}\">{pr}</psuz:summaryZmObj>", escape(section), escape(title));
                    pics += &look.picture(p, n + 1 + k as u32, &format!("{} {}", ooxml::word("Imagen"), n + 1 + k as u32), title, link, &spot(a, c));
                }
                data += "<psuz:gridLayout/></psuz:summaryZm>";
                let child = place.replacen(":off ", ":chOff ", 1).replacen(":ext ", ":chExt ", 1);
                let group = format!("<{p}:grpSp><{p}:nvGrpSpPr><{p}:cNvPr id=\"{n}\" name=\"{name}\"/><{p}:cNvGrpSpPr><{a}:grpSpLocks noChangeAspect=\"1\"/></{p}:cNvGrpSpPr><{p}:nvPr/></{p}:nvGrpSpPr><{p}:grpSpPr><{a}:xfrm>{place}{child}</{a}:xfrm></{p}:grpSpPr>{pics}</{p}:grpSp>");
                pair(p, a, ("psuz", PSUZ), (n, &name, &place), &data, &group)
            })?;
            Ok(i)
        })
    }
    /// The relationships of a zoom of slide `i`: that of its picture and that of the slide it goes to.
    fn zoom_rels(&mut self, i: usize, png: Vec<u8>, to: &str) -> R<(String, String)> {
        let part = self.d(i).ok_or("no existe esa diapositiva")?.part.clone();
        let media = self.zoom_media(png);
        self.make(None, |e| {
            let rels = &mut e.touch(i)?.1;
            Ok((add_rel(rels, dir_of(&part), "image", &media, false), add_rel(rels, dir_of(&part), "slide", to, false)))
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
    pub(super) fn zoom_places(&self) -> (HashMap<String, u32>, HashMap<String, String>) {
        let s = &self.state.slides;
        let mut first = HashMap::new();
        for d in s {
            if let Some(k) = &d.section {
                first.entry(k.called().to_ascii_uppercase()).or_insert_with(|| d.part.clone());
            }
        }
        (s.iter().map(|d| (key(&d.part), d.sid)).collect(), first)
    }
}

#[cfg(test)]
#[path = "zooms_tests.rs"]
mod tests;
