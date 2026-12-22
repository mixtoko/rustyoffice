//! Lighter pictures in a document of Office: with no more pixels than its size on the page needs,
//! and without what is cropped away. Works on the whole package, whatever program it is for.
use crate::canvas::MAX_PIXELS;
use image::{DynamicImage, ExtendedColorType, ImageFormat};
use ooxml::picture::crop_of;
use ooxml::tree::{Child, Elem, Tree};
use ooxml::{Error, Package};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// Smaller than this it is not worth touching them, in bytes.
const SMALL: usize = 20 << 10;
/// A picture is left as it is unless it gets this much smaller.
const GAIN: f64 = 0.9;
const QUALITY: u8 = 85;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Options {
    /// Dots per inch that are enough; `None` leaves the pixels there are.
    pub dpi: Option<u32>,
    /// Take out what is cropped.
    pub drop_hidden: bool,
}
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Report {
    /// Pictures there are, and how many have changed.
    pub pictures: usize,
    pub changed: usize,
    /// Bytes of all of them, before and after.
    pub before: u64,
    pub after: u64,
}

/// A place where a picture is shown.
struct Use {
    crop: [f32; 4],
    /// Of the box it is in, in points.
    size: Option<(f64, f64)>,
    /// A fill, or a picture that also has its drawing in SVG: its crop stays.
    keep: bool,
}
#[derive(Default)]
struct Medium {
    path: String,
    uses: Vec<Use>,
    /// Used in some way that is not understood here: it is not touched.
    other: bool,
}
struct Done {
    bytes: Vec<u8>,
    ext: &'static str,
    cropped: bool,
}

/// `shown` has pictures and the size in points they are seen at, where the file does not say it
/// well: in a sheet it depends on the cells.
pub fn lighter(q: &mut Package, o: &Options, shown: &[(Arc<Vec<u8>>, f64, f64)]) -> Result<Report, Error> {
    let owners: Vec<String> = q.names().filter_map(|n| n.strip_suffix(".rels")?.rsplit_once("_rels/").map(|(d, n)| format!("{d}{n}"))).filter(|p| !p.is_empty()).collect();
    let page = slide_size(q);
    let mut media: BTreeMap<String, Medium> = BTreeMap::new();
    // Each part with the relationships of its pictures.
    let mut parts: Vec<(String, HashMap<String, String>)> = vec![];
    // What is there for something else too, which would be left without it.
    let mut others: Vec<String> = vec![];
    for p in owners {
        let mut ids: HashMap<String, String> = HashMap::new();
        for (i, r) in q.relationships(&p).into_iter().filter(|(_, r)| !r.external) {
            if r.kind == "image" {
                ids.insert(i, r.target);
            } else {
                others.push(r.target);
            }
        }
        if ids.is_empty() {
            continue;
        }
        for t in ids.values() {
            media.entry(t.to_lowercase()).or_insert_with(|| Medium { path: t.clone(), ..Medium::default() });
        }
        let tree = q.part(&p).and_then(|b| Tree::read(&b));
        let Ok(tree) = tree else {
            ids.values().for_each(|t| mark(&mut media, t));
            continue;
        };
        let mut seen = Seen { ids: &ids, media: &mut media, page, understood: HashSet::new() };
        seen.element(&tree.root, (1., 1.), None);
        let understood = seen.understood;
        tree.root.walk(&mut |e| {
            for (k, v) in e.list() {
                // Any other attribute that names one of them.
                if let Some(t) = ids.get(v).filter(|_| k.contains(':') && !(understood.contains(&e.id) && e.is("blip"))) {
                    mark(&mut media, t);
                }
            }
        });
        parts.push((p, ids));
    }
    others.iter().for_each(|t| mark(&mut media, t));
    let mut r = Report::default();
    let mut done: HashMap<String, Done> = HashMap::new();
    let all: Vec<(&String, &Medium)> = media.iter().collect();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(4);
    // A few at a time: whole, each one may take hundreds of MB.
    for v in all.chunks(threads) {
        let read: Vec<(&String, &Medium, Vec<u8>)> = v.iter().filter_map(|(k, m)| Some((*k, *m, q.part(&m.path).ok()?))).collect();
        let new: Vec<Option<Done>> = std::thread::scope(|s| {
            let h: Vec<_> = read.iter().map(|(_, m, b)| s.spawn(move || one(b, m, o, shown))).collect();
            h.into_iter().map(|h| h.join().ok().flatten()).collect()
        });
        for ((k, _, b), n) in read.iter().zip(new) {
            r.pictures += 1;
            r.before += b.len() as u64;
            r.after += n.as_ref().map_or(b.len(), |n| n.bytes.len()) as u64;
            if let Some(n) = n {
                r.changed += 1;
                done.insert(k.to_string(), n);
            }
        }
    }
    put(q, &media, &parts, done)?;
    Ok(r)
}

fn mark(media: &mut BTreeMap<String, Medium>, target: &str) {
    if let Some(m) = media.get_mut(&target.to_lowercase()) {
        m.other = true;
    }
}

fn slide_size(q: &mut Package) -> Option<(f64, f64)> {
    let p = q.primary().ok().filter(|p| p.to_lowercase().starts_with("ppt/"))?;
    let n = q.xml(&p).ok()?;
    let s = n.child("sldSz")?;
    Some((s.num::<f64>("cx")? / 12_700., s.num::<f64>("cy")? / 12_700.)).filter(|s| s.0 > 0. && s.1 > 0.)
}

/// Looks for the pictures of a part.
struct Seen<'a> {
    ids: &'a HashMap<String, String>,
    media: &'a mut BTreeMap<String, Medium>,
    page: Option<(f64, f64)>,
    understood: HashSet<u32>,
}
/// Of an `xfrm` or an `extent`: `cx` and `cy` of that child, in points.
fn measures(e: Option<&Elem>) -> Option<(f64, f64)> {
    let n = |k: &str| e?.attr(k)?.trim().parse::<f64>().ok().map(|v| v / 12_700.).filter(|v| v.is_finite() && *v > 0.);
    Some((n("cx")?, n("cy")?))
}
impl Seen<'_> {
    /// `scale` is that of the groups it is in; `frame`, the size the document gives it.
    fn element(&mut self, e: &Elem, scale: (f64, f64), frame: Option<(f64, f64)>) {
        let (mut scale, mut frame) = (scale, frame);
        match e.local() {
            "inline" | "anchor" => frame = measures(e.child("extent")),
            "grpSp" | "wgp" => {
                let x = e.child("grpSpPr").and_then(|p| p.child("xfrm"));
                if let (Some(a), Some(b)) = (measures(x.and_then(|x| x.child("ext"))), measures(x.and_then(|x| x.child("chExt")))) {
                    scale = (scale.0 * a.0 / b.0, scale.1 * a.1 / b.1);
                }
            }
            "blipFill" => self.fill(e, None),
            "pic" => {
                let own = measures(e.child("spPr").and_then(|p| p.child("xfrm")).and_then(|x| x.child("ext"))).map(|s| (s.0 * scale.0, s.1 * scale.1));
                let size = match (own, frame) {
                    (Some(a), Some(b)) => Some((a.0.max(b.0), a.1.max(b.1))),
                    (a, b) => a.or(b),
                };
                if let Some(f) = e.child("blipFill") {
                    self.fill(f, Some(size));
                }
                return;
            }
            _ => {}
        }
        for c in e.elems() {
            self.element(c, scale, frame);
        }
    }
    /// `picture` is its size, if it is a picture and not the fill of something.
    fn fill(&mut self, f: &Elem, picture: Option<Option<(f64, f64)>>) {
        let Some(b) = f.child("blip") else { return };
        let Some(m) = b.attr("embed").and_then(|i| self.ids.get(&i)).and_then(|t| self.media.get_mut(&t.to_lowercase())) else { return };
        let size = match picture {
            Some(s) => s,
            // What fills something is not seen larger than the slide.
            None => self.page.filter(|_| f.child("tile").is_none()),
        };
        let mut keep = picture.is_none();
        b.walk(&mut |e| keep |= e.id != b.id && e.list().iter().any(|(k, _)| k.ends_with(":embed")));
        m.uses.push(Use { crop: crop_of(&f.to_node()), size, keep });
        // A crop that adds space around is not for here.
        let odd = f.child("srcRect").is_some_and(|r| ["l", "t", "r", "b"].iter().any(|k| r.attr(k).is_some_and(|v| v.trim().starts_with('-'))));
        if !odd {
            self.understood.insert(b.id);
        }
    }
}

fn one(b: &[u8], m: &Medium, o: &Options, shown: &[(Arc<Vec<u8>>, f64, f64)]) -> Option<Done> {
    if m.other || m.uses.is_empty() {
        return None;
    }
    // The inks of a press would become colours of a screen.
    if segments(b).any(|s| matches!(s[1], 0xC0..=0xC2) && s.get(9) == Some(&4)) {
        return None;
    }
    // An animation would lose all but its first picture.
    let format = crate::image_read::format(b).filter(|f| matches!(f, ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::Bmp))?;
    let (w, h) = crate::image_read::dimensions(b).filter(|(w, h)| *w > 0 && *h > 0 && *w as u64 * *h as u64 <= MAX_PIXELS)?;
    let first = m.uses[0].crop;
    let same = m.uses.iter().all(|u| !u.keep && u.crop == first);
    let cut = Some(first).filter(|c| o.drop_hidden && same && c.iter().any(|v| *v > 0.));
    let scale = match o.dpi {
        None => 1.,
        Some(d) => {
            let known: Vec<(f64, f64)> = shown.iter().filter(|s| s.0.as_slice() == b).map(|s| (s.1, s.2)).collect();
            // What the file of a workbook says is often old.
            let sheet = m.path.to_lowercase().starts_with("xl/");
            let largest = |u: &Use| {
                if sheet && known.is_empty() {
                    return None;
                }
                let sizes = if known.is_empty() { vec![u.size?] } else { known.clone() };
                let seen = |a: f32, z: f32| (1. - a as f64 - z as f64).max(0.05);
                let (x, y) = (seen(u.crop[0], u.crop[2]), seen(u.crop[1], u.crop[3]));
                Some(sizes.iter().map(|s| (s.0 / x / w as f64).max(s.1 / y / h as f64)).fold(0., f64::max) * d as f64 / 72.)
            };
            m.uses.iter().map(largest).try_fold(0f64, |a, v| Some(a.max(v?))).unwrap_or(1.)
        }
    };
    // A little less is not seen, and costs quality.
    let scale = Some(scale).filter(|s| *s < 0.9 && b.len() >= SMALL);
    if cut.is_none() && scale.is_none() {
        return None;
    }
    let mut im = crate::image_read::decode(b)?;
    let grey = matches!(im, DynamicImage::ImageLuma8(_));
    if let Some(c) = cut {
        let from = |v: f32, n: u32| ((v as f64 * n as f64).round() as u32).min(n - 1);
        let (x, y) = (from(c[0], w), from(c[1], h));
        im = im.crop_imm(x, y, (w - x - from(c[2], w).min(w - x - 1)).max(1), (h - y - from(c[3], h).min(h - y - 1)).max(1));
    }
    if let Some(s) = scale {
        let side = |n: u32| ((n as f64 * s - 1e-6).ceil() as u32).clamp(1, n);
        im = {
            let (w, h) = (side(im.width()), side(im.height()));
            crate::image_write::resized(im, w, h)
        };
    }
    if grey {
        im = im.into_luma8().into();
    }
    let see_through = im.color().has_alpha() && im.to_rgba8().pixels().any(|p| p[3] < 255);
    let (bytes, ext) = if format == ImageFormat::Jpeg {
        (with_profile(b, crate::image_write::jpeg_of(im, QUALITY)?), "jpeg")
    } else {
        let colours = png_colours(b);
        let p = with_colours(crate::image_write::png_of(&im)?, &colours, im.color().has_color());
        // A photo kept as a PNG: as a JPEG it is many times smaller. A drawing is not.
        let photo = if see_through || !colours.is_empty() || p.len() < SMALL { None } else { crate::image_write::jpeg_of(im, 90).filter(|j| j.len() * 4 < p.len()) };
        match photo {
            Some(j) => (j, "jpeg"),
            None => (p, "png"),
        }
    };
    // What is cropped goes even if it does not save much: it was asked for.
    let less = (bytes.len() as f64) < b.len() as f64 * GAIN;
    (less || cut.is_some()).then_some(Done { bytes, ext, cropped: cut.is_some() })
}

/// The pieces of a JPEG before its data, whole.
fn segments(b: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut i = if b.starts_with(&[0xFF, 0xD8]) { 2 } else { b.len() };
    std::iter::from_fn(move || {
        let Some(&[0xFF, m, a, z]) = b.get(i..i + 4) else { return None };
        let n = u16::from_be_bytes([a, z]) as usize + 2;
        let s = b.get(i..i + n).filter(|_| m != 0xDA && n >= 4)?;
        i += n;
        Some(s)
    })
}
/// The pieces of a PNG that say how its colours are, whole; and whether it is in colour.
fn png_colours(b: &[u8]) -> Vec<(Vec<u8>, bool)> {
    let mut v = vec![];
    let mut i = 8usize;
    let colour = b.get(25).is_some_and(|c| c & 2 != 0);
    while let Some(h) = b.get(i..i.saturating_add(8)).filter(|_| b.starts_with(b"\x89PNG")) {
        let n = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as usize;
        let Some(c) = b.get(i..i.saturating_add(n).saturating_add(12)) else { break };
        match &h[4..8] {
            b"IDAT" | b"IEND" => break,
            b"iCCP" | b"gAMA" | b"cHRM" => v.push((c.to_vec(), colour)),
            _ => {}
        }
        i += n + 12;
    }
    v
}
fn with_colours(mut to: Vec<u8>, from: &[(Vec<u8>, bool)], colour: bool) -> Vec<u8> {
    // After the header, of 25 bytes. A profile for colours does not go with greys.
    let v: Vec<u8> = from.iter().filter(|c| c.1 == colour).flat_map(|c| c.0.iter().copied()).collect();
    if to.len() > 33 {
        to.splice(33..33, v);
    }
    to
}

/// A JPEG with the colour profile of the one it was made from, without which its colours change.
fn with_profile(from: &[u8], mut to: Vec<u8>) -> Vec<u8> {
    let Some(kinds) = crate::image_read::color_type(&to).map(|c| if c == ExtendedColorType::L8 { b"GRAY" } else { b"RGB " }) else { return to };
    let mut v = vec![];
    for s in segments(from).filter(|s| s[1] == 0xE2 && s[4..].starts_with(b"ICC_PROFILE\0")) {
        // The first piece says what colours it is for.
        if v.is_empty() && s.get(18 + 16..18 + 20) != Some(kinds.as_slice()) {
            return to;
        }
        v.extend_from_slice(s);
    }
    // After the header, which has to be the first.
    let at = if to.get(2..4) == Some(&[0xFF, 0xE0]) { 4 + u16::from_be_bytes([to[4], to[5]]) as usize } else { 2 };
    if at <= to.len() {
        to.splice(at..at, v);
    }
    to
}

/// Leaves the new ones in the package.
fn put(q: &mut Package, media: &BTreeMap<String, Medium>, parts: &[(String, HashMap<String, String>)], done: HashMap<String, Done>) -> Result<(), Error> {
    // Those that change their name, as they change their format.
    let mut renamed: HashMap<String, String> = HashMap::new();
    let mut types: Vec<(String, &str)> = vec![];
    let cropped: HashSet<&String> = done.iter().filter(|d| d.1.cropped).map(|d| d.0).collect();
    for (p, ids) in parts {
        if ids.values().any(|t| cropped.contains(&t.to_lowercase())) {
            ooxml::parts::edit(q, p, |t| {
                t.root.walk_mut(&mut |e| {
                    if e.is("blipFill") && e.child("blip").and_then(|b| b.attr("embed")).and_then(|i| ids.get(&i)).is_some_and(|t| cropped.contains(&t.to_lowercase())) {
                        e.remove("srcRect");
                    }
                });
                Ok(())
            })?;
        }
    }
    for (k, d) in done {
        let old = &media[&k].path;
        let (stem, ext) = old.rsplit_once('.').unwrap_or((old, ""));
        let same = ext.eq_ignore_ascii_case(d.ext) || d.ext == "jpeg" && ext.eq_ignore_ascii_case("jpg");
        if same {
            q.set(old, d.bytes);
            continue;
        }
        let new = (0..).map(|n| if n == 0 { format!("{stem}.{}", d.ext) } else { format!("{stem}_{n}.{}", d.ext) }).find(|p| !q.exists(p)).unwrap_or_default();
        q.set(&new, d.bytes);
        q.delete(old);
        types.push((new.clone(), if d.ext == "png" { "image/png" } else { "image/jpeg" }));
        renamed.insert(k, new);
    }
    if renamed.is_empty() {
        return Ok(());
    }
    for (p, ids) in parts {
        if !ids.values().any(|t| renamed.contains_key(&t.to_lowercase())) {
            continue;
        }
        ooxml::parts::edit(q, &ooxml::parts::rels_path(p), |t| {
            for e in t.root.elems_mut() {
                if let Some(n) = e.attr("Id").and_then(|i| renamed.get(&ids.get(&i)?.to_lowercase())) {
                    e.set_attr("Target", &format!("/{n}"));
                }
            }
            Ok(())
        })?;
    }
    ooxml::parts::edit(q, "[Content_Types].xml", |t| {
        t.root.children.retain(|c| !matches!(c, Child::E(e) if e.attr("PartName").is_some_and(|n| renamed.contains_key(&n.trim_start_matches('/').to_lowercase()))));
        Ok(())
    })?;
    types.into_iter().try_for_each(|(p, t)| ooxml::parts::add_type(q, &p, t))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Noise, which neither format makes small: `w` by `h`.
    fn noise(w: u32, h: u32) -> DynamicImage {
        let mut s = 7u32;
        image::RgbImage::from_fn(w, h, |x, _| {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            image::Rgb([(s >> 24) as u8, (x * 255 / w) as u8, (s >> 16) as u8 / 2])
        })
        .into()
    }
    fn jpeg(w: u32, h: u32) -> Vec<u8> {
        crate::image_write::jpeg_of(noise(w, h), 95).unwrap()
    }
    const PT: u32 = 12_700;
    fn pic(id: &str, crop: &str, w: u32, h: u32) -> String {
        format!("<p:pic><p:blipFill><a:blip r:embed=\"{id}\"/>{crop}<a:stretch/></p:blipFill><p:spPr><a:xfrm><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm></p:spPr></p:pic>", w * PT, h * PT)
    }
    /// A slide of 720 by 540 points with that inside, and its pictures `rId1`...
    fn slide(inside: &str, pictures: &[(&str, Vec<u8>)]) -> Package {
        const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        const P: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
        let rels: String = pictures.iter().enumerate().map(|(i, p)| format!("<Relationship Id=\"rId{}\" Type=\"{R}/image\" Target=\"../media/{}\"/>", i + 1, p.0)).collect();
        let mut q = Package::new(&[
            ("[Content_Types].xml", "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/ppt/media/a.png\" ContentType=\"image/png\"/></Types>"),
            ("_rels/.rels", &format!("<Relationships xmlns=\"{P}\"><Relationship Id=\"a\" Type=\"{R}/officeDocument\" Target=\"ppt/presentation.xml\"/></Relationships>")),
            ("ppt/presentation.xml", &format!("<p:presentation xmlns:p=\"p\"><p:sldSz cx=\"{}\" cy=\"{}\"/></p:presentation>", 720 * PT, 540 * PT)),
            ("ppt/slides/slide1.xml", &format!("<p:sld xmlns:p=\"p\" xmlns:a=\"a\" xmlns:r=\"{R}\">{inside}</p:sld>")),
            ("ppt/slides/_rels/slide1.xml.rels", &format!("<Relationships xmlns=\"{P}\">{rels}</Relationships>")),
        ]);
        for (n, b) in pictures {
            q.set(&format!("ppt/media/{n}"), b.clone());
        }
        q
    }
    fn size(q: &mut Package, n: &str) -> (u32, u32) {
        crate::image_read::dimensions(&q.part(&format!("ppt/media/{n}")).unwrap()).unwrap()
    }
    fn text(q: &mut Package) -> String {
        String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap()
    }
    const CROP: &str = "<a:srcRect l=\"25000\" r=\"25000\" b=\"50000\"/>";

    #[test]
    fn as_large_as_it_is_seen() {
        // 144 points at 150 dpi are 300 pixels; the second one is seen twice, and the largest counts.
        let x = [pic("rId1", "", 144, 72), pic("rId2", "", 72, 36), pic("rId2", "", 288, 144)].concat();
        let mut q = slide(&x, &[("a.jpg", jpeg(800, 400)), ("b.jpg", jpeg(800, 400)), ("c.jpg", jpeg(800, 400))]);
        let r = lighter(&mut q, &Options { dpi: Some(150), drop_hidden: true }, &[]).unwrap();
        assert_eq!((r.pictures, r.changed), (3, 2));
        assert!(r.after < r.before);
        assert_eq!((size(&mut q, "a.jpg"), size(&mut q, "b.jpg")), ((300, 150), (600, 300)));
        assert_eq!(size(&mut q, "c.jpg"), (800, 400), "nobody shows it: it is not known how large");
        // Again there is nothing to do.
        assert_eq!(lighter(&mut q, &Options { dpi: Some(150), drop_hidden: true }, &[]).unwrap().changed, 0);
        // The package is still one.
        let mut q = Package::from_bytes(q.write().unwrap()).unwrap();
        assert_eq!(size(&mut q, "a.jpg"), (300, 150));
    }
    #[test]
    fn what_is_cropped_goes_only_if_nobody_shows_it() {
        let o = Options { dpi: None, drop_hidden: true };
        let mut q = slide(&pic("rId1", CROP, 100, 50), &[("a.jpg", jpeg(400, 200))]);
        assert_eq!(lighter(&mut q, &o, &[]).unwrap().changed, 1);
        assert_eq!(size(&mut q, "a.jpg"), (200, 100));
        assert!(!text(&mut q).contains("srcRect"));
        // Seen whole somewhere else, as a fill, in an unknown way, or with space around.
        let whole = pic("rId1", "", 100, 50);
        let fill = "<p:sp><p:spPr><a:blipFill><a:blip r:embed=\"rId1\"/><a:srcRect l=\"25000\" r=\"25000\" b=\"50000\"/><a:stretch/></a:blipFill></p:spPr></p:sp>";
        let other = "<p:x r:pict=\"rId1\"/>";
        let around = pic("rId1", "<a:srcRect l=\"-5000\"/>", 100, 50);
        for x in [whole.as_str(), fill, other, &around] {
            let mut q = slide(&[pic("rId1", CROP, 100, 50).as_str(), x].concat(), &[("a.jpg", jpeg(400, 200))]);
            assert_eq!(lighter(&mut q, &o, &[]).unwrap().changed, 0, "{x}");
            assert!(text(&mut q).contains("srcRect"));
        }
        // With fewer dots, the crop stays and what is seen has enough.
        let mut q = slide(&pic("rId1", CROP, 72, 36), &[("a.jpg", jpeg(800, 400))]);
        lighter(&mut q, &Options { dpi: Some(100), drop_hidden: false }, &[]).unwrap();
        assert_eq!(size(&mut q, "a.jpg"), (200, 100));
        assert!(text(&mut q).contains("srcRect"));
    }
    #[test]
    fn what_something_else_uses_stays() {
        const RELS: &str = "ppt/slides/_rels/slide1.xml.rels";
        for (kind, changed) in [("image", 1), ("video", 0)] {
            let b = jpeg(400, 200);
            let mut q = slide(&pic("rId1", CROP, 100, 50), &[("a.jpg", b.clone())]);
            let r = String::from_utf8(q.part(RELS).unwrap()).unwrap();
            q.set(RELS, r.replace("</Rel", &format!("<Relationship Id=\"rId9\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}\" Target=\"../media/A.jpg\"/></Rel")).into_bytes());
            assert_eq!(lighter(&mut q, &Options { dpi: None, drop_hidden: true }, &[]).unwrap().changed, changed, "{kind}");
            assert_eq!(q.part("ppt/media/a.jpg").unwrap() == b, changed == 0);
        }
    }
    #[test]
    fn groups_fills_and_given_sizes() {
        let o = Options { dpi: Some(72), drop_hidden: false };
        // A group that shows what is inside at half its size.
        let g = format!("<p:grpSp><p:grpSpPr><a:xfrm><a:ext cx=\"{0}\" cy=\"{0}\"/><a:chExt cx=\"{1}\" cy=\"{1}\"/></a:xfrm></p:grpSpPr>{2}</p:grpSp>", 100 * PT, 200 * PT, pic("rId1", "", 200, 100));
        let mut q = slide(&g, &[("a.jpg", jpeg(400, 200))]);
        lighter(&mut q, &o, &[]).unwrap();
        assert_eq!(size(&mut q, "a.jpg"), (100, 50));
        // A background is as large as the slide.
        let mut q = slide("<p:bgPr><a:blipFill><a:blip r:embed=\"rId1\"/><a:stretch/></a:blipFill></p:bgPr>", &[("a.jpg", jpeg(1440, 1080))]);
        lighter(&mut q, &o, &[]).unwrap();
        assert_eq!(size(&mut q, "a.jpg"), (720, 540));
        // The size that is given counts more than that of the file.
        let b = jpeg(400, 200);
        let mut q = slide(&pic("rId1", "", 400, 200), &[("a.jpg", b.clone())]);
        lighter(&mut q, &o, &[(Arc::new(b), 100., 50.)]).unwrap();
        assert_eq!(size(&mut q, "a.jpg"), (100, 50));
    }
    #[test]
    fn a_photo_in_a_png_becomes_a_jpeg_and_a_drawing_does_not() {
        let soft = |w: u32, h: u32, a: u8| -> Vec<u8> {
            let mut s = 7u32;
            let p = image::RgbaImage::from_fn(w, h, |x, y| {
                s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let v = ((x + y) * 200 / (w + h)) as u8 + (s >> 29) as u8;
                image::Rgba([v, v / 2 + (s >> 30) as u8, 255 - v, a])
            });
            crate::image_write::png_of(&p.into()).unwrap()
        };
        let x = pic("rId1", CROP, 400, 200);
        let mut q = slide(&x, &[("a.png", soft(800, 400, 255))]);
        let r = lighter(&mut q, &Options { dpi: None, drop_hidden: true }, &[]).unwrap();
        assert_eq!(r.changed, 1);
        let mut q = Package::from_bytes(q.write().unwrap()).unwrap();
        assert!(!q.exists("ppt/media/a.png"));
        assert_eq!(size(&mut q, "a.jpeg"), (400, 200));
        assert_eq!(q.relationships("ppt/slides/slide1.xml")["rId1"].target, "ppt/media/a.jpeg");
        let t = String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap();
        assert!(t.contains("/ppt/media/a.jpeg") && !t.contains("a.png"), "{t}");
        // Transparent: it stays a PNG.
        let mut q = slide(&x, &[("a.png", soft(800, 400, 100))]);
        lighter(&mut q, &Options { dpi: None, drop_hidden: true }, &[]).unwrap();
        assert_eq!(size(&mut q, "a.png"), (400, 200));
    }
    #[test]
    fn the_colour_profile_stays() {
        let mut icc = b"ICC_PROFILE\0\x01\x01".to_vec();
        icc.extend([0; 16]);
        icc.extend(b"RGB XYZ profile");
        let mut b = jpeg(400, 200);
        let mut s = vec![0xFF, 0xE2, 0, icc.len() as u8 + 2];
        s.extend(&icc);
        b.splice(2..2, s);
        let mut q = slide(&pic("rId1", "", 72, 36), &[("a.jpg", b.clone())]);
        lighter(&mut q, &Options { dpi: Some(96), drop_hidden: false }, &[]).unwrap();
        let n = q.part("ppt/media/a.jpg").unwrap();
        assert!(n.windows(icc.len()).any(|w| w == icc));
        assert_eq!(crate::image_read::decode(&n).map(|i| i.width()), Some(96));
        // One for the inks of a press is not for a picture on the screen.
        let i = b.windows(4).position(|w| w == b"RGB ").unwrap();
        b[i..i + 4].copy_from_slice(b"CMYK");
        assert_eq!(with_profile(&b, jpeg(20, 10)), jpeg(20, 10));
    }
    #[test]
    fn colours_of_a_png() {
        let mut b = crate::image_write::png_of(&noise(400, 200)).unwrap();
        // Gamma of 1/2.2, with its checksum.
        let g = [0, 0, 0, 4, b'g', b'A', b'M', b'A', 0, 0, 0xB1, 0x8F, 0x0B, 0xFC, 0x61, 0x05];
        b.splice(33..33, g);
        let mut q = slide(&pic("rId1", "", 72, 36), &[("a.png", b)]);
        lighter(&mut q, &Options { dpi: Some(96), drop_hidden: false }, &[]).unwrap();
        let n = q.part("ppt/media/a.png").unwrap();
        assert!(n.windows(g.len()).any(|w| w == g));
        assert_eq!(crate::image_read::decode(&n).map(|i| i.width()), Some(96));
    }
    #[test]
    fn a_picture_with_its_svg_keeps_the_crop() {
        let x = pic("rId1", CROP, 100, 50).replace("<a:blip r:embed=\"rId1\"/>", "<a:blip r:embed=\"rId1\"><a:extLst><a:ext><s:svgBlip xmlns:s=\"s\" r:embed=\"rId2\"/></a:ext></a:extLst></a:blip>");
        let mut q = slide(&x, &[("a.jpg", jpeg(400, 200)), ("b.svg", b"<svg/>".to_vec())]);
        assert_eq!(lighter(&mut q, &Options { dpi: None, drop_hidden: true }, &[]).unwrap().changed, 0);
        assert!(text(&mut q).contains("srcRect"));
    }
    #[test]
    fn broken_things_stay_as_they_are() {
        let bad = [jpeg(400, 200)[..2000].to_vec(), b"\xFF\xD8\xFF".to_vec(), vec![0; 40_000]];
        for b in bad {
            let mut q = slide(&pic("rId1", CROP, 10, 5), &[("a.jpg", b.clone())]);
            let r = lighter(&mut q, &Options { dpi: Some(96), drop_hidden: true }, &[]).unwrap();
            if r.changed == 0 {
                assert_eq!(q.part("ppt/media/a.jpg").unwrap(), b);
            }
        }
        let mut q = slide("<broken", &[("a.jpg", jpeg(400, 200))]);
        assert_eq!(lighter(&mut q, &Options { dpi: Some(96), drop_hidden: true }, &[]).unwrap().changed, 0);
    }
}
